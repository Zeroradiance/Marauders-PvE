// Marauders PvE launcher — OUR launcher window, Rust only.
//
// Structure follows the real Fika app (references/fika/Fika-Server-CSharp/
// frontend/src: collapsible SideNav + card pages), the content follows the
// old PvE launcher's contracts (launcher/launcher.pyw + settings.py): the
// server section writes config/settings.json and starts/stops
// target/release/nakama-server exactly like the old SERVER dialog did.
// Colors are the old PvE launcher's own palette (orange #FF8A24 on ink).

use std::collections::BTreeMap;
use std::net::TcpStream;
use std::path::{Path, PathBuf};

use eframe::egui;
use pve_gui::{OptionsPage, GATE_TIMES, RAID_LENGTHS, Preset, Tab};
use serde_json::{json, Value};

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    Server,
    Saves,
    Settings,
    About,
}

const NAV: [(Page, &str); 5] = [
    (Page::Home, "Home"),
    (Page::Server, "Server"),
    (Page::Saves, "Saves"),
    (Page::Settings, "Settings"),
    (Page::About, "About"),
];

struct OptionsApp {
    root: PathBuf,
    loaded: bool,
    page: Page,
    // Settings page state (raid conditions + schema-driven rows + presets).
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
    // Server page state.
    backend: String,
    p_socket: String,
    p_console: String,
    p_punch: String,
    auth_remote: bool,
    status: String,
}

impl OptionsApp {
    fn load_into(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let page = OptionsPage::new(self.root.clone());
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
        // Server settings come from the same store the old launcher used.
        let st = read_settings(&self.root);
        self.backend = st["backend"].as_str().unwrap_or("").to_string();
        self.p_socket = port_str(&st, "socket", 7350);
        self.p_console = port_str(&st, "console", 7351);
        self.p_punch = port_str(&st, "punch", 7352);
        self.auth_remote = std::fs::read_to_string(self.root.join("config/save_authority.txt"))
            .map(|t| t.trim() == "remote")
            .unwrap_or(false);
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

        // ---- side nav (Fika's SideNav shape, our colors) ----
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(200.0)
            .show(ctx, |ui| {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.colored_label(ORANGE, "●");
                    ui.add(
                        egui::Label::new(egui::RichText::new("Marauders PvE").size(17.0).color(TEXT)),
                    );
                });
                ui.colored_label(MUTED, "our launcher");
                ui.add_space(14.0);
                for (i, (p, label)) in NAV.iter().enumerate() {
                    let active = self.page == *p;
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(172.0, 32.0), egui::Sense::click());
                    let bg = if active {
                        egui::Color32::from_rgba_unmultiplied(0xff, 0x8a, 0x24, 26)
                    } else if resp.hovered() {
                        egui::Color32::from_rgb(0x1b, 0x20, 0x27)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    if bg != egui::Color32::TRANSPARENT {
                        ui.painter().rect(rect, 6.0, bg, egui::Stroke::NONE);
                    }
                    let fg = if active { ORANGE } else { MUTED };
                    nav_icon(
                        ui.painter(),
                        egui::pos2(rect.left() + 17.0, rect.center().y),
                        13.0,
                        i as u8,
                        fg,
                    );
                    let label_rect = egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 32.0, rect.top()),
                        egui::pos2(rect.right(), rect.bottom()),
                    );
                    ui.put(label_rect, |ui: &mut egui::Ui| {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.colored_label(fg, egui::RichText::new(*label).size(14.0));
                        })
                        .response
                    });
                    if resp.clicked() {
                        self.page = *p;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.colored_label(MUTED, format!("build {}", read_version(&self.root)));
                });
            });

        // ---- main area: the selected card page ----
        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Home => page_home(self, ui),
            Page::Server => page_server(self, ui),
            Page::Saves => page_saves(self, ui),
            Page::Settings => page_settings(self, ui),
            Page::About => page_about(self, ui),
        });
    }
}

// ---------------------------------------------------------------- pages

fn page_home(app: &mut OptionsApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style())
        .fill(PANEL)
        .stroke(egui::Stroke::new(1.0_f32, LINE))
        .rounding(10.0)
        .inner_margin(egui::Margin::same(16.0))
        .shadow(card_shadow())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.colored_label(
                        TEXT,
                        egui::RichText::new("Marauders PvE").size(24.0),
                    );
                    ui.colored_label(
                        MUTED,
                        "our launcher — the raid on PLAY, everything else on the left",
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let play = ui.add_sized(
                        [200.0, 52.0],
                        egui::Button::new(egui::RichText::new("PLAY").size(21.0).color(INK))
                            .fill(ORANGE)
                            .rounding(8.0),
                    );
                    if play.clicked() {
                        app.status = match launch_game(&app.root) {
                            Ok(()) => {
                                "launcher started — stand-in backend, your save, then the game"
                                    .to_string()
                            }
                            Err(e) => format!("launch failed: {e}"),
                        };
                    }
                });
            });
        });
    ui.add_space(10.0);
    card(ui, "Status", |ui| {
        let game = proc_alive("RaidGame-Win64-Shipping");
        let server = server_pid(&app.root).map(server_pid_alive).unwrap_or(false);
        ui.horizontal(|ui| {
            pill(
                ui,
                if game { "Game running" } else { "Game not running" },
                if game { GOOD } else { MUTED },
            );
            pill(
                ui,
                if server { "Server running on this PC" } else { "No server on this PC" },
                if server { GOOD } else { MUTED },
            );
            pill(ui, &format!("Backend: {}", backend_label(app)), MUTED);
        });
        if !app.status.is_empty() {
            ui.add_space(6.0);
            ui.colored_label(GOOD, &app.status);
        }
    });
    card(ui, "What this window is", |ui| {
        ui.colored_label(
            TEXT,
            "PLAY starts the game the way the old launcher did: your save, the stand-in \
             backend if you run one, and the modded game folder. Every setting lives \
             here — the same files the game and the mod read.",
        );
        ui.colored_label(
            MUTED,
            "In-raid you'll use SHIFT+TAB (the overlay); this window is the control panel.",
        );
    });
}

fn page_server(app: &mut OptionsApp, ui: &mut egui::Ui) {
    card(ui, "Server", |ui| {
        ui.colored_label(
            MUTED,
            "Where the game connects when it plays offline: the backend it talks \
             accounts, stash and raids to. The game reads this when it starts, on \
             Windows and Linux alike.",
        );
        ui.add_space(6.0);
        ui.strong("Backend address (host:port)");
        ui.add(egui::TextEdit::singleline(&mut app.backend).hint_text("127.0.0.1:7350"));
        ui.colored_label(
            MUTED,
            "Empty, or 127.0.0.1:7350, is this PC's own backend. A friend hosting on a \
             LAN or a domain puts that address here — their game points at their \
             server, yours at yours.",
        );
        ui.add_space(4.0);
        if ui
            .checkbox(&mut app.auth_remote, "Saves live on that server (dedicated mode)")
            .on_hover_text("PLAY pulls the save from the server's saves API and closing the game uploads it back.")
            .changed()
        {
            let _ = std::fs::write(
                app.root.join("config/save_authority.txt"),
                if app.auth_remote { "remote\n" } else { "local\n" },
            );
        }
        ui.separator();
        ui.strong("Ports the backend listens on when it runs on this PC");
        port_row(ui, "Server port (the game connects to this one)", &mut app.p_socket);
        port_row(ui, "Admin console port (the web admin page)", &mut app.p_console);
        port_row(ui, "NAT-punch port (co-op through routers)", &mut app.p_punch);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Save server setting").clicked() {
                app.status = save_server_settings(app);
            }
            if ui.button("START SERVER").clicked() {
                app.status = start_server(app);
            }
            if ui.button("STOP SERVER").clicked() {
                app.status = stop_server(app);
            }
        });
        ui.separator();
        let pid = server_pid(&app.root).filter(|p| server_pid_alive(*p));
        ui.colored_label(
            if pid.is_some() { GOOD } else { MUTED },
            match pid {
                Some(pid) => format!("Server running (pid {pid})."),
                None => "No server running on this PC.".to_string(),
            },
        );
        if !app.status.is_empty() {
            ui.colored_label(GOOD, &app.status);
        }
    });
}

fn page_saves(app: &mut OptionsApp, ui: &mut egui::Ui) {
    card(ui, "Saves", |ui| {
        ui.colored_label(
            MUTED,
            "Your offline saves live in backend/saves. Pick the one PLAY uses; the \
             game boots into it.",
        );
        ui.add_space(6.0);
        let dir = app.root.join("backend/saves");
        let active = std::fs::read_to_string(app.root.join("backend/active_save.txt"))
            .map(|t| t.trim().to_string())
            .unwrap_or_default();
        let mut entries: Vec<String> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect(),
            Err(_) => Vec::new(),
        };
        entries.sort();
        if entries.is_empty() {
            ui.colored_label(MUTED, "No saves yet — play once and the first save lands here.");
        }
        for sid in entries {
            ui.horizontal(|ui| {
                let mark = if sid == active { "●" } else { "○" };
                ui.colored_label(if sid == active { ORANGE } else { MUTED }, mark);
                ui.colored_label(TEXT, &sid);
                if sid == active {
                    ui.colored_label(MUTED, "(active)");
                } else if ui.button("Use").clicked() {
                    let _ = std::fs::write(
                        app.root.join("backend/active_save.txt"),
                        format!("{sid}\n"),
                    );
                    app.status = format!("'{sid}' is the save PLAY uses next");
                }
            });
        }
        if !app.status.is_empty() {
            ui.separator();
            ui.colored_label(GOOD, &app.status);
        }
    });
}

fn page_settings(app: &mut OptionsApp, ui: &mut egui::Ui) {
    let page = OptionsPage::new(app.root.clone());
    let mut status: Option<String> = None;

    egui::CollapsingHeader::new("Raid conditions")
        .default_open(true)
        .show(ui, |ui| {
            ui.strong("Raid length");
            let mut len_pick = false;
            egui::ComboBox::from_id_source("raid_length")
                .selected_text(RAID_LENGTHS[app.length])
                .show_ui(ui, |ui| {
                    for (i, l) in RAID_LENGTHS.iter().enumerate() {
                        if ui.selectable_value(&mut app.length, i, *l).clicked() {
                            len_pick = true;
                        }
                    }
                });
            if len_pick {
                status = Some(match page.set_raid_length_index(app.length) {
                    Ok(()) => "raid length written".to_string(),
                    Err(e) => format!("raid length write failed: {e}"),
                });
            }
            ui.add_space(8.0);
            ui.strong("Gate time");
            let mut gate_pick = false;
            egui::ComboBox::from_id_source("gate_time")
                .selected_text(GATE_TIMES[app.gate])
                .show_ui(ui, |ui| {
                    for (i, g) in GATE_TIMES.iter().enumerate() {
                        if ui.selectable_value(&mut app.gate, i, *g).clicked() {
                            gate_pick = true;
                        }
                    }
                });
            if gate_pick {
                status = Some(match page.set_gate_time_index(app.gate) {
                    Ok(()) => "gate time written".to_string(),
                    Err(e) => format!("gate time write failed: {e}"),
                });
            }
            ui.add_space(8.0);
            ui.strong("Female share");
            if ui
                .add(egui::Slider::new(&mut app.female, 0..=100).suffix("%"))
                .changed()
            {
                status = Some(match page.set_female_share(app.female) {
                    Ok(()) => "female share written".to_string(),
                    Err(e) => format!("female share write failed: {e}"),
                });
            }
            ui.add_space(8.0);
            if ui.checkbox(&mut app.skip, "Skip the intro splash").changed() {
                status = Some(match page.set_skip_intro(app.skip) {
                    Ok(()) => {
                        if app.skip {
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
                    Ok(()) => "auto-raid armed (fires once at the splash)".to_string(),
                    Err(e) => format!("auto-raid arm failed: {e}"),
                });
            }
            ui.colored_label(
                MUTED,
                "Takes effect next raid; auto-raid fires once, then the flag is consumed.",
            );
        });

    egui::CollapsingHeader::new("PvE settings — the lobby's F10 menu, same files")
        .default_open(true)
        .show(ui, |ui| {
            if app.tabs.is_empty() {
                ui.colored_label(
                    MUTED,
                    "No settings schema yet — it appears after the game has run once with the mod.",
                );
                return;
            }
            if app.tab >= app.tabs.len() {
                app.tab = 0;
            }
            egui::ComboBox::from_id_source("pve_tab")
                .selected_text(app.tabs[app.tab].name.clone())
                .show_ui(ui, |ui| {
                    for (i, t) in app.tabs.iter().enumerate() {
                        ui.selectable_value(&mut app.tab, i, t.name.clone());
                    }
                });
            let rows = app.tabs[app.tab].rows.clone();
            let base: usize = app.tabs[..app.tab].iter().map(|t| t.rows.len()).sum();
            for (i, row) in rows.iter().enumerate() {
                let idx = base + i;
                let mut slider =
                    egui::Slider::new(&mut app.cur[idx], row.min..=row.max).text(&row.label);
                if row.step > 0.0 {
                    slider = slider.step_by(row.step);
                }
                let resp = ui.add(slider).on_hover_text(if row.help.is_empty() {
                    row.id.clone()
                } else {
                    row.help.clone()
                });
                if (app.cur[idx] - row.default).abs() > 1e-9 {
                    ui.colored_label(ORANGE, "changed");
                }
                if resp.changed() {
                    let v = app.cur[idx];
                    status = Some(match page.set_value(&row.id, v) {
                        Ok(()) => format!("{} written", row.label),
                        Err(e) => format!("write failed: {e}"),
                    });
                }
            }

            let mut map: BTreeMap<String, f64> = BTreeMap::new();
            let mut idx = 0;
            for t in &app.tabs {
                for r in &t.rows {
                    map.insert(r.id.clone(), app.cur[idx]);
                    idx += 1;
                }
            }
            ui.separator();
            ui.strong("Your presets");
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut app.preset_name);
                if ui.button("Save preset").clicked() {
                    status = Some(match page.save_user_preset(&app.preset_name, &map) {
                        Ok(()) => "preset saved".to_string(),
                        Err(e) => format!("preset save failed: {e}"),
                    });
                    app.ups = page.user_presets();
                }
            });
            if !app.ups.is_empty() {
                if app.up >= app.ups.len() {
                    app.up = 0;
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_source("user_preset")
                        .selected_text(app.ups[app.up].name.clone())
                        .show_ui(ui, |ui| {
                            for (i, p) in app.ups.iter().enumerate() {
                                ui.selectable_value(&mut app.up, i, p.name.clone());
                            }
                        });
                    if ui.button("Load preset").clicked() {
                        let name = app.ups[app.up].name.clone();
                        let mut failed = None;
                        for (k, v) in app.ups[app.up].values.clone() {
                            if let Err(e) = page.set_value(&k, v) {
                                failed = Some(e);
                                break;
                            }
                        }
                        let values = page.values();
                        let mut idx = 0;
                        for t in &app.tabs {
                            for r in &t.rows {
                                app.cur[idx] = values.get(&r.id).copied().unwrap_or(r.default);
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
                MUTED,
                format!(
                    "{} settings changed from the game's defaults; saved next raid",
                    page.changed_count(&map)
                ),
            );
        });

    egui::CollapsingHeader::new("AI tuning presets")
        .default_open(false)
        .show(ui, |ui| {
            if app.presets.is_empty() {
                ui.colored_label(MUTED, "No presets in config/settings_schema.json yet.");
                return;
            }
            if app.preset >= app.presets.len() {
                app.preset = 0;
            }
            egui::ComboBox::from_id_source("preset")
                .selected_text(app.presets[app.preset].clone())
                .show_ui(ui, |ui| {
                    for (i, n) in app.presets.iter().enumerate() {
                        ui.selectable_value(&mut app.preset, i, n.clone());
                    }
                });
            let mut apply: Option<String> = None;
            ui.horizontal(|ui| {
                if ui.button("Apply preset").clicked() {
                    apply = Some(app.presets[app.preset].clone());
                }
            });
            if let Some(name) = apply {
                status = Some(match page.apply_preset(&name) {
                    Ok(()) => format!("preset '{name}' applied"),
                    Err(e) => format!("preset apply failed: {e}"),
                });
            }
            ui.colored_label(
                MUTED,
                "Writes config/ai_tuning.txt (id=value); only changed ids differ.",
            );
        });

    if let Some(msg) = status {
        app.status = msg;
    }
    if !app.status.is_empty() {
        ui.separator();
        ui.colored_label(GOOD, &app.status);
    }
}

fn page_about(app: &mut OptionsApp, ui: &mut egui::Ui) {
    card(ui, "About", |ui| {
        ui.heading("Marauders PvE Launcher");
        ui.colored_label(MUTED, format!("build {}", read_version(&app.root)));
        ui.colored_label(
            TEXT,
            "A self-hosted, offline-capable PvE build of Marauders: our launcher, \
             our Rust backend, bots and raids on your own machine. The settings you \
             change here are the same files the game and its mod read — nothing is \
             hidden behind us.",
        );
        ui.colored_label(
            MUTED,
            "Source: github.com/Zeroradiance/Marauders-PvE (rust-backend branch)",
        );
        ui.colored_label(
            MUTED,
            "Design reference: the Fika launcher's structure (side nav + card pages), \
             colors from the original PvE launcher.",
        );
    });
}

// ---------------------------------------------------------------- helpers

const ORANGE: egui::Color32 = egui::Color32::from_rgb(0xff, 0x8a, 0x24);
const INK: egui::Color32 = egui::Color32::from_rgb(0x0b, 0x0d, 0x10);
const TEXT: egui::Color32 = egui::Color32::from_rgb(0xf5, 0xf5, 0xf5);
const MUTED: egui::Color32 = egui::Color32::from_rgb(0x8e, 0x97, 0xa3);
const GOOD: egui::Color32 = egui::Color32::from_rgb(0x7d, 0xd8, 0x8a);
const LINE: egui::Color32 = egui::Color32::from_rgb(0x2b, 0x31, 0x3a);
const PANEL: egui::Color32 = egui::Color32::from_rgb(0x12, 0x15, 0x1a);

// The old PvE launcher's palette, Fika-grade finish.
fn launcher_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.window_fill = INK;
    v.panel_fill = PANEL;
    v.extreme_bg_color = INK;
    v.faint_bg_color = egui::Color32::from_rgb(0x1b, 0x20, 0x27);
    v.hyperlink_color = ORANGE;
    v.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(0xff, 0x8a, 0x24, 90);
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.widgets.noninteractive.bg_stroke.color = LINE;
    v.widgets.inactive.bg_fill = egui::Color32::from_rgb(0x1b, 0x20, 0x27);
    v.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(0x1b, 0x20, 0x27);
    v.widgets.inactive.fg_stroke.color = TEXT;
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(0x22, 0x28, 0x31);
    v.widgets.active.bg_fill = LINE;
    v
}

fn card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(PANEL)
        .stroke(egui::Stroke::new(1.0_f32, LINE))
        .inner_margin(egui::Margin::same(14.0))
        .rounding(8.0)
        .shadow(card_shadow())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(3.0, 14.0), egui::Sense::hover());
                ui.painter().rect(rect, 1.5, ORANGE, egui::Stroke::NONE);
                ui.add_space(7.0);
                ui.colored_label(TEXT, egui::RichText::new(title).size(16.0));
            });
            ui.add_space(8.0);
            body(ui);
        });
}

fn card_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: egui::vec2(0.0, 3.0),
        blur: 10.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(90),
    }
}

fn pill(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    let bg = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24);
    egui::Frame::none()
        .fill(bg)
        .rounding(6.0)
        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.colored_label(color, egui::RichText::new(text).size(13.0));
        });
}

fn nav_icon(painter: &egui::Painter, c: egui::Pos2, s: f32, kind: u8, color: egui::Color32) {
    let st = egui::Stroke::new(1.5_f32, color);
    match kind {
        0 => {
            // home: roof + body
            let r = s * 0.55;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x, c.y - r),
                    egui::pos2(c.x - r, c.y - r * 0.05),
                    egui::pos2(c.x + r, c.y - r * 0.05),
                ],
                color,
                egui::Stroke::NONE,
            ));
            painter.rect(
                egui::Rect::from_center_size(
                    egui::pos2(c.x, c.y + r * 0.42),
                    egui::vec2(r * 1.5, r * 1.05),
                ),
                1.0,
                egui::Color32::TRANSPARENT,
                st,
            );
        }
        1 => {
            // server: three racks with status dots
            for i in 0..3 {
                let y = c.y - s * 0.6 + i as f32 * s * 0.6;
                painter.rect(
                    egui::Rect::from_center_size(
                        egui::pos2(c.x, y),
                        egui::vec2(s * 1.35, s * 0.4),
                    ),
                    1.5,
                    egui::Color32::TRANSPARENT,
                    st,
                );
                painter.circle(egui::pos2(c.x + s * 0.4, y), 1.1, color, egui::Stroke::NONE);
            }
        }
        2 => {
            // saves: folder
            let w = s * 1.4;
            let h = s * 1.05;
            painter.add(egui::Shape::line_segment(
                [
                    egui::pos2(c.x - w * 0.5, c.y - h * 0.5),
                    egui::pos2(c.x - w * 0.1, c.y - h * 0.5),
                ],
                st,
            ));
            painter.rect(
                egui::Rect::from_center_size(
                    egui::pos2(c.x, c.y + h * 0.08),
                    egui::vec2(w, h * 0.8),
                ),
                1.5,
                egui::Color32::TRANSPARENT,
                st,
            );
        }
        3 => {
            // settings: gear (ring + spokes)
            painter.circle(egui::pos2(c.x, c.y), s * 0.42, egui::Color32::TRANSPARENT, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                let (sn, ca) = a.sin_cos();
                painter.add(egui::Shape::line_segment(
                    [
                        egui::pos2(c.x + ca * s * 0.55, c.y + sn * s * 0.55),
                        egui::pos2(c.x + ca * s * 0.8, c.y + sn * s * 0.8),
                    ],
                    st,
                ));
            }
        }
        _ => {
            // about: circled i
            painter.circle(egui::pos2(c.x, c.y), s * 0.62, egui::Color32::TRANSPARENT, st);
            painter.circle(egui::pos2(c.x, c.y - s * 0.3), 1.2, color, egui::Stroke::NONE);
            painter.add(egui::Shape::line_segment(
                [
                    egui::pos2(c.x, c.y - s * 0.05),
                    egui::pos2(c.x, c.y + s * 0.35),
                ],
                st,
            ));
        }
    }
}

fn port_row(ui: &mut egui::Ui, label: &str, field: &mut String) {
    ui.colored_label(MUTED, label);
    ui.add(egui::TextEdit::singleline(field).desired_width(120.0));
}

fn port_str(st: &Value, key: &str, default: u16) -> String {
    match &st["ports"][key] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => default.to_string(),
    }
}

fn read_settings(root: &Path) -> Value {
    std::fs::read_to_string(root.join("config/settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}))
}

fn read_version(root: &Path) -> String {
    std::fs::read_to_string(root.join("version.txt"))
        .map(|t| t.trim().to_string())
        .unwrap_or_else(|_| "dev".into())
}

fn proc_alive(name: &str) -> bool {
    std::process::Command::new("pgrep")
        .args(["-f", name])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn server_pid(root: &Path) -> Option<u32> {
    std::fs::read_to_string(root.join("backend/server.pid"))
        .ok()
        .and_then(|t| t.trim().parse().ok())
}

fn server_pid_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn backend_label(app: &OptionsApp) -> String {
    if app.backend.is_empty() {
        format!("127.0.0.1:{} (this PC)", app.p_socket)
    } else {
        app.backend.clone()
    }
}

fn save_server_settings(app: &mut OptionsApp) -> String {
    let ok = |s: &String| s.parse::<u16>().map(|p| p >= 1).unwrap_or(false);
    if !(ok(&app.p_socket) && ok(&app.p_console) && ok(&app.p_punch)) {
        return "Ports must be whole numbers between 1 and 65535.".to_string();
    }
    let backend = if app.backend.trim().is_empty() {
        format!("127.0.0.1:{}", app.p_socket)
    } else {
        app.backend.trim().to_string()
    };
    let mut st = read_settings(&app.root);
    st["backend"] = json!(backend);
    st["ports"] = json!({
        "socket": app.p_socket.parse::<u16>().unwrap_or(7350),
        "console": app.p_console.parse::<u16>().unwrap_or(7351),
        "punch": app.p_punch.parse::<u16>().unwrap_or(7352),
    });
    match serde_json::to_string_pretty(&st) {
        Ok(text) => {
            let _ = std::fs::create_dir_all(app.root.join("config"));
            match std::fs::write(app.root.join("config/settings.json"), format!("{text}\n")) {
                Ok(()) => "Saved: the game reads the address next start; START SERVER reads the ports.".to_string(),
                Err(e) => format!("Couldn't save the server setting: {e}"),
            }
        }
        Err(e) => format!("Couldn't save: {e}"),
    }
}

fn start_server(app: &mut OptionsApp) -> String {
    if let Some(pid) = server_pid(&app.root).filter(|p| server_pid_alive(*p)) {
        return format!("A server is already running (pid {pid}).");
    }
    let socket: u16 = match app.p_socket.parse() {
        Ok(p) => p,
        Err(_) => return "Ports must be whole numbers between 1 and 65535.".into(),
    };
    let console: u16 = app.p_console.parse().unwrap_or(7351);
    let punch: u16 = app.p_punch.parse().unwrap_or(7352);
    let bin = app.root.join("target/release/nakama-server");
    if !bin.is_file() {
        return "No backend built here yet (target/release is missing it) — build it first.".into();
    }
    if TcpStream::connect(("127.0.0.1", socket)).is_ok() {
        return format!("Something is already listening on port {socket}.");
    }
    let mut cmd = std::process::Command::new(bin);
    cmd.current_dir(&app.root)
        .stdin(std::process::Stdio::null())
        .env_remove("LD_LIBRARY_PATH")
        .env("MARAUDERS_SOCKET_PORT", socket.to_string())
        .env("MARAUDERS_CONSOLE_PORT", console.to_string())
        .env("MARAUDERS_PUNCH_PORT", punch.to_string())
        .env("MARAUDERS_SAVE_STATE", app.root.join("backend/state.json"));
    if app.auth_remote {
        cmd.env("MARAUDERS_SAVES_DIR", app.root.join("backend/saves"));
    }
    if let Some(sid) = read_settings(&app.root)["host_steam_id"].as_str() {
        cmd.env("MARAUDERS_HOST_STEAM_ID", sid);
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(app.root.join("backend/server.log"));
    match log {
        Ok(f) => {
            cmd.stdout(std::process::Stdio::from(f.try_clone().unwrap()))
                .stderr(std::process::Stdio::from(f));
        }
        Err(_) => {
            cmd.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
        }
    }
    match cmd.spawn() {
        Ok(child) => {
            let _ = std::fs::write(
                app.root.join("backend/server.pid"),
                format!("{}\n", child.id()),
            );
            format!("Server started on port {socket}; log: backend/server.log")
        }
        Err(e) => format!("Couldn't start the server: {e}"),
    }
}

fn stop_server(app: &mut OptionsApp) -> String {
    match server_pid(&app.root).filter(|p| server_pid_alive(*p)) {
        Some(pid) => {
            let _ = std::process::Command::new("kill")
                .args(["-15", &pid.to_string()])
                .status();
            let _ = std::fs::remove_file(app.root.join("backend/server.pid"));
            format!("Server stopped (was pid {pid}).")
        }
        None => "No server running.".to_string(),
    }
}

// PLAY hands off to the Rust launcher CLI (same flow the desktop icon gets).
// One game instance at a time — refuse if one is already up.
fn launch_game(root: &Path) -> std::io::Result<()> {
    if proc_alive("RaidGame-Win64-Shipping") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "the game is already running — one instance at a time",
        ));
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
    let _ = root;
    std::process::Command::new(bin)
        .arg("run")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}

fn main() -> eframe::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(|p| p.to_path_buf())
        .expect("repo root");
    eframe::run_native(
        "Marauders PvE Launcher",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1100.0, 740.0])
                .with_title("Marauders PvE Launcher"),
            ..Default::default()
        },
        Box::new(move |_cc| {
            Box::new(OptionsApp {
                root: root.clone(),
                loaded: false,
                page: Page::Home,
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
                backend: String::new(),
                p_socket: "7350".into(),
                p_console: "7351".into(),
                p_punch: "7352".into(),
                auth_remote: false,
                status: String::new(),
            })
        }),
    )
}