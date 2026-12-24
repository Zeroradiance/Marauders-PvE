//! The PvE mod's game logic. The C++ bridge loads this library, hands it a `PveApi`, and calls
//! `pve_mod_event` on the game thread each time a watched game function runs.
pub mod abi;
pub mod game;
pub mod upscale;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use abi::{PveApi, PveObj, PveStr};
use game::{Game, Obj};

type Handler = Box<dyn for<'e> FnMut(&'e Game, Obj<'e>) + Send>;

struct State {
    game: Game,
    handlers: Vec<(u32, Handler)>,
    disabled: bool,
}

impl State {
    fn new(game: Game, handlers: Vec<(u32, Handler)>) -> State {
        State { game, handlers, disabled: false }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn install(state: State) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(state);
}

/// Start the mod. 0 = running.
///
/// # Safety
/// `api` and `dll_dir` must be what pve_abi.h describes.
#[no_mangle]
pub unsafe extern "C" fn pve_mod_init(api: *const PveApi, _dll_dir: PveStr) -> i32 {
    catch_unwind(|| {
        let Some(game) = Game::new(api) else {
            return 1;
        };
        install(State::new(game, Vec::new()));
        0
    })
    .unwrap_or(3)
}

/// A watched function ran on `this`.
#[no_mangle]
pub extern "C" fn pve_mod_event(watch_id: u32, this: PveObj) {
    // try_lock: an event raised by one of our own calls must not wait for itself
    let Ok(mut guard) = STATE.try_lock() else { return };
    let Some(state) = guard.as_mut() else { return };
    if state.disabled {
        return;
    }
    let State { game, handlers, disabled } = state;
    let Some((_, handler)) = handlers.iter_mut().find(|(id, _)| *id == watch_id) else { return };
    let Some(this) = Obj::new(this) else { return };
    if catch_unwind(AssertUnwindSafe(|| handler(game, this))).is_err() {
        *disabled = true;
        game.log("pve-mod: a bug panicked inside the mod, so it is now disabled");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::*;
    use crate::game::fake;

    #[test]
    fn init_refuses_a_wrong_abi_version() {
        fake::reset();
        let old = PveApi { version: 2, ..fake::API };
        assert_ne!(unsafe { pve_mod_init(&old, PveStr::new("")) }, 0);
    }

    #[test]
    fn panic_disables_mod() {
        fake::reset();
        let game = unsafe { game::Game::new(&fake::API) }.unwrap();
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let n = ran.clone();
        install(State::new(game, vec![(1, Box::new(move |_, _| {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            panic!("boom");
        }))]));
        pve_mod_event(1, 5);
        pve_mod_event(1, 5);
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(fake::logs().iter().filter(|l| l.contains("disabled")).count(), 1);
    }
}
