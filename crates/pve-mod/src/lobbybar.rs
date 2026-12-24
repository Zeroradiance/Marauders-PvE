//! The mod's tabs in the lobby's top bar, after SOCIAL: SETTINGS (the game's), QUIT, PVE, and behind PVE the mod's
//! CREW and SETTINGS (#388). What CREW and SETTINGS open is Lua's (main.lua hooks their click).
use std::time::{Duration, Instant};

use crate::game::{Game, Handle, Obj, Value};
use crate::widgets::*;

/// label, Which_CoreMenuState (none of the lobby's pages: the bar never selects it)
const TABS: [(&str, i64); 5] = [("SETTINGS", 99), ("QUIT", 100), ("PVE", 101), ("CREW", 102), ("SETTINGS", 103)];
const SETTINGS: usize = 0;
const QUIT: usize = 1;
const PVE: usize = 2;
const FOLDED: [usize; 2] = [3, 4];
/// The top bar is centred and the money readout sits right after it: seven tabs at 130 fit before it at 16:9.
const WIDTH: f64 = 130.0;
pub const CONFIRM: Duration = Duration::from_secs(4);

#[derive(Debug, PartialEq)]
pub enum Click {
    /// Open the game's Settings.
    Settings,
    /// Quit the game (asked twice already).
    Quit,
    None,
}

struct Built {
    social: Handle,
    tabs: [Handle; 5],
}

#[derive(Default)]
pub struct LobbyBar {
    /// A SOCIAL tab the game has constructed; the bar is filled on the next tick, when it has all its tabs.
    pending: Option<Handle>,
    built: Option<Built>,
    open: bool,
    armed: Option<Instant>,
}

impl LobbyBar {
    pub fn constructed<'e>(&mut self, game: &'e Game, tab: Obj<'e>) {
        if game.name(tab).contains("MM_CoreMM_TabBtns_Social") {
            self.pending = game.keep(tab);
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.armed.is_some()
    }

    pub fn tick<'e>(&mut self, game: &'e Game, player: Obj<'e>, now: Instant) {
        if self.armed.is_some_and(|until| now > until) {
            self.armed = None;
            if let Some(quit) = self.tab(game, QUIT) {
                set_label(game, quit, TABS[QUIT].0);
            }
        }
        let Some(social) = self.pending.and_then(|h| game.resolve(h)) else {
            self.pending = None;
            return;
        };
        let have = self.built.as_ref().is_some_and(|b| game.resolve(b.social) == Some(social));
        if have && self.tab(game, SETTINGS).is_some() {
            self.pending = None;
            return;
        }
        // no bar yet: try again on the next tick
        let Some(bar) = parent(game, social) else { return };
        self.pending = None;
        self.open = false;
        self.armed = None;
        self.built = build(game, player, bar, social);
        if self.built.is_some() {
            game.log("lobby bar: tabs added");
        }
    }

    pub fn clicked<'e>(&mut self, game: &'e Game, tab: Obj<'e>, now: Instant) -> Click {
        let Some(which) = (0..TABS.len()).find(|&i| self.tab(game, i) == Some(tab)) else {
            return Click::None;
        };
        match which {
            SETTINGS => return Click::Settings,
            QUIT => {
                if self.armed.is_some_and(|until| now <= until) {
                    return Click::Quit;
                }
                self.armed = Some(now + CONFIRM);
                set_label(game, tab, "SURE?");
            }
            PVE => self.fold(game, !self.open),
            _ => self.fold(game, false),
        }
        Click::None
    }

    fn tab<'e>(&self, game: &'e Game, index: usize) -> Option<Obj<'e>> {
        game.resolve(self.built.as_ref()?.tabs[index])
    }

    fn fold<'e>(&mut self, game: &'e Game, open: bool) {
        self.open = open;
        for i in FOLDED {
            if let Some(tab) = self.tab(game, i) {
                visibility(game, tab, if open { VISIBLE } else { COLLAPSED });
            }
        }
    }
}

fn build<'e>(game: &'e Game, player: Obj<'e>, bar: Obj<'e>, social: Obj<'e>) -> Option<Built> {
    let class = class_of(game, social)?;
    let mut tabs = Vec::new();
    for (_, state) in TABS {
        let tab = create(game, player, class)?;
        let _ = game.set(tab, "HeightToUse", Value::Prop(social, "HeightToUse"));
        let _ = game.set(tab, "Which_CoreMenuState", Value::Int(state));
        let slot = add(game, bar, "AddChildToHorizontalBox", tab)?;
        copy_slot(game, slot, social, &[("SetVerticalAlignment", "Slot.VerticalAlignment")]);
        tabs.push(tab);
    }
    // every tab the same width; PreConstruct applies it, and clears our labels, so those come after
    let count = match game.call(bar, "GetChildrenCount", &[]) {
        Ok(Value::Int(n)) => n,
        _ => 0,
    };
    for i in 0..count {
        if let Some(child) = ask(game, bar, "GetChildAt", &[Value::Int(i)]) {
            let _ = game.set(child, "WidthToUse", Value::Float(WIDTH));
            pre_construct(game, child);
        }
    }
    for (i, &tab) in tabs.iter().enumerate() {
        set_label(game, tab, TABS[i].0);
        if FOLDED.contains(&i) {
            visibility(game, tab, COLLAPSED);
        }
    }
    let handles: Vec<Handle> = tabs.iter().filter_map(|&t| game.keep(t)).collect();
    Some(Built { social: game.keep(social)?, tabs: handles.try_into().ok()? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::fake::{self, Rec};
    use crate::game::Game;
    use crate::widgets::fakeui::{self, Ui, PLAYER};
    use std::time::{Duration, Instant};

    const BAR: usize = 50;
    const PLAY: usize = 51;
    const SOCIAL: usize = 52;

    fn lobby(ui: &Ui, bar: usize, social: usize) {
        fake::named(social, "MM_CoreMM_TabBtns_Social");
        ui.borrow_mut().children.insert(bar, vec![PLAY, social]);
        for path in ["WidthToUse", "HeightToUse", "Slot.VerticalAlignment"] {
            fake::prop(social, path, Rec::Float(1.0));
        }
    }

    fn built() -> (Game, Ui, LobbyBar, [usize; 5]) {
        let (game, ui) = fakeui::ui();
        fakeui::labelled();
        lobby(&ui, BAR, SOCIAL);
        fake::object("social", SOCIAL);
        fake::object("player", PLAYER);
        let mut bar = LobbyBar::default();
        bar.constructed(&game, game.find("social").unwrap());
        bar.tick(&game, game.find("player").unwrap(), Instant::now());
        let tabs: [usize; 5] = ui.borrow().children[&BAR][2..].try_into().unwrap();
        (game, ui, bar, tabs)
    }

    fn click(game: &Game, bar: &mut LobbyBar, id: usize, at: Instant) -> Click {
        fake::object("clicked", id);
        bar.clicked(game, game.find("clicked").unwrap(), at)
    }

    fn visibility(id: usize) -> Option<Rec> {
        fakeui::calls_on(id, "SetVisibility").last().map(|a| a[0].clone())
    }

    #[test]
    fn builds_five_tabs_once_after_social() {
        let (game, ui, mut bar, tabs) = built();
        let labels: Vec<String> = tabs.iter().map(|&t| fakeui::label(t)).collect();
        assert_eq!(labels, ["SETTINGS", "QUIT", "PVE", "CREW", "SETTINGS"]);
        let sets = fake::sets();
        for (i, &t) in tabs.iter().enumerate() {
            assert!(sets.contains(&(t, "Which_CoreMenuState".into(), Rec::Int(99 + i as i64))));
            assert!(sets.contains(&(t, "WidthToUse".into(), Rec::Float(130.0))));
        }
        assert!(sets.contains(&(PLAY, "WidthToUse".into(), Rec::Float(130.0))));
        assert_eq!((visibility(tabs[2]), visibility(tabs[3]), visibility(tabs[4])), (None, Some(Rec::Int(1)), Some(Rec::Int(1))));
        // the game constructs the same tab again: nothing new
        bar.constructed(&game, game.find("social").unwrap());
        bar.tick(&game, game.find("player").unwrap(), Instant::now());
        assert_eq!(ui.borrow().children[&BAR].len(), 7);
    }

    #[test]
    fn a_new_lobby_gets_new_tabs() {
        let (game, ui, mut bar, tabs) = built();
        for id in tabs.into_iter().chain([SOCIAL]) {
            fake::destroy(id);
        }
        lobby(&ui, 60, 62);
        fake::object("new social", 62);
        bar.constructed(&game, game.find("new social").unwrap());
        bar.tick(&game, game.find("player").unwrap(), Instant::now());
        bar.tick(&game, game.find("player").unwrap(), Instant::now());
        assert_eq!(ui.borrow().children[&60].len(), 7);
    }

    #[test]
    fn game_tabs_are_left_alone() {
        let (game, _ui, mut bar, _) = built();
        let calls = fake::calls().len();
        assert_eq!(click(&game, &mut bar, PLAY, Instant::now()), Click::None);
        assert_eq!(fake::calls().len(), calls);
    }

    #[test]
    fn pve_opens_and_folds() {
        let (game, _ui, mut bar, tabs) = built();
        let now = Instant::now();
        click(&game, &mut bar, tabs[2], now);
        assert_eq!((visibility(tabs[3]), visibility(tabs[4])), (Some(Rec::Int(0)), Some(Rec::Int(0))));
        click(&game, &mut bar, tabs[3], now);
        assert_eq!((visibility(tabs[3]), visibility(tabs[4])), (Some(Rec::Int(1)), Some(Rec::Int(1))));
    }

    #[test]
    fn quit_asks_then_quits() {
        let (game, _ui, mut bar, tabs) = built();
        let now = Instant::now();
        assert_eq!(click(&game, &mut bar, tabs[0], now), Click::Settings);
        assert_eq!(click(&game, &mut bar, tabs[1], now), Click::None);
        assert_eq!(fakeui::label(tabs[1]), "SURE?");
        assert_eq!(click(&game, &mut bar, tabs[1], now + Duration::from_secs(2)), Click::Quit);
    }

    #[test]
    fn ask_times_out_after_4s() {
        let (game, _ui, mut bar, tabs) = built();
        let now = Instant::now();
        click(&game, &mut bar, tabs[1], now);
        bar.tick(&game, game.find("player").unwrap(), now + Duration::from_millis(4100));
        assert_eq!(fakeui::label(tabs[1]), "QUIT");
        assert_eq!(click(&game, &mut bar, tabs[1], now + Duration::from_secs(5)), Click::None);
    }
}
