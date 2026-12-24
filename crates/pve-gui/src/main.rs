// Marauders PvE options surface — egui window (Rust GUI port lane, theory c: the
// external surface that needs no compositor cooperation). The page mirrors
// third-party/gbe_overlay_page/marauders_options.cpp one-for-one and writes the
// SAME contract files the mod's Lua reads (see lib.rs). The root comes from the
// launcher's own config/game_path.txt bridge — never hardcoded.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui;
use pve_gui::{OptionsPage, GATE_TIMES, RAID_LENGTHS, Preset, Tab};

struct OptionsApp {
    root: Option<PathBuf>,
    loaded: bool,
    length: usize,
    gate: usize,
    female: i32,
    skip: bool,
    presets: Vec<String>,
    preset: usize,
    tabs: Vec<Tab>,
    cur: Vec<f64>,
    tab: usize,
    preset_name: String,
    ups: Vec<Preset>,
    up: usize,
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
            self.tabs = page.tabs();
            let values = page.values();
            self.cur = self
                .tabs
                .iter()
                .flat_map(|t| &t.rows)
                .map(|r| values.get(&r.id).copied().unwrap_or(r.default))
                .collect();
            self.ups = page.user_presets();
        }
    }
}

impl eframe::App for OptionsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.load_into();
        ctx.set_visuals(launcher_visuals());
        let mut style = (*ctx.style()).clone();
        style.text_styles = [
            (egui::TextStyle::Heading, egui::FontId::proportional(22.0)),
            (egui::TextStyle::Body, egui::FontId::proportional(15.0)),
            (egui::TextStyle::Button, egui::FontId::proportional(15.0)),
            (egui::TextStyle::Small, egui::FontId::proportional(13.0)),
        ]
        .into();
        ctx.set_style(style);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Marauders PvE Launcher");
            ui.colored_label(
                egui::Color32::GRAY,
                "All the settings in one window — changes apply to the next raid.",
            );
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

            // The hero bar: title left, the one big primary action right — the
            // Fika shape, our colors.
            let orange = egui::Color32::from_rgb(0xff, 0x8a, 0x24);
            let ink = egui::Color32::from_rgb(0x0b, 0x0d, 0x10);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.heading("Marauders PvE");
                    ui.colored_label(
                        egui::Color32::from_rgb(0x8e, 0x97, 0xa3),
                        "our launcher — settings below, the raid on PLAY",
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let play = ui.add_sized(
                        [190.0, 48.0],
                        egui::Button::new(egui::RichText::new("PLAY").size(20.0).color(ink))
                            .fill(orange)
                            .rounding(6.0),
                    );
                    if play.clicked() {
                        status = Some(match launch_game() {
                            Ok(()) => "launcher started — stand-in backend, your save, then the game".to_string(),
                            Err(e) => format!("launch failed: {e}"),
                        });
                    }
                });
            });
            ui.add_space(6.0);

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

            egui::CollapsingHeader::new("PvE settings — the lobby's F10 menu, same files")
                .default_open(true)
                .show(ui, |ui| {
                    if self.tabs.is_empty() {
                        ui.colored_label(
                            egui::Color32::GRAY,
                            "No settings schema yet — it appears after the game has run once with the mod.",
                        );
                        return;
                    }
                    if self.tab >= self.tabs.len() {
                        self.tab = 0;
                    }
                    egui::ComboBox::from_id_source("pve_tab")
                        .selected_text(self.tabs[self.tab].name.clone())
                        .show_ui(ui, |ui| {
                            for (i, t) in self.tabs.iter().enumerate() {
                                ui.selectable_value(&mut self.tab, i, t.name.clone());
                            }
                        });
                    let rows = self.tabs[self.tab].rows.clone();
                    let base: usize = self.tabs[..self.tab].iter().map(|t| t.rows.len()).sum();
                    for (i, row) in rows.iter().enumerate() {
                        let idx = base + i;
                        let mut slider =
                            egui::Slider::new(&mut self.cur[idx], row.min..=row.max)
                                .text(&row.label);
                        if row.step > 0.0 {
                            slider = slider.step_by(row.step);
                        }
                        let resp = ui.add(slider).on_hover_text(if row.help.is_empty() {
                            row.id.clone()
                        } else {
                            row.help.clone()
                        });
                        if (self.cur[idx] - row.default).abs() > 1e-9 {
                            ui.colored_label(egui::Color32::from_rgb(255, 153, 0), "changed");
                        }
                        if resp.changed() {
                            let v = self.cur[idx];
                            status = Some(match page.set_value(&row.id, v) {
                                Ok(()) => format!("{} written", row.label),
                                Err(e) => format!("write failed: {e}"),
                            });
                        }
                    }

                    // Your own presets — config/ai_presets.txt, the F10 "Saved setups" file.
                    let mut map: BTreeMap<String, f64> = BTreeMap::new();
                    let mut idx = 0;
                    for t in &self.tabs {
                        for r in &t.rows {
                            map.insert(r.id.clone(), self.cur[idx]);
                            idx += 1;
                        }
                    }
                    ui.separator();
                    ui.strong("Your presets");
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut self.preset_name);
                        if ui.button("Save preset").clicked() {
                            status = Some(match page.save_user_preset(&self.preset_name, &map) {
                                Ok(()) => "preset saved".to_string(),
                                Err(e) => format!("preset save failed: {e}"),
                            });
                            self.ups = page.user_presets();
                        }
                    });
                    if !self.ups.is_empty() {
                        if self.up >= self.ups.len() {
                            self.up = 0;
                        }
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_source("user_preset")
                                .selected_text(self.ups[self.up].name.clone())
                                .show_ui(ui, |ui| {
                                    for (i, p) in self.ups.iter().enumerate() {
                                        ui.selectable_value(&mut self.up, i, p.name.clone());
                                    }
                                });
                            if ui.button("Load preset").clicked() {
                                let name = self.ups[self.up].name.clone();
                                let mut failed = None;
                                for (k, v) in self.ups[self.up].values.clone() {
                                    if let Err(e) = page.set_value(&k, v) {
                                        failed = Some(e);
                                        break;
                                    }
                                }
                                let values = page.values();
                                let mut idx = 0;
                                for t in &self.tabs {
                                    for r in &t.rows {
                                        self.cur[idx] =
                                            values.get(&r.id).copied().unwrap_or(r.default);
                                        idx += 1;
                                    }
                                }
                                status = Some(match failed {
                                    None => format!("preset '{name}' loaded"),
                                    Some(e) => format!("preset load failed: {e}"),
                                });
                            }
                        });
                    }
                    ui.colored_label(
                        egui::Color32::GRAY,
                        format!(
                            "{} settings changed from the game's defaults; saved next raid",
                            page.changed_count(&map)
                        ),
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

// The launcher look: the old PvE launcher's own palette (orange #FF8A24 on ink
// #0B0D10) with the Fika-grade finish — thin rules, calm type, one big primary
// action. Colors straight from launcher/launcher.pyw's constants.
fn launcher_visuals() -> egui::Visuals {
    let c = |r: u8, g: u8, b: u8| egui::Color32::from_rgb(r, g, b);
    let orange = c(0xff, 0x8a, 0x24);
    let mut v = egui::Visuals::dark();
    v.window_fill = c(0x0b, 0x0d, 0x10); // INK
    v.panel_fill = c(0x12, 0x15, 0x1a); // PANEL
    v.extreme_bg_color = c(0x0b, 0x0d, 0x10);
    v.faint_bg_color = c(0x1b, 0x20, 0x27); // PANEL_HI
    v.hyperlink_color = orange;
    v.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(0xff, 0x8a, 0x24, 90);
    v.widgets.noninteractive.fg_stroke.color = c(0xf5, 0xf5, 0xf5); // TEXT
    v.widgets.noninteractive.bg_stroke.color = c(0x2b, 0x31, 0x3a); // LINE — thin rules
    v.widgets.inactive.bg_fill = c(0x1b, 0x20, 0x27); // slider tracks, checkboxes
    v.widgets.inactive.weak_bg_fill = c(0x1b, 0x20, 0x27); // buttons at rest
    v.widgets.hovered.bg_fill = c(0x22, 0x28, 0x31);
    v.widgets.active.bg_fill = c(0x2b, 0x31, 0x3a);
    v.widgets.inactive.fg_stroke.color = c(0xf5, 0xf5, 0xf5);
    let _ = orange; // used above via hyperlink/selection; kept named for the palette comment
    v
}

// PLAY hands off to the Rust launcher CLI (same flow the desktop icon used to
// get from the old Python window): stand-in backend, save pick, staging, game.
// One game instance at a time — refuse if one is already up.
fn launch_game() -> std::io::Result<()> {
    let running = std::process::Command::new("pgrep")
        .args(["-f", "RaidGame-Win64-Shipping"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if let Ok(s) = running {
        if s.success() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "the game is already running — one instance at a time",
            ));
        }
    }
    let bin = std::env::current_exe()?
        .parent()
        .map(|d| d.join("pve-launcher"))
        .filter(|p| p.is_file())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "pve-launcher binary not next to this window",
            )
        })?;
    std::process::Command::new(bin)
        .arg("run")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}

fn game_root() -> Option<PathBuf> {
    // The settings contract lives in the repo's config/ — the same root the
    // launcher's settings.py reads and writes (schema, ai_tuning.txt, presets,
    // raid-condition files). config/game_path.txt is the launch bridge, not the
    // settings root; the game folder has no config/ of its own.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(|p| p.to_path_buf())
}

fn main() -> eframe::Result<()> {
    let root = game_root();
    eframe::run_native(
        "Marauders PvE Launcher",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([820.0, 980.0])
                .with_title("Marauders PvE Launcher"),
            ..Default::default()
        },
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
                tabs: Vec::new(),
                cur: Vec::new(),
                tab: 0,
                preset_name: String::new(),
                ups: Vec::new(),
                up: 0,
                status: String::new(),
            })
        }),
    )
}