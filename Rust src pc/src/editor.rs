use crate::ffmpeg::{self, CancelFlag, SharedProgress};
use crate::lang;
use eframe::egui;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::thread;

pub struct AudioPreview {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
}

impl Default for AudioPreview {
    fn default() -> Self {
        let (stream, handle) = match OutputStream::try_default() {
            Ok(value) => (Some(value.0), Some(value.1)),
            Err(_) => (None, None),
        };
        AudioPreview {
            _stream: stream,
            handle,
            sink: None,
        }
    }
}

impl AudioPreview {
    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }

    pub fn play(&mut self, path: &Path) {
        self.stop();
        let Some(handle) = &self.handle else {
            return;
        };
        let Ok(file) = File::open(path) else {
            return;
        };
        let Ok(source) = Decoder::new(BufReader::new(file)) else {
            return;
        };
        if let Ok(sink) = Sink::try_new(handle) {
            sink.append(source);
            sink.play();
            self.sink = Some(sink);
        }
    }
}

pub struct Editor {
    pub open: bool,
    pub path: Option<PathBuf>,
    pub duration: f64,
    pub start: f64,
    pub end: f64,
    pub status: String,
    pub frame: Option<egui::TextureHandle>,
    pub preview: AudioPreview,
    pub progress: SharedProgress,
    pub cancel: CancelFlag,
    pub exporting: bool,
    pub output: Option<PathBuf>,
    /// Выделенная область кадра в долях от 0 до 1.
    pub crop: Option<egui::Rect>,
    drag_from: Option<egui::Pos2>,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            open: false,
            path: None,
            duration: 0.0,
            start: 0.0,
            end: 0.0,
            status: String::new(),
            frame: None,
            preview: AudioPreview::default(),
            progress: ffmpeg::new_progress(),
            cancel: ffmpeg::new_cancel(),
            exporting: false,
            output: None,
            crop: None,
            drag_from: None,
        }
    }
}

impl Editor {
    pub fn set_file(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.path = Some(path.clone());
        self.duration = ffmpeg::probe_duration(&path).unwrap_or(0.0);
        self.start = 0.0;
        self.end = self.duration;
        self.status.clear();
        self.output = None;
        self.frame = None;
        self.crop = None;
        self.drag_from = None;
        self.refresh_frame(ctx);
    }

    pub fn refresh_frame(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.path else {
            return;
        };
        let tmp = std::env::temp_dir().join("flamingif-rs-editor-frame.png");
        if ffmpeg::extract_frame(path, self.start, &tmp).is_ok() {
            if let Ok(img) = image::open(&tmp) {
                let img = img.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                self.frame = Some(ctx.load_texture(
                    "editor-frame",
                    color,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    pub fn preview_audio(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let duration = (self.end - self.start).clamp(0.0, 20.0);
        if duration <= 0.1 {
            self.status = lang::t("Выберите фрагмент.", "Choose a fragment.").to_string();
            return;
        }
        let tmp = std::env::temp_dir().join("flamingif-rs-preview.wav");
        match ffmpeg::extract_audio_wav(path, self.start, duration, &tmp) {
            Ok(_) => {
                self.preview.play(&tmp);
                self.status = lang::t("Играем фрагмент…", "Playing fragment…").to_string();
            }
            Err(err) => self.status = err,
        }
    }

    pub fn export(&mut self, output_dir: &Path) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let duration = (self.end - self.start).max(0.0);
        if duration <= 0.05 {
            self.status = lang::t("Выберите фрагмент.", "Choose a fragment.").to_string();
            return;
        }
        let stem = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("video");
        let output = ffmpeg::unique_output(output_dir, &format!("{}-trim", stem), "mp4");
        let crop = self.crop.and_then(|rect| {
            let rect = rect.intersect(egui::Rect::from_min_max(
                egui::pos2(0.0, 0.0),
                egui::pos2(1.0, 1.0),
            ));
            if rect.width() < 0.03 || rect.height() < 0.03 {
                return None;
            }
            let (w, h) = ffmpeg::probe_size(&path)?;
            let cw = (((rect.width() * w as f32).round() as u32).max(2)) & !1;
            let ch = (((rect.height() * h as f32).round() as u32).max(2)) & !1;
            let cx = (((rect.min.x * w as f32).round() as u32).min(w.saturating_sub(cw))) & !1;
            let cy = (((rect.min.y * h as f32).round() as u32).min(h.saturating_sub(ch))) & !1;
            if cw < 4 || ch < 4 {
                None
            } else {
                Some((cw, ch, cx, cy))
            }
        });
        self.output = Some(output.clone());
        self.exporting = true;
        self.status = lang::t("Сохраняем MP4…", "Saving MP4…").to_string();
        self.cancel.store(false, Ordering::Relaxed);
        crate::ffmpeg::reset_progress(&self.progress, lang::t("Сохраняем MP4…", "Saving MP4…"));
        let progress = self.progress.clone();
        let cancel = self.cancel.clone();
        let start = self.start;
        thread::spawn(move || {
            let result =
                ffmpeg::export_mp4(&path, &output, start, duration, crop, progress.clone(), cancel);
            let mut p = progress.lock().unwrap();
            p.running = false;
            match result {
                Ok(_) => p.stage = lang::t("Готово", "Done").to_string(),
                Err(err) => p.error = Some(err),
            }
        });
    }

    pub fn tick(&mut self) {
        if self.exporting {
            let p = self.progress.lock().unwrap();
            if !p.running {
                self.exporting = false;
                if let Some(err) = &p.error {
                    self.status = err.clone();
                } else if let Some(path) = &p.output {
                    self.status = lang::s(
                        format!("Сохранено: {}", path.display()),
                        format!("Saved: {}", path.display()),
                    );
                }
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, palette: &crate::theme::Palette) -> bool {
        if !self.open {
            return false;
        }
        self.tick();
        let mut open = self.open;
        egui::Window::new(lang::t("Видеоредактор", "Video editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(760.0)
            .default_height(520.0)
            .max_height(ctx.screen_rect().height() * 0.90)
            .scroll([false, true])
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(palette.card)
                    .stroke(egui::Stroke::new(1.0_f32, palette.line)),
            )
            .show(ctx, |ui| {
                if self.path.is_none() {
                    ui.label(lang::t("Откройте видео или фото.", "Open a video or photo."));
                }
                if let Some(path) = &self.path {
                    ui.label(
                        egui::RichText::new(path.to_string_lossy())
                            .size(11.0)
                            .color(palette.muted2),
                    );
                }
                ui.add_space(6.0);
                let mut start = self.start;
                let mut end = self.end;
                ui.add(
                    egui::Slider::new(&mut start, 0.0..=self.duration.max(0.1))
                        .text(lang::t("Начало, с", "Start, s"))
                        .fixed_decimals(2),
                );
                ui.add(
                    egui::Slider::new(&mut end, 0.0..=self.duration.max(0.1))
                        .text(lang::t("Конец, с", "End, s"))
                        .fixed_decimals(2),
                );
                let changed = (start - self.start).abs() > 0.001 || (end - self.end).abs() > 0.001;
                if changed {
                    self.start = start.min(end - 0.05).max(0.0);
                    self.end = end.max(self.start + 0.05);
                }
                ui.horizontal(|ui| {
                    if ui.button(lang::t("Проверить со звуком", "Preview with sound")).clicked() {
                        self.preview_audio();
                    }
                    if ui.button(lang::t("Обновить кадр", "Refresh frame")).clicked() {
                        self.refresh_frame(ctx);
                    }
                    if ui.button(lang::t("Остановить звук", "Stop sound")).clicked() {
                        self.preview.stop();
                    }
                });
                if let Some(texture) = &self.frame {
                    let size = texture.size_vec2();
                    let max = egui::vec2(560.0, 320.0);
                    let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
                    let display = size * scale;
                    let (rect, response) =
                        ui.allocate_exact_size(display, egui::Sense::click_and_drag());
                    ui.painter().image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );

                    let normalized = |p: egui::Pos2| {
                        egui::pos2(
                            ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                            ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
                        )
                    };
                    if response.drag_started() {
                        if let Some(p) = response.interact_pointer_pos() {
                            self.drag_from = Some(normalized(p));
                        }
                    }
                    if response.dragged() {
                        if let (Some(from), Some(p)) =
                            (self.drag_from, response.interact_pointer_pos())
                        {
                            let selection = egui::Rect::from_two_pos(from, normalized(p));
                            if selection.width() > 0.02 && selection.height() > 0.02 {
                                self.crop = Some(selection);
                            }
                        }
                    }
                    if response.drag_stopped() {
                        self.drag_from = None;
                    }

                    if let Some(crop) = self.crop {
                        let c = egui::Rect::from_min_max(
                            egui::pos2(
                                rect.left() + crop.min.x * rect.width(),
                                rect.top() + crop.min.y * rect.height(),
                            ),
                            egui::pos2(
                                rect.left() + crop.max.x * rect.width(),
                                rect.top() + crop.max.y * rect.height(),
                            ),
                        );
                        let dim = egui::Color32::from_black_alpha(140);
                        let painter = ui.painter();
                        painter.rect_filled(
                            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), c.top())),
                            0.0,
                            dim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(rect.left(), c.bottom()),
                                rect.max,
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(rect.left(), c.top()),
                                egui::pos2(c.left(), c.bottom()),
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(c.right(), c.top()),
                                egui::pos2(rect.right(), c.bottom()),
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_stroke(
                            c,
                            2.0,
                            egui::Stroke::new(2.0_f32, palette.accent),
                        );
                    }

                    ui.horizontal(|ui| {
                        if ui
                            .button(lang::t("Сбросить выделение", "Clear selection"))
                            .clicked()
                        {
                            self.crop = None;
                        }
                        ui.label(
                            egui::RichText::new(if self.crop.is_some() {
                                lang::t(
                                    "Будет обрезано по выделенной области",
                                    "Will be cropped to the selection",
                                )
                            } else {
                                lang::t(
                                    "Потяните мышью по кадру, чтобы выбрать область обрезки",
                                    "Drag over the frame to select the crop area",
                                )
                            })
                            .size(11.0)
                            .color(palette.muted2),
                        );
                    });
                }
                let (running, percent, stage) = {
                    let p = self.progress.lock().unwrap();
                    (p.running, p.percent, p.stage.clone())
                };
                if running {
                    ui.label(
                        egui::RichText::new(format!("{} · {:.0}%", stage, percent))
                            .size(12.0)
                            .color(palette.text),
                    );
                    ui.add(egui::ProgressBar::new(percent / 100.0).fill(palette.accent));
                    if ui.button(lang::t("Отмена", "Cancel")).clicked() {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(lang::t("Сохранить MP4", "Save MP4")).clicked() {
                        let dir = crate::settings::Settings::load().output_dir;
                        self.export(Path::new(&dir));
                    }
                    if let Some(out) = &self.output {
                        if ui.button(lang::t("Открыть папку", "Open folder")).clicked() {
                            if let Some(parent) = out.parent() {
                                let _ = open::that(parent);
                            }
                        }
                    }
                });
                if !self.status.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.status)
                            .size(11.5)
                            .color(palette.muted),
                    );
                }
                ui.label(
                    egui::RichText::new(lang::t(
                        "Текст и вторая картинка появятся в следующих сборках.",
                        "Text and a second image are coming in future builds.",
                    ))
                    .size(11.0)
                    .color(palette.muted2),
                );
            });
        self.open = open;
        !open
    }
}
