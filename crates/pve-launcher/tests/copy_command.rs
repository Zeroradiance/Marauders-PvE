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
    let _one = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
    let exe = root.join("pve-launcher");
    fs::copy(env!("CARGO_BIN_EXE_pve-launcher"), &exe).unwrap();
    Command::new(exe)
        .arg("copy")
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
