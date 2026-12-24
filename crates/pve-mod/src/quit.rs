//! Quitting the game from inside it: QUIT GAME in the raid's pause menu, and the lobby's QUIT tab.
//!
//! Quitting from a raid (#361): the raid's contract progress and XP are paid by the bookkeeping the menu runs after
//! a disconnect, which a bare QuitGame skips. So the raid is ended the game's way first, and the game quits once the
//! menu has had `SETTLE`. Gear: what you brought goes back by the unfinished-raid rule (#49), loot picked up is lost.
use std::time::{Duration, Instant};

use crate::game::{Game, Handle, Obj, Value};
use crate::lobbybar::CONFIRM;
use crate::widgets::*;

const SETTLE: Duration = Duration::from_secs(6);
const GIVE_UP: Duration = Duration::from_secs(45);
const LABEL: &str = "QUIT GAME";

struct Leaving {
    at: Instant,
    menu_at: Option<Instant>,
}

#[derive(Default)]
pub struct Quit {
    /// A pause menu the game has constructed; the button is added on the next tick.
    pending: Option<Handle>,
    menu: Option<Handle>,
    button: Option<Handle>,
    armed: Option<Instant>,
    leaving: Option<Leaving>,
}

impl Quit {
    pub fn menu_constructed<'e>(&mut self, game: &'e Game, menu: Obj<'e>) {
        self.pending = game.keep(menu);
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.armed.is_some() || self.leaving.is_some()
    }

    pub fn tick<'e>(&mut self, game: &'e Game, player: Obj<'e>, now: Instant) {
        if let Some(leaving) = &mut self.leaving {
            if leaving.menu_at.is_none() && in_menu(game, player) {
                leaving.menu_at = Some(now);
            }
            let settled = leaving.menu_at.is_some_and(|at| now - at >= SETTLE);
            if settled || now - leaving.at >= GIVE_UP {
                game.log("quit: raid recorded, quitting");
                self.leaving = None;
                quit_now(game, player);
            }
            return;
        }
        if self.armed.is_some_and(|until| now > until) {
            self.armed = None;
            if let Some(button) = self.button.and_then(|h| game.resolve(h)) {
                set_label(game, button, LABEL);
            }
        }
        let Some(menu) = self.pending.take().and_then(|h| game.resolve(h)) else {
            return;
        };
        let have = self.menu.and_then(|h| game.resolve(h)) == Some(menu);
        if let Some(button) = self.button.and_then(|h| game.resolve(h)).filter(|_| have) {
            self.armed = None;
            set_label(game, button, LABEL);
            return;
        }
        if let Some(button) = build(game, player, menu) {
            self.menu = game.keep(menu);
            self.button = game.keep(button);
            self.armed = None;
            game.log("quit: Quit Game button added to the pause menu");
        }
    }

    pub fn clicked<'e>(&mut self, game: &'e Game, button: Obj<'e>, player: Obj<'e>, now: Instant) {
        if self.button.and_then(|h| game.resolve(h)) != Some(button) || self.leaving.is_some() {
            return;
        }
        let raid = !in_menu(game, player);
        if !self.armed.is_some_and(|until| now <= until) {
            self.armed = Some(now + CONFIRM);
            set_label(game, button, if raid { "AGAIN: GEAR BACK, LOOT LOST" } else { "CLICK AGAIN TO QUIT" });
            return;
        }
        game.log("quit: Quit Game from the pause menu");
        let reason = [Value::Str("DISCONNECT".to_string())];
        if raid && game.call(player, "ClientReturnToMainMenuWithTextReason", &reason).is_ok() {
            self.leaving = Some(Leaving { at: now, menu_at: None });
            game.log("quit: ending the raid first (DISCONNECT), so the menu records its progress");
        } else {
            quit_now(game, player);
        }
    }

    pub fn from_lobby<'e>(&mut self, game: &'e Game, player: Obj<'e>) {
        game.log("quit: Quit Game from the lobby");
        quit_now(game, player);
    }
}

fn quit_now<'e>(game: &'e Game, player: Obj<'e>) {
    let Some(system) = game.find("/Script/Engine.Default__KismetSystemLibrary") else { return };
    // 0 = EQuitPreference::Quit
    let args = [Value::Obj(player), Value::Obj(player), Value::Int(0), Value::Bool(false)];
    let _ = game.call(system, "QuitGame", &args);
}

/// Into the pause menu's list of buttons, under Main Menu, in a size box like theirs.
fn build<'e>(game: &'e Game, player: Obj<'e>, menu: Obj<'e>) -> Option<Obj<'e>> {
    let main = object(game, menu, "MM_GenericSmallBtn_MainMenu")?;
    let around = parent(game, main)?;
    let list = parent(game, around)?;
    let button = create(game, player, class_of(game, main)?)?;
    let size_box = spawn(game, "/Script/UMG.SizeBox", object(game, menu, "WidgetTree")?)?;
    copy_look(game, main, button);
    if let Ok(height) = game.get(around, "HeightOverride") {
        let _ = game.call(size_box, "SetHeightOverride", &[height]);
    }
    add(game, size_box, "AddChild", button)?;
    let slot = add(game, list, "AddChildToVerticalBox", size_box)?;
    copy_slot(game, slot, around, &[("SetHorizontalAlignment", "Slot.HorizontalAlignment")]);
    // the menu's panel has a fixed size in its canvas: one row taller
    if let Some(panel) = object(game, menu, "Border_MainMenuOptions.Slot") {
        let size = (
            float(game, panel, "LayoutData.Offsets.Right"),
            float(game, panel, "LayoutData.Offsets.Bottom"),
            float(game, around, "HeightOverride"),
            float(game, around, "Slot.Padding.Top"),
        );
        if let (Some(width), Some(height), Some(row), Some(gap)) = size {
            let _ = game.call(panel, "SetSize", &[Value::Vec2(width as f32, (height + row + gap) as f32)]);
        }
    }
    set_label(game, button, LABEL);
    Some(button)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::fake::{self, Rec};
    use crate::game::Game;
    use crate::widgets::fakeui::{self, Ui, MENU_CLASS, PLAYER};
    use std::time::{Duration, Instant};

    const MENU: usize = 80;
    const MAIN: usize = 81;
    const BOX: usize = 82;
    const LIST: usize = 83;
    const RAID_CLASS: usize = 41;

    fn raid() -> (Game, Ui) {
        let (game, ui) = fakeui::ui();
        fakeui::labelled();
        ui.borrow_mut().children.insert(BOX, vec![MAIN]);
        ui.borrow_mut().children.insert(LIST, vec![BOX]);
        fake::prop(MENU, "MM_GenericSmallBtn_MainMenu", Rec::Obj(MAIN));
        fake::prop(MENU, "WidgetTree", Rec::Obj(85));
        fake::prop(MENU, "Border_MainMenuOptions.Slot", Rec::Obj(84));
        fake::prop(84, "LayoutData.Offsets.Right", Rec::Float(300.0));
        fake::prop(84, "LayoutData.Offsets.Bottom", Rec::Float(400.0));
        fake::prop(BOX, "HeightOverride", Rec::Float(50.0));
        fake::prop(BOX, "Slot.Padding.Top", Rec::Float(5.0));
        fake::named(RAID_CLASS, "MainPlayerController_C");
        fake::object("menu", MENU);
        fake::object("player", PLAYER);
        in_raid(true);
        (game, ui)
    }

    fn in_raid(yes: bool) {
        fake::script("GetObjectClass", move |args| {
            let id = match args[0] {
                Rec::Obj(o) => o,
                _ => 0,
            };
            Ok(Rec::Obj(if id == PLAYER { if yes { RAID_CLASS } else { MENU_CLASS } } else { 1000 + id }))
        });
    }

    fn open(game: &Game, quit: &mut Quit, at: Instant) {
        quit.menu_constructed(game, game.find("menu").unwrap());
        quit.tick(game, game.find("player").unwrap(), at);
    }

    fn click(game: &Game, quit: &mut Quit, id: usize, at: Instant) {
        fake::object("clicked", id);
        quit.clicked(game, game.find("clicked").unwrap(), game.find("player").unwrap(), at);
    }

    fn button(ui: &Ui) -> usize {
        let size_box = ui.borrow().children[&LIST][1];
        ui.borrow().children[&size_box][0]
    }

    fn quits() -> usize {
        fakeui::calls_on(3, "QuitGame").len()
    }

    #[test]
    fn pause_menu_gets_one_button() {
        let (game, ui) = raid();
        let mut quit = Quit::default();
        open(&game, &mut quit, Instant::now());
        open(&game, &mut quit, Instant::now());
        assert_eq!(ui.borrow().children[&LIST].len(), 2);
        assert_eq!(fakeui::label(button(&ui)), "QUIT GAME");
        assert_eq!(fakeui::calls_on(84, "SetSize"), [vec![Rec::Vec2(300.0, 455.0)]]);
    }

    #[test]
    fn raid_quit_disconnects_then_quits_after_6s_in_menu() {
        let (game, ui) = raid();
        let mut quit = Quit::default();
        let now = Instant::now();
        let s = Duration::from_secs;
        open(&game, &mut quit, now);
        click(&game, &mut quit, MAIN, now);
        assert_eq!(fakeui::label(button(&ui)), "QUIT GAME");
        click(&game, &mut quit, button(&ui), now);
        assert_eq!(fakeui::label(button(&ui)), "AGAIN: GEAR BACK, LOOT LOST");
        click(&game, &mut quit, button(&ui), now + s(1));
        assert_eq!(fakeui::calls_on(PLAYER, "ClientReturnToMainMenuWithTextReason"), [vec![Rec::Str("DISCONNECT".into())]]);
        assert_eq!(quits(), 0);
        in_raid(false);
        quit.tick(&game, game.find("player").unwrap(), now + s(10));
        quit.tick(&game, game.find("player").unwrap(), now + s(15));
        assert_eq!(quits(), 0);
        quit.tick(&game, game.find("player").unwrap(), now + s(16));
        assert_eq!(quits(), 1);
        assert_eq!(fakeui::calls_on(3, "QuitGame")[0], [Rec::Obj(PLAYER), Rec::Obj(PLAYER), Rec::Int(0), Rec::Bool(false)]);
    }

    #[test]
    fn gives_up_after_45s() {
        let (game, ui) = raid();
        let mut quit = Quit::default();
        let now = Instant::now();
        open(&game, &mut quit, now);
        click(&game, &mut quit, button(&ui), now);
        click(&game, &mut quit, button(&ui), now);
        quit.tick(&game, game.find("player").unwrap(), now + Duration::from_secs(44));
        assert_eq!(quits(), 0);
        quit.tick(&game, game.find("player").unwrap(), now + Duration::from_secs(45));
        assert_eq!(quits(), 1);
    }

    #[test]
    fn quit_outside_raid_is_immediate() {
        let (game, _ui) = raid();
        in_raid(false);
        Quit::default().from_lobby(&game, game.find("player").unwrap());
        assert_eq!(quits(), 1);
    }

    #[test]
    fn ask_label_returns_after_4s() {
        let (game, ui) = raid();
        let mut quit = Quit::default();
        let now = Instant::now();
        open(&game, &mut quit, now);
        click(&game, &mut quit, button(&ui), now);
        quit.tick(&game, game.find("player").unwrap(), now + Duration::from_millis(4100));
        assert_eq!(fakeui::label(button(&ui)), "QUIT GAME");
    }
}
