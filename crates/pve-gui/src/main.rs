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

mod account_page;

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    Account,
    Server,
    Saves,
    Coop,
    Linux,
    Settings,
    Dev,
    About,
}

const NAV: [(Page, &str); 9] = [
    (Page::Home, "Home"),
    (Page::Account, "Account"),
    (Page::Server, "Server"),
    (Page::Saves, "Saves"),
    (Page::Coop, "Co-op"),
    (Page::Linux, "Linux"),
    (Page::Settings, "Settings"),
    (Page::Dev, "Dev tools"),
    (Page::About, "About"),
];

struct OptionsApp {
    root: PathBuf,
    loaded: bool,
    page: Page,
    account: account_page::AccountPage,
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
    // Dev tools page state (diagnostic mod toggles + overlay key config).
    dev_loaded: bool,
    dev_mods: Vec<(String, String, bool)>,
    ov_mod: String,
    ov_key: String,
    ov_sec: String,
    // Server page state.
    backend: String,
    p_socket: String,
    p_console: String,
    p_punch: String,
    auth_remote: bool,
    // Co-op + Linux page state (same config files the old launcher wrote).
    coop_host: bool,
    coop_addr: String,
    l_proton: String,
    l_prefix: String,
    l_args: String,
    l_env: String,
    c_addr: String,
    c_n: i32,
    proton_names: Vec<(String, PathBuf)>,
    // Saves page state (Rust port of launcher/saves.py).
    new_name: String,
    new_rows: i32,
    new_gear: bool,
    new_money: bool,
    rename_id: Option<String>,
    rename_text: String,
    confirm_del: Option<String>,
    import_path: String,
    update_note: String,
    install_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    install_note: std::sync::Arc<std::sync::Mutex<String>>,
    logo_tex: Option<egui::TextureHandle>,
    frame: bool,
    decor_applied: bool,
    win_max: bool,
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
        self.coop_host = std::fs::read_to_string(self.root.join("config/coop_host.txt"))
            .map(|t| t.trim() == "on")
            .unwrap_or(false);
        self.coop_addr = std::fs::read_to_string(self.root.join("config/coop_last.txt"))
            .map(|t| t.trim().to_string())
            .unwrap_or_default();
        self.l_proton = read_setting(&self.root, "linux_proton.txt");
        self.l_prefix = read_setting(&self.root, "linux_prefix.txt");
        self.l_args = read_setting(&self.root, "linux_launch_args.txt");
        self.l_env = std::fs::read_to_string(self.root.join("config/linux_env.txt"))
            .unwrap_or_default();
        self.proton_names = proton_dirs()
            .into_iter()
            .map(|p| {
                (
                    p.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    p,
                )
            })
            .collect();
        if self.l_proton.is_empty() {
            if let Some((_, p)) = self.proton_names.first() {
                self.l_proton = p.to_string_lossy().to_string();
            }
        }
        self.c_addr = if self.coop_addr.is_empty() {
            "127.0.0.1".to_string()
        } else {
            self.coop_addr.clone()
        };
        self.c_n = 2;
        self.frame = std::fs::read_to_string(self.root.join("config/decorations.txt"))
            .map(|t| t.trim() == "frame")
            .unwrap_or(false);
    }
}

impl eframe::App for OptionsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.load_into();
        if !self.decor_applied {
            self.decor_applied = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.frame));
        }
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

        if self.logo_tex.is_none() {
            // The game's own wordmark heads the nav; the window itself stays solid ink so
            // the panels read clean — calm beats a busy backdrop.
            self.logo_tex = load_png_texture(ctx, &self.root, "logo", "assets/menu/logo.png");
        }

        // ---- our own window buttons (the system title bar can be hidden) ----
        egui::TopBottomPanel::top("winbar")
            .frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(6.0, 2.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(egui::RichText::new("✕").size(13.0)).frame(false))
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.add_space(2.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(if self.win_max { "❐" } else { "□" })
                                        .size(13.0),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.win_max = !self.win_max;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.win_max));
                        }
                        ui.add_space(2.0);
                        if ui
                            .add(egui::Button::new(egui::RichText::new("—").size(13.0)).frame(false))
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });

        // ---- side nav (Fika's SideNav shape, our colors) ----
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(200.0)
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                ui.add_space(10.0);
                match self.logo_tex.clone() {
                    Some(logo) => {
                        let [iw, ih] = logo.size();
                        let ia = iw as f32 / ih as f32;
                        let w = 168.0;
                        let h = (w / ia).min(84.0);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
                        ui.painter().image(
                            logo.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    None => {
                        ui.horizontal(|ui| {
                            ui.colored_label(ORANGE, "●");
                            ui.add(egui::Label::new(
                                egui::RichText::new("Marauders PvE").size(17.0).color(TEXT),
                            ));
                        });
                    }
                }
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
                        // the drawn icons are numbered in the order the pages had before Account
                        match i {
                            0 => 0,
                            1 => 8,
                            _ => i as u8 - 1,
                        },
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
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(10.0))
            .show(ctx, |ui| match self.page {
            Page::Home => page_home(self, ui),
            Page::Account => card(ui, "Account", |ui| {
                let look = account_page::Look { muted: MUTED, good: GOOD };
                self.account.show(ui, &self.root, &look);
            }),
            Page::Server => page_server(self, ui),
            Page::Saves => page_saves(self, ui),
            Page::Coop => page_coop(self, ui),
            Page::Linux => page_linux(self, ui),
            Page::Settings => page_settings(self, ui),
            Page::Dev => page_dev(self, ui),
            Page::About => page_about(self, ui),
        });
    }
}

// ---------------------------------------------------------------- pages

fn page_home(app: &mut OptionsApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style())
        .fill(egui::Color32::from_rgba_unmultiplied(0x12, 0x15, 0x1a, 235))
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
                    ui.colored_label(MUTED, "the raid on PLAY — everything else on the left");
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
        let game = pve_gui::main_game_running();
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
    card(ui, "Server on this PC", |ui| {
        ui.colored_label(
            MUTED,
            "The backend runs on this machine and listens on these ports. Single-player \
             offline play and raids use it by default — START brings it up, STOP takes it down.",
        );
        ui.add_space(6.0);
        ui.strong("Ports the backend listens on");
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
    card(ui, "Server on another machine (remote)", |ui| {
        ui.colored_label(
            MUTED,
            "Hosting somewhere else — a friend's PC, a box on your LAN, a domain — \
             instead of this machine. Put its address here and every game points at it.",
        );
        ui.add_space(6.0);
        ui.strong("Backend address (host:port)");
        ui.add(egui::TextEdit::singleline(&mut app.backend).hint_text("e.g. 192.168.1.20:7350"));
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
        ui.colored_label(
            MUTED,
            "Empty, or 127.0.0.1:7350, means the server on this PC (the card above).",
        );
    });
}

fn page_saves(app: &mut OptionsApp, ui: &mut egui::Ui) {
    use pve_gui::saves as sv;
    let root = app.root.clone();

    card(ui, "New save", |ui| {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut app.new_name)
                    .hint_text("e.g. Weekend raider")
                    .desired_width(220.0),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Stash rows");
            ui.add(egui::Slider::new(&mut app.new_rows, sv::STASH_MIN..=sv::STASH_MAX));
            ui.colored_label(MUTED, "(15 is normal, 25 the most)");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut app.new_gear, "Starting gear");
            ui.checkbox(&mut app.new_money, "Infinite money");
        });
        ui.colored_label(
            MUTED,
            "Gear packs top guns, ammo and armour into the stash; money sets the cheat bank. \
             The row count is fixed once the save exists.",
        );
        ui.add_space(6.0);
        if ui.button("CREATE").clicked() {
            let name = if app.new_name.trim().is_empty() {
                "New save".to_string()
            } else {
                app.new_name.trim().to_string()
            };
            match sv::create(&root, &name, app.new_gear, app.new_money, app.new_rows) {
                Ok(sid) => {
                    app.status = format!("'{sid}' created");
                    app.new_name.clear();
                }
                Err(e) => app.status = format!("Create failed: {e}"),
            }
        }
    });

    let active = std::fs::read_to_string(root.join("backend/active_save.txt"))
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    card(ui, "Saves", |ui| {
        ui.colored_label(
            MUTED,
            "The save PLAY uses; closing the game puts its state back in the slot.",
        );
        ui.add_space(6.0);
        let infos = sv::listing(&root).unwrap_or_default();
        if infos.is_empty() {
            ui.colored_label(
                MUTED,
                "No saves yet — play once and the first save lands here, or create one above.",
            );
        }
        for info in infos.iter() {
            let is_active = info.id == active;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.colored_label(
                    if is_active { ORANGE } else { MUTED },
                    if is_active { "●" } else { "○" },
                );
                ui.colored_label(TEXT, egui::RichText::new(&info.name).size(14.0).strong());
                if info.damaged {
                    pill(ui, "damaged", egui::Color32::from_rgb(220, 80, 80));
                }
                pill(ui, &format!("{} cr", info.cash), ORANGE);
                pill(ui, &format!("{} xp", info.xp), TEXT);
                pill(ui, &format!("{} items", info.items), TEXT);
                pill(ui, &format!("{} rows", info.stash_rows), MUTED);
                pill(ui, &sv::day_string(info.played), MUTED);
                if is_active {
                    ui.colored_label(ORANGE, "(in play)");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Delete").clicked() {
                        app.confirm_del = Some(info.id.clone());
                    }
                    if ui.button("Export").clicked() {
                        app.status = match sv::export(&root, &info.id, None) {
                            Ok(p) => format!("Backup written to {}", p.display()),
                            Err(e) => format!("Export failed: {e}"),
                        };
                    }
                    if ui.button("Copy").clicked() {
                        app.status = match sv::copy(&root, &info.id) {
                            Ok(new) => format!("'{new}' copied"),
                            Err(e) => format!("Copy failed: {e}"),
                        };
                    }
                    if info.can_undo && ui.button("Undo raid").clicked() {
                        app.status = match sv::undo_last_raid(&root, &info.id) {
                            Ok(()) => format!("'{}' back to the last raid start", info.name),
                            Err(e) => format!("Undo failed: {e}"),
                        };
                    }
                    if !is_active && ui.button("Use").clicked() {
                        app.status = match sv::activate(&root, &info.id) {
                            Ok(()) => format!("'{}' is the save PLAY uses next", info.name),
                            Err(e) => format!("Use failed: {e}"),
                        };
                    }
                    if ui.button("Rename").clicked() {
                        app.rename_id = Some(info.id.clone());
                        app.rename_text = info.name.clone();
                    }
                });
            });
            if app.rename_id.as_deref() == Some(info.id.as_str()) {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut app.rename_text).desired_width(220.0));
                    if ui.button("SAVE").clicked() {
                        let name = app.rename_text.trim().to_string();
                        let sid = app.rename_id.take().unwrap_or_default();
                        app.status = if name.is_empty() {
                            "Name can't be empty".to_string()
                        } else {
                            match sv::rename(&root, &sid, &name) {
                                Ok(()) => format!("Renamed to '{name}'"),
                                Err(e) => format!("Rename failed: {e}"),
                            }
                        };
                    }
                    if ui.button("CANCEL").clicked() {
                        app.rename_id = None;
                    }
                });
            }
            if app.confirm_del.as_deref() == Some(info.id.as_str()) {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 80, 80),
                        "Delete this save for good?",
                    );
                    if ui.button("DELETE").clicked() {
                        let sid = app.confirm_del.take().unwrap_or_default();
                        app.status = match sv::delete(&root, &sid) {
                            Ok(()) => format!("'{sid}' deleted"),
                            Err(e) => format!("Delete failed: {e}"),
                        };
                    }
                    if ui.button("KEEP").clicked() {
                        app.confirm_del = None;
                    }
                });
            }
        }
        ui.add_space(6.0);
        if !app.status.is_empty() {
            ui.separator();
            ui.colored_label(GOOD, &app.status);
        }
    });

    card(ui, "Import", |ui| {
        ui.colored_label(
            MUTED,
            "A backup zip, one save folder, or an older install's folder. Nothing at the source is changed.",
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.import_path)
                    .hint_text("/path/to/backup.zip or folder")
                    .desired_width(360.0),
            );
            if ui.button("IMPORT").clicked() {
                let path = app.import_path.trim().to_string();
                app.status = if path.is_empty() {
                    "Enter the path of the zip or folder".to_string()
                } else {
                    match sv::import_from(&root, std::path::Path::new(&path)) {
                        Ok(names) if names.is_empty() => "No saves found there".to_string(),
                        Ok(names) => format!("Imported: {}", names.join(", ")),
                        Err(e) => format!("Import failed: {e}"),
                    }
                };
            }
        });
    });
}

fn page_coop(app: &mut OptionsApp, ui: &mut egui::Ui) {
    card(ui, "Host your raids", |ui| {
        ui.colored_label(
            MUTED,
            "Direct co-op (#201): with Host on, your raids are listen servers — friends \
             join on UDP 7777 once you're in the raid. Each player plays from their own \
             save; nothing of the stash is shared. Network setup: docs/COOP.md.",
        );
        ui.add_space(6.0);
        if ui.checkbox(&mut app.coop_host, "Host: friends can join my raids").changed() {
            let _ = std::fs::write(
                app.root.join("config/coop_host.txt"),
                if app.coop_host { "on\n" } else { "off\n" },
            );
            app.status = if app.coop_host {
                "hosting on — your raids accept joins".to_string()
            } else {
                "hosting off".to_string()
            };
        }
        let addrs = local_addresses();
        ui.colored_label(
            MUTED,
            if addrs.is_empty() {
                "No network address found.".to_string()
            } else {
                format!("Your addresses: {}", addrs.join(", "))
            },
        );
    });
    card(ui, "Join a friend's raid", |ui| {
        ui.colored_label(
            MUTED,
            "Type their address, from their CO-OP box, like 192.168.1.20 or 10.147.17.5:7777. \
             The save you pick plays; the game connects from its menu.",
        );
        ui.add_space(6.0);
        ui.text_edit_singleline(&mut app.coop_addr);
        ui.add_space(6.0);
        if ui.button("JOIN").clicked() {
            let addr = app.coop_addr.trim().to_string();
            let bad = addr.is_empty()
                || addr.chars().any(|c| c.is_whitespace() || matches!(c, '?' | '/' | '\\'));
            if bad {
                app.status = "Type your friend's address, like 192.168.1.20 or 10.147.17.5:7777."
                    .to_string();
            } else {
                let _ = std::fs::write(
                    app.root.join("config/coop_last.txt"),
                    format!("{addr}\n"),
                );
                let _ = std::fs::write(
                    app.root.join("config/coop_join.txt"),
                    format!("{addr}\n"),
                );
                app.status = match launch_game(&app.root) {
                    Ok(()) => format!("joining {addr} — the game connects once its menu is up"),
                    Err(e) => format!("launch failed: {e}"),
                };
            }
        }
        if !app.status.is_empty() {
            ui.separator();
            ui.colored_label(GOOD, &app.status);
        }
    });
}

fn page_linux(app: &mut OptionsApp, ui: &mut egui::Ui) {
    card(ui, "Play without Steam", |ui| {
        ui.colored_label(
            MUTED,
            "The game starts through umu-run under the Proton picked here, like the Faugus \
             launcher. Same saves, same settings, same tidy-up; Steam still has to be running.",
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.strong("Proton");
            let cur = app
                .proton_names
                .iter()
                .position(|(_, p)| p.to_string_lossy() == app.l_proton);
            egui::ComboBox::from_id_source("proton")
                .selected_text(match cur {
                    Some(i) => app.proton_names[i].0.clone(),
                    None => {
                        if app.l_proton.is_empty() {
                            "none found".to_string()
                        } else {
                            app.l_proton.clone()
                        }
                    }
                })
                .show_ui(ui, |ui| {
                    for (i, (n, p)) in app.proton_names.iter().enumerate() {
                        if ui.selectable_label(cur == Some(i), n.clone()).clicked() {
                            app.l_proton = p.to_string_lossy().to_string();
                        }
                    }
                });
        });
        if app.proton_names.is_empty() {
            ui.colored_label(
                ORANGE,
                "No Proton builds found (Steam's steamapps/common and compatibilitytools.d).",
            );
        }
        ui.add_space(4.0);
        ui.strong("Prefix");
        ui.text_edit_singleline(&mut app.l_prefix);
        ui.colored_label(
            MUTED,
            "Steam's own prefix for the game when there is one; umu-run sets a new folder up on first use.",
        );
        ui.add_space(4.0);
        ui.strong("Launch parameters");
        ui.text_edit_singleline(&mut app.l_args);
        ui.colored_label(
            MUTED,
            "Extra game parameters, as the game's own: -windowed, -dx12, -ResX=1280 -ResY=720.",
        );
        ui.add_space(4.0);
        ui.strong("Environment variables (KEY=VALUE, one per line)");
        ui.add(
            egui::TextEdit::multiline(&mut app.l_env)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.colored_label(
            MUTED,
            "Handed to the game's start: PROTON_LOG=1 for a verbose log, or anything a mod reads.",
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Save Linux settings").clicked() {
                app.status = write_linux_settings(app);
            }
            if ui.button("PLAY WITHOUT STEAM").clicked() {
                let _ = std::fs::remove_file(app.root.join("config/coop_join.txt"));
                let problem = write_linux_settings(app);
                if problem.is_empty() {
                    app.status = match launch_game(&app.root) {
                        Ok(()) => "starting under the chosen Proton".to_string(),
                        Err(e) => format!("launch failed: {e}"),
                    };
                } else {
                    app.status = problem;
                }
            }
        });
        if !app.status.is_empty() {
            ui.separator();
            ui.colored_label(GOOD, &app.status);
        }
    });
    card(ui, "Second copy (co-op test)", |ui| {
        ui.colored_label(
            MUTED,
            "Starts a second copy of the game on this PC as another player — its own save, \
             its own backend — which joins your raid once its menu is up. Start your raid \
             first (PLAY, with Host on in CO-OP), then press this. The two-copies-on-one-PC \
             test from docs/COOP.md.",
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.strong("Host address");
            ui.text_edit_singleline(&mut app.c_addr);
            ui.strong("Player");
            ui.add(egui::Slider::new(&mut app.c_n, 2..=9));
        });
        ui.add_space(4.0);
        if ui.button("START SECOND COPY").clicked() {
            app.status = start_second_copy(app, ui.ctx());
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

    card(ui, "Window", |ui| {
        ui.colored_label(
            MUTED,
            "Hide the system title bar and the window carries its own — , □ and ✕ buttons.",
        );
        let mut show = !app.frame;
        if ui.checkbox(&mut show, "Show the system title bar").changed() {
            app.frame = show;
            let _ = std::fs::write(
                app.root.join("config/decorations.txt"),
                if show { "frame\n" } else { "none\n" },
            );
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Decorations(show));
        }
    });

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

/// Worker-thread body for INSTALL LATEST: check, download verified zips, install in place.
fn run_install(root: &std::path::Path) -> String {
    let Some(l) = pve_gui::update::latest() else {
        return "update check failed — offline or GitHub didn't answer.".to_string();
    };
    match pve_gui::update::installed(root) {
        None => {
            return "this is a dev checkout — there is no installed build to update.".to_string()
        }
        Some(have) => {
            if !pve_gui::update::newer(&l.rel, &have) {
                return format!("installed {have} is already the newest build.");
            }
        }
    }
    let dest = std::env::temp_dir().join(format!(
        "pve-update-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let out = pve_gui::update::download_update(&l, &dest, root).and_then(|zips| {
        let v = pve_gui::update::install(&zips, root)?;
        let _ = std::fs::remove_dir_all(&dest);
        Ok(v)
    });
    match out {
        Ok(v) => format!(
            "installed {} — restart the game to run it.",
            v.unwrap_or(l.rel.tag)
        ),
        Err(e) => format!("install failed (anything replaced was restored): {e}"),
    }
}

fn page_about(app: &mut OptionsApp, ui: &mut egui::Ui) {
    card(ui, "About", |ui| {
        ui.heading("Marauders PvE Launcher");
        ui.colored_label(MUTED, format!("build {}", read_version(&app.root)));
        ui.colored_label(
            TEXT,
            "A self-hosted, offline-capable PvE build of Marauders: one launcher, \
             one Rust backend, bots and raids on your own machine. The settings you \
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

    card(ui, "Updates", |ui| {
        ui.colored_label(
            MUTED,
            "Checks the public releases and tells you when a newer build is out. \
             The request carries nothing about you: no cookies, no tokens.",
        );
        ui.add_space(6.0);
        if ui.button("CHECK FOR UPDATES").clicked() {
            app.update_note = match pve_gui::update::latest() {
                None => "No update check — offline or GitHub didn't answer.".to_string(),
                Some(l) => match pve_gui::update::installed(&app.root) {
                    Some(have) => {
                        let behind = pve_gui::update::newer(&l.rel, &have);
                        format!(
                            "Installed {have}; latest is {} — {}.",
                            l.rel.tag,
                            if behind {
                                "press INSTALL LATEST to update"
                            } else {
                                "you are on the newest build"
                            }
                        )
                    }
                    None => format!(
                        "This is a dev checkout (no build number); latest is {}.",
                        l.rel.tag
                    ),
                },
            };
        }
        if !app.update_note.is_empty() {
            ui.add_space(6.0);
            ui.colored_label(GOOD, &app.update_note);
        }
        ui.add_space(6.0);
        if ui.button("INSTALL LATEST").clicked() {
            let ordering = std::sync::atomic::Ordering::SeqCst;
            if !app.install_busy.load(ordering) {
                app.install_busy.store(true, ordering);
                *app.install_note.lock().unwrap() = String::new();
                let root = app.root.clone();
                let busy = app.install_busy.clone();
                let note = app.install_note.clone();
                std::thread::spawn(move || {
                    *note.lock().unwrap() = run_install(&root);
                    busy.store(false, ordering);
                });
            }
        }
        if app.install_busy.load(std::sync::atomic::Ordering::SeqCst) {
            ui.add_space(6.0);
            ui.colored_label(
                MUTED,
                "installing — the window pauses while big parts download…",
            );
        } else {
            let note = app.install_note.lock().unwrap().clone();
            if !note.is_empty() {
                ui.add_space(6.0);
                ui.colored_label(GOOD, &note);
            }
        }
    });

    card(ui, "Report a problem", |ui| {
        ui.colored_label(
            MUTED,
            "One zip on your Desktop with the logs, the newest crash report and the build \
             number — stripped of anything that identifies you. Attach it to an issue.",
        );
        ui.add_space(6.0);
        if ui.button("BUILD REPORT ZIP").clicked() {
            let game_folder = pve_gui::played_game(&app.root);
            let save_dir = std::fs::read_to_string(app.root.join("backend/active_save.txt"))
                .ok()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .map(|sid| app.root.join("backend/saves").join(sid));
            app.status = match pve_gui::report::build(
                &app.root,
                game_folder.as_deref(),
                save_dir.as_deref(),
                true,
                None,
            ) {
                Ok((path, included)) => format!(
                    "Report zip ready: {} ({} files)",
                    path.display(),
                    included.len()
                ),
                Err(e) => format!("Report failed: {e}"),
            };
        }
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
        .fill(egui::Color32::from_rgba_unmultiplied(0x12, 0x15, 0x1a, 235))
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

fn load_png_texture(
    ctx: &egui::Context,
    root: &Path,
    id: &str,
    rel: &str,
) -> Option<egui::TextureHandle> {
    let data = std::fs::read(root.join(rel)).ok()?;
    let img = image::load(std::io::Cursor::new(data), image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let [w, h] = [rgba.width() as usize, rgba.height() as usize];
    Some(ctx.load_texture(
        id,
        egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw()),
        egui::TextureOptions::default(),
    ))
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
        8 => {
            // account: head and shoulders
            painter.circle_stroke(egui::pos2(c.x, c.y - s * 0.22), s * 0.22, st);
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(c.x - s * 0.45, c.y + s * 0.5),
                    egui::pos2(c.x - s * 0.3, c.y + s * 0.14),
                    egui::pos2(c.x + s * 0.3, c.y + s * 0.14),
                    egui::pos2(c.x + s * 0.45, c.y + s * 0.5),
                ],
                st,
            ));
        }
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
            // co-op: two players
            painter.circle(
                egui::pos2(c.x - s * 0.35, c.y - s * 0.3),
                s * 0.22,
                egui::Color32::TRANSPARENT,
                st,
            );
            painter.circle(
                egui::pos2(c.x + s * 0.35, c.y - s * 0.3),
                s * 0.22,
                egui::Color32::TRANSPARENT,
                st,
            );
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(c.x - s * 0.7, c.y + s * 0.55),
                    egui::pos2(c.x - s * 0.35, c.y + s * 0.05),
                    egui::pos2(c.x, c.y + s * 0.55),
                ],
                st,
            ));
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(c.x, c.y + s * 0.55),
                    egui::pos2(c.x + s * 0.35, c.y + s * 0.05),
                    egui::pos2(c.x + s * 0.7, c.y + s * 0.55),
                ],
                st,
            ));
        }
        4 => {
            // linux: a terminal — box + prompt chevron
            painter.rect(
                egui::Rect::from_center_size(c, egui::vec2(s * 1.5, s * 1.2)),
                2.0,
                egui::Color32::TRANSPARENT,
                st,
            );
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(c.x - s * 0.45, c.y - s * 0.25),
                    egui::pos2(c.x - s * 0.1, c.y),
                    egui::pos2(c.x - s * 0.45, c.y + s * 0.25),
                ],
                st,
            ));
            painter.add(egui::Shape::line_segment(
                [
                    egui::pos2(c.x + s * 0.05, c.y + s * 0.3),
                    egui::pos2(c.x + s * 0.45, c.y + s * 0.3),
                ],
                st,
            ));
        }
        5 => {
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
        6 => {
            // dev tools: two slider rails with knobs
            for i in 0..2 {
                let y = c.y - s * 0.3 + i as f32 * s * 0.6;
                painter.add(egui::Shape::line_segment(
                    [egui::pos2(c.x - s * 0.7, y), egui::pos2(c.x + s * 0.7, y)],
                    st,
                ));
                let kx = if i == 0 { c.x + s * 0.25 } else { c.x - s * 0.25 };
                painter.circle(egui::pos2(kx, y), s * 0.16, color, egui::Stroke::NONE);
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

// ---------------------------------------------------------------- dev tools

const DEV_MODS: [(&str, &str); 5] = [
    (
        "PveNativeSpike",
        "ship-feed observer — slows raids badly; only on while dumping the ship feed",
    ),
    ("ConsoleEnablerMod", "lets a key open the UE4SS console window"),
    ("ConsoleCommandsMod", "extra commands inside that console"),
    ("CheatManagerEnablerMod", "unlocks the game's cheat manager"),
    ("PveOverlay", "the overlay mod itself (the show/hide panel)"),
];

fn mod_enabled(body: &str, name: &str) -> bool {
    body.lines().any(|l| {
        l.trim_start().starts_with(name)
            && l.split(':')
                .nth(1)
                .map(|d| d.trim() == "1")
                .unwrap_or(false)
    })
}

fn set_mod_enabled(root: &Path, name: &str, on: bool) -> std::io::Result<()> {
    let p = root.join("config/mods.txt");
    let body = std::fs::read_to_string(&p)?;
    let new_line = format!("{name} : {}", if on { 1 } else { 0 });
    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    let mut seen = false;
    for line in lines.iter_mut() {
        if line.trim_start().starts_with(name) && line.contains(':') {
            *line = new_line.clone();
            seen = true;
            break;
        }
    }
    if !seen {
        let pos = lines
            .iter()
            .position(|l| l.trim_start().starts_with(';'))
            .unwrap_or(lines.len());
        lines.insert(pos, new_line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(p, out)
}

fn key_names() -> Vec<String> {
    let mut v: Vec<String> = ["shift", "ctrl", "alt", "tab", "backslash", "space", "enter"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for i in 1..=12 {
        v.push(format!("f{i}"));
    }
    for c in b'a'..=b'z' {
        v.push((c as char).to_string());
    }
    for c in b'0'..=b'9' {
        v.push((c as char).to_string());
    }
    v
}

fn write_overlay_keys(root: &Path, m: &str, k: &str, s: &str) -> std::io::Result<()> {
    let v = json!({ "overlay_primary": [m, k], "overlay_secondary": [s] });
    let text = serde_json::to_string_pretty(&v).unwrap_or_else(|_| "{}".to_string());
    std::fs::write(root.join("config/overlay_keys.json"), text + "\n")
}

fn open_log(p: &Path) -> String {
    if !p.is_file() {
        return format!("no log yet at {}", p.display());
    }
    match std::process::Command::new("xdg-open").arg(p).spawn() {
        Ok(_) => format!("opening {}", p.display()),
        Err(e) => format!("couldn't open log: {e}"),
    }
}

fn page_dev(app: &mut OptionsApp, ui: &mut egui::Ui) {
    if !app.dev_loaded {
        app.dev_loaded = true;
        let body =
            std::fs::read_to_string(app.root.join("config/mods.txt")).unwrap_or_default();
        app.dev_mods = DEV_MODS
            .iter()
            .map(|(n, d)| (n.to_string(), d.to_string(), mod_enabled(&body, n)))
            .collect();
        let v: Value = serde_json::from_str(
            &std::fs::read_to_string(app.root.join("config/overlay_keys.json"))
                .unwrap_or_default(),
        )
        .unwrap_or_default();
        let pick = |field: &str, idx: usize, default: &str| -> String {
            v.get(field)
                .and_then(|a| a.get(idx))
                .and_then(|s| s.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| default.to_string())
        };
        app.ov_mod = pick("overlay_primary", 0, "shift");
        app.ov_key = pick("overlay_primary", 1, "tab");
        app.ov_sec = pick("overlay_secondary", 0, "backslash");
    }

    card(ui, "Dev tools", |ui| {
        ui.colored_label(
            MUTED,
            "Diagnostic and debug leftovers live here. Keep them off unless you are using \
             them right now — a couple are heavy in raids.",
        );
        ui.add_space(4.0);
        for (name, desc, on) in app.dev_mods.iter_mut() {
            let mut onv = *on;
            let resp =
                ui.checkbox(&mut onv, egui::RichText::new(name.as_str()).size(14.0).color(TEXT));
            ui.colored_label(MUTED, format!("   {desc}"));
            if resp.changed() {
                *on = onv;
                app.status = match set_mod_enabled(&app.root, name, onv) {
                    Ok(()) => format!("{name} {}", if onv { "on" } else { "off" }),
                    Err(e) => format!("write failed: {e}"),
                };
            }
        }
        ui.add_space(6.0);
        ui.colored_label(MUTED, "Changes take effect on the next game launch.");
    });
    ui.add_space(10.0);
    card(ui, "Logs", |ui| {
        ui.colored_label(
            MUTED,
            "The UE4SS log of the last offline run is saved here when the game closes — the \
             game folder itself resets to stock, so the log never stays there. The native \
             control-plane log lives in the game's Binaries folder.",
        );
        ui.add_space(4.0);
        if ui.button("Open last game log (UE4SS)").clicked() {
            app.status = open_log(&app.root.join("backend/last_game.log"));
        }
        let native = pve_gui::played_game(&app.root)
            .unwrap_or_default()
            .join("RaidGame/Binaries/Win64/pvecp_native.log");
        if ui.button("Open native control-plane log").clicked() {
            app.status = open_log(&native);
        }
    });
    ui.add_space(10.0);
    card(ui, "Overlay keys", |ui| {
        ui.colored_label(
            MUTED,
            "Keys that show / hide the in-game overlay panel. The UE4SS window itself still \
             opens with Ctrl+O.",
        );
        ui.add_space(4.0);
        let names = key_names();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.colored_label(MUTED, "primary combo");
            egui::ComboBox::from_id_source("ov_mod")
                .selected_text(app.ov_mod.clone())
                .show_ui(ui, |ui| {
                    for n in &names {
                        if ui.selectable_value(&mut app.ov_mod, n.clone(), n.clone()).changed() {
                            changed = true;
                        }
                    }
                });
            ui.label("+");
            egui::ComboBox::from_id_source("ov_key")
                .selected_text(app.ov_key.clone())
                .show_ui(ui, |ui| {
                    for n in &names {
                        if ui.selectable_value(&mut app.ov_key, n.clone(), n.clone()).changed() {
                            changed = true;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.colored_label(MUTED, "backup key");
            egui::ComboBox::from_id_source("ov_sec")
                .selected_text(app.ov_sec.clone())
                .show_ui(ui, |ui| {
                    for n in &names {
                        if ui.selectable_value(&mut app.ov_sec, n.clone(), n.clone()).changed() {
                            changed = true;
                        }
                    }
                });
        });
        if changed {
            app.status = match write_overlay_keys(&app.root, &app.ov_mod, &app.ov_key, &app.ov_sec)
            {
                Ok(()) => "overlay keys saved".to_string(),
                Err(e) => format!("write failed: {e}"),
            };
        }
        ui.colored_label(MUTED, "The overlay reads the keys on the next game launch.");
    });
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

fn read_setting(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join("config").join(name))
        .map(|t| t.trim().to_string())
        .unwrap_or_default()
}

fn steam_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
    ]
}

fn proton_dirs() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in steam_roots() {
        for base in [
            root.join("steamapps/common"),
            root.join("compatibilitytools.d"),
        ] {
            let rd = match std::fs::read_dir(&base) {
                Ok(rd) => rd,
                Err(_) => continue,
            };
            let mut dirs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.join("proton").exists())
                .collect();
            dirs.sort();
            for d in dirs {
                let real = std::fs::canonicalize(&d).unwrap_or_else(|_| d.clone());
                if seen.insert(real) {
                    found.push(d);
                }
            }
        }
    }
    found
}

fn local_addresses() -> Vec<String> {
    let out = std::process::Command::new("hostname").arg("-I").output();
    let Ok(out) = out else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .filter(|ip| !ip.starts_with("127.") && !ip.starts_with("169.254."))
        .map(|s| s.to_string())
        .collect()
}

fn write_linux_settings(app: &OptionsApp) -> String {
    if let Some(line) = app
        .l_env
        .lines()
        .find(|l| !l.trim().is_empty() && !l.contains('='))
    {
        return format!("the environment box has a line with no '=': {line}");
    }
    let _ = std::fs::create_dir_all(app.root.join("config"));
    let _ = std::fs::write(
        app.root.join("config/linux_proton.txt"),
        format!("{}\n", app.l_proton),
    );
    let _ = std::fs::write(
        app.root.join("config/linux_prefix.txt"),
        format!("{}\n", app.l_prefix.trim()),
    );
    let _ = std::fs::write(
        app.root.join("config/linux_launch_args.txt"),
        format!("{}\n", app.l_args.trim()),
    );
    let _ = std::fs::write(app.root.join("config/linux_env.txt"), app.l_env.clone());
    String::new()
}

fn start_second_copy(app: &OptionsApp, ctx: &egui::Context) -> String {
    if !pve_gui::main_game_running() {
        return "Start your raid first (PLAY as host, with Host on in CO-OP), then start the second copy.".to_string();
    }
    let addr = app.c_addr.trim();
    if addr.is_empty()
        || addr.chars().any(|c| c.is_whitespace() || matches!(c, '?' | '/' | '\\'))
    {
        return "Type the host's address, like 127.0.0.1 or 192.168.1.20.".to_string();
    }
    let screen = ctx.screen_rect().size();
    let name = format!("pve-launcher{}", std::env::consts::EXE_SUFFIX);
    let launcher = std::env::current_exe().map(|e| e.with_file_name(name)).unwrap_or_default();
    let cmd = std::process::Command::new(launcher)
        .arg("second")
        .arg("--player")
        .arg(app.c_n.to_string())
        .arg("--addr")
        .arg(addr)
        .arg("--resx")
        .arg(((screen.x * 0.8) as i32).to_string())
        .arg("--resy")
        .arg(((screen.y * 0.8) as i32).to_string())
        .current_dir(&app.root)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match cmd {
        Ok(_) => format!(
            "Second copy starting (player {}): it joins {addr} once its menu is up. Log: backend/joiner{}_launch.log",
            app.c_n, app.c_n
        ),
        Err(e) => format!("Couldn't start the second copy: {e}"),
    }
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
    if !pve_gui::main_game_running() && proc_alive("RaidGame-Win64-Shipping") {
        return Err(std::io::Error::other("the second copy is still open: close it first"));
    }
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
    // Dev hook: start on a given page for screenshot verification — synthetic clicks never
    // land on Wayland windows, so the page has to be chosen at launch.
    let page = match std::env::var("PVE_GUI_PAGE").as_deref() {
        Ok("saves") => Page::Saves,
        Ok("server") => Page::Server,
        Ok("coop") => Page::Coop,
        Ok("linux") => Page::Linux,
        Ok("settings") => Page::Settings,
        Ok("account") => Page::Account,
        Ok("about") => Page::About,
        _ => Page::Home,
    };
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
                account: Default::default(),
                root: root.clone(),
                loaded: false,
                page,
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
                dev_loaded: false,
                dev_mods: Vec::new(),
                ov_mod: "shift".into(),
                ov_key: "tab".into(),
                ov_sec: "backslash".into(),
                backend: String::new(),
                p_socket: "7350".into(),
                p_console: "7351".into(),
                p_punch: "7352".into(),
                auth_remote: false,
                coop_host: false,
                coop_addr: String::new(),
                l_proton: String::new(),
                l_prefix: String::new(),
                l_args: String::new(),
                l_env: String::new(),
                c_addr: String::new(),
                c_n: 2,
                proton_names: Vec::new(),
                new_name: String::new(),
                new_rows: 15,
                new_gear: false,
                new_money: false,
                rename_id: None,
                rename_text: String::new(),
                confirm_del: None,
                import_path: String::new(),
                update_note: String::new(),
                install_busy: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                install_note: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
                logo_tex: None,
                frame: false,
                decor_applied: false,
                win_max: false,
                status: String::new(),
            })
        }),
    )
}