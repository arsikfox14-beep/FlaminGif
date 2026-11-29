use chrono::{Datelike, Local, TimeZone};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Auto,
    Light,
    Dark,
    Snow,
    Halloween,
    Sakura,
    Summer,
    Gta6,
    Gamesense,
    FlaminGif,
    Custom,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 11] = [
        ThemeKind::Auto,
        ThemeKind::Light,
        ThemeKind::Dark,
        ThemeKind::Snow,
        ThemeKind::Halloween,
        ThemeKind::Sakura,
        ThemeKind::Summer,
        ThemeKind::Gta6,
        ThemeKind::Gamesense,
        ThemeKind::FlaminGif,
        ThemeKind::Custom,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ThemeKind::Auto => "auto",
            ThemeKind::Light => "light",
            ThemeKind::Dark => "dark",
            ThemeKind::Snow => "snow",
            ThemeKind::Halloween => "halloween",
            ThemeKind::Sakura => "sakura",
            ThemeKind::Summer => "summer",
            ThemeKind::Gta6 => "gta6",
            ThemeKind::Gamesense => "gamesense",
            ThemeKind::FlaminGif => "flamingif",
            ThemeKind::Custom => "custom",
        }
    }

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (ThemeKind::Auto, false) => "Авто",
            (ThemeKind::Auto, true) => "Auto",
            (ThemeKind::Light, false) => "Светлая",
            (ThemeKind::Light, true) => "Light",
            (ThemeKind::Dark, false) => "Тёмная",
            (ThemeKind::Dark, true) => "Dark",
            (ThemeKind::Snow, false) => "Снежная",
            (ThemeKind::Snow, true) => "Snow",
            (ThemeKind::Halloween, false) => "Хэллоуин",
            (ThemeKind::Halloween, true) => "Halloween",
            (ThemeKind::Sakura, false) => "Сакура",
            (ThemeKind::Sakura, true) => "Sakura",
            (ThemeKind::Summer, false) => "Лето",
            (ThemeKind::Summer, true) => "Summer",
            (ThemeKind::Gta6, false) => "GTA 6",
            (ThemeKind::Gta6, true) => "GTA 6",
            (ThemeKind::Gamesense, false) => "Gamesense",
            (ThemeKind::Gamesense, true) => "Gamesense",
            (ThemeKind::FlaminGif, false) => "FlaminGif",
            (ThemeKind::FlaminGif, true) => "FlaminGif",
            (ThemeKind::Custom, false) => "Своя",
            (ThemeKind::Custom, true) => "Custom",
        }
    }

    pub fn from_key(value: &str) -> ThemeKind {
        match value.trim().to_lowercase().as_str() {
            "light" => ThemeKind::Light,
            "dark" => ThemeKind::Dark,
            "snow" | "newyear" | "new-year" => ThemeKind::Snow,
            "halloween" => ThemeKind::Halloween,
            "sakura" | "spring" => ThemeKind::Sakura,
            "summer" | "leto" => ThemeKind::Summer,
            "gta6" | "gta" | "gta-6" => ThemeKind::Gta6,
            "gamesense" => ThemeKind::Gamesense,
            "flamingif" | "backrooms" => ThemeKind::FlaminGif,
            "custom" => ThemeKind::Custom,
            _ => ThemeKind::Auto,
        }
    }

    pub fn seasonal(now: chrono::DateTime<Local>) -> ThemeKind {
        let year = now.year();
        if let Some(start) = Local.with_ymd_and_hms(year, 11, 18, 15, 0, 0).single() {
            if let Some(end) = Local.with_ymd_and_hms(year, 11, 20, 0, 0, 0).single() {
                if now >= start && now < end {
                    return ThemeKind::Gta6;
                }
            }
        }
        let month = now.month();
        let day = now.day();
        if month == 10 || (month == 11 && day == 1) {
            return ThemeKind::Halloween;
        }
        if month == 12 || (month == 1 && day == 1) {
            return ThemeKind::Snow;
        }
        if (3..=5).contains(&month) {
            return ThemeKind::Sakura;
        }
        if (6..=8).contains(&month) {
            return ThemeKind::Summer;
        }
        ThemeKind::Dark
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: egui::Color32,
    pub bg2: egui::Color32,
    pub card: egui::Color32,
    pub card2: egui::Color32,
    pub line: egui::Color32,
    pub text: egui::Color32,
    pub muted: egui::Color32,
    pub muted2: egui::Color32,
    pub accent: egui::Color32,
    pub accent2: egui::Color32,
    pub ok: egui::Color32,
    pub err: egui::Color32,
    pub on_accent: egui::Color32,
    pub is_dark: bool,
}

fn c(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

impl Palette {
    pub fn of(kind: ThemeKind, custom_accent: egui::Color32) -> Palette {
        match kind {
            ThemeKind::Light => Palette {
                bg: c(247, 247, 248),
                bg2: c(238, 240, 244),
                card: c(255, 255, 255),
                card2: c(246, 248, 252),
                line: c(232, 232, 235),
                text: c(20, 20, 20),
                muted: c(111, 111, 118),
                muted2: c(160, 160, 167),
                accent: c(23, 23, 23),
                accent2: c(0, 0, 0),
                ok: c(16, 148, 104),
                err: c(214, 48, 49),
                on_accent: egui::Color32::WHITE,
                is_dark: false,
            },
            ThemeKind::Snow => Palette {
                bg: c(9, 21, 38),
                bg2: c(12, 27, 48),
                card: c(16, 34, 56),
                card2: c(20, 42, 68),
                line: c(31, 57, 86),
                text: c(240, 247, 255),
                muted: c(157, 181, 206),
                muted2: c(109, 134, 161),
                accent: c(126, 200, 255),
                accent2: c(90, 175, 240),
                ok: c(104, 226, 168),
                err: c(255, 120, 120),
                on_accent: c(7, 19, 33),
                is_dark: true,
            },
            ThemeKind::Halloween => Palette {
                bg: c(18, 12, 24),
                bg2: c(23, 15, 32),
                card: c(29, 19, 38),
                card2: c(38, 26, 50),
                line: c(54, 38, 68),
                text: c(246, 238, 255),
                muted: c(180, 160, 198),
                muted2: c(126, 107, 144),
                accent: c(255, 140, 66),
                accent2: c(232, 110, 38),
                ok: c(118, 224, 160),
                err: c(255, 92, 92),
                on_accent: c(26, 14, 8),
                is_dark: true,
            },
            ThemeKind::Sakura => Palette {
                bg: c(26, 17, 21),
                bg2: c(33, 22, 27),
                card: c(39, 26, 32),
                card2: c(47, 31, 39),
                line: c(63, 43, 51),
                text: c(250, 238, 242),
                muted: c(205, 178, 187),
                muted2: c(156, 128, 137),
                accent: c(238, 138, 163),
                accent2: c(212, 109, 137),
                ok: c(120, 210, 160),
                err: c(255, 120, 130),
                on_accent: c(43, 21, 32),
                is_dark: true,
            },
            ThemeKind::Summer => Palette {
                bg: c(28, 19, 15),
                bg2: c(36, 24, 17),
                card: c(41, 29, 22),
                card2: c(51, 35, 25),
                line: c(66, 47, 36),
                text: c(252, 241, 230),
                muted: c(206, 182, 160),
                muted2: c(156, 132, 110),
                accent: c(255, 154, 74),
                accent2: c(226, 124, 48),
                ok: c(126, 208, 150),
                err: c(255, 120, 110),
                on_accent: c(43, 23, 8),
                is_dark: true,
            },
            ThemeKind::Gta6 => Palette {
                bg: c(10, 9, 12),
                bg2: c(13, 11, 17),
                card: c(22, 17, 27),
                card2: c(29, 21, 36),
                line: c(45, 35, 55),
                text: c(250, 247, 252),
                muted: c(190, 176, 205),
                muted2: c(132, 118, 146),
                accent: c(255, 79, 163),
                accent2: c(255, 122, 84),
                ok: c(74, 222, 128),
                err: c(255, 107, 107),
                on_accent: egui::Color32::WHITE,
                is_dark: true,
            },
            ThemeKind::Gamesense => Palette {
                bg: c(18, 18, 20),
                bg2: c(13, 13, 15),
                card: c(24, 24, 27),
                card2: c(30, 30, 34),
                line: c(50, 50, 55),
                text: c(235, 235, 237),
                muted: c(168, 168, 173),
                muted2: c(120, 120, 125),
                accent: c(88, 178, 124),
                accent2: c(60, 132, 92),
                ok: c(88, 178, 124),
                err: c(232, 96, 96),
                on_accent: c(10, 12, 10),
                is_dark: true,
            },
            ThemeKind::FlaminGif => Palette {
                bg: c(19, 17, 9),
                bg2: c(16, 14, 7),
                card: c(31, 27, 14),
                card2: c(38, 32, 15),
                line: c(55, 48, 26),
                text: c(244, 237, 203),
                muted: c(198, 184, 143),
                muted2: c(146, 133, 97),
                accent: c(232, 201, 83),
                accent2: c(198, 167, 54),
                ok: c(150, 200, 120),
                err: c(232, 110, 94),
                on_accent: c(28, 24, 9),
                is_dark: true,
            },
            ThemeKind::Custom => {
                let accent = custom_accent;
                let lum = 0.2126 * accent.r() as f32 / 255.0
                    + 0.7152 * accent.g() as f32 / 255.0
                    + 0.0722 * accent.b() as f32 / 255.0;
                Palette {
                    bg: c(16, 16, 18),
                    bg2: c(21, 21, 24),
                    card: c(26, 26, 30),
                    card2: c(33, 33, 38),
                    line: c(48, 48, 54),
                    text: c(242, 242, 245),
                    muted: c(170, 170, 178),
                    muted2: c(120, 120, 128),
                    accent,
                    accent2: accent.linear_multiply(0.82),
                    ok: c(74, 222, 128),
                    err: c(255, 107, 107),
                    on_accent: if lum > 0.62 {
                        c(20, 20, 20)
                    } else {
                        egui::Color32::WHITE
                    },
                    is_dark: true,
                }
            }
            _ => Palette {
                bg: c(14, 14, 15),
                bg2: c(19, 19, 21),
                card: c(24, 24, 26),
                card2: c(31, 31, 34),
                line: c(43, 43, 46),
                text: c(242, 242, 243),
                muted: c(160, 160, 168),
                muted2: c(110, 110, 118),
                accent: c(242, 242, 243),
                accent2: egui::Color32::WHITE,
                ok: c(52, 211, 153),
                err: c(248, 113, 113),
                on_accent: c(17, 17, 17),
                is_dark: true,
            },
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = self.bg;
        visuals.window_fill = self.card;
        visuals.extreme_bg_color = self.bg2;
        visuals.faint_bg_color = self.card2;
        visuals.code_bg_color = self.bg2;
        visuals.hyperlink_color = self.accent;
        visuals.selection.bg_fill = self.accent.linear_multiply(0.45);
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, self.accent);
        visuals.window_stroke = egui::Stroke::new(1.0_f32, self.line);
        visuals.widgets.noninteractive.bg_fill = self.card;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, self.line);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        visuals.widgets.inactive.bg_fill = self.card2;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, self.line);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        visuals.widgets.hovered.bg_fill = self.accent.linear_multiply(0.22);
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, self.accent);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        visuals.widgets.active.bg_fill = self.accent.linear_multiply(0.32);
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        visuals.window_rounding = egui::Rounding::same(10.0);
        visuals.menu_rounding = egui::Rounding::same(8.0);
        ctx.set_visuals(visuals);
    }
}
