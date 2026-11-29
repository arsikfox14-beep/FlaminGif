use crate::ffmpeg::{command, ytdlp_path, CancelFlag, SharedProgress};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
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

pub fn is_spotify(url: &str) -> bool {
    let value = url.to_lowercase();
    value.contains("spotify.com/track/") || value.contains("spotify:track:")
}

fn spotify_track_id(url: &str) -> Option<String> {
    let value = url.trim();
    if let Some(pos) = value.to_lowercase().find("spotify:track:") {
        let rest = &value[pos + "spotify:track:".len()..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !id.is_empty() {
            return Some(id);
        }
    }
    let lower = value.to_lowercase();
    if let Some(pos) = lower.find("/track/") {
        let rest = &value[pos + "/track/".len()..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !id.is_empty() {
            return Some(id);
        }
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

pub fn resolve_spotify_title(url: &str) -> Result<String, String> {
    let id = spotify_track_id(url)
        .ok_or_else(|| "Не удалось найти ID трека Spotify.".to_string())?;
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
            ureq::Error::Status(404, _) => {
                "Spotify не отдал данные трека: возможно, он недоступен в регионе.".to_string()
            }
            ureq::Error::Status(code, _) => format!("Spotify вернул ошибку {}.", code),
            other => format!("Не удалось связаться со Spotify: {}", other),
        })?;
    let text = response
        .into_string()
        .map_err(|e| format!("Не удалось прочитать ответ Spotify: {}", e))?;
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("Некорректный ответ Spotify: {}", e))?;
    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        Err("Spotify не вернул название трека.".to_string())
    } else {
        Ok(title)
    }
}

pub fn download(
    opts: &DownloadOptions,
    progress: SharedProgress,
    cancel: CancelFlag,
) -> Result<PathBuf, String> {
    if opts.url.trim().is_empty() {
        return Err("Вставьте ссылку.".to_string());
    }
    let mut target = opts.url.trim().to_string();
    let mut audio = opts.audio;
    let mut audio_format = opts.audio_format.clone();
    if is_spotify(&target) {
        {
            let mut p = progress.lock().unwrap();
            p.running = true;
            p.stage = "Получаем данные Spotify…".to_string();
        }
        match resolve_spotify_title(&target) {
            Ok(title) => {
                target = format!("ytsearch1:{} official audio", title);
                audio = true;
                if audio_format.trim().is_empty() {
                    audio_format = "mp3".to_string();
                }
            }
            Err(err) => {
                let mut p = progress.lock().unwrap();
                p.running = false;
                p.error = Some(err.clone());
                return Err(err);
            }
        }
    }
    fs::create_dir_all(&opts.output_dir).map_err(|e| e.to_string())?;
    let list = std::env::temp_dir().join(format!(
        "flamingif-rs-{}.txt",
        std::process::id()
    ));
    let _ = fs::remove_file(&list);
    let template = opts
        .output_dir
        .join("%(title).180B [%(id)s].%(ext)s");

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
        let video = quality_format(&opts.quality);
        let combined = combined_format(&opts.quality);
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

    let mut last_error = String::new();
    for (index, attempt) in attempts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&list);
            return Err("Отменено".to_string());
        }
        {
            let mut p = progress.lock().unwrap();
            p.running = true;
            p.percent = 0.0;
            p.error = None;
            p.output = None;
            p.stage = if index == 0 {
                "Скачиваем".to_string()
            } else {
                format!("Пробуем другой способ ({})", index + 1)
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
            .arg(&list)
            .arg("-o")
            .arg(&template);
        if let Some(extractor) = &attempt.extractor {
            cmd.arg("--extractor-args").arg(extractor);
        }
        if let Some(browser) = &attempt.browser {
            cmd.arg("--cookies-from-browser").arg(browser);
        }
        if audio {
            cmd.arg("-x").arg("--audio-format").arg(&audio_format);
            if audio_format.eq_ignore_ascii_case("mp3") {
                cmd.arg("--audio-quality").arg("0");
            }
        } else {
            if let Some(format) = &attempt.format {
                cmd.arg("-f").arg(format);
            }
            cmd.arg("--merge-output-format").arg("mp4");
        }
        cmd.arg(&target);

        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Не удалось запустить yt-dlp: {}", e))?;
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
                            p.percent = value.clamp(0.0, 99.0);
                            p.stage = "Скачиваем".to_string();
                        }
                    }
                } else if line.contains("[ExtractAudio]") {
                    let mut p = progress.lock().unwrap();
                    p.percent = 96.0;
                    p.stage = "Извлекаем звук".to_string();
                }
            }
        }

        let status = child.wait().map_err(|e| e.to_string())?;
        let stderr_text = err_handle.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&list);
            return Err("Отменено".to_string());
        }
        if !status.success() {
            last_error = keep_better_error(last_error, clean_error(&stderr_text));
            continue;
        }
        let saved = fs::read_to_string(&list)
            .ok()
            .and_then(|text| text.lines().find(|line| !line.trim().is_empty()).map(|line| PathBuf::from(line.trim())));
        let _ = fs::remove_file(&list);
        if let Some(path) = saved {
            if path.exists() {
                let mut p = progress.lock().unwrap();
                p.running = false;
                p.percent = 100.0;
                p.stage = "Готово".to_string();
                p.output = Some(path.clone());
                return Ok(path);
            }
        }
        last_error = keep_better_error(last_error, "Файл скачался, но путь не найден.".to_string());
    }
    let mut p = progress.lock().unwrap();
    p.running = false;
    p.error = Some(last_error.clone());
    Err(last_error)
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
        return "yt-dlp завершился с ошибкой.".to_string();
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


