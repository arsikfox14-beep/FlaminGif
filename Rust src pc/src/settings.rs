use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub custom_accent: [u8; 3],
    pub background_path: String,
    pub background_opacity: f32,
    pub card_opacity: f32,
    pub output_dir: String,
    pub start: String,
    pub duration: String,
    pub width: String,
    pub fps: u32,
    pub limit_mb: String,
    pub dither: String,
    pub loop_gif: bool,
    pub fast: bool,
    pub snake_best: u32,
    pub mines_best: u32,
    pub block_best: u32,
    pub game2048_best: u32,
    pub announcements_seen: Vec<String>,
    pub last_file: String,
    pub window_width: f32,
    pub window_height: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "auto".to_string(),
            language: "ru".to_string(),
            custom_accent: [238, 138, 163],
            background_path: String::new(),
            background_opacity: 0.03,
            card_opacity: 1.0,
            output_dir: String::new(),
            start: "0".to_string(),
            duration: "0".to_string(),
            width: "480".to_string(),
            fps: 30,
            limit_mb: String::new(),
            dither: "sierra".to_string(),
            loop_gif: true,
            fast: false,
            snake_best: 0,
            mines_best: 0,
            block_best: 0,
            game2048_best: 0,
            announcements_seen: Vec::new(),
            last_file: String::new(),
            window_width: 880.0,
            window_height: 520.0,
        }
    }
}

impl Settings {
    pub fn folder() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("FlaminGifRust")
    }

    pub fn path() -> PathBuf {
        Self::folder().join("settings.json")
    }

    pub fn load() -> Settings {
        if let Ok(text) = fs::read_to_string(Self::path()) {
            let text = text.trim_start_matches('\u{feff}');
            match serde_json::from_str::<Settings>(text) {
                Ok(mut value) => {
                    if value.output_dir.is_empty() || is_downloads(&value.output_dir) {
                        value.output_dir = default_output_dir();
                    }
                    if value.background_opacity <= 0.001 {
                        value.background_opacity = 0.03;
                    }
                    if value.window_width < 700.0 {
                        value.window_width = 880.0;
                    }
                    if value.window_height < 400.0 {
                        value.window_height = 520.0;
                    }
                    return value;
                }
                Err(err) => eprintln!("settings parse error: {}", err),
            }
        }
        let mut value = Settings::default();
        value.output_dir = default_output_dir();
        value.import_legacy();
        if value.background_opacity <= 0.001 {
            value.background_opacity = 0.03;
        }
        value
    }

    pub fn save(&self) {
        let _ = fs::create_dir_all(Self::folder());
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::path(), text);
        }
    }

    fn import_legacy(&mut self) {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        let legacy = base.join("FlaminGif").join("settings.txt");
        let Ok(text) = fs::read_to_string(legacy) else {
            return;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim().to_lowercase().as_str() {
                "theme" => {
                    let v = value.trim();
                    if !v.is_empty() {
                        self.theme = v.to_string();
                    }
                }
                "language" => {
                    let v = value.trim();
                    if !v.is_empty() {
                        self.language = v.to_string();
                    }
                }
                "background.path" => self.background_path = value.trim().to_string(),
                "background.opacity" => {
                    if let Ok(v) = value.trim().parse::<f32>() {
                        self.background_opacity = v.clamp(0.0, 1.0);
                    }
                }
                "snake.best" => {
                    if let Ok(v) = value.trim().parse() {
                        self.snake_best = v;
                    }
                }
                "mines.best" => {
                    if let Ok(v) = value.trim().parse() {
                        self.mines_best = v;
                    }
                }
                "blockblast.best" => {
                    if let Ok(v) = value.trim().parse() {
                        self.block_best = v;
                    }
                }
                _ => {}
            }
        }
    }
}

fn is_downloads(path: &str) -> bool {
    let normalized = path.replace('\\', "/").to_lowercase();
    normalized.ends_with("/downloads") || normalized.ends_with("/downloads/")
}

pub fn default_output_dir() -> String {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let desktop = PathBuf::from(&profile).join("Desktop");
        if desktop.exists() {
            return desktop.to_string_lossy().to_string();
        }
        let downloads = PathBuf::from(profile).join("Downloads");
        if downloads.exists() {
            return downloads.to_string_lossy().to_string();
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .to_string_lossy()
        .to_string()
}
