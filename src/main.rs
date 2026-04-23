#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, FontFamily, FontId, Key, RichText, TextEdit};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Source};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CLICK_WAV: &[u8] = include_bytes!("../assets/key.wav"); // put any short wav here

#[derive(Serialize, Deserialize, Clone)]
struct Config {
    target_words: usize,
    font_size: f32,
    sounds: bool,
    last_file: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            target_words: 1000,
            font_size: 22.0,
            sounds: true,
            last_file: None,
        }
    }
}

struct Q10App {
    text: String,
    config: Config,
    config_path: PathBuf,
    autosave_path: PathBuf,
    last_autosave: Instant,
    last_len: usize,
    _audio_stream: Option<OutputStream>,
    audio_handle: Option<OutputStreamHandle>,
    show_help: bool,
}

impl Q10App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let dirs = directories::ProjectDirs::from("dev", "q10rs", "q10_rs")
            .expect("no home dir");
        let cfg_dir = dirs.config_dir().to_path_buf();
        let _ = fs::create_dir_all(&cfg_dir);
        let config_path = cfg_dir.join("config.json");
        let autosave_path = cfg_dir.join("autosave.txt");

        let config: Config = fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let text = fs::read_to_string(&autosave_path).unwrap_or_default();

        // Dark theme
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let (stream, handle) = match OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(_) => (None, None),
        };

        Self {
            last_len: text.len(),
            text,
            config,
            config_path,
            autosave_path,
            last_autosave: Instant::now(),
            _audio_stream: stream,
            audio_handle: handle,
            show_help: false,
        }
    }

    fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }

    fn play_click(&self) {
        if !self.config.sounds {
            return;
        }
        if let Some(h) = &self.audio_handle {
            if let Ok(dec) = Decoder::new(Cursor::new(CLICK_WAV)) {
                let _ = h.play_raw(dec.convert_samples().take_duration(Duration::from_millis(60)));
            }
        }
    }

    fn save_config(&self) {
        if let Ok(s) = serde_json::to_string_pretty(&self.config) {
            let _ = fs::write(&self.config_path, s);
        }
    }

    fn autosave(&mut self) {
        let _ = fs::write(&self.autosave_path, &self.text);
        self.last_autosave = Instant::now();
    }
}

impl eframe::App for Q10App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Hotkeys
        ctx.input(|i| {
            if i.key_pressed(Key::F1) {
                self.show_help = !self.show_help;
            }
            if i.key_pressed(Key::F2) {
                self.config.sounds = !self.config.sounds;
                self.save_config();
            }
            if i.modifiers.ctrl && i.key_pressed(Key::S) {
                self.autosave();
            }
            if i.modifiers.ctrl && i.key_pressed(Key::Plus) {
                self.config.font_size = (self.config.font_size + 1.0).min(60.0);
            }
            if i.modifiers.ctrl && i.key_pressed(Key::Minus) {
                self.config.font_size = (self.config.font_size - 1.0).max(10.0);
            }
        });

        // Background — paper-like dark
        let bg = Color32::from_rgb(20, 20, 22);
        let fg = Color32::from_rgb(220, 220, 200);

        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::none().fill(Color32::from_rgb(10, 10, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let words = self.word_count();
                    let target = self.config.target_words.max(1);
                    let pct = (words as f32 / target as f32 * 100.0).min(999.0);
                    ui.label(
                        RichText::new(format!(
                            "  {} / {} words  ({:.0}%)   |   {} chars   |   F1 help  F2 sound:{}  Ctrl+S save",
                            words,
                            target,
                            pct,
                            self.text.chars().count(),
                            if self.config.sounds { "on" } else { "off" }
                        ))
                        .color(Color32::from_gray(140))
                        .font(FontId::new(13.0, FontFamily::Monospace)),
                    );
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(bg).inner_margin(egui::Margin::symmetric(120.0, 60.0)))
            .show(ctx, |ui| {
                let editor = TextEdit::multiline(&mut self.text)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(40)
                    .font(FontId::new(self.config.font_size, FontFamily::Monospace))
                    .text_color(fg);
                let resp = ui.add_sized(ui.available_size(), editor);

                // Click sound on growth
                if self.text.len() > self.last_len {
                    self.play_click();
                }
                self.last_len = self.text.len();

                resp.request_focus();
            });

        if self.show_help {
            egui::Window::new("Q10-rs help")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("F1   Toggle this help");
                    ui.label("F2   Toggle typewriter sound");
                    ui.label("F11  Fullscreen (window manager)");
                    ui.label("Ctrl+S       Save now");
                    ui.label("Ctrl + / -   Font size");
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Target words:");
                        let mut t = self.config.target_words as i32;
                        if ui.add(egui::DragValue::new(&mut t).clamp_range(1..=100_000)).changed() {
                            self.config.target_words = t.max(1) as usize;
                            self.save_config();
                        }
                    });
                });
        }

        // Autosave every 5s if changed
        if self.last_autosave.elapsed() > Duration::from_secs(5) {
            self.autosave();
        }

        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.autosave();
        self.save_config();
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Q10-rs")
            .with_fullscreen(true),
        ..Default::default()
    };
    eframe::run_native("Q10-rs", opts, Box::new(|cc| Box::new(Q10App::new(cc))))
}