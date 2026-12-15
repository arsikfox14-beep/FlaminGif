#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod announcements;
mod decor;
mod download;
mod editor;
mod ffmpeg;
mod games;
mod gif_tools;
mod icons;
mod lang;
mod settings;
mod theme;

use chrono::Local;
use eframe::egui;
use egui::{
    Align, Align2, Color32, FontId, Frame, Layout, Pos2, Rect, RichText, Sense, Stroke,
    Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use download::DownloadOptions;
use settings::Settings;
use theme::{Palette, ThemeKind};

/// Версия Rust-сборки (Rust OBT).
const APP_VERSION: &str = "1.5";

#[cfg(windows)]
fn set_window_theme(dark: bool, bg: Color32) -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }
    unsafe {
        let title: Vec<u16> = "FlaminGif\0".encode_utf16().collect();
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        let value: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(hwnd, 20, &value as *const _ as *const c_void, 4);
        let color: u32 = bg.r() as u32 | ((bg.g() as u32) << 8) | ((bg.b() as u32) << 16);
        let _ = DwmSetWindowAttribute(hwnd, 35, &color as *const _ as *const c_void, 4);
        true
    }
}

#[cfg(not(windows))]
fn set_window_theme(_dark: bool, _bg: Color32) -> bool {
    true
}

struct DownloadUi {
    url: String,
    audio: bool,
    audio_format: String,
    quality: String,
    output_dir: String,
    progress: ffmpeg::SharedProgress,
    cancel: ffmpeg::CancelFlag,
    running: bool,
    result: Option<PathBuf>,
    error: String,
}

impl Default for DownloadUi {
    fn default() -> Self {
        DownloadUi {
            url: String::new(),
            audio: false,
            audio_format: "mp3".to_string(),
            quality: "best".to_string(),
            output_dir: settings::default_output_dir(),
            progress: ffmpeg::new_progress(),
            cancel: ffmpeg::new_cancel(),
            running: false,
            result: None,
            error: String::new(),
        }
    }
}

struct GifPreview {
    frames: Vec<egui::TextureHandle>,
    delays: Vec<f32>,
    start: Instant,
}

impl GifPreview {
    fn load(ctx: &egui::Context, path: &Path) -> Option<GifPreview> {
        if path.extension().and_then(|v| v.to_str()).map(|v| v.eq_ignore_ascii_case("gif")).unwrap_or(false) {
            use image::AnimationDecoder;
            let file = std::fs::File::open(path).ok()?;
            let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)).ok()?;
            let frames = decoder.into_frames().collect_frames().ok()?;
            let mut textures = Vec::new();
            let mut delays = Vec::new();
            for (i, frame) in frames.into_iter().take(120).enumerate() {
                let (num, den) = frame.delay().numer_denom_ms();
                let delay = if den == 0 { 0.1 } else { (num as f32 / den as f32 / 1000.0).clamp(0.02, 1.0) };
                let image = image::imageops::thumbnail(&frame.into_buffer(), 360, 360);
                let size = [image.width() as usize, image.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                let texture = ctx.load_texture(format!("gif-frame-{}", i), color, egui::TextureOptions::LINEAR);
                textures.push(texture);
                delays.push(delay);
            }
            if !textures.is_empty() {
                return Some(GifPreview { frames: textures, delays, start: Instant::now() });
            }
        }
        let image = image::open(path).ok()?;
        let image = image::imageops::thumbnail(&image.to_rgba8(), 640, 640);
        let size = [image.width() as usize, image.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let texture = ctx.load_texture("preview", color, egui::TextureOptions::LINEAR);
        Some(GifPreview { frames: vec![texture], delays: vec![1.0], start: Instant::now() })
    }

    fn current(&self) -> &egui::TextureHandle {
        if self.frames.len() <= 1 {
            return &self.frames[0];
        }
        let total: f32 = self.delays.iter().sum();
        if total <= 0.0 {
            return &self.frames[0];
        }
        let elapsed = self.start.elapsed().as_secs_f32() % total;
        let mut acc = 0.0;
        for (i, delay) in self.delays.iter().enumerate() {
            acc += *delay;
            if elapsed <= acc {
                return &self.frames[i];
            }
        }
        &self.frames[0]
    }

    fn animated(&self) -> bool {
        self.frames.len() > 1
    }
}

struct App {
    settings: Settings,
    theme: ThemeKind,
    palette: Palette,
    lang_en: bool,
    input: Option<PathBuf>,
    progress: ffmpeg::SharedProgress,
    cancel: ffmpeg::CancelFlag,
    converting: bool,
    result: Option<PathBuf>,
    preview: Option<GifPreview>,
    status: String,
    show_settings: bool,
    show_download: bool,
    show_credits: bool,
    show_announcements: bool,
    announcements: Arc<Mutex<Vec<announcements::Announcement>>>,
    announcements_done: Arc<std::sync::atomic::AtomicBool>,
    games: games::Games,
    editor: editor::Editor,
    gif_tools: gif_tools::GifTools,
    download: DownloadUi,
    background: Option<egui::TextureHandle>,
    discord: Option<egui::TextureHandle>,
    custom_accent: Color32,
    shimmer_phase: f32,
    last_theme: ThemeKind,
    last_accent: Color32,
    last_tick: Instant,
    pending_convert: bool,
    last_title: Option<(bool, [u8; 3])>,
    last_size_check: Instant,
    saved_size: (f32, f32),
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let args: Vec<String> = std::env::args().collect();
        let mut initial_input = None;
        let mut pending_convert = false;
        if args.iter().any(|a| a == "--demo") {
            let path = std::env::temp_dir().join("flamingif-rs-demo.png");
            let mut image = image::RgbaImage::new(320, 200);
            for y in 0..200u32 {
                for x in 0..320u32 {
                    image.put_pixel(
                        x,
                        y,
                        image::Rgba([
                            (x * 255 / 320) as u8,
                            (y * 255 / 200) as u8,
                            210,
                            255,
                        ]),
                    );
                }
            }
            let _ = image.save(&path);
            initial_input = Some(path);
            pending_convert = true;
        }
        let mut index = 0;
        while index < args.len() {
            if args[index] == "--input" && index + 1 < args.len() {
                initial_input = Some(PathBuf::from(&args[index + 1]));
                index += 1;
            }
            if args[index] == "--convert" {
                pending_convert = true;
            }
            index += 1;
        }
        let mut editor = editor::Editor::default();
        if args.iter().any(|a| a == "--editor") {
            let sample = std::env::temp_dir().join("flamingif-rs-selftest").join("video.mp4");
            if sample.exists() {
                editor.set_file(sample, &cc.egui_ctx);
                editor.open = true;
            }
        }
        let mut gif_tools = gif_tools::GifTools::default();
        if args.iter().any(|a| a == "--gif-tools") {
            gif_tools.open = true;
        }
        let mut games = games::Games::default();
        if args.iter().any(|a| a == "--games") {
            games.open = true;
        }
        if args.iter().any(|a| a == "--snake") {
            games.active = Some(games::GameKind::Snake);
        }
        if args.iter().any(|a| a == "--mines") {
            games.active = Some(games::GameKind::Mines);
        }
        if args.iter().any(|a| a == "--block") {
            games.active = Some(games::GameKind::Block);
        }
        if args.iter().any(|a| a == "--2048") {
            games.open = true;
            games.active = Some(games::GameKind::Game2048);
        }
        let announcements_store: Arc<Mutex<Vec<announcements::Announcement>>> =
            Arc::new(Mutex::new(Vec::new()));
        let announcements_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let store = announcements_store.clone();
            let done = announcements_done.clone();
            thread::spawn(move || {
                let items = announcements::fetch();
                if let Ok(mut guard) = store.lock() {
                    *guard = items;
                }
                done.store(true, Ordering::Relaxed);
            });
        }
        let mut settings = Settings::load();
        let still = still_background_path(&settings.background_path);
        if still != settings.background_path {
            settings.background_path = still;
            settings.save();
        }
        let saved_size = (settings.window_width, settings.window_height);
        let custom_accent = Color32::from_rgb(
            settings.custom_accent[0],
            settings.custom_accent[1],
            settings.custom_accent[2],
        );
        let theme = ThemeKind::from_key(&settings.theme);
        let resolved = if theme == ThemeKind::Auto {
            ThemeKind::seasonal(Local::now())
        } else {
            theme
        };
        let palette = Palette::of(resolved, custom_accent);
        let background = load_background(&cc.egui_ctx, &settings.background_path);
        let discord = load_discord_texture(&cc.egui_ctx);
        let mut download = DownloadUi::default();
        download.output_dir = settings.output_dir.clone();
        lang::set_english(settings.language == "en");
        let app = App {
            lang_en: settings.language == "en",
            settings,
            theme,
            palette,
            input: initial_input,
            progress: ffmpeg::new_progress(),
            cancel: ffmpeg::new_cancel(),
            converting: false,
            result: None,
            preview: None,
            status: String::new(),
            show_settings: args.iter().any(|a| a == "--settings-window"),
            show_download: args.iter().any(|a| a == "--download-window"),
            show_credits: false,
            show_announcements: args.iter().any(|a| a == "--announcements"),
            announcements: announcements_store,
            announcements_done,
            games,
            editor,
            gif_tools,
            download,
            background,
            discord,
            custom_accent,
            shimmer_phase: 0.0,
            last_theme: theme,
            last_accent: custom_accent,
            last_tick: Instant::now(),
            pending_convert,
            last_title: None,
            last_size_check: Instant::now(),
            saved_size,
        };
        palette.apply(&cc.egui_ctx);
        app
    }

    fn tr(&self, ru: &'static str, en: &'static str) -> &'static str {
        if self.lang_en { en } else { ru }
    }

    fn effective_theme(&self) -> ThemeKind {
        if self.theme == ThemeKind::Auto {
            ThemeKind::seasonal(Local::now())
        } else {
            self.theme
        }
    }

    fn save_settings(&mut self) {
        self.settings.theme = self.theme.key().to_string();
        self.settings.language = if self.lang_en { "en".to_string() } else { "ru".to_string() };
        lang::set_english(self.lang_en);
        self.settings.custom_accent = [self.custom_accent.r(), self.custom_accent.g(), self.custom_accent.b()];
        self.settings.output_dir = self.download.output_dir.clone();
        self.settings.save();
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let resolved = if self.theme == ThemeKind::Auto {
            ThemeKind::seasonal(Local::now())
        } else {
            self.theme
        };
        self.palette = Palette::of(resolved, self.custom_accent);
        self.palette.apply(ctx);
        self.last_theme = self.theme;
        self.last_accent = self.custom_accent;
        self.save_settings();
    }

    fn set_input(&mut self, path: PathBuf, ctx: &egui::Context) {
        if !path.exists() {
            return;
        }
        self.input = Some(path.clone());
        self.result = None;
        self.preview = None;
        self.settings.last_file = path.to_string_lossy().to_string();
        self.status = if self.lang_en {
            format!("Selected: {}", path.display())
        } else {
            format!("Выбрано: {}", path.display())
        };
        self.save_settings();
        let _ = ctx;
    }

    fn pick_input(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                self.tr("Видео и картинки", "Video and images"),
                &[
                    "mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv", "flv", "mpg", "ts", "3gp",
                    "ogv", "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif",
                ],
            )
            .pick_file()
        {
            self.set_input(path, ctx);
        }
    }

    fn start_convert(&mut self, ctx: &egui::Context) {
        if self.converting {
            return;
        }
        let Some(input) = self.input.clone() else {
            self.status = self.tr("Сначала выберите файл.", "Choose a file first.").to_string();
            return;
        };
        let out_dir = if self.download.output_dir.trim().is_empty() {
            PathBuf::from(settings::default_output_dir())
        } else {
            PathBuf::from(self.download.output_dir.trim())
        };
        let stem = input.file_stem().and_then(|v| v.to_str()).unwrap_or("FlaminGif");
        let output = ffmpeg::unique_output(&out_dir, stem, "gif");
        let start = self.settings.start.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
        let duration = self.settings.duration.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
        let width = self.settings.width.trim().parse::<u32>().unwrap_or(480);
        let fps = self.settings.fps.clamp(1, 60);
        let limit = self.settings.limit_mb.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
        let opts = ffmpeg::ConvertOptions {
            start,
            duration,
            width,
            fps,
            dither: self.settings.dither.clone(),
            loop_gif: self.settings.loop_gif,
            fast: self.settings.fast,
            limit_mb: limit,
        };
        self.cancel.store(false, Ordering::Relaxed);
        ffmpeg::reset_progress(
            &self.progress,
            self.tr("Готовим GIF…", "Preparing GIF…"),
        );
        self.converting = true;
        self.result = None;
        self.preview = None;
        self.status = self.tr("Готовим GIF…", "Preparing GIF…").to_string();
        let progress = self.progress.clone();
        let cancel = self.cancel.clone();
        thread::spawn(move || {
            let result = ffmpeg::convert_to_gif(&input, &output, &opts, progress.clone(), cancel);
            let mut p = progress.lock().unwrap();
            p.running = false;
            match result {
                Ok(path) => {
                    p.output = Some(path);
                    p.percent = 100.0;
                    p.stage = lang::t("Готово", "Done").to_string();
                }
                Err(err) => p.error = Some(err),
            }
        });
        let _ = ctx;
    }

    fn tick_convert(&mut self, ctx: &egui::Context) {
        if !self.converting {
            return;
        }
        let p = self.progress.lock().unwrap();
        if p.running {
            self.status = p.stage.clone();
            return;
        }
        let error = p.error.clone();
        let output = p.output.clone();
        drop(p);
        self.converting = false;
        if let Some(err) = error {
            self.status = err;
            return;
        }
        if let Some(path) = output {
            self.preview = GifPreview::load(ctx, &path);
            self.result = Some(path.clone());
            let name = path
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or("FlaminGif.gif");
            self.status = format!(
                "{}: {}",
                self.tr("Сохранено", "Saved"),
                short_name(name, 54)
            );
        }
    }

    fn copy_result(&mut self) {
        let Some(path) = &self.result else {
            return;
        };
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            if clipboard.set().file_list(&[path.clone()]).is_ok() {
                self.status = self.tr("GIF скопирован в буфер.", "GIF copied to clipboard.").to_string();
            } else if let Ok(image) = image::open(path) {
                let rgba = image.to_rgba8();
                let data = arboard::ImageData {
                    width: rgba.width() as usize,
                    height: rgba.height() as usize,
                    bytes: std::borrow::Cow::Owned(rgba.into_raw()),
                };
                if clipboard.set_image(data).is_ok() {
                    self.status = self.tr("Кадр скопирован в буфер.", "Frame copied to clipboard.").to_string();
                }
            }
        }
    }

    fn paste_clipboard(&mut self, ctx: &egui::Context) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(files) = clipboard.get().file_list() {
            if let Some(path) = files.into_iter().next() {
                self.set_input(path, ctx);
                return;
            }
        }
        if let Ok(image) = clipboard.get_image() {
            let path = std::env::temp_dir().join("flamingif-rs-paste.png");
            let buffer = image::RgbaImage::from_raw(
                image.width as u32,
                image.height as u32,
                image.bytes.into_owned(),
            );
            if let Some(buffer) = buffer {
                if buffer.save(&path).is_ok() {
                    self.set_input(path, ctx);
                }
            }
        }
    }

    fn paint_background(&self, ui: &egui::Ui, rect: Rect) {
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 0.0, self.palette.bg);
        let theme = self.effective_theme();
        let glow = |c: Color32, a: u8, x: f32, y: f32, r: f32| {
            for i in (1..=6).rev() {
                let t = i as f32 / 6.0;
                let rr = r * t;
                let aa = (a as f32 * (1.0 - t) * 0.055) as u8;
                painter.circle_filled(Pos2::new(x, y), rr, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), aa));
            }
        };
        match theme {
            ThemeKind::Gta6 => {
                glow(self.palette.accent, 42, rect.right() - 120.0, rect.top() - 40.0, 620.0);
                glow(Color32::from_rgb(96, 92, 240), 32, rect.left() + 80.0, rect.top() - 40.0, 520.0);
            }
            ThemeKind::Sakura => {
                glow(self.palette.accent, 34, rect.right() - 100.0, rect.top() - 60.0, 600.0);
            }
            ThemeKind::Summer => {
                glow(self.palette.accent, 38, rect.right() - 120.0, rect.top() - 50.0, 620.0);
            }
            ThemeKind::Snow => {
                glow(Color32::from_rgb(126, 200, 255), 30, rect.right() - 120.0, rect.top() - 40.0, 620.0);
            }
            ThemeKind::Halloween => {
                glow(self.palette.accent, 34, rect.right() - 120.0, rect.top() - 40.0, 600.0);
                glow(Color32::from_rgb(160, 80, 255), 28, rect.left() + 60.0, rect.top() - 40.0, 500.0);
            }
            ThemeKind::FlaminGif => {
                glow(self.palette.accent, 28, rect.center().x, rect.top() - 80.0, 700.0);
            }
            ThemeKind::Gamesense => {
                glow(self.palette.accent, 18, rect.right() - 120.0, rect.top() - 40.0, 520.0);
            }
            _ => {}
        }
        if let Some(background) = &self.background {
            let opacity = self.settings.background_opacity.clamp(0.0, 1.0);
            if opacity > 0.0 {
                let size = background.size_vec2();
                let scale = (rect.width() / size.x).max(rect.height() / size.y);
                let target = Rect::from_center_size(rect.center(), size * scale);
                let tint = Color32::from_white_alpha((opacity * 255.0) as u8);
                painter.image(background.id(), target, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
        }
        if theme == ThemeKind::Gta6 {
            let line = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0));
            gradient_rect(
                &painter,
                line,
                0.0,
                &[
                    Color32::from_rgb(96, 92, 240),
                    Color32::from_rgb(255, 79, 163),
                    Color32::from_rgb(255, 158, 66),
                ],
            );
        }
        if theme == ThemeKind::Gamesense {
            let strip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 3.0));
            decor::rainbow_strip(&painter, strip, self.shimmer_phase);
        }
        let header = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 68.0));
        decor::draw_header(&painter, header, theme, &self.palette);
    }
}

fn load_discord_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/discord.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let width = image.width();
    let height = image.height();
    let mut raw = image.into_raw();
    for pixel in raw.chunks_exact_mut(4) {
        let alpha = pixel[0].max(pixel[1]).max(pixel[2]);
        pixel[0] = 255;
        pixel[1] = 255;
        pixel[2] = 255;
        pixel[3] = alpha;
    }
    let size = [width as usize, height as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, &raw);
    Some(ctx.load_texture("discord-logo", color, egui::TextureOptions::LINEAR))
}

/// GIF-фон превращаем в обычный PNG (первый кадр). Анимация в egui
/// не поддерживается, да и как статичная картинка фон выглядит чище.
fn still_background_path(path: &str) -> String {
    if !path.to_lowercase().ends_with(".gif") {
        return path.to_string();
    }
    let Ok(image) = image::open(path) else {
        return path.to_string();
    };
    let _ = std::fs::create_dir_all(Settings::folder());
    let target = Settings::folder().join("background-still.png");
    match image.to_rgba8().save(&target) {
        Ok(()) => target.to_string_lossy().to_string(),
        Err(_) => path.to_string(),
    }
}

fn load_background(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    if path.trim().is_empty() {
        return None;
    }
    let image = image::open(path).ok()?;
    let image = image.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture("app-background", color, egui::TextureOptions::LINEAR))
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

fn short_name(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        let mut text: String = value.chars().take(max_chars.saturating_sub(1)).collect();
        text.push('…');
        text
    }
}

fn gradient_rect(painter: &egui::Painter, rect: Rect, rounding: f32, colors: &[Color32]) {
    if colors.is_empty() {
        return;
    }
    painter.rect_filled(rect, rounding, colors[0]);
    if colors.len() == 1 {
        return;
    }
    let inner = rect.shrink(2.0);
    if inner.width() <= 2.0 || inner.height() <= 2.0 {
        return;
    }
    let steps = 72;
    let w = inner.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let pos = t * (colors.len() - 1) as f32;
        let idx = pos.floor() as usize;
        let frac = pos - idx as f32;
        let a = colors[idx];
        let b = colors[(idx + 1).min(colors.len() - 1)];
        let c = Color32::from_rgb(
            (a.r() as f32 + (b.r() as f32 - a.r() as f32) * frac) as u8,
            (a.g() as f32 + (b.g() as f32 - a.g() as f32) * frac) as u8,
            (a.b() as f32 + (b.b() as f32 - a.b() as f32) * frac) as u8,
        );
        let r = Rect::from_min_size(Pos2::new(inner.left() + i as f32 * w, inner.top()), Vec2::new(w + 0.6, inner.height()));
        painter.rect_filled(r, 0.0, c);
    }
}

fn icon_button(ui: &mut egui::Ui, palette: &Palette, icon: icons::Icon, tooltip: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let painter = ui.painter().clone();
    if response.hovered() {
        painter.rect_filled(rect, 10.0, palette.card2);
    }
    icons::draw(&painter, rect.shrink(6.0), icon, if response.hovered() { palette.accent } else { palette.text });
    response.on_hover_text(tooltip).clicked()
}

fn bell_button(ui: &mut egui::Ui, palette: &Palette, unread: bool, tooltip: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let painter = ui.painter().clone();
    if response.hovered() {
        painter.rect_filled(rect, 10.0, palette.card2);
    }
    icons::draw(
        &painter,
        rect.shrink(6.0),
        icons::Icon::Bell,
        if response.hovered() { palette.accent } else { palette.text },
    );
    if unread {
        painter.circle_filled(Pos2::new(rect.right() - 10.0, rect.top() + 10.0), 4.0, palette.err);
    }
    response.on_hover_text(tooltip).clicked()
}

fn discord_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    texture: Option<&egui::TextureHandle>,
    tooltip: &str,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let painter = ui.painter().clone();
    if response.hovered() {
        painter.rect_filled(rect, 10.0, palette.card2);
    }
    if let Some(texture) = texture {
        painter.image(
            texture.id(),
            rect.shrink(5.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            if response.hovered() { palette.accent } else { palette.text },
        );
    } else {
        icons::draw(
            &painter,
            rect.shrink(6.0),
            icons::Icon::Discord,
            if response.hovered() { palette.accent } else { palette.text },
        );
    }
    response.on_hover_text(tooltip).clicked()
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, width: f32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(11.5).color(ui.visuals().weak_text_color()));
        ui.add(egui::TextEdit::singleline(value).desired_width(width));
    });
}

fn show_credits(ctx: &egui::Context, palette: &Palette, open: &mut bool, lang_en: bool) {
    egui::Window::new(if lang_en { "Credits" } else { "Авторы" })
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(Frame::window(&ctx.style()).fill(palette.card).stroke(Stroke::new(1.0_f32, palette.line)))
        .show(ctx, |ui| {
            ui.label(RichText::new("FlaminGif · Rust OBT").strong().color(palette.text));
            ui.add_space(6.0);
            ui.label(RichText::new("Coder: deepseek v4.1 flash 1017, arsikfox14").color(palette.muted));
            ui.label(RichText::new("Alpha-tester: dismasdismavich").color(palette.muted));
            ui.label(RichText::new("Beta-tester: sosiska_0, d.i.0, fagy0gurt").color(palette.muted));
            ui.label(RichText::new("Donaters: none").color(palette.muted));
            ui.add_space(6.0);
            let version = if lang_en {
                format!("Version {} · Rust OBT (open testing).", APP_VERSION)
            } else {
                format!("Версия {} · Rust OBT (открытое тестирование).", APP_VERSION)
            };
            ui.label(RichText::new(version).size(11.0).color(palette.muted2));
        });
}

impl Drop for App {
    fn drop(&mut self) {
        self.settings.save();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.theme != self.last_theme || self.custom_accent != self.last_accent {
            self.apply_theme(ctx);
        }
        if self.theme == ThemeKind::Auto {
            let resolved = ThemeKind::seasonal(Local::now());
            let expected = Palette::of(resolved, self.custom_accent);
            if expected.bg != self.palette.bg {
                self.palette = expected;
                self.palette.apply(ctx);
            }
        }
        let title_key = (
            self.palette.is_dark,
            [self.palette.bg.r(), self.palette.bg.g(), self.palette.bg.b()],
        );
        if self.last_title != Some(title_key) {
            if set_window_theme(title_key.0, self.palette.bg) {
                self.last_title = Some(title_key);
            }
        }
        if self.theme == ThemeKind::Gamesense {
            let time = ctx.input(|i| i.time) as f32;
            self.shimmer_phase = (time * 0.03) % 1.0;
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !maximized {
            let size = ctx
                .input(|i| i.viewport().inner_rect.map(|r| r.size()))
                .unwrap_or_else(|| ctx.screen_rect().size());
            self.settings.window_width = size.x;
            self.settings.window_height = size.y;
            if ((size.x - self.saved_size.0).abs() > 1.5
                || (size.y - self.saved_size.1).abs() > 1.5)
                && self.last_size_check.elapsed() > Duration::from_millis(700)
            {
                self.settings.save();
                self.saved_size = (size.x, size.y);
                self.last_size_check = Instant::now();
            }
        }
        self.tick_convert(ctx);
        self.editor.tick();
        if !self.announcements_done.load(Ordering::Relaxed) {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        if let Some(dropped) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.set_input(dropped, ctx);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V)) {
            self.paste_clipboard(ctx);
        }
        if self.pending_convert {
            self.pending_convert = false;
            self.start_convert(ctx);
        }

        if self.preview.as_ref().map(|p| p.animated()).unwrap_or(false) {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let effective_theme = self.effective_theme();

        egui::CentralPanel::default()
            .frame(Frame::none().fill(self.palette.bg))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                self.paint_background(ui, rect);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    decor::draw_logo(ui.painter(), logo_rect, effective_theme, &self.palette);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("FlaminGif").size(22.0).strong().color(self.palette.text));
                        ui.label(
                            RichText::new(self.tr("видео и картинки в GIF", "video and images to GIF"))
                                .size(12.0)
                                .color(self.palette.muted),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.add_space(24.0);
                        let unread = self
                            .announcements
                            .lock()
                            .map(|items| {
                                items.iter().any(|item| {
                                    announcements::is_unread(
                                        item,
                                        &self.settings.announcements_seen,
                                        APP_VERSION,
                                    )
                                })
                            })
                            .unwrap_or(false);
                        if bell_button(
                            ui,
                            &self.palette,
                            unread,
                            self.tr("Объявления · история изменений", "Announcements · change history"),
                        ) {
                            self.show_announcements = true;
                            {
                                if let Ok(items) = self.announcements.lock() {
                                    for item in items.iter() {
                                        if !self
                                            .settings
                                            .announcements_seen
                                            .iter()
                                            .any(|id| id.eq_ignore_ascii_case(&item.id))
                                        {
                                            self.settings.announcements_seen.push(item.id.clone());
                                        }
                                    }
                                }
                            }
                            self.save_settings();
                        }
                        if icon_button(ui, &self.palette, icons::Icon::Heart, self.tr("Поддержать проект · Donate", "Support · Donate")) {
                            let _ = open::that("https://www.donationalerts.com/r/arsikfox16");
                        }
                        if discord_button(ui, &self.palette, self.discord.as_ref(), self.tr("Discord — чат сообщества", "Discord — community chat")) {
                            let _ = open::that("https://discord.gg/yMaS9HbjHV");
                        }
                        if icon_button(ui, &self.palette, icons::Icon::Settings, self.tr("Настройки · тема оформления", "Settings · theme")) {
                            self.show_settings = true;
                        }
                        if icon_button(ui, &self.palette, icons::Icon::Download, self.tr("Скачать видео, музыку или TikTok", "Download video, music or TikTok")) {
                            self.show_download = true;
                        }
                        if icon_button(ui, &self.palette, icons::Icon::Frames, self.tr("GIF-инструменты · кадры и сборка", "GIF tools · frames and build")) {
                            self.gif_tools.open = true;
                        }
                        if icon_button(ui, &self.palette, icons::Icon::Scissors, self.tr("Видеоредактор · обрезка видео и фото", "Video editor · trim video and photos")) {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter(self.tr("Видео", "Video"), &["mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv", "flv", "mpg", "ts", "3gp"])
                                .pick_file()
                            {
                                self.editor.set_file(path, ctx);
                                self.editor.open = true;
                            }
                        }
                        if icon_button(ui, &self.palette, icons::Icon::Gamepad, self.tr("Игры · Змейка, Сапёр, Блок Бласт, 2048", "Games · Snake, Minesweeper, Block Blast, 2048")) {
                            self.games.open = true;
                        }
                        ui.label(
                            RichText::new(format!("v{} · Rust OBT", APP_VERSION))
                                .size(11.0)
                                .color(self.palette.muted2),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    let card_width = ui.available_width() - 24.0;
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(card_width, 84.0), Sense::click());
                    let painter = ui.painter().clone();
                    let card = with_alpha(self.palette.card2, self.settings.card_opacity);
                    painter.rect_filled(rect, 12.0, card);
                    if effective_theme == ThemeKind::Gta6 {
                        let inner = rect.shrink(2.0);
                        let mut mesh = egui::Mesh::default();
                        mesh.colored_vertex(inner.left_top(), with_alpha(Color32::from_rgb(8, 6, 12), 0.92));
                        mesh.colored_vertex(inner.right_top(), Color32::from_rgba_unmultiplied(255, 158, 66, 145));
                        mesh.colored_vertex(inner.right_bottom(), Color32::from_rgba_unmultiplied(255, 79, 163, 115));
                        mesh.colored_vertex(inner.left_bottom(), with_alpha(Color32::from_rgb(8, 6, 12), 0.92));
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(0, 2, 3);
                        painter.add(egui::Shape::mesh(mesh));
                    } else {
                        painter.rect_filled(rect, 12.0, with_alpha(self.palette.card, self.settings.card_opacity));
                    }
                    painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, self.palette.line));
                    decor::draw_card(&painter, rect, effective_theme, &self.palette);
                    let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 16.0, rect.top() + 20.0), Vec2::splat(44.0));
                    painter.rect_filled(icon_rect, 10.0, with_alpha(self.palette.accent, 0.16));
                    icons::draw(&painter, icon_rect.shrink(10.0), icons::Icon::Download, self.palette.accent);
                    let file_text = short_name(
                        self.input
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|v| v.to_str())
                            .unwrap_or(self.tr("Перетащите файл сюда", "Drop a file here")),
                        50,
                    );
                    painter.text(
                        Pos2::new(rect.left() + 74.0, rect.top() + 25.0),
                        Align2::LEFT_CENTER,
                        file_text.as_str(),
                        FontId::proportional(16.0),
                        self.palette.text,
                    );
                    painter.text(
                        Pos2::new(rect.left() + 74.0, rect.top() + 44.0),
                        Align2::LEFT_CENTER,
                        self.tr("или нажмите, чтобы выбрать", "or click to choose"),
                        FontId::proportional(11.5),
                        self.palette.muted,
                    );
                    painter.text(
                        Pos2::new(rect.left() + 74.0, rect.top() + 61.0),
                        Align2::LEFT_CENTER,
                        self.tr(
                            "Видео: MP4, MKV, MOV, WEBM · Картинки: PNG, JPG, WEBP, BMP, TIFF, GIF",
                            "Video: MP4, MKV, MOV, WEBM · Images: PNG, JPG, WEBP, BMP, TIFF, GIF",
                        ),
                        FontId::proportional(10.5),
                        self.palette.muted2,
                    );
                    let choose = Rect::from_center_size(
                        Pos2::new(rect.right() - 72.0, rect.center().y),
                        Vec2::new(90.0, 30.0),
                    );
                    painter.rect_filled(choose, 9.0, self.palette.card);
                    painter.rect_stroke(choose, 9.0, Stroke::new(1.0_f32, with_alpha(self.palette.accent, 0.55)));
                    painter.text(choose.center(), Align2::CENTER_CENTER, self.tr("Выбрать", "Choose"), FontId::proportional(13.0), self.palette.text);
                    if response.clicked() {
                        self.pick_input(ctx);
                    }

                    ui.add_space(10.0);
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(24.0);
                    let total = ui.available_width() - 24.0;
                    let gap = 10.0;
                    let left_w = (total - gap) * 0.60;
                    let right_w = total - gap - left_w;
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            settings_card(self, ui, ctx, left_w);
                        },
                    );
                    ui.add_space(gap);
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            result_card(self, ui, ctx, right_w);
                        },
                    );
                });
            });

        if self.show_settings {
            settings_window(self, ctx);
        }
        if self.show_download {
            download_window(self, ctx);
        }
        if self.games.open {
            games::show_menu(ctx, &self.palette, &mut self.games, self.lang_en);
        }
        if let Some(kind) = self.games.active {
            let closed = match kind {
                games::GameKind::Snake => games::show_snake(ctx, &self.palette, &mut self.games.snake, &mut self.settings.snake_best, self.lang_en),
                games::GameKind::Mines => games::show_mines(ctx, &self.palette, &mut self.games.mines, &mut self.settings.mines_best, self.lang_en),
                games::GameKind::Block => games::show_block(ctx, &self.palette, &mut self.games.block, &mut self.settings.block_best, self.lang_en),
                games::GameKind::Game2048 => games::show_2048(ctx, &self.palette, &mut self.games.game2048, &mut self.settings.game2048_best, self.lang_en),
            };
            if closed {
                self.games.active = None;
                self.games.open = true;
                self.settings.save();
            }
        }
        if self.editor.show(ctx, &self.palette) {
            self.editor.open = false;
        }
        if self.gif_tools.show(ctx, &self.palette) {
            self.gif_tools.open = false;
        }
        if self.show_credits {
            show_credits(ctx, &self.palette, &mut self.show_credits, self.lang_en);
        }
        if self.show_announcements {
            let items = self
                .announcements
                .lock()
                .map(|guard| guard.clone())
                .unwrap_or_default();
            announcements::show_window(
                ctx,
                &self.palette,
                &mut self.show_announcements,
                &items,
                self.lang_en,
            );
        }
        // Info badge
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("info-badge"))
            .fixed_pos(Pos2::new(screen.right() - 36.0, screen.bottom() - 36.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                let painter = ui.painter();
                painter.circle_filled(rect.center(), 9.0, with_alpha(self.palette.accent, 0.20));
                painter.text(rect.center(), Align2::CENTER_CENTER, "i", FontId::proportional(13.0), self.palette.muted);
                if response.clicked() {
                    self.show_credits = true;
                }
            });
        if self.last_tick.elapsed() > Duration::from_secs(5) {
            self.last_tick = Instant::now();
            self.save_settings();
        }
    }
}

fn settings_card(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, width: f32) {
    let frame = Frame::none()
        .fill(with_alpha(app.palette.card, app.settings.card_opacity))
        .rounding(12.0)
        .stroke(Stroke::new(1.0_f32, app.palette.line))
        .inner_margin(12.0);
    frame.show(ui, |ui| {
        ui.label(RichText::new(app.tr("Настройки", "Settings")).size(17.0).strong().color(app.palette.text));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let w = ((width - 60.0) / 5.0 - 10.0).max(52.0);
            field(ui, app.tr("Начало, с", "Start, s"), &mut app.settings.start, w);
            ui.add_space(4.0);
            field(ui, app.tr("Длительность, с", "Duration, s"), &mut app.settings.duration, w);
            ui.add_space(4.0);
            field(ui, app.tr("Ширина, px", "Width, px"), &mut app.settings.width, w);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(app.tr("Кадров/с", "FPS")).size(11.5).color(app.palette.muted));
                ui.add(egui::DragValue::new(&mut app.settings.fps).range(1..=60));
            });
            ui.add_space(4.0);
            field(ui, app.tr("Лимит, МБ", "Limit, MB"), &mut app.settings.limit_mb, w);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(app.tr("Сглаживание", "Dither")).size(11.5).color(app.palette.muted));
            ui.add_space(8.0);
            let dither_label = match app.settings.dither.as_str() {
                "bayer" => app.tr("Байер", "Bayer"),
                "none" => app.tr("Без сглаживания", "No dithering"),
                _ => "Sierra",
            };
            let bayer_label = app.tr("Байер", "Bayer");
            let none_label = app.tr("Без сглаживания", "No dithering");
            egui::ComboBox::from_id_salt("dither")
                .width(120.0)
                .selected_text(dither_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.settings.dither, "sierra".to_string(), "Sierra");
                    ui.selectable_value(&mut app.settings.dither, "bayer".to_string(), bayer_label);
                    ui.selectable_value(&mut app.settings.dither, "none".to_string(), none_label);
                });
        });
        ui.add_space(6.0);
        let fast_label = app.tr("Быстрый режим — один проход", "Fast mode — one pass");
        if ui.checkbox(&mut app.settings.fast, fast_label).changed() {
            app.save_settings();
        }
        ui.add_space(8.0);
        let (running, percent, stage) = {
            let p = app.progress.lock().unwrap();
            (p.running, p.percent, p.stage.clone())
        };
        if running {
            ui.label(
                RichText::new(format!("{} · {:.0}%", stage, percent))
                    .size(12.0)
                    .color(app.palette.text),
            );
            ui.add(egui::ProgressBar::new(percent / 100.0).fill(app.palette.accent));
            if ui.button(app.tr("Отмена", "Cancel")).clicked() {
                app.cancel.store(true, Ordering::Relaxed);
            }
        }
        ui.add_space(8.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
        if app.converting {
            ui.disable();
        }
        let painter = ui.painter().clone();
        let colors = if app.effective_theme() == ThemeKind::Gta6 {
            vec![
                Color32::from_rgb(96, 92, 240),
                Color32::from_rgb(150, 48, 245),
                Color32::from_rgb(255, 79, 163),
                Color32::from_rgb(255, 122, 84),
                Color32::from_rgb(255, 158, 66),
            ]
        } else {
            vec![app.palette.accent, app.palette.accent2]
        };
        gradient_rect(&painter, rect, 10.0, &colors);
        painter.text(rect.center(), Align2::CENTER_CENTER, app.tr("Сделать GIF", "Make GIF"), FontId::proportional(15.0), app.palette.on_accent);
        if response.clicked() {
            let _ = ctx;
            app.start_convert(ctx);
        }
        ui.add_space(4.0);
        if !app.status.is_empty() {
            ui.label(RichText::new(&app.status).size(12.0).color(app.palette.muted));
        }
    });
}

fn result_card(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, width: f32) {
    let frame = Frame::none()
        .fill(with_alpha(app.palette.card, app.settings.card_opacity))
        .rounding(12.0)
        .stroke(Stroke::new(1.0_f32, app.palette.line))
        .inner_margin(12.0);
    frame.show(ui, |ui| {
        ui.label(RichText::new(app.tr("Результат", "Result")).size(17.0).strong().color(app.palette.text));
        ui.add_space(10.0);
        let h = (ui.available_height() - 100.0).max(180.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width - 26.0, h), Sense::hover());
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 12.0, with_alpha(app.palette.bg2, 0.75));
        painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, app.palette.line));
        if let Some(preview) = &app.preview {
            let texture = preview.current();
            let size = texture.size_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y).min(1.0);
            let target = Rect::from_center_size(rect.center(), size * scale);
            painter.image(texture.id(), target, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            let icon = Rect::from_center_size(rect.center() - Vec2::new(0.0, 45.0), Vec2::splat(64.0));
            painter.rect_filled(icon, 14.0, with_alpha(app.palette.accent, 0.16));
            icons::draw(&painter, icon.shrink(16.0), icons::Icon::Frames, app.palette.accent);
            painter.text(rect.center() + Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, app.tr("Здесь появится GIF", "Your GIF will appear here"), FontId::proportional(14.0), app.palette.text);
            painter.text(rect.center() + Vec2::new(0.0, 50.0), Align2::CENTER_CENTER, app.tr("Настройте параметры и нажмите «Сделать GIF»", "Set options and press “Make GIF”"), FontId::proportional(11.0), app.palette.muted2);
        }
        ui.add_space(10.0);
        let result_opt = app.result.clone();
        if let Some(result) = result_opt {
            if let Some(name) = result.file_name().and_then(|v| v.to_str()) {
                ui.label(RichText::new(short_name(name, 52)).size(12.0).color(app.palette.muted));
            }
            ui.horizontal(|ui| {
                if ui.button(app.tr("Открыть", "Open")).clicked() {
                    let _ = open::that(&result);
                }
                if ui.button(app.tr("Папка", "Folder")).clicked() {
                    if let Some(parent) = result.parent() {
                        let _ = open::that(parent);
                    }
                }
                if ui.button(app.tr("Копировать", "Copy")).clicked() {
                    app.copy_result();
                }
            });
        } else {
            ui.label(RichText::new(app.tr("Пока ничего не сделано.", "Nothing made yet.")).size(11.5).color(app.palette.muted2));
        }
        let _ = ctx;
    });
}

fn theme_tile(
    ui: &mut egui::Ui,
    kind: ThemeKind,
    selected: bool,
    en: bool,
    palette: &Palette,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(96.0, 58.0), Sense::click());
    let painter = ui.painter().clone();
    let bg = if selected {
        palette.accent.linear_multiply(0.20)
    } else {
        palette.card2
    };
    painter.rect_filled(rect, 8.0, bg);
    let bar = Rect::from_min_size(
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Vec2::new(rect.width() - 4.0, 20.0),
    );
    let colors = decor::swatch_colors(kind, palette);
    decor::gradient_bar(&painter, bar, &colors);
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 39.0),
        Align2::CENTER_CENTER,
        kind.label(en),
        FontId::proportional(11.5),
        if selected { palette.accent } else { palette.text },
    );
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(
            1.0_f32,
            if selected {
                palette.accent
            } else if response.hovered() {
                palette.muted
            } else {
                palette.line
            },
        ),
    );
    response.clicked()
}

fn settings_window(app: &mut App, ctx: &egui::Context) {
    let mut open = app.show_settings;
    egui::Window::new(app.tr("Настройки", "Settings"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(520.0)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(Frame::window(&ctx.style()).fill(app.palette.card).stroke(Stroke::new(1.0_f32, app.palette.line)))
        .show(ctx, |ui| {
            ui.label(RichText::new(app.tr("Тема оформления", "Theme")).strong().color(app.palette.text));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for kind in ThemeKind::ALL {
                    if theme_tile(ui, kind, app.theme == kind, app.lang_en, &app.palette) {
                        app.theme = kind;
                        app.apply_theme(ctx);
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.tr("Свой акцент", "Custom accent")).size(12.0).color(app.palette.muted));
                if ui.color_edit_button_srgba(&mut app.custom_accent).changed() {
                    app.apply_theme(ctx);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.tr("Язык", "Language")).size(12.0).color(app.palette.muted));
                egui::ComboBox::from_id_salt("language-select")
                    .selected_text(if app.lang_en { "English" } else { "Русский" })
                    .width(130.0)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(!app.lang_en, "Русский").clicked() {
                            app.lang_en = false;
                            app.save_settings();
                        }
                        if ui.selectable_label(app.lang_en, "English").clicked() {
                            app.lang_en = true;
                            app.save_settings();
                        }
                    });
            });
            ui.separator();
            ui.label(RichText::new(app.tr("Свой фон", "Custom background")).strong().color(app.palette.text));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut app.settings.background_path).hint_text("PNG / JPG / GIF").desired_width(300.0));
                if ui.button(app.tr("Выбрать", "Choose")).clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]).pick_file() {
                        app.settings.background_path = still_background_path(&path.to_string_lossy());
                        app.background = load_background(ctx, &app.settings.background_path);
                        app.save_settings();
                    }
                }
                if ui.button("×").clicked() {
                    app.settings.background_path.clear();
                    app.background = None;
                }
            });
            let bg_label = app.tr("Прозрачность фона", "Background opacity");
            ui.add(egui::Slider::new(&mut app.settings.background_opacity, 0.0..=1.0).text(bg_label));
            let card_label = app.tr("Прозрачность карточек", "Card opacity");
            ui.add(egui::Slider::new(&mut app.settings.card_opacity, 0.2..=1.0).text(card_label));
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.tr("Куда сохранять", "Save to")).size(12.0).color(app.palette.muted));
                ui.add(egui::TextEdit::singleline(&mut app.download.output_dir).desired_width(300.0));
                if ui.button("…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        app.download.output_dir = path.to_string_lossy().to_string();
                        app.save_settings();
                    }
                }
            });
            ui.add_space(6.0);
            if ui.button(app.tr("Проверить обновления", "Check updates")).clicked() {
                let _ = open::that("https://github.com/arsikfox14-beep/FlaminGif/releases");
            }
            ui.label(RichText::new(app.tr("Rust OBT · версия 1.5", "Rust OBT · version 1.5")).size(10.5).color(app.palette.muted2));
            if ui.button(app.tr("Сохранить", "Save")).clicked() {
                app.save_settings();
                app.show_settings = false;
            }
        });
    app.show_settings = open;
}

fn download_window(app: &mut App, ctx: &egui::Context) {
    let mut open = app.show_download;
    if app.download.running {
        let p = app.download.progress.lock().unwrap();
        if !p.running {
            drop(p);
            app.download.running = false;
            let p = app.download.progress.lock().unwrap();
            if let Some(err) = &p.error {
                app.download.error = err.clone();
            } else if let Some(path) = &p.output {
                app.download.result = Some(path.clone());
            }
        }
    }
    egui::Window::new(app.tr("Скачать видео или музыку", "Download video or music"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(500.0)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(Frame::window(&ctx.style()).fill(app.palette.card).stroke(Stroke::new(1.0_f32, app.palette.line)))
        .show(ctx, |ui| {
            ui.label(RichText::new(app.tr("Куда сохранить", "Save to")).size(11.5).color(app.palette.muted));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut app.download.output_dir).desired_width(390.0));
                if ui.button(app.tr("Выбрать", "Choose")).clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        app.download.output_dir = path.to_string_lossy().to_string();
                        app.save_settings();
                    }
                }
            });
            ui.add_space(6.0);
            let spotify = crate::download::is_spotify(&app.download.url);
            let yandex = crate::download::is_yandex(&app.download.url);
            let music = spotify || yandex;
            if music {
                app.download.audio = true;
            }
            let video_label = app.tr("Видео", "Video");
            let audio_label = app.tr("Музыка", "Audio");
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!music, |ui| {
                    ui.radio_value(&mut app.download.audio, false, video_label);
                });
                ui.radio_value(&mut app.download.audio, true, audio_label);
                if spotify {
                    ui.label(
                        RichText::new(app.tr(
                            "Spotify → MP3 через поиск YouTube",
                            "Spotify → MP3 via YouTube search",
                        ))
                        .size(10.5)
                        .color(app.palette.accent),
                    );
                } else if yandex {
                    ui.label(
                        RichText::new(app.tr(
                            "Яндекс Музыка → MP3 через поиск YouTube",
                            "Yandex Music → MP3 via YouTube search",
                        ))
                        .size(10.5)
                        .color(app.palette.accent),
                    );
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.tr("Ссылка", "Link")).size(11.5).color(app.palette.muted));
                ui.add(egui::TextEdit::singleline(&mut app.download.url).hint_text("https://…").desired_width(400.0));
            });
            ui.horizontal(|ui| {
                if !app.download.audio {
                    ui.label(app.tr("Качество", "Quality"));
                    egui::ComboBox::from_id_salt("dl-quality")
                        .selected_text(&app.download.quality)
                        .show_ui(ui, |ui| {
                            for q in ["best", "1080", "720", "480", "360"] {
                                ui.selectable_value(&mut app.download.quality, q.to_string(), q);
                            }
                        });
                } else {
                    ui.label(app.tr("Формат", "Format"));
                    egui::ComboBox::from_id_salt("dl-audio")
                        .selected_text(&app.download.audio_format)
                        .show_ui(ui, |ui| {
                            for f in ["mp3", "m4a", "wav", "opus"] {
                                ui.selectable_value(&mut app.download.audio_format, f.to_string(), f);
                            }
                        });
                }
            });
            if app.download.running {
                let (percent, stage) = {
                    let p = app.download.progress.lock().unwrap();
                    (p.percent, p.stage.clone())
                };
                ui.horizontal(|ui| {
                    ui.add_space(50.0);
                    ui.label(
                        RichText::new(format!("{} · {:.0}%", stage, percent))
                            .size(12.0)
                            .color(app.palette.text),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add_space(50.0);
                    ui.add_sized(
                        Vec2::new(400.0, 10.0),
                        egui::ProgressBar::new(percent / 100.0).fill(app.palette.accent),
                    );
                });
                if ui.button(app.tr("Отмена", "Cancel")).clicked() {
                    app.download.cancel.store(true, Ordering::Relaxed);
                }
            } else {
                if ui.button(RichText::new(app.tr("Скачать", "Download")).strong()).clicked() {
                    if app.download.url.trim().is_empty() {
                        app.download.error = app.tr("Вставьте ссылку.", "Paste a link.").to_string();
                    } else {
                        app.download.error.clear();
                        app.download.result = None;
                        app.download.running = true;
                        app.download.cancel.store(false, Ordering::Relaxed);
                        ffmpeg::reset_progress(&app.download.progress, app.tr("Скачиваем", "Downloading"));
                        let opts = DownloadOptions {
                            url: app.download.url.trim().to_string(),
                            audio: app.download.audio,
                            audio_format: app.download.audio_format.clone(),
                            quality: app.download.quality.clone(),
                            output_dir: PathBuf::from(app.download.output_dir.trim()),
                        };
                        let progress = app.download.progress.clone();
                        let cancel = app.download.cancel.clone();
                        thread::spawn(move || {
                            let _ = download::download(&opts, progress, cancel);
                        });
                    }
                }
            }
            if !app.download.error.is_empty() {
                ui.label(RichText::new(&app.download.error).size(11.0).color(app.palette.err));
            }
            if let Some(path) = &app.download.result {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(path.file_name().and_then(|v| v.to_str()).unwrap_or("")).size(11.5).color(app.palette.muted));
                    if ui.button(app.tr("Открыть", "Open")).clicked() {
                        let _ = open::that(path);
                    }
                });
            }
        });
    app.show_download = open;
}

fn run_selftest() -> bool {
    println!("FlaminGif Rust OBT selftest, version {}", APP_VERSION);
    let ffmpeg = ffmpeg::ffmpeg_path();
    println!("ffmpeg: {}", ffmpeg.display());
    let mut merge_score = 0;
    let merged = games::merge_line([2, 2, 4, 4], &mut merge_score);
    if merged == [4, 8, 0, 0] && merge_score == 12 {
        println!("OK   2048 merge");
    } else {
        println!("FAIL 2048 merge: {:?} score {}", merged, merge_score);
        return false;
    }
    match download::parse_yandex_url("https://music.yandex.ru/album/1/track/2") {
        Some(download::YandexTarget::Track(id)) if id == "2" => {
            println!("OK   Yandex Music link");
        }
        other => {
            println!("FAIL Yandex Music link: {:?}", other);
            return false;
        }
    }
    let dir = std::env::temp_dir().join("flamingif-rs-selftest");
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() {
        println!("FAIL: cannot create temp folder");
        return false;
    }
    let png = dir.join("source.png");
    let mut image = image::RgbaImage::new(96, 64);
    for y in 0..64u32 {
        for x in 0..96u32 {
            image.put_pixel(
                x,
                y,
                image::Rgba([
                    (x * 255 / 96) as u8,
                    (y * 255 / 64) as u8,
                    180,
                    255,
                ]),
            );
        }
    }
    if image.save(&png).is_err() {
        println!("FAIL: cannot save test image");
        return false;
    }
    let gif = dir.join("out.gif");
    let opts = ffmpeg::ConvertOptions {
        start: 0.0,
        duration: 0.0,
        width: 64,
        fps: 10,
        dither: "sierra".to_string(),
        loop_gif: true,
        fast: false,
        limit_mb: 0.0,
    };
    match ffmpeg::convert_to_gif(
        &png,
        &gif,
        &opts,
        ffmpeg::new_progress(),
        ffmpeg::new_cancel(),
    ) {
        Ok(path) => println!("OK   convert image to GIF: {}", path.display()),
        Err(err) => {
            println!("FAIL convert: {}", err);
            return false;
        }
    }
    // Проверяем видео с обрезкой и сменой частоты кадров.
    let video = dir.join("video.mp4");
    let status = ffmpeg::command(ffmpeg::ffmpeg_path())
        .args([
            "-y", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", "testsrc=size=160x120:rate=15",
            "-f", "lavfi", "-i", "sine=frequency=440",
            "-t", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
        ])
        .arg(&video)
        .status();
    match status {
        Ok(s) if s.success() => println!("OK   create test video"),
        _ => {
            println!("FAIL: cannot create test video");
            return false;
        }
    }
    let video_gif = dir.join("video.gif");
    let video_opts = ffmpeg::ConvertOptions {
        start: 0.2,
        duration: 1.0,
        width: 80,
        fps: 10,
        dither: "sierra".to_string(),
        loop_gif: true,
        fast: false,
        limit_mb: 0.0,
    };
    match ffmpeg::convert_to_gif(
        &video,
        &video_gif,
        &video_opts,
        ffmpeg::new_progress(),
        ffmpeg::new_cancel(),
    ) {
        Ok(path) => println!("OK   convert video to GIF: {}", path.display()),
        Err(err) => {
            println!("FAIL video convert: {}", err);
            return false;
        }
    }
    match ffmpeg::probe_duration(&video) {
        Some(seconds) if (seconds - 2.0).abs() < 0.5 => println!("OK   probe duration: {:.2}s", seconds),
        other => {
            println!("FAIL probe duration: {:?}", other);
            return false;
        }
    }
    let trimmed = dir.join("trim.mp4");
    match ffmpeg::export_mp4(
        &video,
        &trimmed,
        0.3,
        0.7,
        None,
        ffmpeg::new_progress(),
        ffmpeg::new_cancel(),
    ) {
        Ok(path) if path.exists() => println!("OK   export MP4: {}", path.display()),
        Ok(_) => {
            println!("FAIL export MP4: file missing");
            return false;
        }
        Err(err) => {
            println!("FAIL export MP4: {}", err);
            return false;
        }
    }
    let cropped = dir.join("crop.mp4");
    if let Some((w, h)) = ffmpeg::probe_size(&video) {
        let cw = (w / 2).max(2) & !1;
        let ch = (h / 2).max(2) & !1;
        match ffmpeg::export_mp4(
            &video,
            &cropped,
            0.3,
            0.7,
            Some((cw, ch, 0, 0)),
            ffmpeg::new_progress(),
            ffmpeg::new_cancel(),
        ) {
            Ok(path) if path.exists() => match ffmpeg::probe_size(&path) {
                Some((ow, oh)) if ow <= cw + 2 && oh <= ch + 2 => {
                    println!("OK   crop MP4: {}x{}", ow, oh)
                }
                other => {
                    println!("FAIL crop MP4 size: {:?}", other);
                    return false;
                }
            },
            Ok(_) => {
                println!("FAIL crop MP4: file missing");
                return false;
            }
            Err(err) => {
                println!("FAIL crop MP4: {}", err);
                return false;
            }
        }
    } else {
        println!("FAIL crop MP4: cannot probe source size");
        return false;
    }
    let frame_png = dir.join("frame.png");
    match ffmpeg::extract_frame(&video, 0.5, &frame_png) {
        Ok(_) if frame_png.exists() => println!("OK   extract frame"),
        _ => {
            println!("FAIL extract frame");
            return false;
        }
    }
    let wav = dir.join("audio.wav");
    match ffmpeg::extract_audio_wav(&video, 0.3, 0.7, &wav) {
        Ok(_) if wav.exists() => println!("OK   extract audio"),
        _ => {
            println!("FAIL extract audio");
            return false;
        }
    }
    let ytdlp = ffmpeg::ytdlp_path();
    match ffmpeg::command(&ytdlp).arg("--version").output() {
        Ok(out) if out.status.success() => {
            println!("OK   yt-dlp: {}", String::from_utf8_lossy(&out.stdout).trim());
        }
        _ => {
            println!("FAIL: yt-dlp not runnable ({})", ytdlp.display());
            return false;
        }
    }
    let frames = dir.join("frames");
    let count = match ffmpeg::split_gif(&video_gif, &frames) {
        Ok(count) => {
            println!("OK   split GIF: {} frames", count);
            count
        }
        Err(err) => {
            println!("FAIL split: {}", err);
            return false;
        }
    };
    if count < 2 {
        println!("FAIL: expected several frames, got {}", count);
        return false;
    }
    let rebuilt = dir.join("rebuilt.gif");
    match ffmpeg::build_gif_from_folder(
        &frames,
        &rebuilt,
        10,
        64,
        true,
        ffmpeg::new_progress(),
        ffmpeg::new_cancel(),
    ) {
        Ok(path) => println!("OK   build GIF from frames: {}", path.display()),
        Err(err) => {
            println!("FAIL build: {}", err);
            return false;
        }
    }
    println!("RESULT: PASS");
    true
}

fn make_icon() -> egui::IconData {
    let bytes = include_bytes!("../assets/play-icon.png");
    let image = image::load_from_memory(bytes)
        .expect("sakura icon")
        .to_rgba8();
    let width = image.width();
    let height = image.height();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result<()> {
    let cli: Vec<String> = std::env::args().collect();
    if let Some(pos) = cli.iter().position(|arg| arg == "--spotify") {
        if let Some(url) = cli.get(pos + 1) {
            match download::resolve_spotify_title(url) {
                Ok(title) => println!("Spotify title: {}", title),
                Err(err) => println!("Spotify error: {}", err),
            }
            return Ok(());
        }
    }
    if let Some(pos) = cli.iter().position(|arg| arg == "--download") {
        if let Some(url) = cli.get(pos + 1) {
            let opts = DownloadOptions {
                url: url.clone(),
                audio: true,
                audio_format: "mp3".to_string(),
                quality: "best".to_string(),
                output_dir: PathBuf::from(settings::default_output_dir()),
            };
            match download::download(
                &opts,
                ffmpeg::new_progress(),
                ffmpeg::new_cancel(),
            ) {
                Ok(path) => println!("Downloaded: {}", path.display()),
                Err(err) => println!("Download error: {}", err),
            }
            return Ok(());
        }
    }
    if std::env::args().any(|arg| arg == "--settings") {
        println!("{:#?}", Settings::load());
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--selftest") {
        std::process::exit(if run_selftest() { 0 } else { 1 });
    }
    let saved = Settings::load();
    let initial_width = saved.window_width.clamp(700.0, 3500.0);
    let initial_height = saved.window_height.clamp(400.0, 2500.0);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([initial_width, initial_height])
            .with_min_inner_size([820.0, 480.0])
            .with_title("FlaminGif")
            .with_icon(make_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "FlaminGif",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let mut app = App::new(cc);
            if std::env::args().any(|arg| arg == "--credits") {
                app.show_credits = true;
            }
            Ok(Box::new(app))
        }),
    )
}
