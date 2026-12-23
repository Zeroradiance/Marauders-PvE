# Upstream docs survey — 2026-12-22 (build 68, HaywireHayley/Marauders-PvE)

What the user asked to check: CONTRIBUTING.md, the AI-design doc, CLAUDE.md, "whatever md files
that could be useful". Surveyed upstream master's md surface; this is what matters to us.

| Doc | What it is | Why it matters to us |
| --- | --- | --- |
| `CONTRIBUTING.md` | Beginner-friendly PR guide + ground rules | Ground rules match ours: offline-only, never commit game files/paks/captures, leave the game folder stock, write findings into the research log. Their CI runs `scripts/luacheck.py` on every Lua file and compiles every Python file — we do `luac -p` before commit, same spirit. |
| `AI_DESIGN.md` | The bot brain spec: 10 Hz decision loop (avoid grenade → self-actions in cover → squad → enemy decisions), gain-sight times, hearing dispersion, suppression tiers | Reference for our `nakama-ai` / RaidAiManager backend workstreams — their profiles (aggression/hold-ground) are the shapes our server-side AI should emit. |
| `CLAUDE.md` | One line: `@AGENTS.md` | Pointer only. |
| `AGENTS.md` | Guide for AI agents: docs discipline (KNOWN_ISSUES / DECISIONS / notes/ / internals/), git+PR conventions, checks before a PR | Their docs discipline is the same one we run (docs/ evidence, dated sessions). Their branch/PR model assumes a true fork with related history; our fork has unrelated histories, so our sync stays file-level (see PLAYTEST.md session 2). |
| `docs/KNOWN_ISSUES.md` | Open-bug table with "what is known / next step" per issue | No post-raid black-screen row yet — our bug is new to them. #161 "mod doesn't start under Proton" points to LINUX.md; we run Proton fine today. |
| `OFFLINE_AUDIT.md` | Audit of game code that never runs offline (nothing replicates standalone; OnRep_* never fires): 263 role gates, 50 uncalled OnReps, 41 BP net-checks, plus their pvepatch fix list | Directly overlaps our decomp/pvepatch work — their "already fixed" list is a cross-check for our native patches (FireWeapon RPCs, recoil gate, bullet impacts, space-gate extraction...). Their scanner scripts live in `tools/offline-audit/`. |
| `CHANGELOG.md` | Build notes 63-68 | Confirms build 68 (18 Dec) is the latest release and what it changed (fan intro VO, updater fix for builds 63-66). |

## Follow-ups taken from this survey
- Launcher parity (user ask): CLOSED 2026-12-23 — the survey note was backwards; OUR launcher
  is the one with `launcher/update.py`. Verified live: it checks upstream `releases/latest`,
  compares `public-test-YYYYMMDD.N` keys, installs release zips (checksums, backups,
  KEEP-protected player data) and repairs stale deps; the main bar shows
  "OFFLINE PvE · build <installed>" and lights the update button when a newer build is out.
  `python launcher/update.py check`: installed public-test-20261218.68 == latest, not behind,
  no stale dependencies.
- `OFFLINE_AUDIT.md` gate list = a ready cross-reference for the decomp artifacts workstream.