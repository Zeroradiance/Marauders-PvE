//! The PvE mod's game logic. The C++ bridge loads this library, hands it a `PveApi`, and calls
//! `pve_mod_event` on the game thread each time a watched game function runs.
pub mod abi;
pub mod endmatch;
pub mod game;
pub mod leave;
pub mod lobbybar;
pub mod login;
pub mod settings;
pub mod upscale;
pub mod widgets;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use abi::{PveApi, PveObj, PveStr};
use endmatch::EndMatch;
use game::{Game, Obj};
use leave::Leave;
use lobbybar::{Click, LobbyBar};
use login::Login;
use settings::GameSettings;
use upscale::Upscale;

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
pub unsafe extern "C" fn pve_mod_init(api: *const PveApi, dll_dir: PveStr) -> i32 {
    catch_unwind(|| {
        let Some(game) = Game::new(api) else {
            return 1;
        };
        match start(game, Path::new(&dll_dir.text())) {
            Ok(state) => {
                install(state);
                0
            }
            Err((game, why)) => {
                game.log(&format!("pve-mod: not started: {why}"));
                2
            }
        }
    })
    .unwrap_or(3)
}

/// The launcher writes the project folder into `pveproject.txt` beside the DLLs.
fn start(game: Game, dll_dir: &Path) -> Result<State, (Game, String)> {
    let file = dll_dir.join("pveproject.txt");
    let root = match std::fs::read_to_string(&file) {
        Ok(text) => text.lines().next().unwrap_or("").trim().to_string(),
        Err(e) => return Err((game, format!("can't read {}: {e}", file.display()))),
    };
    if root.is_empty() {
        return Err((game, format!("{} is empty", file.display())));
    }
    let root = PathBuf::from(root);
    let offline = root.join("bridge/offline_backend").is_file();
    let parts = Arc::new(Mutex::new(Parts {
        login: Login::new(offline),
        end: EndMatch::new(offline),
        leave: Leave::new(&root, offline, std::env::var("PVE_BACKEND").ok()),
        settings_file: root.join("config/ai_tuning.txt"),
        ..Parts::default()
    }));
    let mut handlers: Vec<(u32, Handler)> = Vec::new();
    for (class, function, part) in watches() {
        let Some(id) = game.watch(class, function) else {
            game.log(&format!("pve-mod: can't watch {class}:{function}"));
            continue;
        };
        let parts = parts.clone();
        handlers.push((
            id,
            Box::new(move |game: &Game, this| {
                if let Ok(mut parts) = parts.lock() {
                    parts.event(part, game, this, Instant::now());
                }
            }),
        ));
    }
    Ok(State::new(game, handlers))
}

/// What a watched function means to the mod.
#[derive(Clone, Copy)]
enum Event {
    Tick,
    MenuTick,
    EndScreen,
    Tab,
    TabClicked,
    ButtonClicked,
    Login,
    TitleTick,
    TitlePlay,
    Overlay,
    LeftRaid,
}

fn watches() -> [(&'static str, &'static str, Event); 11] {
    const CLICK: &str = "BndEvt__Btn_Main_K2Node_ComponentBoundEvent_0_OnButtonClickedEvent__DelegateSignature";
    [
        // the two ticks the Lua director also runs on: in a raid, and in the menus
        ("MainPlayerController_C", "ReceiveTick", Event::Tick),
        ("MM_CoreMissions_C", "ReceiveTick", Event::MenuTick),
        ("SIGIS_EndMatch_C", "Construct", Event::EndScreen),
        ("MM_CoreMM_TabBtns_C", "Construct", Event::Tab),
        ("MM_CoreMM_TabBtns_C", CLICK, Event::TabClicked),
        ("MM_GenericSmallBtn01_C", CLICK, Event::ButtonClicked),
        ("SIGIS_LoginWidget_C", "Construct", Event::Login),
        ("SIGIS_MainOverlay_C", "Construct", Event::Overlay),
        ("SIGIS_LoginWidget_C", "Tick", Event::TitleTick),
        ("SIGIS_LoginWidget_C", "WaitingForLogIn", Event::TitlePlay),
        ("SIGIS_Exit_Widget_C", leave::EXIT_BUTTON, Event::LeftRaid),
    ]
}

#[derive(Default)]
struct Parts {
    settings_file: PathBuf,
    upscale: Upscale,
    bar: LobbyBar,
    settings: GameSettings,
    login: Login,
    end: EndMatch,
    leave: Leave,
}

impl Parts {
    fn event<'e>(&mut self, event: Event, game: &'e Game, this: Obj<'e>, now: Instant) {
        if let Event::MenuTick = event {
            self.end.tick(game, now);
        }
        match event {
            Event::Tick | Event::MenuTick => {
                self.upscale.tick(game, this, now, &self.settings_file);
                // the player is asked for only when a part has something to do: this runs every frame
                if !(self.bar.busy() || self.settings.busy()) {
                    return;
                }
                let Some(player) = widgets::local_player(game, this) else { return };
                self.bar.tick(game, player, now);
                self.settings.tick(game, player);
            }
            Event::EndScreen => self.end.constructed(game, this),
            Event::Tab => self.bar.constructed(game, this),
            Event::TabClicked => match self.bar.clicked(game, this, now) {
                Click::Settings => self.settings.open(game),
                Click::Quit => {
                    if let Some(player) = widgets::local_player(game, this) {
                        widgets::quit_game(game, player);
                    }
                }
                Click::None => {}
            },
            Event::ButtonClicked => self.settings.clicked(game, this),
            Event::Login => self.settings.login_constructed(game, this),
            Event::Overlay => self.settings.overlay_constructed(game, this),
            Event::TitleTick => self.login.tick(game, this, now),
            Event::TitlePlay => self.login.pressed(game, this, now),
            Event::LeftRaid => self.leave.pressed(game),
        }
    }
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

    static ONE_MOD: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn init_refuses_a_wrong_abi_version() {
        fake::reset();
        let old = PveApi { version: 1, ..fake::API };
        assert_ne!(unsafe { pve_mod_init(&old, PveStr::new("")) }, 0);
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pve-mod-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // one test, not two: both start the mod, and there is one mod per process
    #[test]
    fn init_needs_the_project_file_then_ticks_apply_settings() {
        let _one = ONE_MOD.lock().unwrap_or_else(|e| e.into_inner());
        fake::reset();
        let dlls = folder("dlls");
        let dll_dir = dlls.to_str().unwrap();
        let _ = std::fs::remove_file(dlls.join("pveproject.txt"));
        assert_ne!(unsafe { pve_mod_init(&fake::API, PveStr::new(dll_dir)) }, 0);
        assert!(fake::watches().is_empty());
        assert!(fake::logs().iter().any(|l| l.contains("pveproject.txt")));

        let root = folder("root");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config/ai_tuning.txt"), "Features:SHARPEN=1.5\n").unwrap();
        std::fs::write(dlls.join("pveproject.txt"), format!("{}/\n", root.display())).unwrap();
        fake::object("/Script/Engine.Default__KismetSystemLibrary", 10);
        fake::object("/Script/Engine.Default__GameplayStatics", 20);
        fake::script("GetPlayerController", |_| Ok(fake::Rec::Obj(30)));
        assert_eq!(unsafe { pve_mod_init(&fake::API, PveStr::new(dll_dir)) }, 0);
        let watched: Vec<String> = fake::watches().into_iter().map(|(c, f)| format!("{c}:{f}")).collect();
        assert_eq!(watched[..2], ["MainPlayerController_C:ReceiveTick", "MM_CoreMissions_C:ReceiveTick"]);
        pve_mod_event(1, 99);
        assert!(fake::calls().iter().any(|c| c.2.contains(&fake::Rec::Str("r.Tonemapper.Sharpen 1.5".into()))));
    }

    #[test]
    fn events_reach_the_menu_parts() {
        let _one = ONE_MOD.lock().unwrap_or_else(|e| e.into_inner());
        let (_game, ui) = widgets::fakeui::ui();
        widgets::fakeui::labelled();
        let dlls = folder("menu-dlls");
        std::fs::write(dlls.join("pveproject.txt"), "/nowhere/\n").unwrap();
        assert_eq!(unsafe { pve_mod_init(&fake::API, PveStr::new(dlls.to_str().unwrap())) }, 0);
        let event = |class: &str, function: &str, on: usize| {
            let i = fake::watches().iter().position(|(c, f)| c == class && f.starts_with(function));
            pve_mod_event(i.expect("watched") as u32 + 1, on);
        };
        fake::named(52, "MM_CoreMM_TabBtns_Social");
        ui.borrow_mut().children.insert(50, vec![52]);
        event("MM_CoreMM_TabBtns_C", "Construct", 52);
        event("MM_CoreMissions_C", "ReceiveTick", 99);
        let quit_tab = ui.borrow().children[&50][2];
        event("MM_CoreMM_TabBtns_C", "BndEvt", quit_tab);
        event("MM_CoreMM_TabBtns_C", "BndEvt", quit_tab);
        assert_eq!(widgets::fakeui::calls_on(3, "QuitGame").len(), 1);
    }

    /// As close to the original game as possible: its pause menu gets nothing added (user, 2026-12-24). The one
    /// watch on it only listens to the game's own EXIT button.
    #[test]
    fn the_pause_menu_is_only_listened_to() {
        let pause: Vec<_> = watches().into_iter().filter(|w| w.0 == "SIGIS_Exit_Widget_C").collect();
        assert_eq!(pause.len(), 1);
        assert!(matches!(pause[0].2, Event::LeftRaid));
    }

    #[test]
    fn leaving_by_the_pause_menu_is_reported_as_a_loss() {
        let _one = ONE_MOD.lock().unwrap_or_else(|e| e.into_inner());
        fake::reset();
        for (name, offline) in [("leave", true), ("leave-online", false)] {
            let dlls = folder(&format!("{name}-dlls"));
            let root = folder(&format!("{name}-root"));
            let lost = root.join("backend/ship_lost.txt");
            std::fs::create_dir_all(root.join("backend")).unwrap();
            std::fs::create_dir_all(root.join("bridge")).unwrap();
            let _ = std::fs::remove_file(&lost);
            let _ = std::fs::remove_file(root.join("bridge/offline_backend"));
            if offline {
                std::fs::write(root.join("bridge/offline_backend"), "").unwrap();
            }
            std::fs::write(dlls.join("pveproject.txt"), format!("{}/\n", root.display())).unwrap();
            fake::reset();
            assert_eq!(unsafe { pve_mod_init(&fake::API, PveStr::new(dlls.to_str().unwrap())) }, 0);
            let id = fake::watches().iter().position(|(c, _)| c == "SIGIS_Exit_Widget_C").expect("watched");
            assert!(!lost.exists());
            pve_mod_event(id as u32 + 1, 7);
            assert_eq!(lost.exists(), offline, "{name}");
        }
    }

    #[test]
    fn panic_disables_mod() {
        let _one = ONE_MOD.lock().unwrap_or_else(|e| e.into_inner());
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
