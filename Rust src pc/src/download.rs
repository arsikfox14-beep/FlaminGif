use crate::ffmpeg::{command, ytdlp_path, CancelFlag, SharedProgress};
use crate::lang;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::thread;

#[derive(Clone, Debug)]
pub struct DownloadOptions {
    pub url: String,
    pub audio: bool,
    pub audio_format: String,
    pub quality: String,
    pub output_dir: PathBuf,
}

struct Attempt {
    format: Option<String>,
    extractor: Option<String>,
    browser: Option<String>,
}

#[derive(Clone, Debug)]
struct SpotifyTrack {
    title: String,
    artist: String,
}

impl SpotifyTrack {
    fn query(&self) -> String {
        if self.artist.trim().is_empty() {
            self.title.clone()
        } else {
            format!("{} {}", self.artist.trim(), self.title.trim())
        }
    }
}

#[derive(Debug)]
struct SpotifySelection {
    tracks: Vec<SpotifyTrack>,
    /// Название альбома или плейлиста. Пусто для одиночного трека.
    collection: String,
}

pub fn is_spotify(url: &str) -> bool {
    let value = url.to_lowercase();
    value.contains("spotify.com")
        || value.starts_with("spotify:")
        || value.contains("spoti.fi")
        || value.contains("spotify.link")
}

fn take_id(rest: &str) -> String {
    rest.chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Понимает обычные ссылки (включая /intl-xx/) и URI вида spotify:album:id.
fn parse_spotify_url(url: &str) -> Option<(String, String)> {
    let value = url.trim();
    let lower = value.to_lowercase();
    for kind in ["track", "album", "playlist"] {
        let marker = format!("spotify:{}:", kind);
        if let Some(pos) = lower.find(&marker) {
            let id = take_id(&value[pos + marker.len()..]);
            if !id.is_empty() {
                return Some((kind.to_string(), id));
            }
        }
    }

    let marker = "spotify.com/";
    let pos = lower.find(marker)?;
    let mut rest = &value[pos + marker.len()..];
    if rest.to_lowercase().starts_with("intl-") {
        if let Some(slash) = rest.find('/') {
            rest = &rest[slash + 1..];
        }
    }
    let slash = rest.find('/')?;
    let kind = rest[..slash].to_lowercase();
    if !matches!(kind.as_str(), "track" | "album" | "playlist") {
        return None;
    }
    let id = take_id(&rest[slash + 1..]);
    if id.is_empty() {
        None
    } else {
        Some((kind, id))
    }
}

/// Разворачивает короткие ссылки spoti.fi / spotify.link.
fn spotify_target(url: &str) -> Option<(String, String)> {
    if let Some(found) = parse_spotify_url(url) {
        return Some(found);
    }
    let lower = url.to_lowercase();
    if lower.contains("spoti.fi/") || lower.contains("spotify.link/") {
        let link = if lower.starts_with("http") {
            url.trim().to_string()
        } else {
            format!("https://{}", url.trim().trim_start_matches('/'))
        };
        let response = ureq::get(&link)
            .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .timeout(std::time::Duration::from_secs(20))
            .call()
            .ok()?;
        return parse_spotify_url(response.get_url());
    }
    None
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn spotify_playable(item: &Value) -> bool {
    item.get("isPlayable")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

fn spotify_artists(entity: &Value) -> String {
    entity
        .get("artists")
        .and_then(|v| v.as_array())
        .map(|artists| {
            artists
                .iter()
                .filter_map(|artist| artist.get("name").and_then(|v| v.as_str()))
                .map(|name| name.trim())
                .filter(|name| !name.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn parse_spotify_html(html: &str) -> Result<SpotifySelection, String> {
    let marker = "id=\"__NEXT_DATA__\"";
    let pos = html
        .find(marker)
        .ok_or_else(|| lang::t("Не удалось прочитать ссылку Spotify.", "Could not read the Spotify link.").to_string())?;
    let start = html[pos..]
        .find('>')
        .map(|offset| pos + offset + 1)
        .ok_or_else(|| lang::t("Не удалось прочитать ссылку Spotify.", "Could not read the Spotify link.").to_string())?;
    let end = html[start..]
        .find("</script>")
        .map(|offset| start + offset)
        .ok_or_else(|| lang::t("Не удалось прочитать ссылку Spotify.", "Could not read the Spotify link.").to_string())?;
    let root: Value = serde_json::from_str(&html[start..end])
        .map_err(|e| lang::s(
            format!("Некорректный ответ Spotify: {}", e),
            format!("Invalid Spotify response: {}", e),
        ))?;

    let page = root.pointer("/props/pageProps");
    let status = page
        .and_then(|v| v.get("status"))
        .and_then(|v| v.as_i64());
    if status == Some(404) {
        return Err(lang::t("Spotify: ссылка устарела или страница не найдена.", "Spotify: the link is outdated or the page was not found.").to_string());
    }
    if status == Some(451) {
        return Err(lang::t(
            "Spotify: этот альбом или плейлист недоступен в вашем регионе (451). Нужен VPN.",
            "Spotify: this album or playlist is not available in your region (451). A VPN is required.",
        ).to_string());
    }
    if let Some(code) = status {
        if code >= 400 {
            return Err(lang::s(
                format!("Spotify вернул ошибку {}.", code),
                format!("Spotify returned error {}.", code),
            ));
        }
    }
    let entity = page
        .and_then(|v| v.pointer("/state/data/entity"))
        .ok_or_else(|| lang::t("Не удалось прочитать ссылку Spotify.", "Could not read the Spotify link.").to_string())?;

    let kind = entity.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let name = entity
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let mut tracks: Vec<SpotifyTrack> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(list) = entity.get("trackList").and_then(|v| v.as_array()) {
        for item in list {
            if !spotify_playable(item) {
                continue;
            }
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let artist = item
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() {
                continue;
            }
            let key = format!("{}|{}", artist.to_lowercase(), title.to_lowercase());
            if !seen.insert(key) {
                continue;
            }
            tracks.push(SpotifyTrack {
                title,
                artist,
            });
        }
    }

    let collection = if kind.eq_ignore_ascii_case("album")
        || kind.eq_ignore_ascii_case("playlist")
        || !tracks.is_empty()
    {
        if name.is_empty() {
            lang::t("Плейлист Spotify", "Spotify playlist").to_string()
        } else {
            name
        }
    } else {
        String::new()
    };

    if tracks.is_empty() {
        if kind.eq_ignore_ascii_case("album") || kind.eq_ignore_ascii_case("playlist") {
            return Err(lang::t("В ссылке Spotify не нашлось доступных треков.", "No playable tracks found in the Spotify link.").to_string());
        }
        if !spotify_playable(entity) {
            return Err(lang::t("Этот трек Spotify недоступен для прослушивания.", "This Spotify track is not playable.").to_string());
        }
        let title = entity
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| entity.get("title").and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            return Err(lang::t("Не удалось прочитать название трека Spotify.", "Could not read the Spotify track title.").to_string());
        }
        tracks.push(SpotifyTrack {
            title,
            artist: spotify_artists(entity),
        });
    }

    Ok(SpotifySelection { tracks, collection })
}

fn fetch_spotify_embed(kind: &str, id: &str) -> Result<SpotifySelection, String> {
    let url = format!("https://open.spotify.com/embed/{}/{}", kind, id);
    let response = ureq::get(&url)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .set("Accept", "text/html,application/xhtml+xml")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(404, _) => lang::t(
                "Spotify: ссылка устарела или страница недоступна в регионе.",
                "Spotify: the link is outdated or unavailable in your region.",
            ).to_string(),
            ureq::Error::Status(code, _) => lang::s(
                format!("Spotify вернул ошибку {}.", code),
                format!("Spotify returned error {}.", code),
            ),
            other => lang::s(
                format!("Не удалось связаться со Spotify: {}", other),
                format!("Could not reach Spotify: {}", other),
            ),
        })?;
    let html = response
        .into_string()
        .map_err(|e| lang::s(
            format!("Не удалось прочитать ответ Spotify: {}", e),
            format!("Could not read the Spotify response: {}", e),
        ))?;
    parse_spotify_html(&html)
}

/// Запасной путь для одиночного трека: oEmbed часто работает даже там,
/// где страница Spotify отвечает 451/404.
fn resolve_spotify_oembed(id: &str) -> Result<SpotifySelection, String> {
    let target = format!("https://open.spotify.com/track/{}", id);
    let api = format!(
        "https://open.spotify.com/oembed?url={}",
        encode_component(&target)
    );
    let response = ureq::get(&api)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(404, _) => lang::t(
                "Spotify не отдал данные трека: возможно, он недоступен в регионе.",
                "Spotify did not return track data: it may be unavailable in your region.",
            ).to_string(),
            ureq::Error::Status(code, _) => lang::s(
                format!("Spotify вернул ошибку {}.", code),
                format!("Spotify returned error {}.", code),
            ),
            other => lang::s(
                format!("Не удалось связаться со Spotify: {}", other),
                format!("Could not reach Spotify: {}", other),
            ),
        })?;
    let text = response
        .into_string()
        .map_err(|e| lang::s(
            format!("Не удалось прочитать ответ Spotify: {}", e),
            format!("Could not read the Spotify response: {}", e),
        ))?;
    let json: Value = serde_json::from_str(&text)
        .map_err(|e| lang::s(
            format!("Некорректный ответ Spotify: {}", e),
            format!("Invalid Spotify response: {}", e),
        ))?;
    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        return Err(lang::t("Spotify не вернул название трека.", "Spotify did not return a track title.").to_string());
    }
    Ok(SpotifySelection {
        tracks: vec![SpotifyTrack {
            title,
            artist: String::new(),
        }],
        collection: String::new(),
    })
}

fn resolve_spotify(url: &str) -> Result<SpotifySelection, String> {
    let (kind, id) = spotify_target(url)
        .ok_or_else(|| lang::t(
            "Это не похоже на ссылку Spotify (трек, альбом или плейлист).",
            "This does not look like a Spotify link (track, album or playlist).",
        ).to_string())?;
    match fetch_spotify_embed(&kind, &id) {
        Ok(selection) => Ok(selection),
        Err(embed_error) => {
            if kind == "track" {
                resolve_spotify_oembed(&id).map_err(|_| embed_error)
            } else {
                Err(embed_error)
            }
        }
    }
}

/// Короткая информация о ссылке Spotify для `--spotify`.
pub fn resolve_spotify_title(url: &str) -> Result<String, String> {
    let selection = resolve_spotify(url)?;
    if selection.tracks.is_empty() {
        return Err(lang::t("В ссылке Spotify не нашлось треков.", "No tracks found in the Spotify link.").to_string());
    }
    if selection.collection.is_empty() {
        Ok(selection.tracks[0].title.clone())
    } else {
        Ok(format!(
            "{} — {} треков",
            selection.collection,
            selection.tracks.len()
        ))
    }
}

fn sanitize_folder_name(name: &str) -> String {
    let mut clean = String::new();
    for c in name.trim().chars() {
        if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            clean.push(' ');
        } else {
            clean.push(c);
        }
    }
    let collapsed = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c| c == ' ' || c == '.' || c == '-');
    let value: String = trimmed.chars().take(80).collect();
    let value = value
        .trim()
        .trim_end_matches(|c| c == ' ' || c == '.' || c == '-')
        .to_string();
    if value.is_empty() {
        lang::t("Плейлист", "Playlist").to_string()
    } else {
        value
    }
}

fn is_empty_dir(path: &Path) -> bool {
    fs::read_dir(path)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false)
}

fn collection_folder(parent: &Path, name: &str) -> PathBuf {
    let base = sanitize_folder_name(name);
    let mut candidate = parent.join(&base);
    if !candidate.exists() || is_empty_dir(&candidate) {
        return candidate;
    }
    for index in 2..1000 {
        candidate = parent.join(format!("{} ({})", base, index));
        if !candidate.exists() || is_empty_dir(&candidate) {
            return candidate;
        }
    }
    parent.join(format!("{} ({})", base, std::process::id()))
}

fn fail(progress: &SharedProgress, error: &str) -> String {
    let mut p = progress.lock().unwrap();
    p.running = false;
    p.stage = lang::t("Ошибка", "Error").to_string();
    p.error = Some(error.to_string());
    error.to_string()
}

pub fn download(
    opts: &DownloadOptions,
    progress: SharedProgress,
    cancel: CancelFlag,
) -> Result<PathBuf, String> {
    if opts.url.trim().is_empty() {
        return Err(lang::t("Вставьте ссылку.", "Paste a link.").to_string());
    }
    fs::create_dir_all(&opts.output_dir).map_err(|e| e.to_string())?;
    let list = std::env::temp_dir().join(format!("flamingif-rs-{}.txt", std::process::id()));
    let _ = fs::remove_file(&list);

    let mut audio = opts.audio;
    let mut audio_format = opts.audio_format.clone();

    if is_spotify(&opts.url) {
        {
            let mut p = progress.lock().unwrap();
            p.running = true;
            p.percent = 0.0;
            p.stage = lang::t("Получаем данные Spotify…", "Reading Spotify data…").to_string();
        }
        let selection = match resolve_spotify(&opts.url) {
            Ok(selection) => selection,
            Err(err) => {
                let _ = fs::remove_file(&list);
                return Err(fail(&progress, &err));
            }
        };
        audio = true;
        if audio_format.trim().is_empty() {
            audio_format = "mp3".to_string();
        }

        if selection.collection.is_empty() {
            let track = &selection.tracks[0];
            let target = format!("ytsearch1:{} official audio", track.query());
            let outcome = run_single(
                &target,
                audio,
                &audio_format,
                &opts.quality,
                &opts.output_dir,
                &list,
                &progress,
                &cancel,
                0.0,
                100.0,
                "",
            );
            let _ = fs::remove_file(&list);
            return match outcome {
                Ok(path) => {
                    let mut p = progress.lock().unwrap();
                    p.running = false;
                    p.percent = 100.0;
                    p.stage = lang::t("Готово", "Done").to_string();
                    p.output = Some(path.clone());
                    Ok(path)
                }
                Err(err) => Err(fail(&progress, &err)),
            };
        }

        let folder = collection_folder(&opts.output_dir, &selection.collection);
        if let Err(err) = fs::create_dir_all(&folder) {
            let _ = fs::remove_file(&list);
            return Err(fail(&progress, &lang::s(
                format!("Не удалось создать папку: {}", err),
                format!("Could not create the folder: {}", err),
            )));
        }
        {
            let mut p = progress.lock().unwrap();
            let name = folder
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or(lang::t("Плейлист", "Playlist"));
            p.stage = lang::s(
                format!("Плейлист: {}", name),
                format!("Playlist: {}", name),
            );
        }

        let total = selection.tracks.len();
        let span = 100.0 / total as f32;
        let mut saved: Vec<PathBuf> = Vec::new();
        let mut last_error = String::new();
        let mut failed = 0usize;

        for (index, track) in selection.tracks.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                let _ = fs::remove_file(&list);
                return Err(fail(&progress, lang::t("Отменено", "Cancelled")));
            }
            {
                let mut p = progress.lock().unwrap();
                p.stage = if total > 1 {
                    lang::s(
                        format!("Ищем на YouTube {} из {} · {}", index + 1, total, track.title),
                        format!("Searching YouTube {} of {} · {}", index + 1, total, track.title),
                    )
                } else {
                    lang::s(
                        format!("Ищем на YouTube: {}", track.title),
                        format!("Searching YouTube: {}", track.title),
                    )
                };
            }
            let target = format!("ytsearch1:{} official audio", track.query());
            let label = if total > 1 {
                lang::s(
                    format!("{} из {} · {}", index + 1, total, track.title),
                    format!("{} of {} · {}", index + 1, total, track.title),
                )
            } else {
                track.title.clone()
            };
            match run_single(
                &target,
                audio,
                &audio_format,
                &opts.quality,
                &folder,
                &list,
                &progress,
                &cancel,
                index as f32 * span,
                span,
                &label,
            ) {
                Ok(path) => saved.push(path),
                Err(err) => {
                    if err == lang::t("Отменено", "Cancelled") {
                        let _ = fs::remove_file(&list);
                        return Err(fail(&progress, lang::t("Отменено", "Cancelled")));
                    }
                    failed += 1;
                    last_error = err;
                }
            }
        }

        let _ = fs::remove_file(&list);
        if saved.is_empty() {
            let err = if last_error.is_empty() {
                lang::t("Ничего не скачалось.", "Nothing was downloaded.").to_string()
            } else {
                last_error
            };
            return Err(fail(&progress, &err));
        }

        let result = if saved.len() == 1 {
            saved[0].clone()
        } else {
            folder.clone()
        };
        {
            let mut p = progress.lock().unwrap();
            p.running = false;
            p.percent = 100.0;
            p.output = Some(result.clone());
            p.stage = if failed > 0 {
                lang::s(
                    format!("Готово, пропущено треков: {}", failed),
                    format!("Done, skipped tracks: {}", failed),
                )
            } else {
                lang::t("Готово", "Done").to_string()
            };
        }
        return Ok(result);
    }

    let outcome = run_single(
        opts.url.trim(),
        audio,
        &audio_format,
        &opts.quality,
        &opts.output_dir,
        &list,
        &progress,
        &cancel,
        0.0,
        100.0,
        "",
    );
    let _ = fs::remove_file(&list);
    match outcome {
        Ok(path) => {
            let mut p = progress.lock().unwrap();
            p.running = false;
            p.percent = 100.0;
            p.stage = lang::t("Готово", "Done").to_string();
            p.output = Some(path.clone());
            Ok(path)
        }
        Err(err) => Err(fail(&progress, &err)),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_single(
    target: &str,
    audio: bool,
    audio_format: &str,
    quality: &str,
    output_dir: &Path,
    list: &Path,
    progress: &SharedProgress,
    cancel: &CancelFlag,
    percent_base: f32,
    percent_span: f32,
    label: &str,
) -> Result<PathBuf, String> {
    let _ = fs::remove_file(list);
    let template = output_dir.join("%(title).180B [%(id)s].%(ext)s");

    let mut attempts: Vec<Attempt> = Vec::new();
    if audio {
        attempts.push(Attempt { format: None, extractor: None, browser: None });
        attempts.push(Attempt {
            format: None,
            extractor: Some("youtube:player_client=tv_embedded".to_string()),
            browser: None,
        });
        attempts.push(Attempt {
            format: None,
            extractor: Some("youtube:player_client=android_vr".to_string()),
            browser: None,
        });
        attempts.push(Attempt {
            format: None,
            extractor: Some("youtube:player_client=web_safari".to_string()),
            browser: None,
        });
        for browser in ["firefox", "chrome", "edge", "brave", "opera", "vivaldi"] {
            attempts.push(Attempt {
                format: None,
                extractor: Some("youtube:player_client=web".to_string()),
                browser: Some(browser.to_string()),
            });
        }
    } else {
        let video = quality_format(quality);
        let combined = combined_format(quality);
        attempts.push(Attempt { format: Some(video.clone()), extractor: None, browser: None });
        attempts.push(Attempt {
            format: Some(video.clone()),
            extractor: Some("youtube:player_client=tv_embedded".to_string()),
            browser: None,
        });
        attempts.push(Attempt {
            format: Some(video.clone()),
            extractor: Some("youtube:player_client=android_vr".to_string()),
            browser: None,
        });
        attempts.push(Attempt {
            format: Some(combined.clone()),
            extractor: Some("youtube:player_client=android_vr".to_string()),
            browser: None,
        });
        // Один готовый MP4 360p — без фрагментов, если CDN рвёт SSL.
        attempts.push(Attempt {
            format: Some("18".to_string()),
            extractor: Some("youtube:player_client=android_vr".to_string()),
            browser: None,
        });
        for browser in ["firefox", "chrome", "edge", "brave", "opera", "vivaldi"] {
            attempts.push(Attempt {
                format: Some(video.clone()),
                extractor: Some("youtube:player_client=web".to_string()),
                browser: Some(browser.to_string()),
            });
            attempts.push(Attempt {
                format: Some(combined.clone()),
                extractor: Some("youtube:player_client=web".to_string()),
                browser: Some(browser.to_string()),
            });
        }
    }

    let base_stage = if label.is_empty() {
        lang::t("Скачиваем", "Downloading").to_string()
    } else {
        lang::s(
            format!("Скачиваем · {}", label),
            format!("Downloading · {}", label),
        )
    };
    let mut last_error = String::new();

    for (index, attempt) in attempts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(lang::t("Отменено", "Cancelled").to_string());
        }
        {
            let mut p = progress.lock().unwrap();
            p.running = true;
            p.percent = percent_base;
            p.error = None;
            p.output = None;
            p.stage = if index == 0 {
                base_stage.clone()
            } else if label.is_empty() {
                lang::s(
                    format!("Пробуем другой способ ({})", index + 1),
                    format!("Trying another method ({})", index + 1),
                )
            } else {
                lang::s(
                    format!("Пробуем другой способ ({}) · {}", index + 1, label),
                    format!("Trying another method ({}) · {}", index + 1, label),
                )
            };
        }
        let mut cmd = command(ytdlp_path());
        cmd.arg("--ignore-config")
            .arg("--no-warnings")
            .arg("--color")
            .arg("never")
            .arg("--newline")
            .arg("--no-playlist")
            .arg("--force-overwrites")
            .arg("--force-ipv4")
            .arg("--socket-timeout")
            .arg("30")
            .arg("--http-chunk-size")
            .arg("1M")
            .arg("--retries")
            .arg("10")
            .arg("--fragment-retries")
            .arg("10")
            .arg("--concurrent-fragments")
            .arg("1")
            .arg("--print-to-file")
            .arg("after_move:filepath")
            .arg(list)
            .arg("-o")
            .arg(&template);
        if let Some(extractor) = &attempt.extractor {
            cmd.arg("--extractor-args").arg(extractor);
        }
        if let Some(browser) = &attempt.browser {
            cmd.arg("--cookies-from-browser").arg(browser);
        }
        if audio {
            cmd.arg("-x").arg("--audio-format").arg(audio_format);
            if audio_format.eq_ignore_ascii_case("mp3") {
                cmd.arg("--audio-quality").arg("0");
            }
        } else {
            if let Some(format) = &attempt.format {
                cmd.arg("-f").arg(format);
            }
            cmd.arg("--merge-output-format").arg("mp4");
        }
        cmd.arg(target);

        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| lang::s(
                format!("Не удалось запустить yt-dlp: {}", e),
                format!("Could not start yt-dlp: {}", e),
            ))?;
        let stderr = child.stderr.take();
        let err_handle = thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut stream) = stderr {
                let _ = stream.read_to_string(&mut text);
            }
            text
        });

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().flatten() {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    break;
                }
                if let Some(idx) = line.find("[download]") {
                    let rest = &line[idx + 10..];
                    if let Some(pct) = rest.trim().split('%').next() {
                        if let Ok(value) = pct.trim().parse::<f32>() {
                            let mut p = progress.lock().unwrap();
                            let value = value.clamp(0.0, 99.0);
                            p.percent = percent_base + value * percent_span / 100.0;
                            p.stage = base_stage.clone();
                        }
                    }
                } else if line.contains("[ExtractAudio]") {
                    let mut p = progress.lock().unwrap();
                    p.percent = percent_base + percent_span * 0.96;
                    p.stage = lang::t("Извлекаем звук", "Extracting audio").to_string();
                }
            }
        }

        let status = child.wait().map_err(|e| e.to_string())?;
        let stderr_text = err_handle.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            return Err(lang::t("Отменено", "Cancelled").to_string());
        }
        if !status.success() {
            last_error = keep_better_error(last_error, clean_error(&stderr_text));
            continue;
        }
        let saved = fs::read_to_string(list).ok().and_then(|text| {
            text.lines()
                .find(|line| !line.trim().is_empty())
                .map(|line| PathBuf::from(line.trim()))
        });
        if let Some(path) = saved {
            if path.exists() {
                return Ok(path);
            }
        }
        last_error = keep_better_error(
            last_error,
            lang::t(
                "Файл скачался, но путь не найден.",
                "The file downloaded, but its path was not found.",
            ).to_string(),
        );
    }

    Err(if last_error.is_empty() {
        lang::t("yt-dlp завершился с ошибкой.", "yt-dlp failed.").to_string()
    } else {
        last_error
    })
}

fn quality_format(quality: &str) -> String {
    let height = quality.parse::<u32>().ok();
    match height {
        Some(h) if h > 0 => format!(
            "bv*[height<={}][ext=mp4]+ba[ext=m4a]/bv*[height<={}]+ba/b[height<={}]/b",
            h, h, h
        ),
        _ => "bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b".to_string(),
    }
}

fn combined_format(quality: &str) -> String {
    let height = quality.parse::<u32>().ok();
    match height {
        Some(h) if h > 0 => format!("b[height<={}][ext=mp4]/b[height<={}]/b", h, h),
        _ => "b[ext=mp4]/b/bv*+ba/b".to_string(),
    }
}

fn clean_error(text: &str) -> String {
    let mut lines: Vec<&str> = text
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return lang::t("yt-dlp завершился с ошибкой.", "yt-dlp failed.").to_string();
    }
    if lines.len() > 6 {
        lines = lines.split_off(lines.len() - 6);
    }
    lines.join("\n")
}

fn keep_better_error(current: String, next: String) -> String {
    let important = |text: &str| {
        let lower = text.to_lowercase();
        lower.contains("sign in") || lower.contains("not a bot") || lower.contains("unavailable")
    };
    if current.is_empty() || (important(&next) && !important(&current)) {
        next
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn embed(json: &str) -> String {
        format!(
            "<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{}</script></html>",
            json
        )
    }

    #[test]
    fn parses_album_embed() {
        let html = embed(
            r#"{"props":{"pageProps":{"state":{"data":{"entity":{"type":"album","name":"Test Album","trackList":[{"title":"One","subtitle":"Artist","duration":1000,"isPlayable":true},{"title":"Two","subtitle":"Artist","duration":2000,"isPlayable":true}]}}}}}}"#,
        );
        let selection = parse_spotify_html(&html).unwrap();
        assert_eq!(selection.collection, "Test Album");
        assert_eq!(selection.tracks.len(), 2);
        assert_eq!(selection.tracks[0].query(), "Artist One");
    }

    #[test]
    fn parses_single_track_embed() {
        let html = embed(
            r#"{"props":{"pageProps":{"state":{"data":{"entity":{"type":"track","name":"Song","artists":[{"name":"Artist"}],"isPlayable":true}}}}}}"#,
        );
        let selection = parse_spotify_html(&html).unwrap();
        assert!(selection.collection.is_empty());
        assert_eq!(selection.tracks[0].query(), "Artist Song");
    }

    #[test]
    fn reports_region_block() {
        let html = embed(r#"{"props":{"pageProps":{"status":451}}}"#);
        let error = parse_spotify_html(&html).unwrap_err();
        assert!(error.contains("451"));
    }

    #[test]
    fn parses_intl_and_uri_links() {
        assert_eq!(
            parse_spotify_url("https://open.spotify.com/intl-ru/album/abc123?si=x"),
            Some(("album".to_string(), "abc123".to_string()))
        );
        assert_eq!(
            parse_spotify_url("spotify:playlist:xyz789"),
            Some(("playlist".to_string(), "xyz789".to_string()))
        );
    }
}
