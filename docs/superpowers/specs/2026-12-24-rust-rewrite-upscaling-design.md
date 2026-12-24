# Design: releasable core, Rust mod, upscaling, mod support

Date: 2026-12-24. Status: **approved 2026-12-24.** Nothing here is built yet.

## Why

Marauders PvE that the owner, their friends and later the public can run: self-hosted, no official
servers, press PLAY and it works. Preservation of a game people paid for.

## Goals

- Windows and Linux are both supported. Today the Rust launcher only handles Linux (it starts the
  game through `umu-run`), so Windows launch support has to be written.
- A backend that runs on the player's own PC, or self-hosted on a server in Docker, as Fika does.
- Bots run away from the players' PCs where possible, so clients do less work.
- A launcher and server that start reliably on a fresh PC.
- The PvE mod's game logic in Rust, not Lua (including the community mod's Lua).
- FSR 2/3/4, XeSS and DLSS upscaling; frame generation later.
- Mod support for players.

## As close to the original game as possible (user, 2026-12-24)

- The game's own screens and menus stay as they shipped. The mod adds no buttons or tabs to them.
- What is specific to Marauders PvE (bots, crew, tuning, debug) is controlled from our own overlay on top of the
  game. The overlay is not designed yet.
- The mod's lobby tabs and title SETTINGS button stay until the overlay can do their jobs, then go.

## Not goals, and things that would make this a failure

- Not a crack: no patching of the game's protections or its executable.
- No half-ported system where Rust and Lua both drive the same thing.
- No public download containing Epic source or UEPseudo headers, or game files.

## Order of work

Each stage ends in something playable. Each later stage gets its own detailed plan.

### 1. Reliable core

- **Own copy of the game.** The Steam install is only read. The launcher finds it from Steam's
  library files, and builds its own game folder: real copies of everything we change or add beside,
  links to the large untouched pak files (full copy when linking is not possible). Never write into a
  linked file. About 11 GB if copied in full. This replaces today's swap-and-restore of the Steam
  folder. It also uses its own Proton prefix instead of Steam's.
- **Ownership check at setup:** with Steam running, ask Steam whether this account owns app 1789480,
  and record the game build and file hashes. Steam's manifest file alone only shows an install and
  can be faked. Later play works without Steam.
- **Linux settings, as in Faugus Launcher** (MIT; reference for sources and layout):
  - Download, pick and remove Proton builds: GE-Proton, Proton-CachyOS, DW-Proton and
    nanomatters' CachyOS build. Installed into Steam's `compatibilitytools.d`, so builds are shared.
    Also list builds already installed, such as Proton-Wineland.
  - Verify each download against the release's published SHA-256, and mark builds we have tested
    with Marauders.
  - Toggles for MangoHud, GameMode and Wayland; a free environment-variable editor; launch
    arguments; prefix location.
  - Variables the game needs to start (the emulator's `PROTON_DISABLE_LSTEAMCLIENT`) are set by the
    launcher and cannot be removed by accident.
  - Hidden on Windows.
- The launcher itself sets `PROTON_DISABLE_LSTEAMCLIENT=1` for the emulator lane (today it lives in
  the local file `config/linux_env.txt`).
- Each player gets their own Steam ID, generated once and saved; today the launcher writes one fixed ID.
- Friends over the internet: set `disable_lan_only=1`, or require a VPN. The emulator's experimental
  build blocks non-LAN addresses by default.
- Clear error messages, and tests for the launch steps.
- Windows launch path (no Proton, no `umu-run`), built and tested alongside Linux.
- A Docker image for the Rust server, with saves and config in a volume. None exists yet.
- Raid frame rate: seen 2026-12-24 as about 19 to 50 fps early in a session, then a steady 90 (the
  set cap); cause unproven. Test early in the rebuild: two raids in one session, and one with the mod's
  scripts off.

**Launcher: Tauri** (chosen 2026-12-24). Rust does the work; screens are HTML, CSS and a little
TypeScript. The save, update and report code in `crates/pve-gui` carries over; the egui screens are
rebuilt and then retired, along with `launcher/launcher.pyw`. Screens are tested on Windows and
Linux, which use different web engines. The look was approved on 2026-12-24:
`mockups/launcher.html` (Raid, Server, Settings). Its station picker is an idea; whether the launcher
can choose the raid station is unchecked.
Approved on 2026-12-24 as the current look: `mockups/launcher-v2.html`, with rotating or
player-chosen artwork. The publisher's art is never shipped or committed: the launcher reads what
Steam has saved on the player's PC and falls back to our own artwork. (The mockup also uses store
screenshots; whether the launcher may fetch those at run time is undecided.)

| Considered | Why not |
|---|---|
| Slint | Nearly all Rust, but its own layout language and more hand styling |
| egui (today) | Hardest to make look good |
| C# | A second main language and a rewrite of the Rust launcher code |

**Web dashboard for the backend** (added 2026-12-24). A basic one already exists: the server serves
an admin page and API on its console port (`crates/nakama-server/src/console_http.rs`, spine in
`crates/nakama-console`): login, users, groups, stored data, settings, audit. Admin login is disabled
until `MARAUDERS_CONSOLE_PASSWORD` is set.

- Screens approved 2026-12-24 (`mockups/dashboard.html`): overview, players and saves, raids and
  bots, items and traders, activity log, settings. Redesign the page to them and add server status and logs, connected
  players, saves, raid and bot settings, items and traders.
- **Container screen:** health, memory, restarts, every server setting (the `MARAUDERS_*` variables:
  ports, database, data folder, log detail, raid hosts), and a compose file to download. App settings
  can be changed from the page; port and volume changes are applied on the host. Secrets are never
  shown back. The dashboard gets no access to the Docker socket, which would hand anyone who broke
  into the page control of the whole host. No Dockerfile exists yet.
- The launcher talks to the same API (connection test, status, sign-in, settings, saves) and can open
  the dashboard. One API, so they cannot disagree.
- The console port listens on every network interface today. Decide the default (this PC only unless
  self-hosting is chosen) before release.

### 2. Rust mod

```
UE4SS  ->  pve-bridge-cpp (small, C++)  ->  pve-mod (Rust, all logic)
```

- The C++ layer only exposes: find object, read/write property, call function, register hook, per-frame
  tick. It is built against the official UEPseudo headers at the commit pinned by UE4SS `d935b5b`
  (access verified 2026-12-24), replacing the substitute headers.
- The boundary is a plain C interface. No C++ types cross it.
- Builds that need Epic headers run locally or in a private repo, never the public fork.
- Rust code can be tested without the game by putting a fake behind the C interface.
- First port: `upscale.lua` (61 lines). It needs find object, call function and a timed tick, so it
  proves the bridge end to end. Its Lua is deleted in the same commit.
- Then one system at a time, smaller and self-contained first; bots, rivals and the minimap last.
- A ported system no longer receives community updates. Changes upstream are reviewed and ported by hand.

### Native calls, not workarounds

The port calls the game's own functions; it does not rebuild what the Lua hacks did.

1. Prefer Unreal's own reflected functions and properties, found by name through the bridge.
2. Where a function is not reflected, call it natively using what the decompilation of the exe and
   DLLs shows (`exe-re-specs/`, the `reverse-engineering` branch), with the exe hash checked first
   and the address and signature recorded next to the call.
3. Hooks only where no call or event gives the same result. No patching of the executable.
4. Before porting a system, look up its functions in the decompiled data and write down what it
   will call. A workaround needs a written reason.

**Name-to-address list.** One of the first jobs for the bridge: from the running game, write out
every reflected native function with its address (relative to the exe base) and the exe hash. The
address is Unreal's wrapper for the function, which leads to the real code in the decompile. Pak
names alone carry no addresses (`slice28` section 10), and only about 1.2% of decompiled records
have a name in them. Functions that are not reflected still need call tracing.

### Bots away from the client

Fika's answer is a headless game client that hosts the raid. A server program alone cannot run the
world: movement, line of sight and physics live in the game engine.

| Piece | Where it runs |
|---|---|
| Accounts, saves, lobby, crews | Rust server (PC or Docker) |
| Bot decisions | Can run on the Rust server (`nakama-ai`, `/raid-ai`, `pve-bridge` are a start) |
| Bot bodies, the world, hit detection | The game instance hosting the raid |
| Taking that load off players | A separate headless game host, on a spare PC or game-capable server |

- Order: bots run on the raid host first; then server-side decisions; then a headless host.
- Unproven: whether Marauders can host without a window or graphics card. Test this early, because
  it decides what a headless host needs. It is not assumed to run in the plain Docker backend.
- Co-op today is the community mod's host-and-join, marked early and lightly tested upstream.

### 3. Upscaling (DirectX 11)

- Our mod finds the game's temporal anti-aliasing step and passes colour, depth, motion vectors and
  jitter to an upscaler call. Luma's Unreal mod and `third-party/luma-patches/` show how.
- OptiScaler catches that call and offers FSR, XeSS and DLSS.
- To settle by experiment: which call to send (DLSS or FSR 3.1), and how to load OptiScaler. Drop-in
  proxy files crashed with Luma's ready-made build, so loading is the main risk.
- DLSS stays labelled untested until someone runs it on an RTX card.
- OptiScaler is GPL-3.0: ship its licence and a pointer to its source.

### 4. Frame generation

Separate work: it needs DirectX 12, so a second hook. Least certain part; DLSS frame generation most of all.

### 5. Mod support

UE4SS's Blueprint mod loader is already on. What players and mod authors need is not designed yet and
gets its own conversation.

### 6. PvP with friends

Friends on our own server can fight each other as well as
bots: PvPvE, with co-op against bots kept as a choice. Private play only, no official services.
Its own stage, after the reliable core (decided 2026-12-24).

- Today (upstream `docs/COOP.md`): early co-op, one joiner aboard the host's ship, over UDP 7777,
  joining only once the host is in a raid. Lightly tested over the internet. No PvP.
- Needed: join from the lobby, a separate crew and ship per team, player-to-player damage, looting
  bodies, separate extraction and saves, and more than one joiner. The retail game was PvPvE, so look
  for its native team and damage rules before writing our own. None of this is checked yet.
- The raid still runs inside one player's game, who therefore has an advantage and could cheat. A
  separate game host would remove that; whether one is possible is open.

### Ideas for later


- *Custom content and terrain.* Our own paks are skipped by the game (likely signing, unproven).
  Loose cooked files already load offline through `pve_loose_assets` (upstream
  `docs/internals/PAKS.md`), and fit the launcher's own game copy. Untested: loose levels or terrain,
  with collision and bot navigation. The engine has `LoadLevelInstance` for streaming a level in; no
  sign of a procedural mesh component. Depends on what the developer's terrain engine outputs.
- *Start on foot at a location, then fly out.* Plausible: move the player to a station spawn and have
  their ship docked there. The extracted space maps hold docking-area and player-start data. Untested. Related: upstream issue 577 (MoonBase land map).

## Approaches considered

**Lua to Rust**

| Approach | Trade-off |
|---|---|
| **Rust behind a small C++ bridge (chosen)** | A little C++ remains; community updates stop for ported systems |
| Pure Rust without UE4SS | Rebuild engine hooking ourselves; may be blocked by the game's protection |
| Keep community Lua, new work in Rust | Least work, but stays on Lua |

**Upscaling**

| Approach | Trade-off |
|---|---|
| **Our hook plus OptiScaler (chosen)** | One hook, many upscalers; one more add-on to load |
| Our hook calling each SDK | No add-on; more code and our own menu |
| Luma's ready-made add-on | Already tried: crashed, retired |

## Before a public release

- Ask the community mod's author for permission; no licence file was found in that repo.
- Include the emulator's LGPL-3.0 licence and the source of our changes to it.
- Require an owned copy of the game.

## Left to the builder

Crate and file layout, the exact C interface, the port order after the first system, and the settings
screens.
