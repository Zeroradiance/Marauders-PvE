//! The game's Settings outside a raid (#293): the Settings widget the lobby overlay already holds, shown directly,
//! and a SETTINGS button on the title screen.
use crate::game::{Game, Handle, Obj, Value};
use crate::widgets::*;

const PAGES: [&str; 6] = [
    "WB_Options_Video",
    "WB_Options_Audio",
    "WB_Options_Gameplay",
    "WB_Options_Social",
    "WB_Options_Controls",
    "WB_Options_Misc",
];

#[derive(Default)]
pub struct GameSettings {
    overlay: Option<Handle>,
    /// A login screen the game has constructed and that has no button yet.
    login: Option<Handle>,
    button: Option<Handle>,
}

impl GameSettings {
    pub fn overlay_constructed<'e>(&mut self, game: &'e Game, overlay: Obj<'e>) {
        self.overlay = game.keep(overlay);
    }

    pub fn login_constructed<'e>(&mut self, game: &'e Game, login: Obj<'e>) {
        // the same login screen constructed again keeps its button
        if self.login.and_then(|h| game.resolve(h)) != Some(login) {
            self.login = game.keep(login);
            self.button = None;
        }
    }

    pub fn busy(&self) -> bool {
        self.login.is_some() && self.button.is_none()
    }

    pub fn tick<'e>(&mut self, game: &'e Game, player: Obj<'e>) {
        if !self.busy() {
            return;
        }
        let Some(login) = self.login.and_then(|h| game.resolve(h)) else {
            self.login = None;
            return;
        };
        if let Some(button) = build(game, player, login) {
            self.button = game.keep(button);
            game.log("settings: SETTINGS button added to the title screen");
        }
    }

    pub fn clicked<'e>(&mut self, game: &'e Game, button: Obj<'e>) {
        if self.button.and_then(|h| game.resolve(h)) == Some(button) {
            self.open(game);
        }
    }

    pub fn open<'e>(&mut self, game: &'e Game) {
        let Some(overlay) = self.overlay.and_then(|h| game.resolve(h)) else {
            game.log("settings: no lobby overlay to open them in");
            return;
        };
        let Some(options) = object(game, overlay, "SIGIS_Options") else {
            game.log("settings: the overlay has no Settings widget");
            return;
        };
        let mut shown = None;
        for name in PAGES {
            let Some(page) = object(game, options, name) else { continue };
            if !matches!(game.call(page, "GetVisibility", &[]), Ok(Value::Int(COLLAPSED))) {
                shown = Some(name);
                break;
            }
        }
        if let Some(video) = object(game, options, PAGES[0]) {
            if shown.is_none() {
                visibility(game, video, SELF_HIT_TEST_INVISIBLE);
                shown = Some(PAGES[0]);
            }
            // current values each time: the window mode or resolution may have changed (Alt+Enter)
            if shown == Some(PAGES[0]) {
                let _ = game.call(video, "InitializeVideoSettings", &[]);
            }
        }
        visibility(game, options, VISIBLE);
        game.log("settings: opened");
    }
}

/// At the end of the EXIT / PLAY row, after a spacer like the one between them. Not between them: that means taking
/// PLAY out of the row and adding it back, and PLAY then no longer started the game.
fn build<'e>(game: &'e Game, player: Obj<'e>, login: Obj<'e>) -> Option<Obj<'e>> {
    let exit = object(game, login, "MM_GenericSmallBtn01_Exit")?;
    let row = parent(game, exit)?;
    let gap = ask(game, row, "GetChildAt", &[Value::Int(1)])?;
    let button = create(game, player, class_of(game, exit)?)?;
    let spacer = spawn(game, "/Script/UMG.Spacer", object(game, login, "WidgetTree")?)?;
    copy_look(game, exit, button);
    let _ = game.call(spacer, "SetSize", &[Value::Prop(gap, "Size")]);
    add(game, row, "AddChildToHorizontalBox", spacer)?;
    let slot = add(game, row, "AddChildToHorizontalBox", button)?;
    for (function, path) in [
        ("SetVerticalAlignment", "Slot.VerticalAlignment"),
        ("SetHorizontalAlignment", "Slot.HorizontalAlignment"),
    ] {
        if let Ok(value) = game.get(exit, path) {
            let _ = game.call(slot, function, &[value]);
        }
    }
    set_label(game, button, "SETTINGS");
    Some(button)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::fake::{self, Rec};
    use crate::game::Game;
    use crate::widgets::fakeui::{self, Ui, PLAYER};

    const LOGIN: usize = 60;
    const ROW: usize = 61;
    const EXIT: usize = 62;
    const GAP: usize = 63;
    const PLAY: usize = 64;
    const OVERLAY: usize = 70;
    const OPTIONS: usize = 71;
    const VIDEO: usize = 72;

    fn title() -> (Game, Ui) {
        let (game, ui) = fakeui::ui();
        fakeui::labelled();
        ui.borrow_mut().children.insert(ROW, vec![EXIT, GAP, PLAY]);
        fake::prop(LOGIN, "MM_GenericSmallBtn01_Exit", Rec::Obj(EXIT));
        fake::prop(LOGIN, "WidgetTree", Rec::Obj(65));
        fake::object("login", LOGIN);
        fake::object("overlay", OVERLAY);
        fake::object("player", PLAYER);
        (game, ui)
    }

    fn overlay_props() {
        fake::prop(OVERLAY, "SIGIS_Options", Rec::Obj(OPTIONS));
        fake::prop(OPTIONS, "WB_Options_Video", Rec::Obj(VIDEO));
        fake::script("GetVisibility", |_| Ok(Rec::Int(1)));
    }

    fn built(game: &Game, settings: &mut GameSettings) {
        settings.login_constructed(game, game.find("login").unwrap());
        settings.tick(game, game.find("player").unwrap());
    }

    #[test]
    fn title_button_added_after_play_once() {
        let (game, ui) = title();
        let mut s = GameSettings::default();
        built(&game, &mut s);
        built(&game, &mut s);
        let row = ui.borrow().children[&ROW].clone();
        assert_eq!(row.len(), 5); // EXIT, GAP, PLAY, spacer, ours
        assert_eq!(&row[..3], [EXIT, GAP, PLAY]);
        assert_eq!(fakeui::label(row[4]), "SETTINGS");
        assert_eq!(fakeui::calls_on(row[3], "SetSize"), [vec![Rec::Prop(GAP, "Size".into())]]);
    }

    #[test]
    fn title_click_opens_settings() {
        let (game, ui) = title();
        overlay_props();
        let mut s = GameSettings::default();
        s.overlay_constructed(&game, game.find("overlay").unwrap());
        built(&game, &mut s);
        let ours = ui.borrow().children[&ROW][4];
        fake::object("exit", EXIT);
        s.clicked(&game, game.find("exit").unwrap());
        assert!(fakeui::calls_on(OPTIONS, "SetVisibility").is_empty());
        fake::object("ours", ours);
        s.clicked(&game, game.find("ours").unwrap());
        assert_eq!(fakeui::calls_on(OPTIONS, "SetVisibility"), [vec![Rec::Int(0)]]);
    }

    #[test]
    fn open_shows_video_page_when_none_shown() {
        let (game, _ui) = title();
        overlay_props();
        let mut s = GameSettings::default();
        s.overlay_constructed(&game, game.find("overlay").unwrap());
        s.open(&game);
        assert_eq!(fakeui::calls_on(VIDEO, "SetVisibility"), [vec![Rec::Int(4)]]);
        assert_eq!(fakeui::calls_on(VIDEO, "InitializeVideoSettings").len(), 1);
    }

    #[test]
    fn open_without_overlay_logs_and_returns() {
        let (game, _ui) = title();
        GameSettings::default().open(&game);
        assert!(fake::logs().iter().any(|l| l == "settings: no lobby overlay to open them in"));
        assert!(fake::calls().is_empty());
    }
}
