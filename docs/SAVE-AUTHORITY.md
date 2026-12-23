# Save authority — as-built, and the dedicated-mode plan

Standing ask (user, 2026-12-22): "shouldnt the saves also be on the server as well if its running
dedicated? how does Project Fika do it". This doc is the answer, in plain terms: what owns the
profile today, what Fika does, and what a dedicated host must change.

## As-built (launcher + stand-in, 2026-12-23)

- A save is `backend/saves/<id>/` holding `state.json` (the account: cash, stash, stats) and
  `meta.json` — see `launcher/saves.py`. The hired crew lives beside it in `backend/crew.lua`.
- The stand-in always works on `backend/state.json` (`LIVE` in saves.py). Play = the chosen save is
  copied there (`saves.activate()`); on exit the settled profile is copied back (`settle()` —
  launcher.pyw: a running game works on backend/state.json and would write over the save otherwise).
- The game's own `.sav` files (Auth.sav, MatchmakeSettings.sav in the Saved dir) are **client
  settings only** — region/matchmaking preferences. They are not the profile.
- The mod reads the profile from state.json (`launch.lua:125`, `guild.lua:134`); pgos-standin writes
  its display state to `bridge/chrome_state.json`.
- Known failure vector: `.sav` files written during play feed the intermittent boot-hang cluster
  (run71/run75, CrashContext GameThread). Remedy today: quarantine (`capture/quarantine-save-run75/`).
  state.json has never fed a hang — the hang follows the client `.sav` state, root cause still unknown.

## What Fika (SPT) does

The **server** owns the profile. The client boots, pulls its profile from the server, plays, and the
server settles the raid outcome (kills, XP, stash deltas) authoritatively; the client's local
profile file is a cache, never the authority. Two clients on a shared host therefore never split
brain — there is one copy of the truth.

## Dedicated-mode plan (server as authority)

1. **Profile fetch on Play.** The launcher's SERVER section (host:port, already a setting —
   `bridge/backend.txt`) points the client at the host; Play pulls `state.json` from the host's
   saves API instead of copying a local file. The host's copy is the one copy of truth.
2. **Server-side raid settlement.** The host updates the profile when a raid ends (the `/raid-ai`
   host API already exists, c0832d9; the raid data flows mod-side via killstats/raidsummary). The
   client mod stops writing the profile on exit; settle() becomes a no-op on dedicated clients.
3. **Client `.sav` stays settings-only** (already true) and never authoritative.
4. **Failure containment.** With server authority, a corrupted client save can no longer corrupt the
   profile, and the `.sav` hang cluster stays quarantined as a client-side nuisance only.

Status: direction locked 2026-12-22. First code step landed 2026-12-23: the saves API
(`crates/nakama-server/src/saves_http.rs`) — `GET/POST /saves/<id>/state` over the client port,
serving `<MARAUDERS_SAVES_DIR>/<id>/state.json` (the launcher's `backend/saves/` layout). Empty
`saves_dir` = disabled (404); when `MARAUDERS_HOST_API_KEY` is set the same `x-raid-ai-key`
header is required; ids outside [A-Za-z0-9_-] are rejected so none can escape the dir. The
same surface carries the raid settlement: `POST /saves/<id>/settle` books one closed raid's
tally (raidsummary vocabulary: outcome/kills/loot) into the authoritative `user.metadata` —
Matches/Escapes/Deaths/K_*/Looted/TotalCash accumulate the way `statChangeArray`'s
apply_stat_deltas does — rewritten tmp+rename so the authoritative copy never tears. 5 tests
in the crate's 107.

**Play-path switch landed 2026-12-23:** `launcher/saves.py` grew the authority concept
(`config/save_authority.txt`: local|remote; the SERVER dialog checkbox writes it). With remote,
`activate()` pulls the host's `state.json` into LIVE whole-or-not-at-all and plays the local slot
on fetch failure (noted to `backend/last_remote_error.txt` — a dead host must not stop the game);
`settle()` hands the settled profile back to the host (the local copy stays a cache). Headless-
tested against a live throwaway server: roundtrip (host copy fetched, edited profile uploaded
back) and the fail-open fallback both pass. The launcher's START SERVER also passes
`MARAUDERS_SAVES_DIR=<repo>/backend/saves` when authority is remote, so a locally started
host serves its own slot directory as the authority surface; local authority leaves the
surface disabled (404). The host-side raid settlement landed the same day
(`POST /saves/<id>/settle`); remaining = the sender side (the client's raid tally reaching
the host — a bridge tally file the native "/raid-ai talk" concern POSTs) and making the
client settle() a no-op on dedicated clients once that path is live end-to-end.