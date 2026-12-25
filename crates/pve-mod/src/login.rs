//! The title screen with our own backend. The game logs in by itself but never tells its title screen so: the
//! "connecting to backend" banner stays up and PLAY does nothing. These are the two events it is waiting for.
use std::time::{Duration, Instant};

use crate::game::{Game, Handle, Obj, Value};
use crate::widgets::object;

/// How often the banner is looked at: the title ticks every frame.
const LOOK: Duration = Duration::from_secs(1);
/// From PLAY to "you are logged in": the game loads the player's data in between (seen to work, 2026-12-25).
const SETTLE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Login {
    /// Only our backend leaves the title waiting.
    offline: bool,
    next_look: Option<Instant>,
    /// The title PLAY was pressed on, and when.
    pressed: Option<(Handle, Instant)>,
}

impl Login {
    pub fn new(offline: bool) -> Login {
        Login { offline, ..Login::default() }
    }

    /// PLAY was pressed (the title's `WaitingForLogIn`).
    pub fn pressed<'e>(&mut self, game: &'e Game, title: Obj<'e>, now: Instant) {
        if !self.offline || self.pressed.is_some_and(|(h, _)| game.resolve(h) == Some(title)) {
            return;
        }
        self.pressed = game.keep(title).map(|h| (h, now));
    }

    pub fn tick<'e>(&mut self, game: &'e Game, title: Obj<'e>, now: Instant) {
        if !self.offline {
            return;
        }
        if let Some((handle, at)) = self.pressed {
            if game.resolve(handle) == Some(title) {
                if now >= at + SETTLE {
                    self.pressed = None;
                    game.log("login: telling the title you are logged in");
                    let _ = game.call(title, "LoginReturned", &[Value::Bool(true)]);
                }
                return;
            }
        }
        if self.next_look.is_some_and(|next| now < next) {
            return;
        }
        self.next_look = Some(now + LOOK);
        if connecting(game, title) && matches!(game.call(title, "HasAuthToken", &[]), Ok(Value::Bool(true))) {
            game.log("login: telling the title the backend is connected");
            let _ = game.call(title, "BackEndConnected", &[]);
        }
    }
}

/// The "connecting to backend" banner is up.
fn connecting<'e>(game: &'e Game, title: Obj<'e>) -> bool {
    let Some(switcher) = object(game, title, "WidgetSwitcher_ReadyToLogin") else { return false };
    let Some(banner) = object(game, title, "Border_ConnectingToBackend") else { return false };
    matches!(game.call(switcher, "GetActiveWidgetIndex", &[]), Ok(Value::Int(1)))
        && matches!(game.call(banner, "IsVisible", &[]), Ok(Value::Bool(true)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::fake::{self, Rec};

    const TITLE: usize = 70;

    fn title(banner: bool, token: bool) -> Game {
        fake::reset();
        fake::prop(TITLE, "WidgetSwitcher_ReadyToLogin", Rec::Obj(71));
        fake::prop(TITLE, "Border_ConnectingToBackend", Rec::Obj(72));
        fake::script("GetActiveWidgetIndex", move |_| Ok(Rec::Int(banner as i64)));
        fake::script("IsVisible", move |_| Ok(Rec::Bool(banner)));
        fake::script("HasAuthToken", move |_| Ok(Rec::Bool(token)));
        unsafe { Game::new(&fake::API) }.unwrap()
    }

    fn sent(name: &str) -> Vec<Vec<Rec>> {
        fake::calls().into_iter().filter(|c| c.0 == TITLE && c.1 == name).map(|c| c.2).collect()
    }

    fn offline() -> Login {
        Login::new(true)
    }

    #[test]
    fn a_waiting_banner_is_told_the_backend_is_connected_once_a_second() {
        let game = title(true, true);
        let on = Obj::new(TITLE).unwrap();
        let (mut login, start) = (offline(), Instant::now());
        login.tick(&game, on, start);
        login.tick(&game, on, start + LOOK / 2);
        assert_eq!(sent("BackEndConnected").len(), 1);
        login.tick(&game, on, start + LOOK);
        assert_eq!(sent("BackEndConnected").len(), 2);
    }

    #[test]
    fn nothing_is_said_without_a_token_without_the_banner_or_with_real_servers() {
        for (banner, token, ours) in [(true, false, true), (false, true, true), (true, true, false)] {
            let game = title(banner, token);
            let on = Obj::new(TITLE).unwrap();
            let mut login = Login::new(ours);
            login.tick(&game, on, Instant::now());
            login.pressed(&game, on, Instant::now());
            login.tick(&game, on, Instant::now() + SETTLE);
            assert!(sent("BackEndConnected").is_empty());
            assert_eq!(sent("LoginReturned").len(), ours as usize, "{banner} {token} {ours}");
        }
    }

    #[test]
    fn play_logs_in_once_after_the_wait() {
        let game = title(false, true);
        let on = Obj::new(TITLE).unwrap();
        let (mut login, start) = (offline(), Instant::now());
        login.pressed(&game, on, start);
        login.pressed(&game, on, start + SETTLE / 2); // a second click does not put it off
        login.tick(&game, on, start + SETTLE / 2);
        assert!(sent("LoginReturned").is_empty());
        login.tick(&game, on, start + SETTLE);
        login.tick(&game, on, start + SETTLE * 2);
        assert_eq!(sent("LoginReturned"), vec![vec![Rec::Bool(true)]]);
    }
}
