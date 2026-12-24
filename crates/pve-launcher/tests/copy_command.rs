//! `pve-launcher copy` against a made-up install. The binary is run from inside the made-up project
//! folder, so it can never find the real one.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;

const EXE: &str = "RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe";
const PAK: &str = "RaidGame/Content/Paks/pakchunk0-WindowsNoEditor.pak";
/// Copying a program while another test starts one makes Linux refuse to run it.
static SPAWN: Mutex<()> = Mutex::new(());

fn put(base: &Path, rel: &str, text: &str) {
    let p = base.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// (project root, Steam game folder, copy folder)
fn fake_install(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("pve-copy-cmd-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let root = base.join("project");
    let game = base.join("library/steamapps/common/PHtest");
    let copy = base.join("library/marauders-pve/game");
    put(&game, EXE, "exe");
    put(&game, PAK, "pak");
    put(&root, "config/game_path.txt", &format!("{}\n", game.display()));
    put(&root, "config/game_copy.txt", &format!("{}\n", copy.display()));
    fs::create_dir_all(base.join("home")).unwrap();
    (root, game, copy)
}

fn run_copy(root: &Path) -> Output {
    launcher(root, "copy")
}

fn launcher(root: &Path, command: &str) -> Output {
    let _one = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
    let exe = root.join("pve-launcher");
    fs::copy(env!("CARGO_BIN_EXE_pve-launcher"), &exe).unwrap();
    Command::new(exe)
        .arg(command)
        .current_dir(root)
        .env("HOME", root.parent().unwrap().join("home"))
        .output()
        .unwrap()
}

/// Every file with its content.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.insert(p.clone(), fs::read(p).unwrap());
            }
        }
    }
    out
}

#[test]
fn copy_builds_our_copy_and_leaves_steam_as_it_was() {
    let (root, steam_game, copy) = fake_install("clean");
    let before = snapshot(&steam_game);
    let out = run_copy(&root);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    assert!(copy.join(EXE).is_file());
    assert_eq!(snapshot(&steam_game), before);
}

#[test]
fn a_modded_steam_folder_is_put_back_before_copying() {
    let (root, steam_game, copy) = fake_install("modded");
    put(&steam_game, "RaidGame/Binaries/Win64/dwmapi.dll", "mod");
    put(&root, "backup/offline_applied", &format!("{}\n", steam_game.display()));
    let out = run_copy(&root);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    assert!(!steam_game.join("RaidGame/Binaries/Win64/dwmapi.dll").exists());
    assert!(!copy.join("RaidGame/Binaries/Win64/dwmapi.dll").exists());
    assert!(!root.join("backup/offline_applied").exists(), "restored once, not on every start");
}

#[test]
fn an_unsafe_copy_folder_is_refused_with_a_message() {
    let (root, steam_game, _) = fake_install("unsafe");
    put(&root, "config/game_copy.txt", &format!("{}\n", steam_game.display()));
    let out = run_copy(&root);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("won't build the game copy"));
}

const INI: &str = "RaidGame/Binaries/pgos_res/pgos_config.ini";
const STOCK: &str = "http_base_url = https://stock\n";
const MODDED: &str = "http_base_url = http://127.0.0.1:7351\n";

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn read(p: PathBuf) -> String {
    fs::read_to_string(p).unwrap()
}

#[test]
fn online_never_touches_a_folder_that_is_not_our_copy() {
    let (root, steam_game, _) = fake_install("online-steam");
    put(&root, "config/game_copy.txt", &format!("{}\n", steam_game.display()));
    put(&steam_game, "RaidGame/Binaries/Win64/Mods/mine.lua", "the user's");
    put(&steam_game, INI, STOCK);
    put(&root, "backup/pgos_config.ini.original", "older");
    let before = snapshot(&steam_game);
    let out = launcher(&root, "online");
    assert_eq!(snapshot(&steam_game), before, "{}", said(&out));
}

#[test]
fn recovery_puts_back_only_what_we_changed() {
    for (name, now, want) in [("stock-newer", "http_base_url = https://newer\n", "http_base_url = https://newer\n"), ("still-modded", MODDED, STOCK)] {
        let (root, steam_game, _) = fake_install(name);
        put(&steam_game, INI, now);
        put(&root, "backup/pgos_config.ini.original", STOCK);
        put(&root, "backup/offline_applied", &format!("{}\n", steam_game.display()));
        let out = run_copy(&root);
        assert!(out.status.success(), "{}", said(&out));
        assert_eq!(read(steam_game.join(INI)), want, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn a_restore_that_fails_keeps_the_marker_and_stops() {
    use std::os::unix::fs::PermissionsExt;
    let (root, steam_game, copy) = fake_install("restore-fails");
    put(&steam_game, INI, MODDED);
    put(&root, "backup/pgos_config.ini.original", STOCK);
    put(&root, "backup/offline_applied", &format!("{}\n", steam_game.display()));
    let dir = steam_game.join(INI).parent().unwrap().to_path_buf();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let out = run_copy(&root);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!out.status.success(), "{}", said(&out));
    assert!(root.join("backup/offline_applied").is_file());
    assert!(!copy.exists());
}

#[test]
fn a_marked_folder_that_cannot_be_found_stops_the_launcher() {
    let (root, _, copy) = fake_install("marker-gone");
    put(&root, "backup/offline_applied", "/nowhere/PHtest\n");
    let out = run_copy(&root);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(root.join("backup/offline_applied").is_file());
    // our own copy having been deleted is no reason to stop
    put(&root, "backup/offline_applied", &format!("{}\n", copy.display()));
    let out = run_copy(&root);
    assert!(out.status.success(), "{}", said(&out));
    assert!(!root.join("backup/offline_applied").exists());
}

#[test]
fn a_steam_update_survives_putting_the_copy_back() {
    let (root, steam_game, copy) = fake_install("ini-update");
    put(&steam_game, INI, STOCK);
    put(&root, "backup/pgos_config.ini.original", STOCK);
    assert!(run_copy(&root).status.success());
    put(&steam_game, INI, "http_base_url = https://after-the-update\n");
    assert!(run_copy(&root).status.success());
    put(&copy, INI, MODDED);
    let out = launcher(&root, "online");
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(read(copy.join(INI)), "http_base_url = https://after-the-update\n");
}

#[test]
fn registry_values_go_back_to_the_prefix_they_came_from() {
    let (root, _, _) = fake_install("old-prefix");
    assert!(run_copy(&root).status.success());
    let old = root.join("old-prefix");
    let section = "[Software\\\\Valve\\\\Steam\\\\ActiveProcess] 1\n";
    let ours = r#""SteamClientDll64"="C:\\steamemu\\steamclient64.dll""#;
    put(&old, "pfx/user.reg", &format!("{section}{ours}\n"));
    put(&root, "backup/gbe_steamclient_reg.txt", "\"SteamClientDll64\"=\"theirs\"\n");
    put(&root, "backup/gbe_prefix.txt", &format!("{}\n", old.display()));
    let out = launcher(&root, "online");
    assert!(out.status.success(), "{}", said(&out));
    assert!(read(old.join("pfx/user.reg")).contains("theirs"));
}

#[test]
fn a_second_launcher_is_refused() {
    let (root, _, copy) = fake_install("two");
    fs::create_dir_all(root.join("backup")).unwrap();
    let lock = fs::File::create(root.join("backup/launcher.lock")).unwrap();
    lock.lock().unwrap();
    let out = run_copy(&root);
    assert!(!out.status.success());
    assert!(said(&out).contains("already running"), "{}", said(&out));
    assert!(!copy.exists());
}

/// Stands in for umu-run, Proton and Wine: an outdated prefix is updated before anything runs in it,
/// and the update writes Proton's own Steam client values over whatever is there.
const FAKE_UMU: &str = r##"#!/bin/sh
inf="$PROTONPATH/files/share/wine/wine.inf"
reg="$WINEPREFIX/pfx/user.reg"
stamp="$WINEPREFIX/pfx/.update-timestamp"
if [ "$1" = wineboot ] || [ "$(cat "$stamp")" != "$(stat -c %Y "$inf")" ]; then
    printf '%s\n' '[Software\\Valve\\Steam\\ActiveProcess] 1' '"SteamClientDll64"="proton own"' > "$reg"
    printf %s "$(stat -c %Y "$inf")" > "$stamp"
fi
[ "$1" = wineboot ] || cp "$reg" "$WINEPREFIX/reg-the-game-saw"
"##;

#[cfg(unix)]
#[test]
fn an_outdated_prefix_is_updated_before_the_registry_is_edited() {
    use std::os::unix::fs::PermissionsExt;
    let (root, _, _) = fake_install("outdated-prefix");
    let base = root.parent().unwrap().to_path_buf();
    let (proton, prefix) = (base.join("proton"), base.join("prefix"));
    put(&proton, "proton", "");
    put(&proton, "files/share/wine/wine.inf", "");
    put(&prefix, "pfx/user.reg", "old\n");
    put(&prefix, "pfx/.update-timestamp", "1");
    put(&root, "config/linux_proton.txt", &format!("{}\n", proton.display()));
    put(&root, "config/linux_prefix.txt", &format!("{}\n", prefix.display()));
    put(&root, "bridge/gbe_steam.txt", "1\n");
    put(&root, "third-party/gbe_fork/extracted/release/steamclient_experimental/steamclient64.dll", "emu");
    put(&root, "backend/saves/s1/state.json", r#"{"playerstats": 1, "inventory": 1}"#);
    put(&base, "bin/umu-run", FAKE_UMU);
    fs::set_permissions(base.join("bin/umu-run"), fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!("{}:{}", base.join("bin").display(), std::env::var("PATH").unwrap());
    let out = {
        let _one = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        let exe = root.join("pve-launcher");
        fs::copy(env!("CARGO_BIN_EXE_pve-launcher"), &exe).unwrap();
        Command::new(exe)
            .arg("run")
            .current_dir(&root)
            .env("HOME", base.join("home"))
            .env("PATH", path)
            .output()
            .unwrap()
    };
    assert!(out.status.success(), "{}", said(&out));
    let saw = read(prefix.join("reg-the-game-saw"));
    assert!(saw.contains("steamemu"), "{saw}\n{}", said(&out));
}
