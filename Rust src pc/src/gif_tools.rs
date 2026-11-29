use crate::ffmpeg::{self, CancelFlag, SharedProgress};
use crate::lang;
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;

pub struct GifTools {
    pub open: bool,
    pub gif: String,
    pub folder: String,
    pub output: String,
    pub fps: u32,
    pub width: u32,
    pub loop_gif: bool,
    pub status: String,
    pub progress: SharedProgress,
    pub cancel: CancelFlag,
    pub running: bool,
}

impl Default for GifTools {
    fn default() -> Self {
        GifTools {
            open: false,
            gif: String::new(),
            folder: String::new(),
            output: String::new(),
            fps: 15,
            width: 480,
            loop_gif: true,
            status: String::new(),
            progress: ffmpeg::new_progress(),
            cancel: ffmpeg::new_cancel(),
            running: false,
        }
    }
}

impl GifTools {
    pub fn show(&mut self, ctx: &egui::Context, palette: &crate::theme::Palette) -> bool {
        if !self.open {
            return false;
        }
        let mut open = self.open;
        egui::Window::new(lang::t("GIF-инструменты", "GIF tools"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(palette.card)
                    .stroke(egui::Stroke::new(1.0_f32, palette.line)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(lang::t("Разбить GIF на кадры", "Split GIF into frames"))
                        .strong()
                        .color(palette.text),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.gif)
                            .hint_text("GIF")
                            .desired_width(360.0),
                    );
                    if ui.button(lang::t("Выбрать", "Choose")).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("GIF", &["gif"])
                            .pick_file()
                        {
                            self.gif = path.to_string_lossy().to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(lang::t("Разбить на PNG", "Split into PNG")).clicked() && !self.running {
                        if self.gif.trim().is_empty() {
                            self.status = lang::t("Выберите GIF.", "Choose a GIF.").to_string();
                        } else {
                            let gif = PathBuf::from(self.gif.trim());
                            let folder = if self.folder.trim().is_empty() {
                                let parent = gif.parent().unwrap_or(std::path::Path::new("."));
                                let stem = gif
                                    .file_stem()
                                    .and_then(|v| v.to_str())
                                    .unwrap_or("frames");
                                parent.join(format!("{}-frames", stem))
                            } else {
                                PathBuf::from(self.folder.trim())
                            };
                            self.folder = folder.to_string_lossy().to_string();
                            match ffmpeg::split_gif(&gif, &folder) {
                                Ok(count) => {
                                    self.status = lang::s(
                                        format!("Готово: {} кадров в {}", count, folder.display()),
                                        format!("Done: {} frames in {}", count, folder.display()),
                                    )
                                }
                                Err(err) => self.status = err,
                            }
                        }
                    }
                });

                ui.separator();
                ui.label(
                    egui::RichText::new(lang::t("Собрать GIF из папки", "Build GIF from a folder"))
                        .strong()
                        .color(palette.text),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.folder)
                            .hint_text(lang::t("Папка с PNG/JPG", "Folder with PNG/JPG"))
                            .desired_width(360.0),
                    );
                    if ui.button(lang::t("Выбрать", "Choose")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            self.folder = path.to_string_lossy().to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(lang::t("Кадров/с", "FPS"));
                    ui.add(egui::DragValue::new(&mut self.fps).range(1..=60));
                    ui.label(lang::t("Ширина", "Width"));
                    ui.add(egui::DragValue::new(&mut self.width).range(0..=3840));
                    ui.checkbox(&mut self.loop_gif, lang::t("Цикл", "Loop"));
                });
                ui.horizontal(|ui| {
                    if ui.button(lang::t("Собрать GIF", "Build GIF")).clicked() && !self.running {
                        if self.folder.trim().is_empty() {
                            self.status = lang::t("Выберите папку.", "Choose a folder.").to_string();
                        } else {
                            let folder = PathBuf::from(self.folder.trim());
                            let output = if self.output.trim().is_empty() {
                                ffmpeg::unique_output(&folder, "FlaminGif", "gif")
                            } else {
                                PathBuf::from(self.output.trim())
                            };
                            self.output = output.to_string_lossy().to_string();
                            self.running = true;
                            self.status = lang::t("Собираем GIF…", "Building GIF…").to_string();
                            self.cancel.store(false, Ordering::Relaxed);
                            crate::ffmpeg::reset_progress(&self.progress, lang::t("Собираем GIF…", "Building GIF…"));
                            let progress = self.progress.clone();
                            let cancel = self.cancel.clone();
                            let fps = self.fps;
                            let width = self.width;
                            let loop_gif = self.loop_gif;
                            thread::spawn(move || {
                                let _ = ffmpeg::build_gif_from_folder(
                                    &folder, &output, fps, width, loop_gif, progress, cancel,
                                );
                            });
                        }
                    }
                    if self.running && ui.button(lang::t("Отмена", "Cancel")).clicked() {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                });
                if self.running {
                    let (running, percent, stage, error, output) = {
                        let p = self.progress.lock().unwrap();
                        (p.running, p.percent, p.stage.clone(), p.error.clone(), p.output.clone())
                    };
                    if running {
                        ui.label(
                            egui::RichText::new(format!("{} · {:.0}%", stage, percent))
                                .size(12.0)
                                .color(palette.text),
                        );
                        ui.add(egui::ProgressBar::new(percent / 100.0).fill(palette.accent));
                    } else {
                        self.running = false;
                        if let Some(err) = error {
                            self.status = err;
                        } else if let Some(out) = output {
                            self.status = lang::s(
                                format!("Сохранено: {}", out.display()),
                                format!("Saved: {}", out.display()),
                            );
                        }
                    }
                } else if !self.status.is_empty() {
                    ui.label(egui::RichText::new(&self.status).color(palette.muted));
                }
            });
        self.open = open;
        !open
    }
}
