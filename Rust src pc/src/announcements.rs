use eframe::egui;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::time::Duration;

pub const URL: &str =
    "https://raw.githubusercontent.com/arsikfox14-beep/FlaminGif/main/rust-announcements.json";
pub const README_URL: &str =
    "https://raw.githubusercontent.com/arsikfox14-beep/FlaminGif/main/Rust%20src%20pc/README.md";

#[derive(Clone, Debug, Default)]
pub struct Announcement {
    pub id: String,
    pub date: String,
    pub title: String,
    pub text: String,
    pub title_en: String,
    pub text_en: String,
    pub version: String,
}

fn fetch_text(url: &str) -> Result<String, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let separator = if url.contains('?') { '&' } else { '?' };
    let full = format!("{}{}t={}", url, separator, stamp);
    let response = ureq::get(&full)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .timeout(Duration::from_secs(8))
        .call()
        .map_err(|err| err.to_string())?;
    response.into_string().map_err(|err| err.to_string())
}

fn text_field(item: &Value, key: &str) -> String {
    item.get(key)
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

pub(crate) fn parse_json(text: &str) -> Vec<Announcement> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let items: Vec<&Value> = if let Some(list) = root.as_array() {
        list.iter().collect()
    } else if let Some(list) = root.get("announcements").and_then(|value| value.as_array()) {
        list.iter().collect()
    } else if root.is_object() {
        vec![&root]
    } else {
        Vec::new()
    };

    let mut result = Vec::new();
    for item in items {
        let title = text_field(item, "title");
        if title.is_empty() {
            continue;
        }
        let date = text_field(item, "date");
        let mut id = text_field(item, "id");
        if id.is_empty() {
            id = format!("{}-{}", date, title);
        }
        result.push(Announcement {
            id,
            date,
            title,
            text: text_field(item, "text"),
            title_en: text_field(item, "title_en"),
            text_en: text_field(item, "text_en"),
            version: text_field(item, "version"),
        });
    }
    result.sort_by(|a, b| b.date.cmp(&a.date));
    result
}

/// Строки вида «- **5.6** — текст» из раздела обновлений README.
pub(crate) fn parse_changelog(markdown: &str) -> Vec<Announcement> {
    let mut result = Vec::new();
    for raw in markdown.lines() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix("- **") else {
            continue;
        };
        let Some(end) = rest.find("**") else {
            continue;
        };
        let version = &rest[..end];
        if version.is_empty()
            || !version.contains('.')
            || !version.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
        {
            continue;
        }
        let after = rest[end + 2..].trim_start();
        let text = after
            .strip_prefix('—')
            .or_else(|| after.strip_prefix('–'))
            .or_else(|| after.strip_prefix('-'))
            .map(|value| value.trim())
            .unwrap_or("");
        if text.is_empty() {
            continue;
        }
        result.push(Announcement {
            id: format!("readme-{}", version),
            version: version.to_string(),
            title: format!("FlaminGif {}", version),
            title_en: format!("FlaminGif {}", version),
            text: text.to_string(),
            ..Default::default()
        });
    }
    result
}

pub(crate) fn parse_version(value: &str) -> Option<Vec<u32>> {
    if value.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for part in value.split('.') {
        parts.push(part.parse::<u32>().ok()?);
    }
    if parts.len() < 2 {
        None
    } else {
        Some(parts)
    }
}

/// Новые версии сверху; записи без версии остаются внизу.
pub(crate) fn sort_newest_first(mut items: Vec<Announcement>) -> Vec<Announcement> {
    items.sort_by(|a, b| match (parse_version(&a.version), parse_version(&b.version)) {
        (Some(left), Some(right)) => right.cmp(&left),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
    items
}

pub fn is_unread(item: &Announcement, seen: &[String], current: &str) -> bool {
    if seen
        .iter()
        .any(|id| id.eq_ignore_ascii_case(&item.id))
    {
        return false;
    }
    match (parse_version(&item.version), parse_version(current)) {
        (Some(version), Some(installed)) => version > installed,
        _ => true,
    }
}

/// Объявления из announcements.json плюс записи «Обновления» из README.
pub fn fetch() -> Vec<Announcement> {
    let mut result = fetch_text(URL)
        .map(|text| parse_json(&text))
        .unwrap_or_default();

    let versions: HashSet<String> = result
        .iter()
        .map(|item| item.version.to_lowercase())
        .filter(|version| !version.is_empty())
        .collect();
    if let Ok(text) = fetch_text(README_URL) {
        for item in parse_changelog(&text) {
            if !versions.contains(&item.version.to_lowercase()) {
                result.push(item);
            }
        }
    }
    sort_newest_first(result)
}

pub fn show_window(
    ctx: &egui::Context,
    palette: &crate::theme::Palette,
    open: &mut bool,
    items: &[Announcement],
    en: bool,
) {
    let mut is_open = *open;
    let mut close = false;
    egui::Window::new(if en { "Announcements" } else { "Объявления" })
        .open(&mut is_open)
        .collapsible(false)
        .resizable(true)
        .default_width(520.0)
        .default_height(430.0)
        .max_height(ctx.screen_rect().height() * 0.90)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(palette.card)
                .stroke(egui::Stroke::new(1.0_f32, palette.line)),
        )
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(if en { "Announcements" } else { "Объявления" })
                    .size(19.0)
                    .strong()
                    .color(palette.text),
            );
            ui.label(
                egui::RichText::new(if en {
                    "Notification history"
                } else {
                    "История уведомлений"
                })
                .size(11.5)
                .color(palette.muted),
            );
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(330.0)
                .show(ui, |ui| {
                    if items.is_empty() {
                        ui.label(
                            egui::RichText::new(if en {
                                "No announcements yet."
                            } else {
                                "Пока нет объявлений."
                            })
                            .size(12.0)
                            .color(palette.muted),
                        );
                    }
                    for item in items {
                        if !item.date.trim().is_empty() {
                            ui.label(
                                egui::RichText::new(item.date.trim())
                                    .size(10.0)
                                    .color(palette.muted2),
                            );
                        }
                        let title = if en && !item.title_en.is_empty() {
                            &item.title_en
                        } else {
                            &item.title
                        };
                        let text = if en && !item.text_en.is_empty() {
                            &item.text_en
                        } else {
                            &item.text
                        };
                        ui.label(
                            egui::RichText::new(title)
                                .size(14.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(egui::RichText::new(text).size(12.0).color(palette.muted));
                        ui.add_space(6.0);
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 1.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(rect, 0.0, palette.line);
                        ui.add_space(8.0);
                    }
                });
            ui.add_space(6.0);
            if ui
                .button(egui::RichText::new(if en { "Close" } else { "Закрыть" }).strong())
                .clicked()
            {
                close = true;
            }
        });
    if close {
        is_open = false;
    }
    *open = is_open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_changelog_lines() {
        let items = parse_changelog(
            "# Updates\n- **5.6** — баг-фиксы: поиск\n- **5.5** - 2048\n- not a version\n",
        );
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].version, "5.6");
        assert_eq!(items[0].text, "баг-фиксы: поиск");
        assert_eq!(items[1].id, "readme-5.5");
    }

    #[test]
    fn sorts_newest_first() {
        let items = parse_changelog(
            "- **5.5** — old\n- **5.6** — new\n- **5.10** — newer\n",
        );
        let sorted = sort_newest_first(items);
        assert_eq!(sorted[0].version, "5.10");
        assert_eq!(sorted[1].version, "5.6");
        assert_eq!(sorted[2].version, "5.5");
    }

    #[test]
    fn parses_json_shapes() {
        let single = parse_json(
            r#"{"id":"a","title":"Hello","text":"Body","title_en":"Hi","version":"1.5"}"#,
        );
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].title_en, "Hi");

        let listed = parse_json(
            r#"{"announcements":[{"id":"b","title":"One"},{"id":"c","title":"Two"}]}"#,
        );
        assert_eq!(listed.len(), 2);
    }

    #[test]
    fn unread_only_for_newer_versions() {
        let mut item = Announcement {
            id: "readme-1.6".to_string(),
            version: "1.6".to_string(),
            ..Default::default()
        };
        assert!(is_unread(&item, &[], "1.5"));
        item.version = "1.5".to_string();
        assert!(!is_unread(&item, &[], "1.5"));
        item.version = "1.4".to_string();
        assert!(!is_unread(&item, &[], "1.5"));
        item.version = "1.6".to_string();
        assert!(!is_unread(&item, &["readme-1.6".to_string()], "1.5"));
    }
}
