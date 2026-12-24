// Marauders PvE options surface — egui window (Rust GUI port lane, theory c: the
// external surface that needs no compositor cooperation). The page mirrors
// third-party/gbe_overlay_page/marauders_options.cpp one-for-one and writes the
// SAME contract files the mod's Lua reads (see lib.rs). The root comes from the
// launcher's own config/game_path.txt bridge — never hardcoded.

use std::path::{Path, PathBuf};

use eframe::egui;
use pve_gui::{OptionsPage, GATE_TIMES, RAID_LENGTHS};

struct OptionsApp {
    root: Option<PathBuf>,
    loaded: bool,
    length: usize,
    gate: usize,
    female: i32,
    skip: bool,
    presets: Vec<String>,
    preset: usize,
    status: String,
}

impl OptionsApp {
    fn load_into(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Some(root) = &self.root {
            let page = OptionsPage::new(root.clone());
            self.length = page.raid_length_index();
            self.gate = page.gate_time_index();
            self.female = page.female_share();
            self.skip = page.skip_intro();
            self.presets = page.preset_names();
        }
    }
}

impl eframe::App for OptionsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.load_into();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Marauders PvE Options");
            let root = match &self.root {
                Some(r) => {
                    ui.colored_label(egui::Color32::GRAY, r.display().to_string());
                    r.clone()
                }
                None => {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 153, 0),
                        "No game folder set — put the game path in config/game_path.txt",
                    );
                    return;
                }
            };
            // A local page built from the cloned root: the view never borrows
            // self while writing contract files.
            let page = OptionsPage::new(root);
            ui.separator();

            let mut status: Option<String> = None;

            egui::CollapsingHeader::new("Raid conditions")
                .default_open(true)
                .show(ui, |ui| {
                    ui.strong("Raid length");
                    let mut len_pick = false;
                    egui::ComboBox::from_id_source("raid_length")
                        .selected_text(RAID_LENGTHS[self.length])
                        .show_ui(ui, |ui| {
                            for (i, l) in RAID_LENGTHS.iter().enumerate() {
                                if ui.selectable_value(&mut self.length, i, *l).clicked() {
                                    len_pick = true;
                                }
                            }
                        });
                    if len_pick {
                        status = Some(match page.set_raid_length_index(self.length) {
                            Ok(()) => "raid length written".to_string(),
                            Err(e) => format!("raid length write failed: {e}"),
                        });
                    }

                    ui.add_space(8.0);
                    ui.strong("Gate time");
                    let mut gate_pick = false;
                    egui::ComboBox::from_id_source("gate_time")
                        .selected_text(GATE_TIMES[self.gate])
                        .show_ui(ui, |ui| {
                            for (i, g) in GATE_TIMES.iter().enumerate() {
                                if ui.selectable_value(&mut self.gate, i, *g).clicked() {
                                    gate_pick = true;
                                }
                            }
                        });
                    if gate_pick {
                        status = Some(match page.set_gate_time_index(self.gate) {
                            Ok(()) => "gate time written".to_string(),
                            Err(e) => format!("gate time write failed: {e}"),
                        });
                    }

                    ui.add_space(8.0);
                    ui.strong("Female share");
                    if ui
                        .add(egui::Slider::new(&mut self.female, 0..=100).suffix("%"))
                        .changed()
                    {
                        status = Some(match page.set_female_share(self.female) {
                            Ok(()) => "female share written".to_string(),
                            Err(e) => format!("female share write failed: {e}"),
                        });
                    }

                    ui.add_space(8.0);
                    if ui.checkbox(&mut self.skip, "Skip the intro splash").changed() {
                        status = Some(match page.set_skip_intro(self.skip) {
                            Ok(()) => {
                                if self.skip {
                                    "intro skip armed"
                                } else {
                                    "intro skip removed"
                                }
                                .to_string()
                            }
                            Err(e) => format!("skip-intro write failed: {e}"),
                        });
                    }

                    if ui.button("Arm auto-raid (one-shot)").clicked() {
                        status = Some(match page.arm_auto_raid() {
                            Ok(()) => {
                                "auto-raid armed (fires once at the splash)".to_string()
                            }
                            Err(e) => format!("auto-raid arm failed: {e}"),
                        });
                    }
                    ui.colored_label(
                        egui::Color32::GRAY,
                        "Takes effect next raid; auto-raid fires once, then the flag is consumed.",
                    );
                });

            egui::CollapsingHeader::new("AI tuning presets")
                .default_open(true)
                .show(ui, |ui| {
                    if self.presets.is_empty() {
                        ui.colored_label(
                            egui::Color32::GRAY,
                            "No presets in config/settings_schema.json yet.",
                        );
                        return;
                    }
                    if self.preset >= self.presets.len() {
                        self.preset = 0;
                    }
                    egui::ComboBox::from_id_source("preset")
                        .selected_text(self.presets[self.preset].clone())
                        .show_ui(ui, |ui| {
                            for (i, n) in self.presets.iter().enumerate() {
                                ui.selectable_value(&mut self.preset, i, n.clone());
                            }
                        });
                    let mut apply: Option<String> = None;
                    ui.horizontal(|ui| {
                        if ui.button("Apply preset").clicked() {
                            apply = Some(self.presets[self.preset].clone());
                        }
                    });
                    if let Some(name) = apply {
                        status = Some(match page.apply_preset(&name) {
                            Ok(()) => format!("preset '{name}' applied"),
                            Err(e) => format!("preset apply failed: {e}"),
                        });
                    }
                    ui.colored_label(
                        egui::Color32::GRAY,
                        "Writes config/ai_tuning.txt (id=value); only changed ids differ.",
                    );
                });

            if let Some(msg) = status {
                self.status = msg;
            }
            if !self.status.is_empty() {
                ui.separator();
                ui.colored_label(egui::Color32::from_rgb(120, 220, 120), &self.status);
            }
        });
    }
}

fn game_root() -> Option<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)?
        .to_path_buf();
    std::fs::read_to_string(repo.join("config/game_path.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn main() -> eframe::Result<()> {
    let root = game_root();
    eframe::run_native(
        "Marauders PvE Options",
        eframe::NativeOptions::default(),
        Box::new(move |_cc| {
            Box::new(OptionsApp {
                root: root.clone(),
                loaded: false,
                length: 0,
                gate: 0,
                female: 35,
                skip: false,
                presets: Vec::new(),
                preset: 0,
                status: String::new(),
            })
        }),
    )
}