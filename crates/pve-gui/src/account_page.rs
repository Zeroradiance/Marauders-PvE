//! The Account page: sign up and in on your server, change the password, sign out. The calls are the launcher's
//! (pve_launcher::account), run off the window's thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui;
use pve_launcher::account::{self, Signed};

#[derive(Default)]
pub struct AccountPage {
    opened: bool,
    server: String,
    name: String,
    password: String,
    new_password: String,
    again: String,
    changing: bool,
    signed: Option<Signed>,
    note: String,
    /// The running call's answer, once it is in.
    answer: Arc<Mutex<Option<Result<String, String>>>>,
    busy: bool,
}

/// What the page draws with: the window's card and colours.
pub struct Look {
    pub muted: egui::Color32,
    pub good: egui::Color32,
}

impl AccountPage {
    fn start(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        self.busy = true;
        self.note = "Asking the server...".into();
        let (answer, ctx) = (self.answer.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = work();
            *answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
            ctx.request_repaint();
        });
    }

    fn take_answer(&mut self, root: &Path) {
        let done = self.answer.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(done) = done else { return };
        self.busy = false;
        self.signed = account::status(root);
        if done.is_ok() {
            self.password.clear();
            self.new_password.clear();
            self.again.clear();
            self.changing = false;
        }
        self.note = done.unwrap_or_else(|e| e);
    }

    /// The heading for the card the caller draws around `ui`.
    pub fn show(&mut self, ui: &mut egui::Ui, root: &Path, look: &Look) {
        if !self.opened {
            self.opened = true;
            self.server = account::server_url(root).unwrap_or_default();
            self.signed = account::status(root);
            if self.signed.is_some() {
                let root = root.to_path_buf();
                self.start(ui.ctx(), move || Ok(account::refresh(&root).1.unwrap_or_default()));
            }
        }
        self.take_answer(root);
        let root: PathBuf = root.to_path_buf();
        ui.colored_label(look.muted, "Your account on a Marauders PvE server. Friends find you by this name.");
        ui.add_space(8.0);
        ui.add_enabled_ui(!self.busy, |ui| match self.signed.clone() {
            None => self.signed_out(ui, root, look),
            Some(who) => self.signed_in(ui, root, who, look),
        });
        if !self.note.is_empty() {
            ui.separator();
            ui.colored_label(look.good, &self.note);
        }
    }

    fn field(ui: &mut egui::Ui, look: &Look, label: &str, text: &mut String, secret: bool) {
        ui.colored_label(look.muted, label);
        ui.add(egui::TextEdit::singleline(text).password(secret).desired_width(260.0));
    }

    fn signed_out(&mut self, ui: &mut egui::Ui, root: PathBuf, look: &Look) {
        Self::field(ui, look, "Server address, like 192.168.1.20:7350", &mut self.server, false);
        Self::field(ui, look, "Name", &mut self.name, false);
        Self::field(ui, look, "Password (8 characters or more)", &mut self.password, true);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let sign_in = ui.button("SIGN IN").clicked();
            let create = ui.button("CREATE ACCOUNT").clicked();
            if sign_in || create {
                let (server, name, password) = (self.server.clone(), self.name.trim().to_string(), self.password.clone());
                self.start(ui.ctx(), move || {
                    account::set_server_url(&root, &server)?;
                    let call = if create { account::sign_up } else { account::sign_in };
                    call(&root, &name, &password).map(|s| format!("Signed in as {}.", s.username))
                });
            }
        });
    }

    fn signed_in(&mut self, ui: &mut egui::Ui, root: PathBuf, who: Signed, look: &Look) {
        ui.label(format!("Signed in as {} (player {})", who.username, who.number));
        ui.colored_label(look.muted, format!("Server: {}", self.server));
        ui.add_space(6.0);
        if who.must_change {
            ui.label("Your password was reset. Pick a new one to play signed in.");
        }
        if who.must_change || self.changing {
            Self::field(ui, look, "Current (or temporary) password", &mut self.password, true);
            Self::field(ui, look, "New password", &mut self.new_password, true);
            Self::field(ui, look, "New password again", &mut self.again, true);
            if ui.button("SAVE PASSWORD").clicked() {
                if self.new_password != self.again {
                    self.note = "The two new passwords differ.".into();
                } else {
                    let (root, old, new) = (root.clone(), self.password.clone(), self.new_password.clone());
                    self.start(ui.ctx(), move || {
                        account::change_password(&root, &old, &new).map(|_| "Password changed.".to_string())
                    });
                }
            }
        }
        ui.horizontal(|ui| {
            if !who.must_change && ui.button("CHANGE PASSWORD").clicked() {
                self.changing = !self.changing;
            }
            if ui.button("SIGN OUT").clicked() {
                self.start(ui.ctx(), move || {
                    account::sign_out(&root);
                    Ok("Signed out.".to_string())
                });
            }
        });
    }
}
