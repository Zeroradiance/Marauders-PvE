//! Upscaling and sharpness (#628), ported from upscale.lua: engine console variables, set from
//! config/ai_tuning.txt (F10 > Features, the launcher's SETTINGS). Once a second, only changes are sent. A setting
//! turned back to the game's own gets the value the game had before we first changed it.
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::game::{CallError, Game, Obj, Value};

const KISMET: &str = "/Script/Engine.Default__KismetSystemLibrary";
const STATICS: &str = "/Script/Engine.Default__GameplayStatics";
/// The game's Settings stop at 144 and it writes its cap back at start and whenever video settings are applied.
const MAX_FPS: &str = "t.MaxFPS";

/// The Features switches, with the defaults of features.lua.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 1 = the resolution scale upsamples inside the anti-aliasing (TAAU).
    pub taau: f64,
    /// r.Tonemapper.Sharpen 0-2, 0 = the game's (none).
    pub sharpen: f64,
    /// 0 = the game's own slider, 50-100 = r.ScreenPercentage, which then overrides it.
    pub render_scale: f64,
    /// 1 = the game's, 0 = off.
    pub motion_blur: f64,
    /// 1 = no frame cap.
    pub unlimited_fps: f64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { taau: 1.0, sharpen: 0.5, render_scale: 0.0, motion_blur: 1.0, unlimited_fps: 0.0 }
    }
}

/// The `Features:KEY=value` lines; anything missing or garbled keeps its default.
pub fn parse_settings(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let Some((key, value)) = line.strip_prefix("Features:").and_then(|l| l.split_once('=')) else {
            continue;
        };
        let Some(value) = value.trim().parse::<f64>().ok().filter(|v| v.is_finite()) else {
            continue;
        };
        match key.trim() {
            "TAAU" => s.taau = value,
            "SHARPEN" => s.sharpen = value,
            "RENDER_SCALE" => s.render_scale = value,
            "MOTION_BLUR" => s.motion_blur = value,
            "UNLIMITED_FPS" => s.unlimited_fps = value,
            _ => {}
        }
    }
    s
}

/// Console variable and the value wanted now; None = the game's own.
pub fn wanted(s: &Settings) -> [(&'static str, Option<f64>); 5] {
    [
        ("r.TemporalAA.Upsampling", (s.taau >= 1.0).then_some(1.0)),
        ("r.Tonemapper.Sharpen", (s.sharpen > 0.0).then(|| s.sharpen.min(2.0))),
        ("r.ScreenPercentage", (s.render_scale > 0.0).then(|| s.render_scale.clamp(50.0, 100.0))),
        ("r.MotionBlurQuality", (s.motion_blur < 1.0).then_some(0.0)),
        (MAX_FPS, (s.unlimited_fps >= 1.0).then_some(0.0)),
    ]
}

/// A console variable we changed.
struct Changed {
    sent: f64,
    /// The game's value before we first set it, if it could be read.
    original: Option<f64>,
}

#[derive(Default)]
pub struct Upscale {
    changed: HashMap<&'static str, Changed>,
    next: Option<Instant>,
}

impl Upscale {
    /// `context` is whatever the watched tick ran on (a controller, or the lobby's widget).
    pub fn tick<'e>(&mut self, game: &'e Game, context: Obj<'e>, now: Instant, settings_file: &Path) {
        if self.next.is_some_and(|next| now < next) {
            return;
        }
        self.next = Some(now + Duration::from_secs(1));
        let (Some(kismet), Some(statics)) = (game.find(KISMET), game.find(STATICS)) else {
            return;
        };
        // the local player's controller, as the console command's world context
        let args = [Value::Obj(context), Value::Int(0)];
        let Ok(Value::Obj(player)) = game.call(statics, "GetPlayerController", &args) else {
            return;
        };
        let text = std::fs::read_to_string(settings_file).unwrap_or_default();
        for (name, want) in wanted(&parse_settings(&text)) {
            let Some(target) = want.or_else(|| self.changed.get(name).and_then(|c| c.original)) else {
                continue;
            };
            if self.changed.get(name).is_some_and(|c| c.sent == target) {
                let put_back = name == MAX_FPS && want.is_some() && read(game, kismet, player, name).is_some_and(|v| v != target);
                if !put_back {
                    continue;
                }
            }
            let original = match self.changed.get(name) {
                Some(c) => c.original,
                None => read(game, kismet, player, name),
            };
            let command = Value::Str(format!("{name} {target}"));
            let args = [Value::Obj(player), command, Value::Obj(player)];
            if game.call(kismet, "ExecuteConsoleCommand", &args).is_err() {
                continue;
            }
            if want.is_some() {
                self.changed.insert(name, Changed { sent: target, original });
                game.log(&format!("upscale: {name} {target}"));
            } else {
                self.changed.remove(name);
                game.log(&format!("upscale: {name} {target} (the game's own again)"));
            }
        }
    }
}

fn read<'e>(game: &'e Game, kismet: Obj<'e>, player: Obj<'e>, name: &str) -> Option<f64> {
    const GET: &str = "GetConsoleVariableFloatValue";
    let name = Value::Str(name.to_string());
    let mut answer = game.call(kismet, GET, &[Value::Obj(player), name.clone()]);
    // whether this build's function takes a world context first is not known
    if answer == Err(CallError::ArgCount) {
        answer = game.call(kismet, GET, &[name]);
    }
    match answer {
        Ok(Value::Float(v)) => Some(v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{PVE_ARG_COUNT, PVE_NO_FUNCTION};
    use crate::game::fake::{self, Rec};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    const PC: usize = 30;
    type Cvars = Rc<RefCell<HashMap<String, f64>>>;

    /// The engine's side: the two libraries, a player controller and console variables.
    fn engine() -> (Game, Cvars) {
        fake::reset();
        fake::object(KISMET, 10);
        fake::object(STATICS, 20);
        fake::script("GetPlayerController", |_| Ok(Rec::Obj(PC)));
        let cvars: Cvars = Default::default();
        let live = cvars.clone();
        fake::script("GetConsoleVariableFloatValue", move |args| match args {
            [Rec::Obj(PC), Rec::Str(name)] => Ok(Rec::Float(*live.borrow().get(name).unwrap_or(&0.0))),
            _ => Err(PVE_ARG_COUNT),
        });
        let live = cvars.clone();
        fake::script("ExecuteConsoleCommand", move |args| {
            if let Rec::Str(command) = &args[1] {
                let (name, v) = command.split_once(' ').unwrap();
                live.borrow_mut().insert(name.to_string(), v.parse().unwrap());
            }
            Ok(Rec::None)
        });
        (unsafe { Game::new(&fake::API) }.unwrap(), cvars)
    }

    fn sent() -> Vec<String> {
        fake::calls()
            .into_iter()
            .filter(|c| c.1 == "ExecuteConsoleCommand")
            .map(|c| match &c.2[1] {
                Rec::Str(s) => s.clone(),
                other => panic!("command {other:?}"),
            })
            .collect()
    }

    fn file(name: &str, text: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("pve-mod-{}-{name}", std::process::id()));
        std::fs::write(&p, text).unwrap();
        p
    }

    /// Ticks, each 1.1 s after the one before, returning what was sent by it.
    struct Clock(Upscale, Instant);
    impl Clock {
        fn new() -> Clock {
            Clock(Upscale::default(), Instant::now())
        }
        fn after(&mut self, seconds: f64, game: &Game, settings: &PathBuf) -> Vec<String> {
            let before = sent().len();
            self.1 += Duration::from_secs_f64(seconds);
            let context = game.find(STATICS).unwrap();
            self.0.tick(game, context, self.1, settings);
            sent().split_off(before)
        }
        fn tick(&mut self, game: &Game, settings: &PathBuf) -> Vec<String> {
            self.after(1.1, game, settings)
        }
    }

    fn want(s: &Settings) -> HashMap<&'static str, Option<f64>> {
        wanted(s).into_iter().collect()
    }

    #[test]
    fn defaults_and_clamps() {
        let d = want(&Settings::default());
        assert_eq!(d["r.TemporalAA.Upsampling"], Some(1.0));
        assert_eq!(d["r.Tonemapper.Sharpen"], Some(0.5));
        assert_eq!(d["r.ScreenPercentage"], None);
        assert_eq!(d["r.MotionBlurQuality"], None);
        assert_eq!(d["t.MaxFPS"], None);
        let s = |f: fn(&mut Settings)| {
            let mut s = Settings::default();
            f(&mut s);
            want(&s)
        };
        assert_eq!(s(|s| s.sharpen = 9.0)["r.Tonemapper.Sharpen"], Some(2.0));
        assert_eq!(s(|s| s.render_scale = 30.0)["r.ScreenPercentage"], Some(50.0));
        assert_eq!(s(|s| s.render_scale = 120.0)["r.ScreenPercentage"], Some(100.0));
        assert_eq!(s(|s| s.motion_blur = 0.0)["r.MotionBlurQuality"], Some(0.0));
        assert_eq!(s(|s| s.unlimited_fps = 1.0)["t.MaxFPS"], Some(0.0));
    }

    #[test]
    fn settings_are_read_from_the_tuning_lines() {
        let s = parse_settings("Raid:X=3\r\nFeatures:TAAU=0\r\nFeatures:SHARPEN=1.5\nFeatures:RENDER_SCALE=67\nFeatures:MOTION_BLUR=0\nFeatures:UNLIMITED_FPS=1\n");
        assert_eq!(s, Settings { taau: 0.0, sharpen: 1.5, render_scale: 67.0, motion_blur: 0.0, unlimited_fps: 1.0 });
    }

    #[test]
    fn bad_settings_give_defaults() {
        assert_eq!(parse_settings(""), Settings::default());
        assert_eq!(parse_settings("Features:SHARPEN=abc\njunk\nFeatures:RENDER_SCALE=\nFeatures:TAAU=nan"), Settings::default());
        let (game, _) = engine();
        let missing = PathBuf::from("/nonexistent/ai_tuning.txt");
        assert_eq!(Clock::new().tick(&game, &missing).len(), 2);
    }

    #[test]
    fn defaults_match_features_lua() {
        let lua = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods/PvEDirector/Scripts/features.lua"),
        )
        .unwrap();
        let value = |key: &str| -> f64 {
            let line = lua.lines().find(|l| l.trim_start().starts_with(&format!("{key} ="))).unwrap();
            line.split_once('=').unwrap().1.split(',').next().unwrap().trim().parse().unwrap()
        };
        let d = Settings::default();
        assert_eq!(value("TAAU"), d.taau);
        assert_eq!(value("SHARPEN"), d.sharpen);
        assert_eq!(value("RENDER_SCALE"), d.render_scale);
        assert_eq!(value("MOTION_BLUR"), d.motion_blur);
        assert_eq!(value("UNLIMITED_FPS"), d.unlimited_fps);
    }

    #[test]
    fn sends_only_changes_once_a_second() {
        let (game, _) = engine();
        let f = file("changes", "");
        let mut clock = Clock::new();
        assert_eq!(clock.tick(&game, &f), ["r.TemporalAA.Upsampling 1", "r.Tonemapper.Sharpen 0.5"]);
        let command = fake::calls().into_iter().find(|c| c.1 == "ExecuteConsoleCommand").unwrap();
        assert_eq!((command.0, &command.2[0], &command.2[2]), (10, &Rec::Obj(PC), &Rec::Obj(PC)));
        let calls = fake::calls().len();
        clock.after(0.5, &game, &f);
        assert_eq!(fake::calls().len(), calls);
        assert!(clock.tick(&game, &f).is_empty());
    }

    #[test]
    fn restores_the_game_value() {
        let (game, _) = engine();
        let f = file("restore", "");
        let mut clock = Clock::new();
        clock.tick(&game, &f);
        std::fs::write(&f, "Features:SHARPEN=0").unwrap();
        assert_eq!(clock.tick(&game, &f), ["r.Tonemapper.Sharpen 0"]);
        assert!(fake::logs().iter().any(|l| l == "upscale: r.Tonemapper.Sharpen 0 (the game's own again)"));
        assert!(clock.tick(&game, &f).is_empty());
    }

    #[test]
    fn reads_without_a_world_context_when_the_function_takes_none() {
        let (game, _) = engine();
        fake::script("GetConsoleVariableFloatValue", |args| match args {
            [Rec::Str(_)] => Ok(Rec::Float(0.25)),
            _ => Err(PVE_ARG_COUNT),
        });
        let f = file("nocontext", "");
        let mut clock = Clock::new();
        clock.tick(&game, &f);
        std::fs::write(&f, "Features:SHARPEN=0").unwrap();
        assert_eq!(clock.tick(&game, &f), ["r.Tonemapper.Sharpen 0.25"]);
    }

    #[test]
    fn unreadable_old_value_is_never_invented() {
        let (game, _) = engine();
        fake::script("GetConsoleVariableFloatValue", |_| Err(PVE_NO_FUNCTION));
        let f = file("unreadable", "");
        let mut clock = Clock::new();
        assert_eq!(clock.tick(&game, &f).len(), 2);
        std::fs::write(&f, "Features:SHARPEN=0\nFeatures:TAAU=0").unwrap();
        assert!(clock.tick(&game, &f).is_empty());
        std::fs::write(&f, "Features:SHARPEN=1\nFeatures:TAAU=0").unwrap();
        assert_eq!(clock.tick(&game, &f), ["r.Tonemapper.Sharpen 1"]);
    }

    #[test]
    fn no_player_controller() {
        let (game, _) = engine();
        fake::script("GetPlayerController", |_| Ok(Rec::None));
        let f = file("nopc", "");
        let mut clock = Clock::new();
        assert!(clock.tick(&game, &f).is_empty());
        fake::script("GetPlayerController", |_| Ok(Rec::Obj(PC)));
        assert_eq!(clock.tick(&game, &f).len(), 2);
    }

    #[test]
    fn unlimited_frame_rate_survives_the_games_own_cap() {
        let (game, cvars) = engine();
        cvars.borrow_mut().insert("t.MaxFPS".into(), 144.0);
        let f = file("fps", "Features:TAAU=0\nFeatures:SHARPEN=0\nFeatures:UNLIMITED_FPS=1");
        let mut clock = Clock::new();
        assert_eq!(clock.tick(&game, &f), ["t.MaxFPS 0"]);
        cvars.borrow_mut().insert("t.MaxFPS".into(), 144.0); // the game applies its own settings again
        assert_eq!(clock.tick(&game, &f), ["t.MaxFPS 0"]);
        assert!(clock.tick(&game, &f).is_empty());
        std::fs::write(&f, "Features:TAAU=0\nFeatures:SHARPEN=0").unwrap();
        assert_eq!(clock.tick(&game, &f), ["t.MaxFPS 144"]);
        cvars.borrow_mut().insert("t.MaxFPS".into(), 60.0); // the player picks another cap
        assert!(clock.tick(&game, &f).is_empty());
    }
}
