use crate::lang;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn command(exe: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn reset_progress(progress: &SharedProgress, stage: &str) {
    let mut p = progress.lock().unwrap();
    p.running = true;
    p.percent = 0.0;
    p.stage = stage.to_string();
    p.error = None;
    p.output = None;
}

#[derive(Clone, Debug)]
pub struct ConvertOptions {
    pub start: f64,
    pub duration: f64,
    pub width: u32,
    pub fps: u32,
    pub dither: String,
    pub loop_gif: bool,
    pub fast: bool,
    pub limit_mb: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ProgressState {
    pub percent: f32,
    pub stage: String,
    pub running: bool,
    pub error: Option<String>,
    pub output: Option<PathBuf>,
}

pub type SharedProgress = Arc<Mutex<ProgressState>>;
pub type CancelFlag = Arc<AtomicBool>;

pub fn new_progress() -> SharedProgress {
    Arc::new(Mutex::new(ProgressState::default()))
}

pub fn new_cancel() -> CancelFlag {
    Arc::new(AtomicBool::new(false))
}

pub fn bin_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let mut candidates = Vec::new();
    if let Some(dir) = exe.parent() {
        candidates.push(dir.join("bin"));
        candidates.push(dir.join("../bin"));
        candidates.push(dir.join("../../bin"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("bin"));
    }
    for dir in candidates {
        if dir.join("ffmpeg.exe").exists() {
            return dir;
        }
    }
    PathBuf::from("bin")
}

pub fn ffmpeg_path() -> PathBuf {
    let local = bin_dir().join("ffmpeg.exe");
    if local.exists() {
        local
    } else {
        PathBuf::from("ffmpeg")
    }
}

pub fn ytdlp_path() -> PathBuf {
    let local = bin_dir().join("yt-dlp.exe");
    if local.exists() {
        local
    } else {
        PathBuf::from("yt-dlp")
    }
}

pub fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" | "avif" | "gif"
    )
}

pub fn probe_duration(path: &Path) -> Option<f64> {
    let output = command(ffmpeg_path())
        .arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    for line in text.lines() {
        if let Some(rest) = line.split("Duration:").nth(1) {
            let stamp = rest.trim().split(',').next().unwrap_or("").trim();
            let parts: Vec<&str> = stamp.split(':').collect();
            if parts.len() == 3 {
                let h: f64 = parts[0].parse().ok()?;
                let m: f64 = parts[1].parse().ok()?;
                let s: f64 = parts[2].parse().ok()?;
                return Some(h * 3600.0 + m * 60.0 + s);
            }
        }
    }
    None
}

pub fn probe_size(path: &Path) -> Option<(u32, u32)> {
    let output = command(ffmpeg_path())
        .arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    for line in text.lines() {
        if line.contains("Video:") {
            for token in line.split_whitespace() {
                if let Some((w, h)) = token.split_once('x') {
                    if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                        if w > 16 && h > 16 {
                            return Some((w, h));
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn probe_fps(path: &Path) -> Option<f64> {
    let output = command(ffmpeg_path())
        .arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    for line in text.lines() {
        if !line.contains("Video:") {
            continue;
        }
        let tokens: Vec<&str> = line
            .split(|ch: char| ch == ',' || ch == ' ')
            .filter(|token| !token.is_empty())
            .collect();
        for (index, token) in tokens.iter().enumerate() {
            if *token == "fps" && index > 0 {
                if let Ok(value) = tokens[index - 1].parse::<f64>() {
                    if value > 0.0 && value < 1000.0 {
                        return Some(value);
                    }
                }
            }
        }
    }
    None
}

fn dither_name(value: &str) -> &'static str {
    match value {
        "bayer" => "bayer:bayer_scale=3",
        "none" => "none",
        _ => "sierra2_4a",
    }
}

pub fn unique_output(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let base = sanitize(stem);
    let mut path = dir.join(format!("{}.{}", base, ext));
    let mut i = 2;
    while path.exists() {
        path = dir.join(format!("{}-{}.{}", base, i, ext));
        i += 1;
    }
    path
}

pub fn sanitize(value: &str) -> String {
    let mut out: String = value
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        out = "FlaminGif".to_string();
    }
    if out.chars().count() > 120 {
        out = out.chars().take(120).collect();
    }
    out
}

fn video_filter(opts: &ConvertOptions, width: u32, image: bool) -> String {
    let scale = if width > 0 {
        format!("scale={}:-1:flags=lanczos", width)
    } else {
        "scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string()
    };
    if image {
        scale
    } else {
        format!("fps={},{}", opts.fps.clamp(1, 60), scale)
    }
}

pub fn convert_to_gif(
    input: &Path,
    output: &Path,
    opts: &ConvertOptions,
    progress: SharedProgress,
    cancel: CancelFlag,
) -> Result<PathBuf, String> {
    let image = is_image(input);
    let duration = if image {
        0.0
    } else if opts.duration > 0.0 {
        opts.duration
    } else {
        probe_duration(input).unwrap_or(0.0)
    };

    let mut width = opts.width;
    let mut attempt = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(lang::t("Отменено", "Cancelled").to_string());
        }
        {
            let mut p = progress.lock().unwrap();
            p.running = true;
            p.percent = 0.0;
            p.error = None;
            p.output = None;
            p.stage = if attempt == 0 {
                lang::t("Готовим GIF", "Preparing GIF").to_string()
            } else {
                lang::s(
                    format!("Уменьшаем размер (попытка {})", attempt + 1),
                    format!("Reducing size (attempt {})", attempt + 1),
                )
            };
        }

        let tmp = output.with_extension(format!("tmp{}.gif", attempt));
        let mut cmd = command(ffmpeg_path());
        cmd.arg("-y")
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-progress")
            .arg("pipe:1")
            .arg("-nostats");
        if !image && opts.start > 0.0 {
            cmd.arg("-ss").arg(format!("{:.3}", opts.start));
        }
        if !image && opts.duration > 0.0 {
            cmd.arg("-t").arg(format!("{:.3}", opts.duration));
        }
        cmd.arg("-i").arg(input);
        cmd.arg("-an").arg("-sn").arg("-dn");

        let vf = video_filter(opts, width, image);
        if opts.fast {
            cmd.arg("-vf").arg(vf);
        } else {
            let filter = format!(
                "[0:v]{},split[s0][s1];[s0]palettegen=max_colors=256:stats_mode=diff[p];[s1][p]paletteuse=dither={}:diff_mode=rectangle",
                vf,
                dither_name(&opts.dither)
            );
            cmd.arg("-filter_complex").arg(filter);
        }
        cmd.arg("-loop")
            .arg(if opts.loop_gif { "0" } else { "-1" })
            .arg(&tmp);

        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| lang::s(
                format!("Не удалось запустить FFmpeg: {}", e),
                format!("Could not start FFmpeg: {}", e),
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
                if let Some(value) = line.strip_prefix("out_time_us=") {
                    if duration > 0.0 {
                        if let Ok(us) = value.trim().parse::<f64>() {
                            let percent = ((us / 1_000_000.0) / duration * 100.0) as f32;
                            let mut p = progress.lock().unwrap();
                            p.percent = percent.clamp(0.0, 99.0);
                            p.stage = lang::t("Собираем GIF", "Building GIF").to_string();
                        }
                    }
                } else if let Some(value) = line.strip_prefix("frame=") {
                    if duration <= 0.0 {
                        if let Ok(frames) = value.trim().parse::<u32>() {
                            let mut p = progress.lock().unwrap();
                            p.percent = ((frames as f32 * 2.0) % 95.0).max(3.0);
                        }
                    }
                }
            }
        }

        let status = child.wait().map_err(|e| e.to_string())?;
        let stderr_text = err_handle.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&tmp);
            return Err(lang::t("Отменено", "Cancelled").to_string());
        }
        if !status.success() {
            let _ = fs::remove_file(&tmp);
            return Err(clean_error(&stderr_text));
        }
        if !tmp.exists() {
            return Err(lang::t("FFmpeg не создал файл.", "FFmpeg did not create a file.").to_string());
        }

        if opts.limit_mb > 0.0 {
            let size_mb = fs::metadata(&tmp).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
            if size_mb > opts.limit_mb && attempt < 6 {
                let _ = fs::remove_file(&tmp);
                width = if width == 0 {
                    probe_size(input).map(|(w, _)| w).unwrap_or(480) * 85 / 100
                } else {
                    (width * 85 / 100).max(120)
                };
                attempt += 1;
                continue;
            }
        }

        if output.exists() {
            let _ = fs::remove_file(output);
        }
        fs::rename(&tmp, output)
            .map_err(|e| lang::s(
                format!("Не удалось сохранить GIF: {}", e),
                format!("Could not save GIF: {}", e),
            ))?;
        {
            let mut p = progress.lock().unwrap();
            p.percent = 100.0;
            p.running = false;
            p.output = Some(output.to_path_buf());
            p.stage = lang::t("Готово", "Done").to_string();
        }
        return Ok(output.to_path_buf());
    }
}

fn clean_error(text: &str) -> String {
    let mut lines: Vec<&str> = text
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return "FFmpeg завершился с ошибкой.".to_string();
    }
    if lines.len() > 5 {
        lines = lines.split_off(lines.len() - 5);
    }
    lines.join("\n")
}

pub fn export_mp4(
    input: &Path,
    output: &Path,
    start: f64,
    duration: f64,
    crop: Option<(u32, u32, u32, u32)>,
    progress: SharedProgress,
    cancel: CancelFlag,
) -> Result<PathBuf, String> {
    let total = if duration > 0.0 {
        duration
    } else {
        probe_duration(input).unwrap_or(0.0)
    };
    {
        let mut p = progress.lock().unwrap();
        p.running = true;
        p.percent = 0.0;
        p.stage = lang::t("Сохраняем MP4", "Saving MP4").to_string();
        p.error = None;
    }
    let mut cmd = command(ffmpeg_path());
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-progress")
        .arg("pipe:1")
        .arg("-nostats");
    if start > 0.0 {
        cmd.arg("-ss").arg(format!("{:.3}", start));
    }
    if duration > 0.0 {
        cmd.arg("-t").arg(format!("{:.3}", duration));
    }
    cmd.arg("-i")
        .arg(input)
        .arg("-c:v")
        .arg("libx264")
        .arg("-preset")
        .arg("medium");
    if let Some((width, height, x, y)) = crop {
        cmd.arg("-vf").arg(format!("crop={}:{}:{}:{}", width, height, x, y));
    }
    cmd.arg("-crf")
        .arg("20")
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg("192k")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output);

    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| lang::s(
            format!("Не удалось запустить FFmpeg: {}", e),
            format!("Could not start FFmpeg: {}", e),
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
            if let Some(value) = line.strip_prefix("out_time_us=") {
                if total > 0.0 {
                    if let Ok(us) = value.trim().parse::<f64>() {
                        let mut p = progress.lock().unwrap();
                        p.percent = ((us / 1_000_000.0) / total * 100.0) as f32;
                    }
                }
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let stderr_text = err_handle.join().unwrap_or_default();
    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(output);
        return Err(lang::t("Отменено", "Cancelled").to_string());
    }
    if !status.success() {
        let _ = fs::remove_file(output);
        return Err(clean_error(&stderr_text));
    }
    let mut p = progress.lock().unwrap();
    p.percent = 100.0;
    p.running = false;
    p.output = Some(output.to_path_buf());
    p.stage = lang::t("Готово", "Done").to_string();
    Ok(output.to_path_buf())
}

pub fn extract_frame(input: &Path, time: f64, output: &Path) -> Result<(), String> {
    let status = command(ffmpeg_path())
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-ss")
        .arg(format!("{:.3}", time.max(0.0)))
        .arg("-i")
        .arg(input)
        .arg("-frames:v")
        .arg("1")
        .arg("-vf")
        .arg("scale=720:-1:flags=lanczos")
        .arg(output)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(lang::t("Не удалось получить кадр.", "Could not capture the frame.").to_string())
    }
}

pub fn extract_audio_wav(
    input: &Path,
    start: f64,
    duration: f64,
    output: &Path,
) -> Result<(), String> {
    let mut cmd = command(ffmpeg_path());
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error");
    if start > 0.0 {
        cmd.arg("-ss").arg(format!("{:.3}", start));
    }
    if duration > 0.0 {
        cmd.arg("-t").arg(format!("{:.3}", duration));
    }
    let status = cmd
        .arg("-i")
        .arg(input)
        .arg("-vn")
        .arg("-ac")
        .arg("2")
        .arg("-ar")
        .arg("44100")
        .arg(output)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(lang::t("Не удалось извлечь звук.", "Could not extract audio.").to_string())
    }
}

pub fn split_gif(gif: &Path, folder: &Path) -> Result<usize, String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let pattern = folder.join("frame_%04d.png");
    let status = command(ffmpeg_path())
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(gif)
        .arg("-fps_mode")
        .arg("passthrough")
        .arg(&pattern)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(lang::t("Не удалось разобрать GIF.", "Could not split the GIF.").to_string());
    }
    let count = fs::read_dir(folder)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|v| v.to_str())
                        .map(|v| v.eq_ignore_ascii_case("png"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);
    Ok(count)
}

pub fn build_gif_from_folder(
    folder: &Path,
    output: &Path,
    fps: u32,
    width: u32,
    loop_gif: bool,
    progress: SharedProgress,
    cancel: CancelFlag,
) -> Result<PathBuf, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_image(p))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(lang::t("В папке нет картинок.", "No images in the folder.").to_string());
    }
    // Приводим кадры к последовательности 0001.png, 0002.png — так FFmpeg
    // стабильно читает папку с любыми именами файлов.
    let seq = folder.join(format!(".flamingif-seq-{}", std::process::id()));
    let _ = fs::remove_dir_all(&seq);
    fs::create_dir_all(&seq).map_err(|e| e.to_string())?;
    for (i, file) in files.iter().enumerate() {
        let img = image::open(file)
            .map_err(|e| lang::s(
                format!("Не удалось открыть {}: {}", file.display(), e),
                format!("Could not open {}: {}", file.display(), e),
            ))?;
        img.save(seq.join(format!("{:04}.png", i + 1)))
            .map_err(|e| lang::s(
                format!("Не удалось подготовить {}: {}", file.display(), e),
                format!("Could not prepare {}: {}", file.display(), e),
            ))?;
    }
    let pattern = seq.join("%04d.png");

    let scale = if width > 0 {
        format!("scale={}:-1:flags=lanczos", width)
    } else {
        "scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string()
    };
    let filter = format!(
        "[0:v]{},split[s0][s1];[s0]palettegen=max_colors=256:stats_mode=diff[p];[s1][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle",
        scale
    );
    let mut cmd = command(ffmpeg_path());
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-framerate")
        .arg(fps.max(1).to_string())
        .arg("-i")
        .arg(&pattern)
        .arg("-filter_complex")
        .arg(filter)
        .arg("-loop")
        .arg(if loop_gif { "0" } else { "-1" })
        .arg(output);
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stderr = child.stderr.take();
    let err_handle = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_string(&mut text);
        }
        text
    });
    {
        let mut p = progress.lock().unwrap();
        p.running = true;
        p.percent = 15.0;
        p.stage = lang::t("Собираем GIF", "Building GIF").to_string();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let stderr_text = err_handle.join().unwrap_or_default();
    let _ = fs::remove_dir_all(&seq);
    if cancel.load(Ordering::Relaxed) {
        return Err(lang::t("Отменено", "Cancelled").to_string());
    }
    if !status.success() {
        return Err(clean_error(&stderr_text));
    }
    {
        let mut p = progress.lock().unwrap();
        p.running = false;
        p.percent = 100.0;
        p.output = Some(output.to_path_buf());
        p.stage = lang::t("Готово", "Done").to_string();
    }
    Ok(output.to_path_buf())
}


