//! The game's own end-of-raid results screen (`SIGIS_EndMatch`). The game fills in the numbers itself, but the
//! screen stays black until it hears that the account has loaded (its `LoggedInSuccess`), and with our own backend
//! that signal never comes (seen in the game, 2026-12-25).
use std::time::{Duration, Instant};

use crate::game::{Game, Handle, Obj, Value};

/// How often the screens are looked at: the menu ticks every frame.
const LOOK: Duration = Duration::from_millis(250);
/// The game collapses the screen it has just built when there is nothing to show: give it time to.
const SETTLE: Duration = Duration::from_secs(1);

struct Screen {
    widget: Handle,
    /// Since when it has been up.
    shown: Option<Instant>,
    told: bool,
}

#[derive(Default)]
pub struct EndMatch {
    /// Only our backend leaves the screen waiting.
    offline: bool,
    screens: Vec<Screen>,
    next_look: Option<Instant>,
}

impl EndMatch {
    pub fn new(offline: bool) -> EndMatch {
        EndMatch { offline, ..EndMatch::default() }
    }

    /// The game has constructed one (the in-game overlay has one, and so does the lobby).
    pub fn constructed<'e>(&mut self, game: &'e Game, widget: Obj<'e>) {
        if !self.offline {
            return;
        }
        self.screens.retain(|s| game.resolve(s.widget).is_some_and(|w| w != widget));
        if let Some(widget) = game.keep(widget) {
            self.screens.push(Screen { widget, shown: None, told: false });
        }
    }

    /// A menu frame.
    pub fn tick(&mut self, game: &Game, now: Instant) {
        if self.screens.is_empty() || self.next_look.is_some_and(|next| now < next) {
            return;
        }
        self.next_look = Some(now + LOOK);
        for screen in &mut self.screens {
            let Some(widget) = game.resolve(screen.widget) else { continue };
            if !matches!(game.call(widget, "IsVisible", &[]), Ok(Value::Bool(true))) {
                screen.shown = None;
                screen.told = false;
                continue;
            }
            let since = *screen.shown.get_or_insert(now);
            if !screen.told && now >= since + SETTLE {
                screen.told = true;
                game.log("end of raid: telling the results screen the account is loaded");
                let _ = game.call(widget, "LoggedInSuccess", &[Value::Bool(true)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::fake::{self, Rec};
    use std::cell::Cell;
    use std::rc::Rc;

    const SCREEN: usize = 80;

    fn screen(offline: bool) -> (Game, EndMatch, Rc<Cell<bool>>) {
        fake::reset();
        let up = Rc::new(Cell::new(false));
        let seen = up.clone();
        fake::script("IsVisible", move |_| Ok(Rec::Bool(seen.get())));
        let game = unsafe { Game::new(&fake::API) }.unwrap();
        let mut end = EndMatch::new(offline);
        end.constructed(&game, Obj::new(SCREEN).unwrap());
        (game, end, up)
    }

    fn told() -> Vec<Vec<Rec>> {
        fake::calls().into_iter().filter(|c| c.0 == SCREEN && c.1 == "LoggedInSuccess").map(|c| c.2).collect()
    }

    #[test]
    fn a_screen_that_stays_up_is_told_once_each_time_it_shows() {
        let (game, mut end, up) = screen(true);
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        end.tick(&game, at(0));
        assert!(told().is_empty());
        up.set(true);
        end.tick(&game, at(1));
        assert!(told().is_empty(), "not before the game has settled it");
        end.tick(&game, at(2));
        end.tick(&game, at(9));
        assert_eq!(told(), vec![vec![Rec::Bool(true)]]);
        // closed with CONTINUE, then another raid
        up.set(false);
        end.tick(&game, at(10));
        up.set(true);
        end.tick(&game, at(20));
        end.tick(&game, at(21));
        assert_eq!(told().len(), 2);
    }

    #[test]
    fn a_screen_up_for_a_moment_and_real_servers_are_left_alone() {
        for (offline, hidden_at) in [(true, 0), (false, 9)] {
            let (game, mut end, up) = screen(offline);
            let start = Instant::now();
            up.set(true);
            end.tick(&game, start);
            up.set(hidden_at != 0);
            end.tick(&game, start + Duration::from_millis(500));
            end.tick(&game, start + Duration::from_secs(5));
            assert!(told().is_empty(), "offline {offline}");
        }
    }

    #[test]
    fn the_same_screen_constructed_again_is_kept_once_and_dead_ones_are_dropped() {
        let (game, mut end, _) = screen(true);
        end.constructed(&game, Obj::new(SCREEN).unwrap());
        assert_eq!(end.screens.len(), 1);
        fake::destroy(SCREEN);
        end.constructed(&game, Obj::new(81).unwrap());
        assert_eq!(end.screens.len(), 1);
    }
}
