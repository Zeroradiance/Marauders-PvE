//! The second copy of the game on this PC, for testing co-op: its own Proton prefix, save folder, bridge and server
//! sign-in, which joins the host's raid once its menu is up. It always runs with real Steam (so both copies have the
//! same Steam ID): the game's server check refuses the emulator in a prefix real Steam hasn't run it in.
//! The server and the host are started first; this leaves both alone and adds only the second copy's pieces.

use std::fs;
use std::io::{self, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::account;
use crate::launchenv::{dll_overrides, game_env, parse_env_lines, toggle_env, wine_path, STEAM_FIX};
use crate::prefixreg::unpoint_steam_client;
use crate::steam::EXE_REL;

const APPID: &str = "1789480";
/// The second copy's stand-in listens here plus its player number.
const SOCIAL_PORT: u16 = 7420;

pub struct Setup {
    pub root: PathBuf,
    /// The launcher's copy of the game, already modded by the host's start.
    pub game: PathBuf,
    pub umu: PathBuf,
    pub proton: PathBuf,
    /// The host's prefix; the second copy's is beside it unless config/linux_prefix_joiner.txt says otherwise.
    pub host_prefix: PathBuf,
    /// Where Proton keeps the Steam client files a new prefix needs.
    pub legacycompat: PathBuf,
    /// The pgos-standin program.
    pub standin: PathBuf,
    pub player: u64,
    pub addr: String,
    pub size: Option<(u32, u32)>,
}

fn line(path: &Path) -> String {
    fs::read_to_string(path).ok().and_then(|t| t.lines().next().map(|l| l.trim().to_string())).unwrap_or_default()
}

fn prefix_of(setup: &Setup) -> PathBuf {
    let want = line(&setup.root.join("config/linux_prefix_joiner.txt"));
    if let (Some(rest), Ok(home)) = (want.strip_prefix("~/"), std::env::var("HOME")) {
        return PathBuf::from(home).join(rest);
    }
    if !want.is_empty() {
        return want.into();
    }
    // two copies can't share a prefix: the host's wineserver holds its lock while its game runs
    let mut name = setup.host_prefix.file_name().unwrap_or_default().to_os_string();
    name.push(format!("-joiner{}", setup.player));
    setup.host_prefix.with_file_name(name)
}

/// Where the game is pointed for its backend (bridge/backend.txt, as pvenet.dll reads it).
fn server_address(root: &Path) -> String {
    let set = line(&root.join("bridge/backend.txt"));
    if set.contains(':') { set } else { "127.0.0.1:7350".into() }
}

fn answers(address: &str) -> bool {
    let Ok(found) = address.to_socket_addrs() else { return false };
    found.into_iter().any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).is_ok())
}

/// A brand-new prefix can boot without the Steam client files and exit; Proton's copy does not always run.
fn seed_steam_files(from: &Path, prefix: &Path) -> io::Result<()> {
    let to = prefix.join("pfx/drive_c/Program Files (x86)/Steam");
    for (src, dst) in [
        ("steamclient.dll", "steamclient.dll"),
        ("steamclient64.dll", "steamclient64.dll"),
        ("Steam.dll", "Steam.dll"),
        ("GameOverlayRenderer64.dll", "GameOverlayRenderer64.dll"),
        ("SteamService.exe", "steam.exe"),
    ] {
        let (src, dst) = (from.join(src), to.join(dst));
        if src.is_file() && !dst.exists() {
            fs::create_dir_all(&to)?;
            fs::copy(src, dst)?;
        }
    }
    Ok(())
}

/// An earlier emulator start left this prefix pointing at the emulator; real Steam needs Proton's client back.
fn real_steam(prefix: &Path) -> io::Result<()> {
    let reg = prefix.join("pfx/user.reg");
    match fs::read_to_string(&reg) {
        Ok(text) => fs::write(reg, unpoint_steam_client(&text)),
        // a new prefix: Proton writes its own values
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The game's social address at this PC's `port`.
pub fn point_social(ini: &str, port: u16) -> String {
    ini.split_inclusive('\n')
        .map(|row| {
            let body = row.trim_end_matches(['\r', '\n']);
            let ours = body
                .split_once('=')
                .filter(|(key, _)| matches!(key.trim(), "socket_base_url" | "http_base_url"))
                .and_then(|_| body.find("://"));
            match ours {
                Some(at) => format!("{}127.0.0.1:{port}{}", &body[..at + 3], &row[body.len()..]),
                None => row.to_string(),
            }
        })
        .collect()
}

/// The second copy's social stand-in and the address change that sends the game to it. Both go when dropped.
struct Social {
    child: Child,
    ini: PathBuf,
    before: String,
    after: String,
}

impl Drop for Social {
    fn drop(&mut self) {
        // unless something else rewrote the file since: the host closing puts the game's own back
        if fs::read_to_string(&self.ini).is_ok_and(|now| now == self.after) {
            let _ = fs::write(&self.ini, &self.before);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn social(setup: &Setup, own: &Path, server: &str) -> io::Result<Social> {
    let port = SOCIAL_PORT + setup.player as u16;
    if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        return Err(io::Error::other(format!("something already listens on port {port}")));
    }
    let ini = setup.game.join("RaidGame/Binaries/pgos_res/pgos_config.ini");
    let before = fs::read_to_string(&ini)?;
    let after = point_social(&before, port);
    let child = Command::new(&setup.standin)
        .current_dir(&setup.root)
        .args(["--port", &port.to_string(), "--server", server])
        .arg("--log")
        .arg(own.join("pgos-wire.log"))
        .arg("--token-file")
        .arg(own.join(account::TOKEN_FILE))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let social = Social { child, ini, before, after };
    fs::write(&social.ini, &social.after)?;
    Ok(social)
}

/// Run the second copy until it closes. Returns the game's exit code.
pub fn run(setup: &Setup, log: &mut fs::File) -> Result<i32, String> {
    let mut say = |text: String| {
        println!("{text}");
        let _ = writeln!(log, "{text}");
    };
    let n = setup.player;
    let root = &setup.root;
    if !(2..=9).contains(&n) {
        return Err("the player number is 2 to 9".into());
    }
    if !setup.game.join("RaidGame/Binaries/Win64/dwmapi.dll").is_file() {
        return Err("the game copy isn't modded: start the host first (Play)".into());
    }
    let server = server_address(root);
    if !answers(&server) {
        return Err(format!("no server answers at {server}: start the server first"));
    }
    let fail = |what: &str| {
        let what = what.to_string();
        move |e: io::Error| format!("{what}: {e}")
    };
    let prefix = prefix_of(setup);
    fs::create_dir_all(&prefix).map_err(fail("can't make the second prefix"))?;
    seed_steam_files(&setup.legacycompat, &prefix).map_err(fail("can't fill the second prefix"))?;
    let own = account::player_root(root, n)?;
    say(format!("player {n} joins {} on the server at {server}; its files are in {}", setup.addr, own.display()));

    let toggles = fs::read_to_string(root.join("config/linux_toggles.txt")).unwrap_or_default();
    let user = fs::read_to_string(root.join("config/linux_env.txt")).map(|t| parse_env_lines(&t)).unwrap_or_default();
    let mut env: Vec<(String, String)> = toggle_env(&toggles).into_iter().chain(game_env(&user, false)).collect();
    // it would cut the game off from the real Steam client
    env.retain(|(k, _)| k != STEAM_FIX);
    let prefix_text = prefix.display().to_string();
    env.extend(
        [
            ("PROTONPATH", setup.proton.display().to_string()),
            ("WINEPREFIX", prefix_text.clone()),
            ("STEAM_COMPAT_DATA_PATH", prefix_text),
            ("GAMEID", format!("umu-{APPID}")),
            ("SteamAppId", APPID.into()),
            ("SteamGameId", APPID.into()),
        ]
        .map(|(k, v)| (k.to_string(), v)),
    );
    let umu = |log: &dyn Fn() -> io::Result<fs::File>| -> io::Result<Command> {
        let mut cmd = Command::new(&setup.umu);
        cmd.env_remove(STEAM_FIX).envs(env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).stdout(log()?).stderr(log()?);
        Ok(cmd)
    };
    let log_path = root.join(format!("backend/joiner{n}_launch.log"));
    let append = || fs::OpenOptions::new().append(true).create(true).open(&log_path);

    real_steam(&prefix).map_err(fail("can't point the second copy at real Steam"))?;

    // its own bridge folder, so tools drive the copies apart, and its own %TEMP% for the game's one-instance lock
    let bridge = root.join(format!("bridge{n}"));
    let temp = root.join(format!("tmp{n}"));
    fs::create_dir_all(&bridge).and_then(|()| fs::create_dir_all(&temp)).map_err(fail("can't make its folders"))?;
    let flag = root.join("bridge/offline_backend");
    if flag.exists() {
        fs::copy(&flag, bridge.join("offline_backend")).map_err(fail("can't set up its bridge"))?;
    }
    // the mod joins the host once, at the menu (launch.lua reads and deletes coop_join.txt)
    let join = format!("{}\n", setup.addr);
    fs::create_dir_all(root.join("config"))
        .and_then(|()| fs::write(root.join("config/coop_join.txt"), &join))
        .and_then(|()| fs::write(root.join("config/coop_last.txt"), &join))
        .map_err(fail("can't write the address to join"))?;

    // with a server set, the two copies are two players: the game reads this address as it starts
    let _social = match account::server_url(root).map(|url| social(setup, &own, &url)) {
        Some(Ok(social)) => Some(social),
        Some(Err(e)) => {
            say(format!("no stand-in of its own, so it shows the first copy's account: {e}"));
            None
        }
        None => None,
    };

    let mut game = umu(&append).map_err(fail("can't write its log"))?;
    game.arg(setup.game.join(EXE_REL)).arg("-windowed");
    if let Some((w, h)) = setup.size {
        game.arg(format!("-ResX={w}")).arg(format!("-ResY={h}"));
    }
    game.arg("-nosplash").current_dir(&setup.game);
    game.env("PVE_BRIDGE", wine_path(&bridge) + "/")
        .env("PVE_BACKEND", wine_path(&own) + "/")
        .env("TMP", wine_path(&temp))
        .env("TEMP", wine_path(&temp))
        .env("TMPDIR", &temp)
        .env("WINEDLLOVERRIDES", dll_overrides(&std::env::var("WINEDLLOVERRIDES").unwrap_or_default()));
    let status = game.status().map_err(fail("can't start the game"))?;
    let code = status.code().unwrap_or(1);
    say(format!("the second copy exited with code {code}"));
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir;

    const INI: &str = "[pgos]\r\nsocket_base_url = ws://127.0.0.1:7352\r\nhttp_base_url = http://127.0.0.1:7352\r\nother = a://b\r\n";

    #[test]
    fn only_the_two_social_addresses_move() {
        let moved = point_social(INI, 7422);
        assert_eq!(moved, INI.replace("7352", "7422"));
    }

    fn setup(name: &str, backend: &str) -> Setup {
        let root = testdir(name);
        let game = root.join("game");
        for (path, text) in [
            ("game/RaidGame/Binaries/Win64/dwmapi.dll", "ue4ss"),
            ("bridge/gbe_steam.txt", ""),
            ("bridge/offline_backend", ""),
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fs::write(root.join("bridge/backend.txt"), backend).unwrap();
        fs::create_dir_all(root.join("backend")).unwrap();
        let umu = root.join("umu-run");
        let script = format!("#!/bin/sh\nenv > '{}'\n", root.join("seen").display());
        fs::write(&umu, script).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&umu, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        Setup {
            game,
            umu,
            proton: root.join("proton"),
            host_prefix: root.join("prefix"),
            legacycompat: root.join("legacy"),
            standin: root.join("pgos-standin"),
            player: 2,
            addr: "127.0.0.1".into(),
            size: None,
            root,
        }
    }

    fn log_of(setup: &Setup) -> fs::File {
        fs::File::create(setup.root.join("backend/joiner2_launch.log")).unwrap()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_second_copy_uses_real_steam_even_with_the_emulator_on() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let s = setup("second-run", &server.local_addr().unwrap().to_string());
        // what an earlier emulator start left in its prefix, and the setting the emulator needs
        let pfx = s.root.join("prefix-joiner2/pfx");
        fs::create_dir_all(&pfx).unwrap();
        let (left, _) = crate::prefixreg::point_steam_client("WINE REGISTRY Version 2\n");
        fs::write(pfx.join("user.reg"), left).unwrap();
        fs::create_dir_all(s.root.join("config")).unwrap();
        fs::write(s.root.join("config/linux_env.txt"), "PROTON_DISABLE_LSTEAMCLIENT=1\n").unwrap();

        assert_eq!(run(&s, &mut log_of(&s)), Ok(0));
        let reg = fs::read_to_string(pfx.join("user.reg")).unwrap();
        assert!(!reg.contains("steamemu"), "{reg}");
        assert_eq!(reg.matches("Program Files (x86)").count(), 2, "{reg}");
        let seen = fs::read_to_string(s.root.join("seen")).unwrap();
        assert!(!seen.contains("PROTON_DISABLE_LSTEAMCLIENT"), "{seen}");
        for wanted in ["PVE_BRIDGE=Z:", "PVE_BACKEND=Z:", "WINEDLLOVERRIDES=dwmapi=n,b"] {
            assert!(seen.contains(wanted), "{wanted}");
        }
        assert_eq!(line(&s.root.join("config/coop_join.txt")), "127.0.0.1");
    }

    #[test]
    fn no_server_no_start() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let s = setup("second-no-server", &format!("127.0.0.1:{port}"));
        assert!(run(&s, &mut log_of(&s)).unwrap_err().contains("start the server"));
        assert!(!s.root.join("seen").exists());
    }
}
