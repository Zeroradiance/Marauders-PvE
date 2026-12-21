# Two-client dev rig: testing and packet inspection

Two copies of the game on one machine — one hosts, the other joins — used as the development testing rig:
the join flow, the offline backend stand-in, and packet inspection. [COOP.md](COOP.md) covers the same
setup from the player's side (playing together); this file is for the person changing code.

The 2026-12-21 join test ran on exactly this rig and PASSED (the joiner joined the host's raid over
`127.0.0.1` and stayed — no bounce). The engineering trail is in NOTES.md under *Join-test attempt 1*
and *Join-bounce test RESULT*.

## Starting the two copies

| | Host | Joiner |
|---|---|---|
| Linux | launcher > LINUX > PLAY (or PLAY WITHOUT STEAM), then START RAID | launcher > LINUX > **START SECOND COPY** (`python3 scripts/pvemode.py joiner-run --n 2 --addr 127.0.0.1`) |
| Windows | launcher > CO-OP > Host on, PLAY, then START RAID | `powershell -File scripts\launch-joiner.ps1 -N 2`, then once its menu is up: `scripts/bsend.sh bridge2 join` |

`joiner-run` writes the join note itself: `config/coop_join.txt` (the address to join), which the mod's
`launch.lua` reads and deletes once, at the menu. **The host must be IN A RAID when that note exists** —
any instance sitting at the main menu reads and deletes the note, so a host at the menu eats its own join
(#201; the per-joiner fix is deferred).

## What each copy gets

| Piece | Host | Joiner |
|---|---|---|
| Save / stash | the selected save | `backend/joiners/<N>/` — its own, so gear never crosses over |
| Backend stand-in | port 7350 | port `7349 + N` (same scheme as `launch-joiner.ps1`, so reports read the same on both OSes) |
| Command bridge | `bridge/` | `bridge<N>/` |
| Temp dir (single-instance lock) | system temp | `tmp<N>/` |
| Wine prefix (Linux) | the one the LINUX page picked | its own, `compatdata/<appid>-joiner<N>` (`pvemode.py joiner_prefix`) — the host's wineserver holds the shared prefix's `pfx.lock` while its game runs, so a shared prefix deadlocks the joiner's wineserver in `fcntl_setlk` (#201) |
| Steam client files (Linux) | Proton copies them on first launch | `seed_prefix_steam_files` copies the `legacycompat` Steam set in automatically — a brand-new prefix without `steamclient64.dll` boots and exits 255 (#201) |
| Logs | `backend/linux_launch.log` | `backend/joiner<N>_launch.log` |

Each copy also writes its own `UE4SS.log` inside the game folder's log area; `pvenet.log` lists the modules
it hooked, but only exists if a `capture/` folder does.

## Talking to a copy while it runs

`scripts/bsend.sh <bridge> <command>` sends `"status"`, `"lua <code>"` etc. into the running game through
the PvEBridge mod; replies land in `bridge/out.txt`. Use `bridge2` (or `bridge<N>`) for the joiner.

## Watching and capturing

- `UE4SS.log` per copy — mod lifecycle, hook errors, the `co-op: joining …` / `aboard after Ns` lines.
- `capture/pvenet.log` — created only when a `capture/` folder exists; lists hooked modules.
- `capture/winhttp-<time>.jsonl` — one JSON per finished backend request (host, verb, path, headers with
  the Authorization header masked, bodies, status).

**`capture/` can contain live session tokens** (auth headers, account JSON). Never commit it or share it
outside the machine; it is gitignored for that reason.

## Packet inspection

The network diagnostics are small C DLLs in [native/](../native/README.md) — build them with the command
in each file's header comment (MinGW-w64; only the two DLLs needed to play are committed, so build the
diagnostics yourself):

| Tool | What it does |
|---|---|
| `pveudp.c` → `pveudp.dll` | IAT-hooks the game exe's `sendto`/`recvfrom`/`WSASendTo`/`WSARecvFrom` and logs every UDP datagram to or from `127.0.0.1` as hex to `capture/udp-<pid>.log` (stops after 4000 packets). Inject with `tracelaunch.exe -p <pid> pveudp.dll`. Use it to watch the co-op handshake and any rejection the host sends back. |
| `scripts/udpstr.py` | Decodes that log: UE4 packets are bit streams, so it re-aligns each packet at all 8 bit shifts and prints printable ASCII runs (≥ minlen, default 6) with time, direction and port. `python -I scripts/udpstr.py capture/udp-<pid>.log` |
| `pveeac.c` | Logs the EOS anti-cheat SERVER calls the game makes. |
| `pvetrace.c` / `pvestacks.c` | Stacks of a hung process — how the "second copy quits" and join-bounce sessions were read. |
| `vtprobe.c` | Finds engine objects by vtable, samples a net connection on a shared clock, and logs hardware watch/execute breakpoints with the call stack (#26 co-op research). |

These inject into a Windows process, so on Linux they apply to the game under Proton via `tracelaunch`;
the Linux two-copy rig as tested on 2026-12-21 was observed through the logs and bridge commands above.

## Gotchas found building this rig (#201, 2026-12-21)

1. **Host at the menu eats the join note** — `joinPending` has no host/joiner distinction; the host must
   be in a raid when `coop_join.txt` is written.
2. **Shared prefix deadlocks** — the host's wineserver holds `pfx.lock` while its game runs; the joiner
   needs `joiner_prefix(n)`, its own `compatdata/<appid>-joiner<N>`.
3. **Fresh prefix exits 255** — a brand-new prefix has no `steamclient64.dll` (Proton's legacycompat copy
   block doesn't fire for it); `seed_prefix_steam_files` seeds it automatically now.
4. **Broken `steamclient64.dll` recurs** — see NOTES.md: re-copy from `~/.local/share/Steam/legacycompat/`.

## Pointers

- [COOP.md](COOP.md) — co-op setup, two PCs or one, troubleshooting (player-facing).
- [native/README.md](../native/README.md) — what each native helper does, how to build.
- [scripts/README.md](../scripts/README.md) — every script in one table.
- NOTES.md — *Join-test attempt 1*, *Join-bounce test RESULT: the joiner joined and stayed — NO BOUNCE*.