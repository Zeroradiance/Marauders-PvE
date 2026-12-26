# Stage 1A: Own Game Copy and Safe Launch Implementation Plan

> 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The launcher plays from its own copy of the game, in its own Proton prefix, with its own player ID and the Steam fix built in. The Steam install is only read.

**Architecture:** New OS-neutral modules in a `pve_launcher` library (`crates/pve-launcher/src/lib.rs`), each tested on temporary folders. `main.rs` keeps the launch sequence and calls them.

**Tech Stack:** Rust 2021, `serde`, `serde_json`, `sha2`. No new tools.

**Spec:** `docs/superpowers/specs/2026-12-24-rust-rewrite-upscaling-design.md`, "1. Reliable core".

## Stage 1 is four plans

| Plan | Covers | State |
|---|---|---|
| **1A (this)** | Own game copy, own prefix, player ID, Steam fix, frame rate test | ready |
| 1B | Windows launch, Steam ownership check (needs a Windows cross-compiler installed) | later |
| 1C | Friends connecting, Docker image, dashboard screens. Today the launcher starts the **Python** stand-in, not the Rust server: 1C switches it | later |
| 1D | Tauri launcher, Proton downloads, Linux settings | later |

## Global Constraints

- The Steam install is only read once it is back to stock. Never write into a linked file.
- Linked files are exactly: `RaidGame/Content/Paks/pakchunk0-WindowsNoEditor.pak` and `.sig`. Everything else is a real copy.
- Steam app ID `1789480`. Game exe `RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe`.
- `PROTON_DISABLE_LSTEAMCLIENT=1` is always set when the emulator is on (`bridge/gbe_steam.txt` exists).
- No patching of the game's exe or protections.
- Never start the game without the user's explicit go-ahead.
- Commit locally on `rust-rewrite`; never push. Never commit game files, publisher art or keys.
- Modules under `lib.rs` use no Linux-only APIs outside `#[cfg(unix)]`.

## Review Focus

1. The Steam folder is already modded (it is today): mod files must not reach the copy, and the old restore runs first. Tasks 2, 6.
2. Steam library on a different drive from the copy, or a filesystem without links: falls back, never fails silently. Task 2.
3. Copy interrupted (power off, disk full): the next run finishes it; a half copy is never launched. Task 2.
4. Steam updates the game: changed files, including the linked pak, are refreshed. Task 2.
5. A brand new prefix has no Steam registry keys, or no registry at all: the first PLAY still works. Task 5.

---

### Task 1: Find the game in Steam

**Files:**
- Create: `crates/pve-launcher/src/lib.rs` (`pub mod steam;`, plus a `testdir(name) -> PathBuf` test helper making a fresh folder under `std::env::temp_dir()`)
- Create: `crates/pve-launcher/src/steam.rs`

**Interfaces:**
- Produces:
  - `pub struct SteamGame { pub dir: PathBuf, pub library: PathBuf, pub build_id: String }`
  - `pub fn library_folders(vdf: &str) -> Vec<PathBuf>` (move from `main.rs`; `proton_dirs` calls this one)
  - `pub fn parse_manifest(acf: &str) -> Option<(String, String)>` returning `(installdir, buildid)`
  - `pub fn find_game(steam_roots: &[PathBuf], app_id: &str) -> Option<SteamGame>`

- [ ] **Step 1: Write the failing tests** in `steam.rs`

```rust
#[test]
fn manifest_gives_installdir_and_build() {
    let acf = "\"AppState\"\n{\n\t\"installdir\"\t\t\"PHtest\"\n\t\"buildid\"\t\t\"15398774\"\n}";
    assert_eq!(parse_manifest(acf), Some(("PHtest".into(), "15398774".into())));
}

#[test]
fn finds_the_game_in_a_second_library() {
    // root/steamapps/libraryfolders.vdf lists `lib`; lib holds appmanifest_1789480.acf
    // and steamapps/common/PHtest/<exe>
    let found = find_game(&[root.clone()], "1789480").unwrap();
    assert_eq!(found.dir, lib.join("steamapps/common/PHtest"));
    assert_eq!(found.build_id, "15398774");
}

#[test]
fn manifest_without_the_exe_is_not_a_game() {
    assert!(find_game(&[root], "1789480").is_none());
}
```

- [ ] **Step 2:** Run `cargo test -p pve-launcher --offline`. Expected: FAIL to compile, `find_game` not found.
- [ ] **Step 3:** Implement the three functions.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** `git add crates/pve-launcher && git commit -m "pve-launcher: find the game through Steam's library files"`

### Task 2: Build the launcher's own copy

**Files:**
- Create: `crates/pve-launcher/src/gamecopy.rs`
- Modify: `crates/pve-launcher/Cargo.toml` (`serde` with `derive`, `serde_json`, `sha2 = "0.10"`), `src/lib.rs`

**Interfaces:**
- Consumes: `SteamGame`
- Produces:
  - `pub struct CopyReport { pub linked: u32, pub copied: u32, pub unchanged: u32, pub removed: u32 }`
  - `pub enum CopyError { SourceMissing(PathBuf), UnsafeDestination(PathBuf), Io { path: PathBuf, error: io::Error } }` with `Display` naming the path and what to do
  - `pub type Linker = dyn Fn(&Path, &Path) -> io::Result<()>;`
  - `pub fn system_link(src: &Path, dst: &Path) -> io::Result<()>`: hard link, then on Unix a symlink
  - `pub fn ensure_copy(game: &SteamGame, dest: &Path, link: &Linker) -> Result<CopyReport, CopyError>` (if `link` fails, copy)
  - `pub fn is_mod_leftover(rel: &str) -> bool`: the `ADDED` list from `main.rs` (move it here as `pub const ADDED`), `steam_settings/`, `*.dmp`, `*.log`, `*.proxy11`, `imgui.ini`
  - Manifest `dest/.pve-copy.json`: `{ build_id, source, exe_sha256, files: { rel: { len, mtime, linked } } }`, written last by rename. `dest/.pve-copy.partial` exists while copying.

Unchanged means the **source** file's length and mtime match the manifest, so files the launcher changed in the copy are left alone. Files are written with copy-to-temporary then rename, which never writes through a link.

- [ ] **Step 1: Write the failing tests.** `fixture()` returns a `SteamGame` with the exe, the pak, the sig, `RaidGame/Binaries/pgos_res/pgos_config.ini` and `RaidGame/Binaries/Win64/nakama-cpp.dll`.

```rust
#[test]
fn links_only_the_pak_and_copies_the_rest() {
    let r = ensure_copy(&game, &dest, &system_link).unwrap();
    assert_eq!((r.linked, r.copied), (2, 3));
}

#[test]
fn changing_a_copied_file_leaves_steam_untouched() {
    ensure_copy(&game, &dest, &system_link).unwrap();
    std::fs::write(dest.join(INI), "changed").unwrap();
    assert_eq!(std::fs::read_to_string(game.dir.join(INI)).unwrap(), "original");
    ensure_copy(&game, &dest, &system_link).unwrap();
    assert_eq!(std::fs::read_to_string(dest.join(INI)).unwrap(), "changed");
}

#[test]
fn mod_leftovers_are_not_copied() {
    // source also holds Win64/dwmapi.dll, Win64/Mods/x.lua, Win64/crash_1.dmp
    ensure_copy(&game, &dest, &system_link).unwrap();
    assert!(!dest.join("RaidGame/Binaries/Win64/dwmapi.dll").exists());
    assert!(!dest.join("RaidGame/Binaries/Win64/Mods").exists());
}

#[test]
fn falls_back_to_copying_when_linking_fails() {
    let no = |_: &Path, _: &Path| Err(io::Error::other("cross-device"));
    let r = ensure_copy(&game, &dest, &no).unwrap();
    assert_eq!((r.linked, r.copied), (0, 5));
}

#[test]
fn finishes_an_interrupted_copy() {
    ensure_copy(&game, &dest, &system_link).unwrap();
    std::fs::remove_file(dest.join(".pve-copy.json")).unwrap();
    std::fs::write(dest.join(".pve-copy.partial"), "").unwrap();
    std::fs::remove_file(dest.join(INI)).unwrap();
    ensure_copy(&game, &dest, &system_link).unwrap();
    assert!(dest.join(INI).is_file() && dest.join(".pve-copy.json").is_file());
}

#[test]
fn a_steam_update_refreshes_the_linked_pak() {
    ensure_copy(&game, &dest, &system_link).unwrap();
    // Steam replaces files, it does not edit them in place
    std::fs::remove_file(game.dir.join(PAK)).unwrap();
    std::fs::write(game.dir.join(PAK), "new bigger pak").unwrap();
    ensure_copy(&game, &dest, &system_link).unwrap();
    assert_eq!(std::fs::read_to_string(dest.join(PAK)).unwrap(), "new bigger pak");
}

#[test]
fn refuses_unsafe_destinations() {
    for bad in [game.dir.clone(), game.dir.join("inside"), non_empty_folder_without_our_marker] {
        assert!(matches!(ensure_copy(&game, &bad, &system_link),
                         Err(CopyError::UnsafeDestination(_))));
    }
}
```

- [ ] **Step 2:** `cargo test -p pve-launcher --offline gamecopy`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement. Compare canonical paths for the destination checks.
- [ ] **Step 4:** Same command. Expected: 7 passed.
- [ ] **Step 5:** `git add crates/pve-launcher Cargo.lock && git commit -m "pve-launcher: build our own game copy, linking only the pak"`

### Task 3: One player ID per install

**Files:** Create `crates/pve-launcher/src/player.rs`; modify `src/lib.rs`, `src/main.rs` (`gbe_reg_point`, `gbe_steam`: replace `GBE_STEAM_ID`). (`config/` is already ignored by git.)

**Interfaces:** Produces `pub fn player_id(root: &Path) -> io::Result<u64>`: reads `config/player_id.txt`; if missing or invalid, creates one in `76561197960265729..=76561197960265728 + u32::MAX`. Randomness from `std::hash::RandomState` hashing the time.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn id_is_valid_and_stays_the_same() {
    let a = player_id(&root).unwrap();
    assert!(a > 76561197960265728 && a <= 76561197960265728 + u32::MAX as u64);
    assert_eq!(player_id(&root).unwrap(), a);
}
#[test]
fn two_installs_differ() { assert_ne!(player_id(&a).unwrap(), player_id(&b).unwrap()); }
#[test]
fn rubbish_in_the_file_is_replaced() { /* file holds "abc" -> valid id */ }
```

- [ ] **Step 2:** `cargo test -p pve-launcher --offline player`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement and wire into both `configs.user.ini` writes; delete `GBE_STEAM_ID`.
- [ ] **Step 4:** Same command. Expected: 3 passed; `grep -rn 76561190000000000 crates/pve-launcher` prints nothing.
- [ ] **Step 5:** `git commit -am "pve-launcher: a player ID of its own per install"` (after `git add` of the new file)

### Task 4: The Steam fix cannot be lost

**Files:** Create `crates/pve-launcher/src/launchenv.rs`; modify `src/lib.rs`, `src/main.rs` (`run`).

**Interfaces:** Produces `pub fn game_env(user: &[(String, String)], emulator: bool) -> Vec<(String, String)>`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn emulator_forces_the_fix_over_the_users_value() {
    let env = game_env(&[("PROTON_DISABLE_LSTEAMCLIENT".into(), "0".into()),
                         ("WINEDEBUG".into(), "-all".into())], true);
    let v: Vec<_> = env.iter().filter(|(k, _)| k == "PROTON_DISABLE_LSTEAMCLIENT").collect();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].1, "1");
    assert!(env.contains(&("WINEDEBUG".into(), "-all".into())));
}
#[test]
fn without_the_emulator_the_users_values_are_left_alone() {
    let user = [("A".to_string(), "1".to_string())];
    assert_eq!(game_env(&user, false), user.to_vec());
}
```

- [ ] **Step 2:** `cargo test -p pve-launcher --offline launchenv`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement; in `run`, apply `game_env(&extra_env, app.root("bridge/gbe_steam.txt").is_file())`.
- [ ] **Step 4:** Same command. Expected: 2 passed.
- [ ] **Step 5:** `git commit -m "pve-launcher: always set the Steam fix with the emulator on"`

### Task 5: A new prefix of our own works first time

**Files:** Create `crates/pve-launcher/src/prefixreg.rs`; modify `src/lib.rs`, `src/main.rs` (`gbe_reg_point`, `gbe_reg_restore`, `chosen_prefix`, `run`).

**Interfaces:**
- `pub struct Previous { pub dll64: Option<String>, pub dll32: Option<String> }` (whole original lines)
- `pub fn point_steam_client(reg: &str) -> (String, Previous)`: sets both values under `[Software\\Valve\\Steam\\ActiveProcess]` to `C:\\steamemu\\...`, adding the values or the section when absent
- `pub fn restore_steam_client(reg: &str, previous: &Previous) -> String`: puts originals back; removes values that were absent
- `pub fn needs_init(prefix: &Path) -> bool`: true without `pfx/user.reg`
- `chosen_prefix`: `config/linux_prefix.txt` if set, otherwise `<root>/prefix` (no longer Steam's compatdata)
- `run`: if `needs_init`, run `umu-run wineboot -u` with the same `PROTONPATH`, `WINEPREFIX`, `GAMEID`, and stop with a message if `user.reg` still does not exist

- [ ] **Step 1: Write the failing tests** with registry text fixtures: (a) both values present, (b) section present, values absent, (c) no section.

```rust
#[test]
fn sets_both_values_in_every_shape_of_registry() {
    for reg in [BOTH, SECTION_ONLY, NO_SECTION] {
        let (out, _) = point_steam_client(reg);
        assert_eq!(out.matches(r#""SteamClientDll64"="C:\\steamemu\\steamclient64.dll""#).count(), 1);
        assert_eq!(out.matches(r#""SteamClientDll"="C:\\steamemu\\steamclient.dll""#).count(), 1);
    }
}
#[test]
fn restore_gives_back_the_original_values() {
    for reg in [BOTH, SECTION_ONLY] {
        let (out, prev) = point_steam_client(reg);
        assert_eq!(restore_steam_client(&out, &prev).trim_end(), reg.trim_end());
    }
}
#[test]
fn a_prefix_without_a_registry_needs_setting_up() { assert!(needs_init(&empty_dir)); }
```

- [ ] **Step 2:** `cargo test -p pve-launcher --offline prefixreg`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement. Keep the existing backup files (`backup/gbe_steamclient_reg.txt`, `..32_reg.txt`); an empty file means the value was absent.
- [ ] **Step 4:** Same command. Expected: 3 passed.
- [ ] **Step 5:** `git commit -m "pve-launcher: own Proton prefix, set up on first run"`

### Task 6: Play from the copy

**Files:** Modify `crates/pve-launcher/src/main.rs`, `.gitignore` (add `prefix/`).

**Interfaces:**
- Copy location: first line of `config/game_copy.txt`, else `<library>/marauders-pve/game` (same drive as Steam, so linking works); the path used is written back to that file
- `fn own_game(app: &mut App) -> Result<PathBuf, String>`: find the Steam game (fall back to `config/game_path.txt`); refuse while the game runs; if `backup/offline_applied` names the Steam folder, run `folder_online` on it first; then `ensure_copy`
- `run` uses `own_game` wherever it used `read_game`; `folder_offline`/`folder_online` act on the copy
- New command `pve-launcher copy`: runs `own_game`, prints the `CopyReport`, never starts the game
- `config/game_path.txt` keeps meaning the Steam folder (the current window reads it)

- [ ] **Step 1: Write the failing test** `tests/copy_command.rs`: a fake root (`config/game_path.txt`, `config/game_copy.txt`) and fake game; run the built binary with `copy`, with `HOME` set to an empty folder.

```rust
assert!(out.status.success());
assert!(copy.join(EXE_REL).is_file());
assert_eq!(snapshot(&steam_game), before); // every path, length and content unchanged
```

- [ ] **Step 2:** `cargo test -p pve-launcher --offline --test copy_command`. Expected: FAIL, unknown command `copy`.
- [ ] **Step 3:** Implement `own_game` and the command; print `CopyError` text on failure and exit 1.
- [ ] **Step 4:** `cargo test --workspace --offline`. Expected: all pass, none fewer than the 320 passing today.
- [ ] **Step 5:** `cargo build --release --offline -p pve-launcher`, then `git commit -m "pve-launcher: play from our own game copy"`

### Task 7: Prove it on the real game (with the user)

**Files:** Modify `docs/HANDOFF.md` (short entry: what was proven, date, frame rates).

The order matters: the first `copy` undoes the old offline state in the Steam folder, so it comes before
Steam's check and the "before" list. The Rust server must already be listening on port 7350.

- [ ] **Step 1:** `target/release/pve-launcher copy`. Expected: `linked 2`, no error, `backup/offline_applied` gone.
- [ ] **Step 2:** Ask the user to run Steam's "Verify integrity of game files" once.
- [ ] **Step 3:** `target/release/pve-launcher copy` again (picks up what Steam repaired), then record the Steam
  folder: `find "$GAME" -type f -printf '%P %s %T@\n' | sort > steam-before.txt` (in the scratch folder).
- [ ] **Step 4:** With the user's OK, empty `config/linux_prefix.txt` (it names Steam's prefix today), so the
  launcher's own prefix is tested.
- [ ] **Step 5:** **Ask before starting the game.** User presses PLAY. Expected: reaches the lobby with no
  Steam error. Then repeat the list into `steam-after.txt` and `diff`. Expected: no output.
- [ ] **Step 6:** If the lobby fails in the new prefix, write Steam's compatdata path into `config/linux_prefix.txt`, retry, and record which worked.
- [ ] **Step 7:** Frame rate: two raids in one session, then one with `PvEDirector : 0` in `config/mods.txt` (restore after). Record fps on foot and flying for each.
- [ ] **Step 8:** `git add docs/HANDOFF.md && git commit -m "docs: own game copy proven; raid frame rates"`
