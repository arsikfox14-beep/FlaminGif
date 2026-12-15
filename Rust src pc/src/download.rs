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
struct MusicTrack {
    title: String,
    artist: String,
    duration_ms: i64,
}

impl MusicTrack {
    fn query(&self) -> String {
        if self.artist.trim().is_empty() {
            self.title.clone()
        } else {
            format!("{} {}", self.artist.trim(), self.title.trim())
        }
    }

    fn key(&self) -> String {
        format!("{}|{}", self.artist.to_lowercase(), self.title.to_lowercase())
    }
}

#[derive(Debug)]
struct MusicSelection {
    tracks: Vec<MusicTrack>,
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

fn join_artists(entity: &Value) -> String {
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

fn value_i64(entity: &Value, key: &str) -> i64 {
    entity
        .get(key)
        .and_then(|value| value.as_i64())
        .unwrap_or(0)
}

fn push_track(
    tracks: &mut Vec<MusicTrack>,
    seen: &mut HashSet<String>,
    title: &str,
    artist: &str,
    duration_ms: i64,
) {
    let title = title.trim();
    let artist = artist.trim();
    if title.is_empty() {
        return;
    }
    let track = MusicTrack {
        title: title.to_string(),
        artist: artist.to_string(),
        duration_ms,
    };
    if !seen.insert(track.key()) {
        return;
    }
    tracks.push(track);
}

fn parse_spotify_html(html: &str) -> Result<MusicSelection, String> {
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

    let mut tracks: Vec<MusicTrack> = Vec::new();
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
            push_track(
                &mut tracks,
                &mut seen,
                &title,
                &artist,
                value_i64(item, "duration"),
            );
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
        tracks.push(MusicTrack {
            title,
            artist: join_artists(entity),
            duration_ms: value_i64(entity, "duration"),
        });
    }

    Ok(MusicSelection { tracks, collection })
}

fn fetch_spotify_embed(kind: &str, id: &str) -> Result<MusicSelection, String> {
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
fn resolve_spotify_oembed(id: &str) -> Result<MusicSelection, String> {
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
    Ok(MusicSelection {
        tracks: vec![MusicTrack {
            title,
            artist: String::new(),
            duration_ms: 0,
        }],
        collection: String::new(),
    })
}

fn resolve_spotify(url: &str) -> Result<MusicSelection, String> {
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

pub fn is_yandex(url: &str) -> bool {
    !url.trim().is_empty() && url.to_lowercase().contains("music.yandex.")
}

#[derive(Debug, PartialEq)]
pub(crate) enum YandexTarget {
    Track(String),
    Album(String),
    Playlist(String, String),
}

/// Понимает ссылки вида music.yandex.ru/album/1/track/2, /album/1 и
/// /users/name/playlists/3 (в том числе с /intl-xx/).
pub(crate) fn parse_yandex_url(url: &str) -> Option<YandexTarget> {
    let trimmed = url.trim();
    let lower = trimmed.to_lowercase();
    let pos = lower.find("music.yandex.")?;
    let rest = &trimmed[pos..];
    let slash = rest.find('/')?;
    let path = &rest[slash + 1..];
    let path = path.split(|ch| ch == '?' || ch == '#').next().unwrap_or(path);
    let mut parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if parts
        .first()
        .map(|part| part.starts_with("intl-"))
        .unwrap_or(false)
    {
        parts.remove(0);
    }
    match parts.as_slice() {
        ["album", _album, "track", track] => Some(YandexTarget::Track(track.to_string())),
        ["album", album] => Some(YandexTarget::Album(album.to_string())),
        ["users", user, "playlists", id] => {
            Some(YandexTarget::Playlist(user.to_string(), id.to_string()))
        }
        _ => None,
    }
}

fn text_of(entity: &Value, key: &str) -> String {
    entity
        .get(key)
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn yandex_get(url: &str) -> Result<Value, String> {
    let response = ureq::get(url)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .set("Accept", "application/json")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|err| lang::s(
            format!("Не удалось открыть Яндекс Музыку: {}", err),
            format!("Could not open Yandex Music: {}", err),
        ))?;
    let text = response.into_string().map_err(|err| lang::s(
        format!("Не удалось прочитать ответ Яндекс Музыки: {}", err),
        format!("Could not read the Yandex Music response: {}", err),
    ))?;
    serde_json::from_str(&text).map_err(|err| lang::s(
        format!("Некорректный ответ Яндекс Музыки: {}", err),
        format!("Invalid Yandex Music response: {}", err),
    ))
}

fn resolve_yandex(url: &str) -> Result<MusicSelection, String> {
    let target = parse_yandex_url(url).ok_or_else(|| lang::t(
        "Это не похоже на ссылку Яндекс Музыки (трек, альбом или плейлист).",
        "This does not look like a Yandex Music link (track, album or playlist).",
    ).to_string())?;

    let mut tracks: Vec<MusicTrack> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut collection = String::new();

    match target {
        YandexTarget::Track(id) => {
            let root = yandex_get(&format!("https://api.music.yandex.net/tracks/{}", id))?;
            if let Some(item) = root
                .get("result")
                .and_then(|value| value.as_array())
                .and_then(|list| list.first())
            {
                push_track(
                    &mut tracks,
                    &mut seen,
                    &text_of(item, "title"),
                    &join_artists(item),
                    value_i64(item, "durationMs"),
                );
            }
            if tracks.is_empty() {
                return Err(lang::t(
                    "Не удалось прочитать трек Яндекс Музыки.",
                    "Could not read the Yandex Music track.",
                ).to_string());
            }
        }
        YandexTarget::Playlist(user, id) => {
            let api = format!(
                "https://api.music.yandex.net/users/{}/playlists/{}",
                encode_component(&user),
                id
            );
            let root = yandex_get(&api)?;
            let result = root.get("result").ok_or_else(|| lang::t(
                "Не удалось прочитать плейлист Яндекс Музыки.",
                "Could not read the Yandex Music playlist.",
            ).to_string())?;
            collection = text_of(result, "title");
            if let Some(list) = result.get("tracks").and_then(|value| value.as_array()) {
                for item in list {
                    push_track(
                        &mut tracks,
                        &mut seen,
                        &text_of(item, "title"),
                        &join_artists(item),
                        value_i64(item, "durationMs"),
                    );
                }
            }
            if tracks.is_empty() {
                return Err(lang::t(
                    "В плейлисте Яндекс Музыки не нашлось треков.",
                    "No tracks found in the Yandex Music playlist.",
                ).to_string());
            }
            if collection.is_empty() {
                collection = lang::t("Плейлист Яндекс Музыки", "Yandex Music playlist").to_string();
            }
        }
        YandexTarget::Album(id) => {
            let root = yandex_get(&format!(
                "https://api.music.yandex.net/albums/{}/with-tracks",
                id
            ))?;
            let result = root.get("result").ok_or_else(|| lang::t(
                "Не удалось прочитать альбом Яндекс Музыки.",
                "Could not read the Yandex Music album.",
            ).to_string())?;
            collection = text_of(result, "title");
            let album_artist = join_artists(result);
            if let Some(volumes) = result.get("volumes").and_then(|value| value.as_array()) {
                for volume in volumes {
                    let Some(list) = volume.as_array() else {
                        continue;
                    };
                    for item in list {
                        let mut artist = join_artists(item);
                        if artist.is_empty() {
                            artist = album_artist.clone();
                        }
                        push_track(
                            &mut tracks,
                            &mut seen,
                            &text_of(item, "title"),
                            &artist,
                            value_i64(item, "durationMs"),
                        );
                    }
                }
            }
            if tracks.is_empty() {
                return Err(lang::t(
                    "В альбоме Яндекс Музыки не нашлось треков.",
                    "No tracks found in the Yandex Music album.",
                ).to_string());
            }
            if collection.is_empty() {
                collection = lang::t("Альбом Яндекс Музыки", "Yandex Music album").to_string();
            }
        }
    }

    Ok(MusicSelection { tracks, collection })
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

#[derive(Clone, Debug, Default)]
struct SearchHit {
    id: String,
    title: String,
    uploader: String,
    duration: f64,
    score: f64,
}

fn normalize_match(value: &str) -> String {
    value
        .to_lowercase()
        .replace('ё', "е")
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

const MATCH_STOP_WORDS: &[&str] = &[
    "official", "audio", "video", "music", "lyrics", "lyric", "topic", "feat", "ft", "prod",
    "remaster", "remastered", "version", "the", "a", "an", "and", "и", "в", "на", "с", "из",
    "по", "для", "new", "full", "hq", "hd",
];

fn match_words(value: &str) -> HashSet<String> {
    value
        .split_whitespace()
        .filter(|word| !MATCH_STOP_WORDS.contains(word))
        .map(|word| word.to_string())
        .collect()
}

fn match_score(track: &MusicTrack, hit: &SearchHit) -> f64 {
    let wanted = normalize_match(&track.title);
    if wanted.is_empty() {
        return -100.0;
    }
    let title = normalize_match(&hit.title);
    let uploader = normalize_match(&hit.uploader);
    let wanted_words = match_words(&wanted);
    let title_words = match_words(&title);
    let uploader_words = match_words(&uploader);

    let mut matched = 0;
    for word in &wanted_words {
        if title_words.contains(word) || uploader_words.contains(word) {
            matched += 1;
        }
    }
    let mut title_score = if wanted_words.is_empty() {
        0.0
    } else {
        matched as f64 / wanted_words.len() as f64
    };
    if title.contains(&wanted) || wanted.contains(&title) {
        title_score = 1.0;
    }
    // Название должно совпадать: одного исполнителя и длительности мало,
    // иначе вместо трека скачивается другая песня.
    if title_score < 0.5 {
        return -5.0;
    }

    let artist = normalize_match(&track.artist);
    let artist_score = if artist.is_empty() {
        0.0
    } else {
        let artist_words = match_words(&artist);
        if artist_words.is_empty() {
            0.0
        } else {
            let found = artist_words
                .iter()
                .filter(|word| title_words.contains(*word) || uploader_words.contains(*word))
                .count();
            found as f64 / artist_words.len() as f64
        }
    };

    let duration_score = if track.duration_ms > 0 && hit.duration > 0.0 {
        let diff = (hit.duration - track.duration_ms as f64 / 1000.0).abs();
        if diff <= 2.0 {
            0.35
        } else if diff <= 6.0 {
            0.25
        } else if diff <= 12.0 {
            0.10
        } else if diff <= 25.0 {
            -0.15
        } else {
            -0.55
        }
    } else {
        0.0
    };

    let mut score = title_score * 0.58 + artist_score * 0.24 + duration_score;
    let bad = [
        "cover",
        "remix",
        "nightcore",
        "8d",
        "sped up",
        "slowed",
        "instrumental",
        "karaoke",
        "reaction",
        "live",
        "concert",
        "tutorial",
        "shorts",
        "meme",
        "прикол",
        "кавер",
    ];
    for word in bad {
        if title.contains(word) && !wanted.contains(word) {
            score -= 0.30;
            break;
        }
    }
    if uploader.contains("topic") || uploader.contains("official") {
        score += 0.06;
    }
    score
}

fn best_hit(track: &MusicTrack, hits: &[SearchHit]) -> Option<SearchHit> {
    let mut best: Option<SearchHit> = None;
    for hit in hits {
        let mut hit = hit.clone();
        hit.score = match_score(track, &hit);
        if best
            .as_ref()
            .map(|current| hit.score > current.score)
            .unwrap_or(true)
        {
            best = Some(hit);
        }
    }
    best
}

fn search_candidates(query: &str, count: usize, cancel: &CancelFlag) -> Vec<SearchHit> {
    let output = command(ytdlp_path())
        .arg("--ignore-config")
        .arg("--no-warnings")
        .arg("--color")
        .arg("never")
        .arg("--simulate")
        .arg("--flat-playlist")
        .arg("--no-playlist")
        .arg("--print")
        .arg("%(id)s\t%(title)s\t%(duration)s\t%(uploader)s")
        .arg(format!("ytsearch{}:{}", count.max(1), query))
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if cancel.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let mut parts = line.split('\t');
        let id = parts.next().unwrap_or("").trim();
        let title = parts.next().unwrap_or("").trim();
        if id.is_empty() || title.is_empty() {
            continue;
        }
        let duration = parts
            .next()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let uploader = parts.next().unwrap_or("").trim();
        hits.push(SearchHit {
            id: id.to_string(),
            title: title.to_string(),
            uploader: uploader.to_string(),
            duration,
            score: 0.0,
        });
        if hits.len() >= count {
            break;
        }
    }
    hits
}

/// Ищет точное совпадение на YouTube по названию, исполнителю и длительности.
fn find_target(track: &MusicTrack, cancel: &CancelFlag) -> Result<String, String> {
    let title = track.title.trim();
    let query = track.query();
    let mut queries: Vec<String> = Vec::new();
    if !query.trim().is_empty() {
        queries.push(query.trim().to_string());
    }
    if !title.is_empty() {
        queries.push(title.to_string());
        queries.push(format!("{} official audio", title));
    }
    if queries.is_empty() {
        return Err(lang::t("Пустое название трека.", "Empty track title.").to_string());
    }

    let mut pool: Vec<SearchHit> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    for query in &queries {
        for hit in search_candidates(query, 10, cancel) {
            if ids.insert(hit.id.clone()) {
                pool.push(hit);
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(lang::t("Отменено", "Cancelled").to_string());
        }
        if let Some(early) = best_hit(track, &pool) {
            if early.score >= 0.8 {
                return Ok(format!("https://www.youtube.com/watch?v={}", early.id));
            }
        }
    }

    match best_hit(track, &pool) {
        Some(best) if best.score >= 0.5 => {
            Ok(format!("https://www.youtube.com/watch?v={}", best.id))
        }
        _ => Err(lang::s(
            format!("Не нашлось точного совпадения на YouTube: {}", track.query()),
            format!("No exact match found on YouTube: {}", track.query()),
        )),
    }
}

fn probe_playlist_title(url: &str, cancel: &CancelFlag) -> String {
    let output = command(ytdlp_path())
        .arg("--ignore-config")
        .arg("--no-warnings")
        .arg("--color")
        .arg("never")
        .arg("--simulate")
        .arg("--flat-playlist")
        .arg("--no-playlist")
        .arg("--playlist-end")
        .arg("1")
        .arg("--print")
        .arg("%(playlist_title)s")
        .arg(url)
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return String::new();
    };
    if cancel.load(Ordering::Relaxed) {
        return String::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(|line| line.trim())
        .find(|line| !line.is_empty() && *line != "NA")
        .unwrap_or("")
        .to_string()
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

    let spotify = is_spotify(&opts.url);
    let yandex = is_yandex(&opts.url);
    let music = spotify || yandex;

    if music {
        {
            let mut p = progress.lock().unwrap();
            p.running = true;
            p.percent = 0.0;
            p.stage = if yandex {
                lang::t(
                    "Получаем данные Яндекс Музыки…",
                    "Reading Yandex Music data…",
                )
                .to_string()
            } else {
                lang::t("Получаем данные Spotify…", "Reading Spotify data…").to_string()
            };
        }
        let selection = match if yandex {
            resolve_yandex(&opts.url)
        } else {
            resolve_spotify(&opts.url)
        } {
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

        let total = selection.tracks.len();
        // Одиночный трек сохраняем прямо в папку загрузки, без подпапки.
        let single = total <= 1;
        let folder = if !selection.collection.is_empty() && !single {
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
            folder
        } else {
            opts.output_dir.clone()
        };

        let span = 100.0 / total.max(1) as f32;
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
            let target = match find_target(track, &cancel) {
                Ok(target) => target,
                Err(err) => {
                    if err == lang::t("Отменено", "Cancelled") {
                        let _ = fs::remove_file(&list);
                        return Err(fail(&progress, lang::t("Отменено", "Cancelled")));
                    }
                    failed += 1;
                    last_error = err;
                    let mut p = progress.lock().unwrap();
                    p.percent = if total > 1 {
                        (index + 1) as f32 * span
                    } else {
                        100.0
                    };
                    p.stage = lang::s(
                        format!("Пропущено: {}", track.title),
                        format!("Skipped: {}", track.title),
                    );
                    continue;
                }
            };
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

    // Плейлист отличается от обычного видео: yt-dlp отдаёт для него
    // название подборки. Тогда создаём отдельную папку.
    let collection = probe_playlist_title(opts.url.trim(), &cancel);
    let folder = if !collection.is_empty() {
        let folder = collection_folder(&opts.output_dir, &collection);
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
        folder
    } else {
        opts.output_dir.clone()
    };

    let outcome = run_single(
        opts.url.trim(),
        audio,
        &audio_format,
        &opts.quality,
        &folder,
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
        assert_eq!(selection.tracks[0].duration_ms, 1000);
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

    #[test]
    fn parses_yandex_links() {
        assert_eq!(
            parse_yandex_url("https://music.yandex.ru/album/123/track/456?si=x"),
            Some(YandexTarget::Track("456".to_string()))
        );
        assert_eq!(
            parse_yandex_url("https://music.yandex.com/intl-ru/album/123"),
            Some(YandexTarget::Album("123".to_string()))
        );
        assert_eq!(
            parse_yandex_url("https://music.yandex.kz/users/name/playlists/789"),
            Some(YandexTarget::Playlist(
                "name".to_string(),
                "789".to_string()
            ))
        );
        assert!(parse_yandex_url("https://music.yandex.ru/").is_none());
        assert!(is_yandex("https://music.yandex.by/album/1"));
        assert!(!is_yandex("https://open.spotify.com/track/1"));
    }

    #[test]
    fn matches_only_the_right_title() {
        let track = MusicTrack {
            title: "GIRL HELL 1999".to_string(),
            artist: "femtanyl".to_string(),
            duration_ms: 146000,
        };
        let good = SearchHit {
            id: "good".to_string(),
            title: "femtanyl - GIRL HELL 1999 (Official Audio)".to_string(),
            uploader: "femtanyl".to_string(),
            duration: 146.0,
            ..Default::default()
        };
        assert!(match_score(&track, &good) >= 0.8);

        let wrong = SearchHit {
            id: "wrong".to_string(),
            title: "Some other song".to_string(),
            uploader: "someone".to_string(),
            duration: 146.0,
            ..Default::default()
        };
        assert!(match_score(&track, &wrong) < 0.5);

        let cover = SearchHit {
            id: "cover".to_string(),
            title: "GIRL HELL 1999 (cover)".to_string(),
            uploader: "someone".to_string(),
            duration: 146.0,
            ..Default::default()
        };
        assert!(match_score(&track, &cover) < match_score(&track, &good));
    }
}
