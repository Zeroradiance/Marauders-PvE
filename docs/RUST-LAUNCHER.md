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

## Verification state

Built clean (`cargo build -p pve-launcher`); `status` smoke-tested against the live
install. The `run` path gets its first live boot on the next game start (the user's
session owns the running instance); pvemode stays the fallback until that boot passes.