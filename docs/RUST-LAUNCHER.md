# Rust launcher (crates/pve-launcher)

The offline start is being moved off the inherited Python tooling onto Rust, per the
Rust-only-tooling rule. `crates/pve-launcher` ports the `scripts/pvemode.py direct-run`
launch path (the one the LINUX page and this repo's playtests use); stdlib-only Rust,
no dependencies.

## What it does (`run`)

Mirrors pvemode direct-run step for step, same config/bridge files, same swaps:

1. `recover()` — folder left offline by a killed game goes back to stock first.
2. pick the save (`--sid`, else `config/linux_save.txt`, else newest non-damaged slot).
3. `saves.activate` (settle → copy slot state + crew → stash-rows file → active_save.txt).
4. start the stand-in backend on 7350 when `bridge/offline_backend` is present.
5. `folder.offline()` — UE4SS + Mods copy (repo `mods/` overlaid on UE4SS's), `pveproject.lua`
   wine-path write, UE4SS.dll PE import patch (#161/UE4SS #345), intro swap, female pak
   overlay, `pgos_config.ini` rewrite (backend host/port, log level, title_id), GBE
   steamclient swap + `steam_settings` identity + prefix `user.reg` SteamClientDll64 point.
6. umu-run launch under the chosen Proton/prefix (`direct_env`: PROTONPATH, WINEPREFIX,
   GAMEID=umu-1789480, …), `WINEDLLOVERRIDES` dwmapi=n,b, game output into
   `backend/linux_launch.log`.
7. on exit: wait for the game to go, stop the stand-in, `folder.online()`, settle the save.

`online` and `status` subcommands cover the restore and the mode read.

## Deliberately not ported (other lanes own them)

- `steam-run` (Steam's `%command%` path), `joiner-run`, `install`, the GUI panel, save
  creation/editing — pvemode keeps owning those until their lanes move.
- The stand-in spawn stays on `backend/nakama_standin.py` (the existing backend entry
  point) until the Rust server (nakama-server/pgos-standin crates, slice30 lane) takes
  over port 7350; the launcher is Rust, the backend swap is the backend lane's job.
- Remote save authority (SAVE-AUTHORITY.md "remote" mode) — settle/activate do the local
  slot path only; `config/save_authority.txt` stays `local` for now.

## GUI decision: no Tauri — pure-Rust native window (egui lane)

The inherited GUI (`launcher/launcher.pyw`, ~2700 lines) is a Tkinter + Pillow window.
The Rust replacement will NOT be Tauri: Tauri wraps a web page in a native window and
drags in a whole web stack (webkit2gtk system packages on Linux, an HTML/JS frontend
build) — the opposite of the single-binary, std-only direction of this crate. The GUI
port will be a pure-Rust native window (egui/eframe: no system deps, Wayland-friendly)
reading/writing the same config files and driving the same engine steps this crate
already implements. The custom title art is re-drawn as an image resource, not re-coded.

## Steam identity section (GBE-supported, user-requested 2026-12-24)

GBE works on this install (the splash gate passes with the real identity), and the
bundled emu docs (`third-party/gbe_fork/extracted/release/README.release.md`) confirm
per-user identity support: `account_name` in `steam_settings/configs.user.ini`, and an
avatar image named `account_avatar` (png/jpg) in the GSE saves/settings folder, gated by
`enable_account_avatar=1` in `configs.main.ini` (avatars share over the local network).
The GUI will get a Steam-identity section: username, avatar picker, and (for friends
hosting/joining) their own SteamID so the backend's steam-auth storage keys match. Until
then `GBE_STEAM_ID` stays the user's real one and `account_name=MaraudersPvE`.

## 2026-12-24 user-vision alignment (checked against the bundled emu docs, not guesses)

- **GBE achievements / overlay / friends / invites: real.** `README.release.md`:
  `achievements.json` + `items.json` in `steam_settings` (optional `unlock_percentage`,
  shown in the overlay); overlay via `configs.overlay.ini` `enable_experimental_overlay=1`
  (SHIFT+TAB), achievement/friend-notification wavs, `auto_accept_invite.txt` (auto-accept
  from a SteamID list); server browsing returns the LAN list. The launcher can write/toggle
  these.
- **Steam username + password: no.** The bundled docs carry `account_name`, steamid and
  avatar only — the emulator never talks to real Steam, so there is nothing to log into.
  The identity section asks name + SteamID + avatar, which is exactly what the emu and the
  backend's storage keys consume.
- **GBE overlay ≠ the lobby's left rail.** The overlay is the emu's own SHIFT+TAB window;
  the unfinished left rail is the game's PGOS+Steam-hybrid social surface (the
  `SteamNakamaFriend`/`SteamPlatformFriend` pairing, pak-names census 2026-12-22). It
  completes via the backend supplying the friends/party/crew graph (slice30 social
  responder + h3 realtime push) while GBE keeps the Steam-side presence, so the client's
  correlation step sees both graphs.
- **Data lives on the backend server: yes, locked direction.** SAVE-AUTHORITY.md server-as-
  authority (saves API + host settle landed), backend = own Rust Nakama-compatible server
  (lite/full editions), guild/friend graph backend-supplied. Saves/stash/player/guild =
  server data; the game's own `.sav` files stay client settings only.
- **Fika-style package pick: already in the data model.** `launcher/saves.py`
  `create(gear, money, rows)` = starting stash/equipment/cash/stash-size options; the GUI
  lane surfaces it as a package picker beside the identity and server sections.
- **In-game options surface (upscaler + PvE toggles): native mod door first; GBE overlay
  extension is a possible later lane** (user idea 2026-12-24: "put the upscaler options
  and marauders pve options in there"). CORRECTION same day: the emulator source IS
  available — `github.com/Detanup01/gbe_fork` (fork of Goldberg's emulator, C++, with
  `overlay_experimental` and Win/Linux build scripts); our local `third-party/gbe_fork`
  carries only the compiled release 7z, and the "no source" claim was wrong at repo level.
  Extending the overlay is therefore possible, but it is a third-party Windows C++ build
  lane (the game loads a Windows DLL under Proton; the fork's Linux build does not produce
  that). The owned pipe for in-game settings stays the native control plane: the C++
  UE4SS mod door is live-verified and its spike already ships ImGui (the standard in-game
  overlay toolkit), matching the locked T9 plan ("settings surface rides the control
  plane + /raid-ai bridge"). Split: launcher GUI = pre-launch (identity/server/package);
  native in-game panel = live toggles; GBE overlay = bonus Steam-style surface, extension
  only as a queued option.

## Verification state

Built clean (`cargo build -p pve-launcher`); `status` smoke-tested against the live
install. The `run` path gets its first live boot on the next game start (the user's
session owns the running instance); pvemode stays the fallback until that boot passes.