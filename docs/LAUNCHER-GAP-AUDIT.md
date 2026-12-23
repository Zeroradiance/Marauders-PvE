# Launcher gap audit — Fika vs our launcher

Date: 2026-12-22. Sources: `references/fika/gitbook-wiki/fika-configuration/server.md` and
`client.md` (read in full), `references/fika` component list (Fika-Plugin, Fika-Server-CSharp incl. FikaWebApp,
Fika-Headless, Fika-ServerTools), vs our `launcher/launcher.pyw`, `scripts/pvemode.py` and
`crates/nakama-server/src/config.rs` (grepped today).

## Verdict in one paragraph

Our launcher matches or beats Fika on everything a player touches for **their own** game — saves/profiles, stash
tools, raid tuning, co-op join, Linux-without-Steam. The gaps are concentrated in two places: (1) **server
ops/hosting** — Fika treats the server as a first-class, configurable, managed thing; ours was terminal-only
until this audit's first increment; (2) the **in-game client** — Fika's F12 menu (chat, pings, nameplates,
hosting-network settings) doesn't exist at all in our mod. The in-game side is mod/backend work, not launcher
UI work, so it is ranked separately at the bottom.

## What we already have (parity or better)

- **Profiles/saves:** save list, NEW SAVE, IMPORT, Back up, Undo last raid, Rename/Copy/Delete — covers and
  exceeds Fika's `launcherListAllProfiles`.
- **Stash tools:** give items or cash, Kits, Crew gear (Fika's answer here is item *sending* between players;
  ours is local tools).
- **Raid tuning:** PVE SETTINGS, schema-driven from the mod, with difficulty presets, my-presets
  save/export/import, per-tab reset — covers Fika's raid-settings policy surface (`canEditRaidSettings` etc.
  are per-host policies, ours are local presets).
- **Co-op:** host toggle + join-by-address on UDP 7777, local address listing.
- **Linux:** Proton dropdown, prefix, args, env, PLAY WITHOUT STEAM, START SECOND COPY — Fika has no Linux
  launcher at all.
- **REPORT** (bundled logs), **UPDATE** badge, CONTROLS.

## Ranked gaps

### A. Server ops / hosting (launcher scope)

1. **Server lifecycle from the launcher — CLOSED 2026-12-22.** Fika's server is a configured service (and
   ServerTools exists); ours needed env vars and a terminal. The SERVER section now carries the listen ports
   (server/console/NAT-punch) and **START SERVER / STOP SERVER** buttons with a running-status line, spawning
   `target/release/nakama-server` with `MARAUDERS_SOCKET_PORT/CONSOLE/PUNCH` and logging to `backend/server.log`.
   Remaining sub-gap: autostart at boot (systemd unit) — later, not needed for a PC-hosting player.
2. **Bind vs advertise — CLOSED 2026-12-22.** Fika separates `SPT.http.ip/port` (listen) from
   `backendIp/backendPort` (what clients are told). Our SERVER section now has the advertise address field
   (`bridge/backend.txt`, read by pvenet) *and* the listen port fields; an empty advertise address follows the
   server port automatically. A domain/LAN hoster sets the address; a local hoster leaves it empty.
3. **NAT-punch port — CLOSED 2026-12-22** (field above; `MARAUDERS_PUNCH_PORT`). Fika also has an
   `natPunchServer.enable` off-switch; our server always binds the punch port. Minor, later.
4. **Headless / AI lobby-filling — OPEN, medium.** Fika: `headless.profiles.amount/aliases`,
   `restartAfterAmountOfRaids`, `setLevelToAverageOfLobby`. Our backend has the AI crates (nakama-ai,
   RaidAiManager) but no launcher-visible bot-profile settings. Next increment after server ops.
5. **Admin parity — apiKey CLOSED 2026-12-23, webhook OPEN, medium-low.** Fika: `adminIds`, `apiKey`,
   `webhook` (Discord pings). Ours: console login + web admin dashboard on the console port, and
   `MARAUDERS_CONSOLE_API_KEY` — a machine-to-machine credential accepted in place of a login token on
   every admin op (audits as "api-key"; empty = disabled, fail-closed; commit `5f5e67f1`). Missing: webhook
   notifications — no consumer in our stack needs one; revisit only if a dashboard consumer appears.
6. **Required/optional mod lists — OPEN, low-medium.** Fika: `mods.required/optional` enforced at connect.
   Ours: the launcher installs a fixed mod set. Only matters when community mods arrive.
7. **Launcher background — OPEN, cosmetic.** Fika: `background.enable`. Last, if ever.

### B. In-game client (mod scope — the "missing many features" feel), ranked by co-op value

1. **Chat + feed notifications** (Fika Coop: Enable Chat, Show Feed) — high.
2. **Hosting network settings** (Force IP, Force Bind IP, UDP Port, Use UPnP, Use NAT Punching, Connection
   Timeout, Send/Smoothing Rate) — high for hosting behind routers; ties into gap A3 and our CO-OP UDP 7777.
3. **Revive config, auto-extract, extract key** — high/medium.
4. **Nameplates + pinging** — medium (co-op feel).
5. **Quest sharing, shared kill/boss XP** — medium.
6. **Item sending between players, session timeout, showDevProfile** — medium-low.
7. **Host policies:** canEditRaidSettings, anyoneCanStartRaid, enableTransits, sharedQuestProgression,
   useInertia, useBtr, friendlyFire, allowFreeCam, forceSaveOnDeath, blacklistedItems — varied, low-medium.
8. **Free camera, spectating bots, keybind overlay, AZERTY/drone modes** — low.

None of B exists in our mod today. It is mod+backend work and starts once the backend login leg is proven in
playtest; the ordering above is the build order.

## Close order

1. DONE 2026-12-22: A1–A3 (SERVER section: ports + START/STOP + advertise/listen split).
2. A4 headless/AI profile settings (launcher field + backend wiring).
3. A5 console: apiKey DONE 2026-12-23 (`5f5e67f1`); webhook deferred (no consumer).
4. B in the order above, after the playtest proves the login leg.
5. A6/A7 last.