# Nakama → Rust full port — plan

> 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.

**Whole-project picture (state + open lanes):** [`MASTER-PLAN.md`](MASTER-PLAN.md); the native
in-game control-plane plan: [`NATIVE-CONTROL-PLANE.md`](NATIVE-CONTROL-PLANE.md). This doc
remains the authoritative backend port plan.

**Directive (2026-12-21, user):** port Nakama to Rust in full — every subsystem, no shortcuts,
no subset. Reference source: `~/Projects/marauders/references/nakama` (heroiclabs/nakama, Apache-2.0,
shallow clone). This doc enumerates the COMPLETE subsystem menu so the port provably covers all of it.

The menu below is read directly from the cloned source tree (`server/`, `internal/`, `console/`,
`social/`, `iap/`, `apigrpc/`, `flags/`, `migrate/`). Each subsystem maps to a Rust crate in the
workspace. Crates fill in over successive phases; the skeleton exists so the whole shape is visible.

## Workspace crates (mirror of Nakama's tree)

| Rust crate | Nakama source subsystems (server/*.go etc.) |
|---|---|
| `nakama-protocol` | shared API request/response types + realtime envelope (mirror `apigrpc/`, `console/` protos, `server/api_*.go` payloads) |
| `nakama-auth` | `authenticate_provider_registry.go`, `core_authenticate.go`, `jwt.go`, `mfa.go`, `session_cache.go`, `session_registry.go`, `login_attempt_cache.go`, `social/`, `iap/`, `iap_provider_registry.go`, `api_session.go`, `api_account.go`, `core_account.go`, `core_user.go`, `core_link.go`, `core_unlink.go`, `api_link.go`, `api_unlink.go` |
| `nakama-storage` | `db.go`, `storage_index.go`, `core_storage.go`, `core_file.go`, `leaderboard_cache.go`, `leaderboard_rank_cache.go`, `leaderboard_scheduler.go`, `migrate/` |
| `nakama-core` | `core_channel.go`, `core_friend.go`, `core_group.go`, `core_leaderboard.go`, `core_notification.go`, `core_purchase.go`, `core_subscription.go`, `core_tournament.go`, `core_wallet.go`, `core_multi.go` + matching `api_*.go` (channel/friend/group/leaderboard/notification/purchase/subscription/tournament/event) |
| `nakama-realtime` | `socket_ws.go`, `session_ws.go`, `message_router.go`, `pipeline*.go`, `stream_manager.go`, `match_registry.go`, `match_presence.go`, `match_handler.go`, `match_common.go`, `party_handler.go`, `party_presence.go`, `party_registry.go`, `status_handler.go`, `status_registry.go`, `grpc_gateway_local.go` |
| `nakama-match` | `matchmaker.go`, `matchmaker_process.go`, match lifecycle |
| `nakama-runtime` | `runtime.go`, `runtime_go*.go`, `runtime_javascript*.go`, `runtime_lua*.go`, `runtime_event.go`, `runtime_config.go`, `internal/gopher-lua` |
| `nakama-console` | `console*.go`, `console/` (proto + UI), `console_audit.go`, `console_satori.go`, `internal/satori` |
| `nakama-punch` | NAT hole-punch rendezvous (full edition): observed-addr registry + simultaneous punch signals; not a Nakama subsystem — the self-host addition that lets NATted friends connect peer-to-peer |
| `nakama-server` | `config.go`, `logger.go`, `metrics*.go`, `tracker.go`, `shutdown.go`, `encryption.go`, `flags/`, `main.go`, `api.go` |
| `nakama-internal` | `internal/cronexpr`, `internal/ctxkeys`, `internal/skiplist` |

## Phase order (game-first, but full coverage)

1. protocol + workspace skeleton (this phase)
2. auth + session (the game's first touch: Steam auth → session)
3. storage (stash / inventories / profile — the core persistent state)
4. core (channel/friend/group/leaderboard/notification/purchase/tournament/...)
5. realtime (gateway + pipelines + match/party/status)
6. match + matchmaker
7. runtime (module VMs for the 78 custom RPCs + match scripting)
8. console (admin API/UI = the dashboard)
9. server wiring (config/logger/metrics/shutdown + binary)
10. game integration (78 `AwsN_*` RPCs, Steam auth, pvenet redirect, configurable ports)
11. editions: lite (embedded storage, single binary) / full (DB) + dashboard + NAT punching + voice

Everything above is in scope. Nothing is trimmed; later phases only fill in the skeleton.

## Status (rolling)

- **Landed:** workspace scaffold; `nakama-protocol`; `nakama-auth` (session); `nakama-storage`
  (stash/inventories/profile); `nakama-core` (friends/guilds/leaderboards/notifications/chat);
  `nakama-realtime` (router/presence/streams); `nakama-match` (match lifecycle + matchmaker);
  `nakama-runtime` (RPC dispatch + 76 Before/After hooks ported 1:1 from `server/runtime.go`);
  `nakama-console` (console login, token-guarded user/group/storage admin, settings, audit);
  `nakama-server` wiring (config/logger/metrics/shutdown; binary boots every service, seeds
  console admin, registers the builtin RPCs). All compiling, tests green.
  HTTP listener on the client port (`/v2/account/{provider}`, `/v2/rpc/{id}`, health) —
  smoke-tested live: auth issues a real session, RPC dispatches by token, misses get code 5;
  realtime websocket gateway on the same port (RFC 6455 handshake verified against the RFC's
  own vector, frame codec, session loop routing envelopes through the message router, live
  integration test over real TCP).
- **Game RPC registry landed** (nakama-server `game_rpc`): all 78 `AwsN_*` ops with exact names
  from the slice2 spec (typos preserved: `CreateCrewRpcReceaved`, `JoingCrewChat`,
  `DeleteNofications`, `IsTwichCampaignActive`, lowercase-p `Getplayer*`, lowercase-l
  `listTournamentRecords*`). 61 handlers wired to ported services (crew/groups incl. search
  family + crew_meta storage, matchmaking incl. solo/cancel/region + MM ticket lifecycle, party
  registry + crew chat/info/look, friends, notifications + mailbox, leaderboards incl.
  around-user, meta stats, player collections, NakRPC passthrough, JSON-prop plumbing). 17 ops
  deliberately unregistered with documented blockers (AddFriendToGroup, MailboxReturned,
  tournaments 6, twitch 5, entitlements 2, BeenKicked/ReportCheater) — truthful code-5 misses
  instead of fake successes. Startup logs registry coverage ("78 known ops, 61 registered,
  17 blocked"). Verified live over HTTP:
  auth → create crew → search by name/steam-id round trip, leaderboard write/read, NakRPC
  passthrough, blocked-op miss. `nakama-auth` now prefixes provider ids idempotently so the
  `steam-<steamid>` convention used by crew lookups holds for both raw and pre-prefixed ids.
- **Steam auth ported** (nakama-auth, mirrors oracle `AuthenticateSteam` in
  `server/core_authenticate.go` + `social.Client.GetSteamProfile`): real ticket verification
  against `partner.steam-api.com/ISteamUserAuth/AuthenticateUserTicket/v1` over HTTPS (ureq),
  account keyed by steam id; configured via `MARAUDERS_STEAM_APP_ID` /
  `MARAUDERS_STEAM_PUBLISHER_KEY`. Unconfigured = offline mode (client-presented ids trusted,
  warned at boot). `/v2/account/steam` takes `token` (ticket) or `id` (offline/dev). Errors
  redact the publisher key. Live-tested: offline token path → not-configured; id path → session;
  configured path with a fake key → real HTTPS call → Steam 403 → redacted error, zero key
  occurrences in logs.
- **Game integration complete:** pvenet redirect confirmed (slice17/18 IAT rewrite sends
  `*.nakamacloud.io` → 127.0.0.1:7350, our default socket_port) and every port selectable via
  `MARAUDERS_*` env (config tests cover overrides).
- **Admin dashboard landed** (nakama-server `console_http`, console port): single self-contained
  HTML page (inline CSS + vanilla JS, no external assets) over the nakama-console spine — login,
  players (rename/delete), crews + members, storage browse/delete, settings get/set, audit trail.
  Token-guarded (401 on auth failures), every admin call audited; live-tested over TCP and
  render-checked with headless Chromium.
- **Embedded storage landed** (nakama-storage `FileBackend`): lite edition now persists — one
  JSON document under `MARAUDERS_DATA_DIR` (default `data/`), loaded at boot, rewritten
  atomically (write-tmp + rename) on every mutation; `StorageService` takes the backend as the
  `Backend` trait so the full edition's DB driver plugs in later. Proven live: write a meta stat,
  restart the server on the same data dir, read it back. Test boots use unique temp data dirs so
  `cargo test` never touches the repo.
- **NAT punching landed** (`nakama-punch`): UDP rendezvous on `MARAUDERS_PUNCH_PORT`
  (default 7352) — peers `register` (server records the observed mapping address), `who`
  learns the other's observed address, `punch` signals both sides to send UDP at the same
  moment so the NAT pinhole opens; after that the server is out of the data path. Tested
  end-to-end on localhost (register/who/punch + direct bidirectional UDP) and wired into
  boot. Match assignment now ties in: `AwsN_RaiderMatchmade` results advertise the punch
  port + peer roster so matched parties know whom to hole-punch with.
- **Party/raid backend landed** (#party-raid backend side, grounded in slice3 matchmaking
  flow + slice16 PGOS verdict + slice20 lifecycle): `nakama-match` grows a party registry
  (create/join/leave/disband, leader transfer) and the MM ticket lifecycle the client's
  `EMatchMakingStatus` expects (Searching → Placing → Completed, slice3 §3.3/§6.1);
  `AwsN_RaiderMatchmade` opens/reuses the caller's ticket and resolves it — self-host
  semantics place the party's members as-is, no global queue wait — returning the session
  fields the join handshake needs (`battle_session_id`, per-player
  `player_battle_session_id`, `matched_players`) plus `raid.host`/`raid.port`
  (`MARAUDERS_RAID_HOST` / `MARAUDERS_RAID_PORT`, default 7777; host is null when unconfigured
  — never a fake address) and the punch tie-in above. The 9 crew/party RPCs registered:
  CreateParty/LeaveParty, JoiningCrewChat/LeaveCrewChat (channel = raw crew id, shared with
  SendCrewChat so history carries), PollCrewInfo/StartPoll/StopPoll, SetCrewMyLook (per-member
  look in nakama-core), AttemptedToJoinCrew (join notification to members). PGOS stays
  replaced-not-replicated (slice16): once it is dead this backend is the membership/chat
  source. Verified live over HTTP (party → COMPLETED match with host/ports/sessions, crew
  chat history through join) + unit tests. Remaining for #party-raid: raid *hosting* itself
  (the host process — see the dedicated-host verdict below) and the GameLift-shim 53-op
  registry (slice20 §3a) if runtime shows the client firing WinHTTP GameLift calls in the
  driven flow; the backend now hands clients everything needed to join once a host exists.
- **MM unified + raid-host allocator landed** (#party-raid follow-up): the three MM entry
  points (`AwsN_NakStartMM`, `AwsN_NakStartSoloMM`, `AwsN_RaiderMatchmade`) now share one
  resolution path (`session_result`): ticket lifecycle + the live-style session payload
  (slice3 §4-5 wire vocabulary) + the allocated raid host + punch tie-in + active-region
  echo. The legacy global queue is retired — the exe's ticket vocabulary
  (`EMatchMakingStatus` subset) is the only queue-like surface, matching slice3 §6 self-host
  semantics. New `RaidHostRegistry` (nakama-match) is the GameLift-shim session allocator
  (slice3 §6.3): a pool of `host:port[:capacity]` raid hosts seeded from
  `MARAUDERS_RAID_HOSTS` (default capacity 8), allocated deterministically (first idle host
  with enough capacity, marked in-use until released); pool miss falls back to the single
  `MARAUDERS_RAID_HOST` default, then null — never a fake address. A dedicated-host runner
  registers into the same pool the way a GameLift fleet registers game servers.
- **Dedicated-host verdict (RE, read-only):** the shipping exe is compiled with server
  support — the string table carries the GameLift **Server SDK** lifecycle surface
  (`AWSGameLiftServerSDKServerParameters`, `EGameLiftServerError::GAMELIFT_SERVER_NOT_INITIALIZED`,
  `GAME_SESSION_NOT_READY` / `GAME_SESSION_READY_FAILED`, `GetFleetRoleCredentials`,
  `GetComputeCertificate`) alongside the engine's `IsDedicatedServer` / `IsUnattended` and
  the full `Server_*` RPC set (slice4/20 join-gate, `ServerAcceptPlayer_Validate`). Dedicated
  mode is standard UE `-server`; the official game's GameLift hosting proves a dedicated
  build existed. The remaining verification is a runtime step (launch with `-server` under
  Proton, watch it initialize as a host) — parked as a runtime task, not a backend blocker;
  the allocator design is host-agnostic (a listen-server client host and a dedicated process
  register the same way).
- **PvP pairing landed (workstream #16):** an explicit `mode: "pvp"` MM call is async versus
  matchmaking — the first party's ticket stays `SEARCHING` (the ticket vocabulary the client's
  `EMatchMakingStatus` expects, slice3 §3.3) and the next searching ticket from a different
  party/user resolves both into ONE versus match: `Matchmaker::find_opponent` + `pair_versus` in
  nakama-match, `Match.sides` + `assign_sides` recording opposing teams, and the session result
  carries `versus`, per-player `team` and a `teams` `{"0": roster, "1": roster}` map, with the raid
  host allocator taking one host for the combined roster. Unknown/other modes keep the proven
  self-host as-is placement (the client's mode strings are ungrounded — honest, not invented).
  Unit + integration tests: same-party tickets never face each other, SEARCHING-then-COMPLETED,
  opposing sides, PvE unchanged.
- **Server-side AI brain landed (`nakama-ai`)** (AI workstream, first increment): a port of
  the exe's data-driven GOAP raid AI (slice10/23). The game's bots are player-character
  subclasses whose brain is a priority-ordered goal-regression planner over a bitset world
  state — collect goals matching unsatisfied desired atoms, dedupe by priority, keep only
  actions whose effects cover every required atom, sort by effect score, chain dedupe by
  priority (stored goal-first); execution is a priority-gated action switch with a hold
  counter (anti-flapping, tier-aware). Ported surface: the 13 `Brain_*` blackboard atoms +
  the `ERaidGOAPEvent` set (`atoms.rs`), a bitset `WorldState` with the game's run
  serializer and version-gated dirty replanning (`world.rs`), `Planner`/`Executor`
  (`planner.rs`), and a lenient `AiCatalog` loader over the game's AI DataTables —
  `AI/AIGoals.json` (55 goals), `AI/AIActionsTable.json` (17 archetypes),
  `Blueprints/NodeSystem/MasterAILoadouts.json` (137 rows: hardness, team, captain, boss
  group, max health, respawn) — read from `MARAUDERS_AI_DATA_DIR` at boot (extracted game
  data; stays out of this repo). Deeper uasset export landed (ue4parse): struct-element
  arrays (`GoalFinishingConditions`' `K_*` keys with the polarity each goal demands) and
  object-reference arrays (the archetypes' action-blueprint lists) now decode, so the
  catalog carries the real condition/action data; the planner/executor mechanics are
  grounded in the disassembly (slice23 §3-5). The roster/lifecycle backbone landed on top
  (`session.rs`): `RaidAiManager` holds one `RaidAiSession` per raid — bots spawned from
  `MasterAILoadouts` rows (team/captain/boss group/health/respawn), perception atom feeds,
  opaque `ERaidGOAPEvent` recording (the event→atom mapping table is perception-side data
  pending RE), kill → loadout-driven respawn with a `ResetWorldState` brain reset, and JSON
  snapshots for host/admin consumers. Brains now ride the catalog's real goal rows: each
  `GoalFinishingConditions` becomes required/cleared desired atoms (polarity-aware — a goal
  is disqualified when a negated key is desired), the atom vocabulary extends with the
  tables' `K_*` keys, and snapshots carry the phase-A selected goal (`last_goal`). Action
  *execution* landed on top: ue4parse grew `--cdos` (per-class CDO override bags plus a
  `super` pointer to the co-located parent blueprint class), and the catalog merges each
  action's bag down the super chain (UE CDO semantics — the serialized bag holds only what
  the child overrides, so `A_Fire` inherits `K_Fired`/3s/priority 1 from `00_ActionParent`)
  into `ActionRule`s, read from `MARAUDERS_ACTION_RULES_DIR` at boot. Each bot's planner is
  now built per-archetype: the archetype's blueprint list maps (minus `_C`) to rules and
  their conditions to world-state ids, and the brain applies a started action's effects to
  its current world — dirtying the next replan (goal progress / plan completion). Tier stays
  an honest gap: the executeGOAP tier table lives in the exe's action switch, not the CDO
  bags, so every action starts at tier 0 and the executor's same-tier hold engages after
  the first start. Live-verified over the host API with the real tables: desired `K_Spoken`
  made the Raider01 (Rusher) brain select the real `G_Warning`, start action 21, and the
  next tick idle with no goal — the started action's effects satisfied the desired state.
  The wire surface landed too (`raid_ai_http.rs`): a
  key-guarded `/raid-ai/*` host API (open/tick/kill/event/atom/list/close on the client
  port; `MARAUDERS_HOST_API_KEY`, fail-closed — disabled with no key, 503 with no catalog)
  that a raid host / PvEBridge drives; verified live over HTTP against the real pak tables
  (3 real loadouts opened, snapshot/kill/event/atom round-tripped, wrong key 401) and
  re-verified with the decoded catalog (desired `K_Fired` made a brain select the real
  `G_AdvancedAttack`). The host side of the PvEBridge wire landed as the `pve-bridge`
  crate: a daemon that owns one backend raid-AI session (`PVE_BRIDGE_BACKEND` /
  `MARAUDERS_HOST_API_KEY` / `PVE_BRIDGE_DIR` / `PVE_BRIDGE_MATCH` /
  `PVE_BRIDGE_LOADOUTS`, all selectable), turns each fresh `start:<id>` into a deduped
  line in the bridge folder's `steps.txt` (the mod-side execution queue), and proxies
  atom/event feeds so the thin consumer never holds the key. Live-verified against the
  real tables (queued `slot=0 action=21 goal=G_Warning`, then idle once the effects
  satisfied the desired state); 4 unit tests incl. a mock-backend HTTP round-trip.
  Next: the mod-side Lua hook that consumes the step queue and runs actions in-game
  (the execution surface is exe-side RE, same honest gap as tiers); brain execution
  through the game's own perception/combat surfaces (ORBIT/SAIN pattern: server-side
  decisions, thin client execution; our brain-on-server goes beyond both).
- **Voice decision (own the how):** voice stays on the Vivox SDK, client-side — Vivox is a
  third-party cloud service requiring credentials we don't hold, and its traffic never
  transits Nakama, so a self-hosted server has nothing to port here. The server exposes no
  voice surface; when the user obtains Vivox credentials (or we swap in a self-hosted voice
  stack later), that's a client-config matter, recoverable without touching this port.
  Documented so it's a decision, not a trim.
- **Full edition DB driver landed** (nakama-storage `SqlBackend`, `sql.rs`): the postgres wire
  protocol driver (covers PostgreSQL and CockroachDB, the oracle's DB) implementing the same
  `Backend` trait — one connection behind a mutex, `storage_kv (key TEXT PRIMARY KEY, value
  TEXT NOT NULL)` created at connect under a transaction advisory lock (concurrent `CREATE
  TABLE IF NOT EXISTS` on a fresh database races otherwise — proven and fixed against a real
  server). Boot switch: non-empty `MARAUDERS_DB_DSN` → SQL backend, else the lite edition's
  embedded file; an unreachable database is **fatal** (exit 1, "refusing to start") so a typo'd
  DSN can never silently downgrade to volatile storage and eat friends' data on restart.
  `LIKE` prefixes escape `%`/`_` so user keys match literally. DB errors degrade safely (get →
  absent, set → no-op) and are reported on stderr rather than vanishing.
  - **TLS: v1 is `NoTls`.** The self-host target is a database on the same host or a private
    network (docker bridge, LAN, SSH/WireGuard tunnel); a database exposed to the public
    internet must be reached through a tunnel until the `MakeTlsConnect` seam grows a rustls
    implementation. Documented as a decision with a recoverable path, not a trim.
  - **Proof:** integration tests are gated behind `MARAUDERS_TEST_DB_DSN` (skipped, with a note,
    when unset). Run them against a throwaway Postgres:
    `docker run -d --rm --name marauders-pgtest -e POSTGRES_PASSWORD=pgtest -e POSTGRES_DB=marauders_test -p 127.0.0.1:55432:5432 docker.io/library/postgres:16-alpine`
    then `MARAUDERS_TEST_DB_DSN="postgres://postgres:pgtest@127.0.0.1:55432/marauders_test" cargo test -p nakama-storage`.
    Also proven live end-to-end: boot with a DSN, write a meta stat over HTTP RPC, confirm the
    row exists in Postgres, restart the binary, read it back (`kills=5`), and confirm a bad DSN
    refuses to start.
- **Editions phase complete:** lite = single binary + embedded storage; full = same binary
  pointed at a real database, plus dashboard and NAT punching already landed.
- **Tournament store landed (`nakama-core` `tournament.rs`)** — the port of the oracle's
  `core_tournament.go` + `api_tournament.go` semantics, closing the "tournament store not
  ported yet" half of the tournaments blocker: `calculate_deadlines` ported branch-for-branch
  (cron-reset + fixed-window, start-after-end cap, end-time caps) with a minimal 5-field
  `cronexpr` mirror validated against the oracle's own four deadline tests (expected values
  verbatim); `parseTournament` computed fields (can_enter/start_active/end_active/next_reset/
  prev_reset); join (join-required window, max-size, per-iteration records); record write with
  the oracle's operator semantics (best follows sort order; set/increment/decrement; first
  writes seed scoreAbs verbatim; max-num-score cap; join-required gate; first-write size bump);
  records list with owner batch + cursor paging; around-owner haystack mirror; list/get with
  category + time windows and id cursors. 12 unit tests green. The 6 `AwsN_*Tournament*` game
  ops stay unregistered until the client payload shapes are grounded (client funcs never
  decompiled) — truthful code-5 misses remain.
- **Wallet store landed (`nakama-core` `wallet.rs`)** — the port of the oracle's
  `core_wallet.go`: `wallets_update` as one transaction (per-user FOR UPDATE ordering; a
  negative balance aborts the whole batch with `WalletNegativeError{user, path, current,
  amount}`, `current` reflecting the batch's earlier same-user updates, nothing committed);
  ledger rows carrying changeset + metadata, `update_wallet_ledger` as the jsonb `||` shallow
  merge (right-side top-level keys win); `ListWalletLedger` newest-first opaque-cursor paging
  (`after`/`before` exclusive bounds, limit+1 overflow check, cursor-and-filter mismatch or
  unknown user → invalid cursor). Divergences from the oracle, documented in the file header:
  monotonic `ledger_seq` as id/create_time/update_time, base64url(JSON) cursors, clean uniform
  next/prev boundaries, and no user registry (first update creates the wallet instead of
  skipping absent users). 12 unit tests green — oracle's 41-value list verbatim (sum 984),
  8-thread concurrent total exact (984×8), deductions to zero, negative-batch abort fidelity,
  metadata merge, paging both directions, after/before filters, invalid/mismatched cursors,
  base64url round-trips. Wallet RPCs stay unregistered in `game_rpc` until the purchase/
  subscription menu wires them — store first, dispatch follows.
- **Multi-update batch landed (`nakama-core` `multi.rs`)** — the port of the oracle's
  `core_multi.go` `MultiUpdate`: one atomic batch over account updates → storage writes →
  storage deletes → wallet updates (the oracle's order), empty batch short-circuits,
  writes/deletes run authoritative like the oracle's runtime-driven path. All-or-nothing is
  snapshot-and-rollback (the oracle gets it from one pgx transaction): touched account rows
  and storage rows are captured before the first mutation and restored in reverse on any
  failure. The oracle's full storage write semantics now live in `nakama-storage`
  (`storageWriteObjects` / `storageDeleteObjects`): version = md5(value), the three version
  cases (last-write-wins upsert / OCC if-match / `*` insert-only), permission rejection for
  non-authoritative writes against owner-only rows, stable (collection, key, owner) ordering
  so the last write to one object wins, and identical-content writes leave `update_time`
  untouched. Account rows gained the oracle's nullable columns (display_name / timezone /
  location / lang_tag / avatar_url) with tri-state set/NULL/leave semantics and the
  control-character username validation. Divergences documented in the file header: no
  storage-index maintenance (listings scan the backend), in-memory atomicity via rollback.
  8 multi tests + 10 new storage-engine tests green (15 storage total); wallet and tournament
  tests unaffected.
- **Purchase store landed (`nakama-core` `purchase.rs`)** — the port of the oracle's
  `core_purchase.go` store layer: the transaction-id-keyed `purchase` table with the oracle's
  upsert rule (conflict updates refund time + update time only when the store matches;
  another store owning the transaction id leaves the row untouched and reports `seen_before`
  with no create/update times), `StorePurchases` with all input validation up front (an
  invalid batch stores nothing; duplicate transaction ids, unregistered store codes, zero
  purchase time and unknown environments rejected), `GetPurchaseByTransactionId`, and
  `ListPurchases` (newest-first pages over `(purchase_time, user_id, transaction_id)` with
  opaque cursors, inclusive `after`/`before` bounds, store filter, default limit 100, the
  oracle's overflow-row cursor quirk mirrored). The IAP provider registry ports with its name
  regex, reserved names, 16-bit codes and built-in-code clash rules; the unified
  `ValidatePurchase` dispatch dedupes by transaction id, requires transaction ids, persists
  through the upsert and merges stored state back. Provider validation runs offline-trust
  (client-presented purchase list parsed and stored), the same stance as `nakama-auth`'s
  Steam port: the per-store legacy validators (Apple/Google/Huawei/Facebook/Samsung over
  HTTPS with store credentials) stay a parked item — the game's PC build shows no IAP
  endpoints in its string table. Divergences documented in the file header: monotonic sequence
  create/update times, base64url(JSON) cursors, wallet-style uniform paging boundaries. 12
  purchase tests green (oracle `TestStorePurchases` subtests ported: new purchase, seen
  before, registered provider, other-store conflict, invalid inputs, batch order, invalid
  batch, duplicates, empty batch, registry rules, cursor paging, validate+persist merge).
- **Subscription store landed (`nakama-core` `subscription.rs`)** — the port of the oracle's
  `core_subscription.go` store layer: the `subscription` table's reconciliation engine
  (`upsertSubscription` — SELECT-FOR-UPDATE other-store conflict rule, the Apple
  refund-of-an-earlier-transaction keep-newer-period rule, the SQL refund `CASE` that keeps a
  stored refund against a non-newer period, the stored-user-wins update path, and empty
  raws defaulting to `"{}"`), the unified `ValidateSubscription` dispatch (offline-trust:
  the client-presented subscription list is stored in listed order with repeats included so
  the last entry per original transaction ID stays, reported in first-appearance order),
  `GetSubscriptionByProductId` (with the oracle quirk that its `active` flag ignores the
  refund time), `getSubscriptionByOriginalTransactionId`, and `ListSubscriptions` cursor
  paging (newest-first, inclusive `after`/`before`, store filter, default limit 100, opaque
  base64url(JSON) cursors invalidated on changed user/bounds/store). The two pure
  notification-type mappings (`appleSubscriptionNotificationType`,
  `googleSubscriptionNotificationType` → the runtime `NotificationType` hook enum) are ported
  ahead of the parked HTTP notification handlers so the parked layer keeps its oracle
  hook-shape documented. The per-store network validators (Apple JWS + legacy
  verifyReceipt, Google RTDN + `GetSubscriptionV2Google`) and the three HTTP notification
  handlers stay parked with the purchase validators (store credentials + outbound network;
  no client IAP endpoints evidenced). The provider registry became a shareable
  `IapRegistryHandle` (`Arc`) because the oracle's registry is one module-level global used
  by both the purchase and subscription dispatches; `PurchaseStore::with_registry` and
  `SubscriptionStore::with_registry` wire it. Divergences documented in the file header:
  monotonic seq times, base64url cursors, wallet-style uniform paging boundaries (the
  oracle's prev-direction ASC walk + cursor swap is replaced), unix-second times, no jsonb
  normalisation of raws, and the sort-consistent cursor tuple (the oracle's no-user
  predicate compares user-id-first against a purchase-time-only sort). 13 subscription tests
  green (upsert reconciliation cases, conflict skip, last-wins order, receipt rejections,
  active-quirk getters, cursor paging, shared registry, both notification-type matrices).
- **Native IAP surface landed (`nakama-server` `iap_http.rs`)** — the port of the oracle's
  `api_purchase.go` / `api_subscription.go` handlers at their grpc-gateway paths:
  `POST /v2/iap/purchase/{provider}` and `POST /v2/iap/subscription/{provider}` (the
  unified offline-trust dispatches over the purchase/subscription stores),
  `POST /v2/iap/subscription` (`ListSubscriptions` for the session user, limit+cursor body;
  the oracle's limit check rejects 0 and >100 with its own "between 1 and 1000" message,
  mirrored verbatim quirk included), `GET /v2/iap/subscription/{product_id}`
  (`GetSubscription`, 404 on missing), and the per-store literals
  `POST /v2/iap/purchase/{apple|google|huawei|facebookinstant|samsung}` +
  `POST /v2/iap/subscription/{apple|google}`. Like the oracle's API methods these are
  session-gated (401 without a valid token). The per-store literals answer with the
  oracle's own unconfigured `FailedPrecondition` texts where the oracle gates on config
  (apple receipt check first, then "Apple IAP is not configured."; google/huawei/
  facebookinstant likewise), and where the oracle has no config gate (samsung) with this
  port's documented parked text — real store verification stays the parked item shared with
  the store layers. The purchase/subscription stores now boot into `Server` sharing one
  `IapRegistryHandle` (the oracle's registry is one module-level global); the reported
  types gained `Serialize` for the JSON surface. 4 live-TCP tests green (session gate,
  purchase validate round-trip incl. seen-before replay + unknown provider, subscription
  validate/get-by-product/list/limit/cursor, per-store unconfigured answers).
- **Native tournament surface landed (`nakama-server` `tournament_http.rs` + store gates)** —
  the port of the oracle's `api_tournament.go` handlers at their grpc-gateway paths:
  `GET /v2/tournament` (`ListTournaments`: category window defaults [0, 127] with the
  oracle's `>=0 and <128` / `greater than category start` texts, the -1 start/end-time
  sentinels mapped onto the store's 0 = no-filter convention, limit 1..100, cursor),
  `GET /v2/tournament/{id}` (`ListTournamentRecords`: limit default 10 unless an
  owner-ids-with-cursor batch is in play, the oracle's 1..100 message, main page plus the
  `owner_ids` batch in `owner_records` as `LeaderboardRecordsList` returns both, 404s
  "Tournament not found." / "Tournament has ended."),
  `GET /v2/tournament/{id}/owner/{owner}` (the haystack, limit default 100),
  `PUT|POST /v2/tournament/{id}` (`WriteTournamentRecord` — the gateway's `body: "record"`
  maps the body straight onto the record; metadata must be JSON starting `{`; the API-level
  found/not-ended pre-checks with the oracle's 404 texts, then the core write errors with
  their `FailedPrecondition` 400s and the authoritative `PermissionDenied` 403),
  `POST /v2/tournament/{id}/join` (join 404/max-size/outside-duration texts), and
  `DELETE /v2/tournament/{id}` (`DeleteTournamentRecord`, the caller's own record, 403 on
  authoritative). Store gaps closed in `nakama-core` `tournament.rs`: `tournament_write`
  gained the oracle's authoritative gate and the active-window (`outside-duration`) gate in
  the oracle's order; new `tournament_record_delete` (authoritative gate, current-iteration
  row removal, `size` decrement under `max_size`, silent success on a missing row);
  `tournament_records` gained the closed-end-time gate; `tournament_records_around` gained
  the expired-iteration empty-list rule. Divergences documented in the module header:
  owner-id uuid validation skipped (house ids are not uuids), plain-string cursors instead
  of gob cursors (no invalid-cursor 400s), no `expiry` override params, the oracle's
  `endTime = 0` sentinel behaves as no end filter, lean record wire shape with unix-second
  timestamps. `respond_with`'s reason map gained 403/404/500. 5 new live-TCP tests + 3 new
  store tests green (session gate; oracle list validations + real listing; join/write/
  records/owner-batch/max-size/delete flow; ended + authoritative gates; haystack window +
  limit guard).
- **Native leaderboard surface landed (`nakama-core` `leaderboard.rs` + `nakama-server`
  `leaderboard_http.rs`)** — the oracle-faithful leaderboard record store
  (`LeaderboardRecordWrite` / `LeaderboardRecordDelete` / `LeaderboardRecordsList` /
  `LeaderboardRecordsHaystack` / `calculateExpiryOverride`) behind the native
  `api_leaderboard.go` handlers at their grpc-gateway paths:
  `GET /v2/leaderboard/{id}` (`ListLeaderboardRecords`: limit 1..1000 with the
  oracle's own message — 1000 here, unlike tournaments' 100 — default 1 when no
  owner-ids batch is in play or a cursor is present, and the oracle's
  limit-unset owner-batch-only mode that skips the main page; main page plus the
  `owner_ids` batch in `owner_records`, both restricted to the current
  iteration's expiry), `GET /v2/leaderboard/{id}/owner/{owner}` (haystack, limit
  default 1, 1..100 guard), `POST /v2/leaderboard/{id}` (`WriteLeaderboardRecord`
  — POST-only binding, unlike tournaments' PUT+POST; metadata JSON gate; 404/403
  texts), `DELETE /v2/leaderboard/{id}` (own record, 403 on authoritative).
  Store fidelity highlights: the oracle's no-op filters verbatim (zero-delta
  increment/decrement, identical-value set, and best's `score OR subscore` quirk
  all read the row back without bumping `num_score`), insert seeding
  (decrement seeds 0/0, `num_score` column default 1, `metadata` `{}` default
  with coalesce), per-reset-schedule iteration expiry on listings + delete, and
  the oracle's `ORDER BY score, subscore, owner_id` tiebreak (DESC descending on
  all three). Divergences documented in the module header: tournaments and
  leaderboards live in separate stores (the oracle's `IsTournament` delete guard
  is a no-op), store-level `leaderboard_create` (the oracle creates via
  console/migrate), plain-string cursors (no invalid-cursor 400s), no `expiry`
  override params, lean record wire shape with unix-second timestamps, owner-batch
  length as `rank_count`. The older simple `CoreService` leaderboards stay for
  the game-RPC handlers; the new store boots on `Server` alongside them. 6 store
  tests + 4 live-TCP tests green (operator semantics + no-op filters + metadata
  coalesce, authoritative/not-found/invalid-operator gates, page/cursor/owner
  batch, scheduled-iteration rotation, haystack window, session gate, write/read
  round-trip incl. owner-batch-only mode + limit guards, delete + authoritative
  gates).
- **Native notification surface landed (`nakama-core` `notification.rs` + `nakama-server`
  `notification_http.rs`)** — the port of the oracle's `api_notification.go`
  over its `core_notification.go` persistence half: `GET /v2/notification`
  (`ListNotifications`: limit default 1, 1..100 guard, `cacheable_cursor`
  param, the oracle's `NotificationList` response) and `DELETE
  /v2/notification` (`DeleteNotifications`: `{ids: [...]}` body, empty id list
  short-circuits to success before the core). Both session-gated like the
  oracle's API methods (no/unknown token → 401). Store fidelity highlights:
  chronological pages (`create_time ASC, id ASC`) with limit+1 overflow
  detection, the cacheable-cursor contract (non-empty page always carries a
  cursor; empty page echoes the given cursor or mints the oracle's empty one),
  deletes remove named rows regardless of existence, `sender_id` "" for the
  system sender, `persistent` always true. The oracle's API layer swallows
  every list error (core's "Malformed cursor was used." included) into
  `Internal` "Error retrieving notifications." — mirrored. Divergences in the
  module headers: zero-padded seq ids (`n000000000042`) instead of uuids,
  unix-second `create_time` instead of the REST ISO string, base64url(JSON)
  cursors instead of gob, and `send` is the store half only (the oracle's
  realtime fan-out stays with the message router / game-RPC handlers). 4
  store tests + 2 live-TCP tests green (chronological paging + cursor echo,
  delete-by-ids incl. empty short-circuit, session gate, list/delete round-trip).
- **Native friend surface landed (`nakama-core` `friend.rs` + `nakama-server`
  `friend_http.rs`)** — the port of the oracle's `api_friend.go` over its
  `core_friend.go` `user_edge` persistence layer: `GET /v2/friend`
  (`ListFriends`: limit default 1000, 1..1000 guard, `state` 0..3 filter,
  cursor with the cursor/filter-mismatch invalidation), `GET
  /v2/friend/friends` (`ListFriendsOfFriends`: limit default 10, 1..100
  guard, `{source_id, destination_id}` cursor, no cross-referrer dedup), `POST
  /v2/friend` (`AddFriends`), `DELETE /v2/friend` (`DeleteFriends` — note the
  oracle returns *success*, not a 400, when nothing resolves), `POST
  /v2/friend/block` (`BlockFriends`), and the two social imports `POST
  /v2/friend/steam` / `POST /v2/friend/facebook`. All session-gated. Store
  fidelity highlights: the paired directed-edge model (states 0 friend / 1
  outgoing request / 2 incoming request / 3 block), the accept branch (a
  pending pair flips both edges to state 0 and merges the caller's metadata
  into the caller's own edge), the insert branch's target-exists + target-not-
  blocked guards (a non-existent or blocking target is a silent no-op with no
  notification, the oracle's `sql.ErrNoRows` path), the delete row-count
  switch (both edges going notifies the removed side; only the caller's edge
  going is an unblock that does not), block's flip-then-drop-reverse-unless-
  already-blocked, and the friend notification triples (FriendRequest -2 /
  FriendAccept -3 / FriendRemove -9 with the oracle's subject templates) which
  the surface persists through the notification store. Divergences documented
  in the module headers: monotonic-seq `position` instead of wall-clock nanos,
  base64url(JSON) cursors instead of gob, no `edge_count` column (console-only
  in the oracle), no uuid format check on ids (house ids are seq strings — an
  unknown id hits the store's silent-skip path exactly like the oracle's
  valid-but-nonexistent uuid), lean snake_case user-object join (id/username/
  display_name) with deleted-account edges dropped as the oracle's inner join
  does, and the social imports answering the oracle's own offline failures
  (steam → FailedPrecondition "Steam authentication is not configured." → 400;
  facebook → token-required 400, else Unauthenticated "Could not authenticate
  Facebook profile." → 401). 5 store tests + 4 live-TCP tests green (request/
  accept/delete flow incl. notification codes + subjects, block-either-way
  silence, unblock-vs-removal delete switch, state/position paging + cursor
  mismatch, FoF exclusion + paging, session gate, all self/empty/no-valid
  gates, limit/state guards, block + FoF interaction, blocked re-add silence).
- **Native group surface landed (`nakama-core` `group.rs` + `nakama-server`
  `group_http.rs`)** — the port of the oracle's `api_group.go` over its
  `core_group.go` `group`/`group_edge` persistence layer, the largest native
  surface yet: all 13 routes — `POST /v2/group` (`CreateGroup`: name-required
  + max-count guards, default 100), `GET /v2/group` (`ListGroups`: the oracle's
  nine filter branches — name ILIKE prefix / lang_tag / open / members edge-count
  / cursor, with the name-filter-cannot-combine gate), `PUT /v2/group/{id}`
  (`UpdateGroup`: nullable field set + per-field empty guards), `DELETE
  /v2/group/{id}` (`DeleteGroup`), `POST /v2/group/{id}/join` + `/leave`,
  `POST /v2/group/{id}/add` / `/kick` / `/ban` / `/promote` / `/demote`, `GET
  /v2/group/{id}/user` (`ListGroupUsers`) and `GET /v2/user/{id}/group`
  (`ListUserGroups`) — all session-gated (no/unknown token → 401). Store
  fidelity highlights: the symmetric directed-edge membership model (`add`
  inserts both directions at the same state+position; states SUPERADMIN 0 /
  ADMIN 1 / MEMBER 2 / JOIN_REQUEST 3 / BANNED 4, the last not in the proto
  enum), the open/closed join split (open → member + edge_count bump; closed →
  JOIN_REQUEST edge + a GroupJoinRequest -5 notification to every admin/
  superadmin), the update permission-then-fields_given ordering (NoUpdateOps on
  an empty field set, name-uniqueness checked before mutation, scalars applied
  unconditionally so Postgres counts identical-value updates as affected), the
  kick/ban existence asymmetry (kick pre-checks the group → ErrGroupNotFound;
  ban has no pre-check — its DELETE's inline EXISTS guard makes a missing group
  a silent 0-row skip; caller-permission always fires first in both), the
  promote/demote shared `shift_users` (demote filters to members only, promote
  bumps admins), the last-superadmin-cannot-leave gate, and the group
  notification triples (GroupAdd -4 to each added member, GroupJoinRequest -5
  to admins) which the surface persists through the notification store. The
  oracle's status asymmetries are mirrored verbatim: `UpdateGroup`'s permission
  error is a 404 while `DeleteGroup`'s is a 400, `ListGroupUsers`/`ListUserGroups`
  reject a bad cursor with "Cursor is invalid." while `ListGroups` uses its own
  "Malformed cursor was used.", and `DemoteGroupUsers` rejects an empty
  `user_ids` ("User IDs must be set.") where add/kick/ban/promote treat empty as
  success. Divergences documented in the module headers: monotonic-seq group ids
  and edge `position` instead of uuids/wall-clock nanos, base64url(JSON) cursors
  instead of gob, no `disable_time` sentinel (house has no disable op), no uuid
  format check and no empty-id guards (path routing subsumes them — an empty id
  segment 404s before the handler), lean snake_case user/group-object joins with
  deleted-account edges dropped as the oracle's inner join does, and the
  `open` query param accepted as the exact strings "true"/"false". 12 store tests
  + 6 live-TCP tests green (create/join/list flow incl. the lean user-object
  join + user-groups listing, closed-group join → admin notification + state-3
  visibility, add/kick/ban flow incl. banned-hidden-from-default-window +
  state=4 listing, session gate across all 13 routes, the name/limit/state/cursor/
  name-combine/empty-demote/join-missing gates, member-cannot-add/update +
  last-superadmin-leave, update field-set + rename + delete/re-delete permission
  switch).
- **Native event surface landed (`nakama-runtime` event registry + `nakama-server`
  `event_http.rs`)** — the port of the oracle's `api_event.go` `Event` RPC at its
  grpc-gateway path `POST /v2/event`, the one native surface with no persistence
  layer (the oracle hands the event to the runtime's custom handler and returns
  empty). Runtime additions first, since the surface is a runtime dispatch: the
  `Event` record (name/properties/timestamp/external, mirroring nakama-common's
  `api.Event`), the single-slot custom event handler registry (`register_event_handler`
  / `event_handler` / `dispatch_event`, mirroring `Runtime.Event()` /
  `RuntimeEventCustomFunction` with the oracle's last-registration-wins), and the
  `BeforeEvent`/`AfterEvent` hook-bus variants completing the runtime.go hook
  1:1 port (39 operations × before/after = 78 hooks). The route mirrors the
  oracle's order exactly: session gate (the `Event` RPC falls to the interceptor's
  default full-user-auth branch, so no/unknown token → 401), the `BeforeEvent`
  hook (first `Err` rejects with the hook's gRPC code mapped through the
  gateway's `HTTPStatusFromCode` table and the message; an `Ok(null)` result is
  the oracle's "resource disabled" nil → 404 "Requested resource was not found.";
  any `Ok(...)` replaces the event), then `external = true` forced on every
  client-sent event, then the handler dispatch, then the observation-only
  `AfterEvent` hook, then an empty 200 — so the happy path is always a 200 and
  the only non-200 outcomes are the gate and a before-hook rejection. Divergences
  documented in the module headers: the oracle's bounded async worker queue is an
  inline dispatch (the handler has no failure channel either way, so the response
  never reflects handler work), the before/after points are hook-bus subscribers
  rather than the oracle's single last-registered function, `timestamp` is a
  unix-second integer (a client-sent RFC3339 string is treated as unset), and the
  rejection body carries the hook's gRPC `code` alongside the message. 2 runtime
  tests + 5 live-TCP tests green (handler registration/dispatch/last-wins,
  before/after hook subscribe+emit, session gate + non-POST fall-through, dispatch
  with `external` forced true + the call context's user id, before-hook
  PermissionDenied → 403-with-code, before-hook null → 404-disabled, after-hook
  observation incl. an after-hook Err that never rejects).
- **Native user surface landed (`nakama-server` `user_http.rs`)** — the port of
  the oracle's `api_user.go` `GetUsers` RPC at its grpc-gateway path `GET /v2/user`
  (repeated `ids` / `usernames` / `facebook_ids` query params), the account-lookup
  sibling of the friend/group user-object joins. Session-gated like the oracle's
  API methods (the RPC falls to the interceptor's default full-user-auth branch,
  so no/unknown token → 401); the route mirrors the oracle's order: the
  no-filters short-circuit (all three param lists empty → an empty `Users`, a 200
  not an error), then the lookup, then the response. The lookup resolves the
  matched accounts by id then by username, deduping by user id so a user matching
  both an id and a username appears once (the oracle's single-row `id = ANY(...)
  OR username = ANY(...) OR facebook_id = ANY(...)` query dedups the same way).
  Divergences documented in the module header: the house's seq-string ids skip the
  oracle's `uuid.FromString` validation ("ID '...' is not a valid system ID.") — an
  unknown id simply matches no account; the auth store tracks no `facebook_id`
  column so the `facebook_ids` branch is inert; there is no status registry so the
  `online` flag is always false; the returned object is the house's lean record
  (`id`/`username`/`display_name`/`avatar_url`/`lang_tag`/`online`) rather than the
  oracle's full `User` message (no metadata, social ids, edge_count, wallet, or
  timestamps, which the house's `Account` does not track); and query values are
  used raw (not URL-decoded), matching `http::query_param`. 4 live-TCP tests green
  (session gate + non-GET fall-through, the no-filters empty short-circuit, by-id
  + by-username + combined + dedup + unknown-id-omitted lookups with the lean
  object shape, and the inert facebook-ids branch).
- **Native storage surface landed (`nakama-server` `storage_http.rs`)** — the port
  of the oracle's `api_storage.go` handlers at their five grpc-gateway route
  patterns: `PUT /v2/storage` (WriteStorageObjects), `POST /v2/storage`
  (ReadStorageObjects), `PUT /v2/storage/delete` (DeleteStorageObjects — PUT, not
  POST, per the pb.gw.go mux), and `GET /v2/storage/{collection}` +
  `GET /v2/storage/{collection}/{user_id}` (ListStorageObjects). The surface rides
  the house's `nakama-storage` `StorageService`, which already mirrors the oracle's
  `storageWriteObjects` / `storageDeleteObjects` cores (deadlock-free batch order,
  the three OCC version cases — `""` LWW upsert, `"*"` insert-only, else exact
  match — and the write-permission check for non-authoritative ops); client
  writes/deletes run non-authoritative so they respect the stored write permission.
  All five routes are session-gated like the oracle's API methods (they fall to the
  interceptor's default full-user-auth branch, so no/unknown token → 401). The
  write route mirrors the oracle's guards (collection/key must be set; the value
  must be a JSON object, accepted as either a JSON object or a JSON-encoded
  string) before handing the batch to the store; a write rejection (OCC version
  mismatch → FailedPrecondition, or write-permission denial → InvalidArgument) is a
  400 "Storage write rejected.", and a delete rejection (not-found / version /
  permission — the oracle's single InvalidArgument case) is a 400 "Storage delete
  rejected.". Read filters each object by the read permission (public, or
  owner-only for the caller — the oracle's `(read = 2 or (read = 1 and user_id =
  caller))`); list runs the oracle's three branches (no owner → public objects
  across all users, owner = caller → all of the caller's own, owner = someone else
  → their public objects) plus the limit guard (default 1, 1..100) and keyset
  cursor pagination over `(user_id, key)` order. Divergences documented in the
  module header: the house models permissions as two-level booleans (true = public,
  false = owner-only) rather than the oracle's ints, so `read = 0` ("no one may
  read") collapses with `read = 1` and the oracle's int-range write guards do not
  apply; the seq-string ids skip the oracle's uuid validation; responses inject
  `user_id` (the house's `StorageObject` carries the owner only in the backend
  key); the cross-user list branch scans every stored object (the house's KV
  backend has no collection-scoped cross-user index); and the list cursor is a
  base64url(JSON) `{user_id, key}` keyset rather than the oracle's gob-encoded
  `(read, key, user_id)` cursor. 6 live-TCP tests green (session gate across all
  five routes, the write→read→delete round-trip incl. the empty-ops short-circuits
  and the JSON-encoded-string value, read-permission filtering public/private/
  owner, the write guard gates, the list branches + cursor follow + limit guard +
  malformed cursor, and the OCC version + insert-only rejections).
- **Native session surface landed (`nakama-auth` session core + `nakama-server`
  `session_http.rs`)** — the port of the oracle's `api_session.go` handlers at
  their two grpc-gateway paths, with the asymmetric routing the pb.gw.go mux
  defines: `POST /v2/account/session/refresh` (`SessionRefresh`, the one session
  route the interceptor whitelists — it needs no user session because the refresh
  token authenticates it) and `POST /v2/session/logout` (`SessionLogout`,
  session-gated like the oracle's other API methods). Because refresh lives under
  `/v2/account/`, the client authenticate catch-all is now single-segment-only so
  the deeper path falls through to the native handlers. `nakama-auth` gained the
  session core first: `session_by_refresh` (resolve the session a refresh token
  belongs to), `refresh` (the oracle's `SessionRefresh` core — resolve, confirm
  the account, reissue a fresh token + refresh token with `created = false` and
  drop the old), and `logout_session` (the oracle's `SessionLogout` core — a
  session/refresh token that is unknown or foreign is `SessionTokenInvalid` /
  `RefreshTokenInvalid`, both empty drops every session the user holds). The
  routes mirror the oracle's order: the `BeforeSessionRefresh`/`BeforeSessionLogout`
  hooks (reject on the first `Err`, `Ok(null)` → 404 "resource disabled", `Ok(...)`
  replaces the body), the empty-refresh-token guard (400 "Refresh token is
  required."), the auth core (refresh-token invalid → 401 "Refresh token invalid
  or expired."; account missing → 404 "User account not found."; logout token
  invalid → 400), the observation-only after hook, then the session / empty 200.
  Divergences documented in the module headers: the house's opaque self-contained
  tokens are not expiring JWTs and there is no separate refresh cache, so a
  refresh mints a new token and drops the old rather than re-signing the same
  token id; the auth store tracks no `disable_time` column so the oracle's
  banned-account branch cannot fire; the request `vars` map is accepted but inert;
  the refresh response is the house's full `Session` record (as the authenticate
  route already returns) rather than the oracle's token/refresh_token/created-only
  session; and the before/after hooks are the house runtime's hook-bus subscribers
  (`Hook::BeforeSessionRefresh` etc., already present in the 78-hook port) rather
  than the oracle's single last-registered function. 4 nakama-auth unit tests + 8
  live-TCP tests green (refresh gates + empty-token + unknown-token + non-POST
  fall-through, reissue with old-token-death, logout session gate + by-token +
  by-refresh + all-sessions + foreign/unknown-token rejection, and the
  before-hook reject/disable on both routes).
- **Native matchmaker stats surface landed (`nakama-match` stats + `nakama-server`
  `matchmaker_http.rs`)** — the port of the oracle's `api_matchmaker.go`
  `GetMatchmakerStats` RPC at its grpc-gateway path `GET /v2/matchmaker/stats`.
  `nakama-match` gained the stats core first: a `create_time` on every `Ticket`
  (set at open), and `Matchmaker::get_stats()` returning a `MatchmakerStats`
  (ticket count + oldest ticket creation time). The route is session-gated like
  the oracle's API methods (the RPC falls to the interceptor's default
  full-user-auth branch, so no/unknown token → 401); the stats are server-wide,
  so the caller's identity is only the gate, and the handler reads the matchmaker
  state and returns `{ticket_count, oldest_ticket_create_time, completions}`.
  Divergences documented in the module header: the oracle's `MatchmakerStats`
  also carries a per-match `completions` list which the house does not track, so
  `completions` is always an empty array (kept for wire-shape compatibility);
  `ticket_count` counts the tickets currently in the queue (Searching) with the
  oldest of their creation times as a unix-second integer (the house convention)
  rather than the oracle's RFC3339 timestamp; the house runtime's 39-operation
  hook set does not include the matchmaker-stats operation, so this surface runs
  without the oracle's before/after hooks; and wire keys follow the house's
  snake_case convention. 1 nakama-match unit test + 2 live-TCP tests green
  (stats reflect the queue count/oldest-time as tickets open and resolve, session
  gate + non-GET fall-through).
- **Native party list surface landed (`nakama-match` party listing + `nakama-server`
  `party_http.rs`)** — the port of the oracle's `api_party.go` `ListParties` RPC
  at its grpc-gateway path `GET /v2/party`. `nakama-match` gained the listing
  first: the `Party` record now carries the oracle's `open`/`hidden`/`max_size`/
  `label` fields (defaulted at create, so the existing call sites are untouched),
  and `PartyRegistry::party_list(limit, open, query, cursor)` filters by the open
  flag and a case-insensitive name/label query, orders by party id, and paginates
  with a keyset cursor. The route is session-gated like the oracle's API methods
  (the RPC falls to the interceptor's default full-user-auth branch, so no/unknown
  token → 401); the list is server-wide, so the caller's identity is only the
  gate, and the handler applies the oracle's limit guard (default 10, 1..100 →
  400) before returning `{parties, cursor}` with the oracle's wire field names
  (`party_id`/`open`/`hidden`/`max_size`/`label`). The house runtime's
  39-operation hook set does not include the party-list operation, so this surface
  runs without the oracle's before/after hooks. Divergences documented in the
  module header: the house has no close/join-limit/hidden-visibility mechanism
  (`open` always true, `max_size` always 0, `hidden` carried but not gating), the
  query matches name/label rather than the oracle's metadata query language, and
  the cursor is a party-id keyset where an unknown cursor is not an error. 1
  nakama-match unit test + 2 live-TCP tests green (filters/order/cursor pagination
  + open filter, session gate + limit guard + non-GET fall-through + the wire
  field shape).
- **Native match list surface landed (`nakama-match` match listing + `nakama-server`
  `match_http.rs`)** — the port of the oracle's `api_match.go` `ListMatches` RPC
  at its grpc-gateway path `GET /v2/match`, completing the match cluster (the
  matchmaker stats + party list + match list read surfaces). `nakama-match` gained
  the listing first: the `Match` record now carries the oracle's `authoritative`/
  `label` fields (defaulted at create, so the existing call sites are untouched),
  and `MatchRegistry::list_matches(limit, authoritative, label, min_size,
  max_size, query)` filters by the authoritative flag and label (when set), by
  member count within `[min_size, max_size]` (when set), and by a case-insensitive
  label query, ordered by match id. The route is session-gated like the oracle's
  API methods (the RPC falls to the interceptor's default full-user-auth branch,
  so no/unknown token → 401) and mirrors the oracle's guards in order: the limit
  guard (default 10, 1..100 → 400), the label/query-not-supported-for-non-
  authoritative guards, the min/max-size sign guards, and the min<=max guard,
  before returning `{matches}` with the oracle's wire field names (`match_id`/
  `authoritative`/`label`/`size`). The house runtime's 39-operation hook set does
  not include the match-list operation, so this surface runs without the oracle's
  before/after hooks. Divergences documented in the module header: the house hosts
  every match itself so `authoritative` is always true and `label` is always empty
  (no per-match label assignment yet), the query matches the label rather than the
  oracle's match-query language, and the response carries no cursor (the oracle's
  `ListMatches` response has none either). 1 nakama-match unit test + 2 live-TCP
  tests green (filters/size/limit, session gate + the full guard set + non-GET
  fall-through + the wire field shape).- **Native link/unlink surface landed (`nakama-auth` identifier registry +
  `nakama-server` link_http)** — the port of the oracle's `api_link.go` /
  `api_unlink.go`: all 20 gateway routes (10 under `/v2/account/link`, 10 under
  `/v2/account/unlink`), every one POST and session-gated. The locally
  verifiable providers port in full — custom, device, email and steam (through
  the house's real ticket verification behind the partner-config guard) — plus
  the generic registry routes; the guard order, the oracle's exact messages and
  the last-identifier unlink rule live in the nakama-auth core, which now
  carries the oracle's identifier columns on `Account` (`custom_id`/`steam_id`,
  plus a salted-hash `password` record for LinkEmail — the house's stand-in for
  bcrypt until the persistent store) and a device registry standing in for the
  oracle's `user_device` table (device auth now registers its row, and account
  deletion cascades it like the oracle's foreign key). The external providers
  (apple/facebook/facebook-instant-game/gamecenter/google) need a remote social
  client the house does not have: a link (or an unlink presenting a credential)
  answers the oracle's own FailedPrecondition shape — the exact message the
  oracle's Apple guard uses — while an unlink with no credential still ports
  faithfully, since the oracle's no-token unlink is just a last-identifier-
  guarded no-op clear. Divergences documented in the module header: the oracle's
  facebook/google/gamecenter/facebook-instant-game cores would attempt remote
  verification offline rather than answer not-configured; the house registers no
  runtime auth providers so the generic link answers the oracle's own NotFound
  and the generic unlink always hits the last-identifier guard (house device
  rows are provider-less); and the house's 39-operation hook set has no
  link/unlink operations, so the surface runs without hooks. 11 nakama-auth unit
  tests + 6 live-TCP tests green (validations/uniqueness/last-identifier, the
  device-row registration + cascade, the steam/external precondition order, the
  generic-route misses, and the session gate + fall-through).

- **Native channel surface landed (`nakama-realtime` channel history +
  `nakama-server` channel_http) — the last native surface** — the port of the
  oracle's `api_channel.go` `ListChannelMessages` RPC at its gateway path
  `GET /v2/channel/{channel_id}`. The core lands across three crates:
  `nakama-protocol` gains the `ChannelMessage` record (the oracle's
  `api.ChannelMessage` wire shape), `nakama-core` gains the
  `GroupStore::user_state` lookup behind the oracle's `groupCheckUserPermission`,
  and `nakama-realtime` gains the oracle's `ChannelIdToStream` (the
  `<mode>.<subject>.<subcontext>.<label>` id grammar, modes 2/3/4), the
  `ListCursor`, the persisted channel history in the `MessageRouter` (standing in
  for the oracle's `message` table — the CHANNEL_MESSAGE op now records
  oracle-shaped rows), and the `channel_messages_list` core: cursor
  direction/stream validation, the (create_time, id) keyset, the limit+1 overflow
  into the next cursor, the first-row prev cursor, the previous-page flip, the
  per-mode wire fields, and the cacheable cursor. `channel_http` mirrors the
  API-layer guard order exactly — empty-channel-ID 400, limit guard (default 1,
  1..100), forward default true, stream conversion, then the core's cursor
  validation and the permission gate (group channels need a group→user edge with
  state <= member; DM channels need the caller to be a participant), keeping the
  oracle's rule that a cursor error wins over a permission error. Divergences
  documented in the module header: the history is the router's in-memory log
  (per-process, every message `persistent: true`); the cursor is base64url(JSON)
  rather than the oracle's gob, with no StdEncoding backwards-compat fallback; an
  unparseable `limit` falls back to the default (house numeric-query convention);
  wire keys are snake_case with UNIX-nano timestamps and unset per-mode fields
  omitted; absent cursors emit `""` (party-list precedent); and the house's
  39-operation hook set has no channel-list operation, so the surface runs
  without hooks. 3 nakama-realtime unit tests (stream parsing + per-mode guards,
  the history record, pagination/validation including the prev-page flip) + 5
  live-TCP tests (session gate, the full guard set, list + pagination + prev-page
  walk + backward listing + cursor mismatches, group permission, DM guard) green.
- **Native account surface landed (`nakama-auth` auth cores + `nakama-server`
  account_http) — the game's real menu path** — the port of the oracle's
  canonical account routes (`api_account.go` + `api_authenticate.go` + the
  `Account` CRUD): the coverage audit found the game client walks
  `POST /v2/account/authenticate/steam?create=true&username=<steamid>` then
  `GET /v2/account` (RE assessment line 660), paths the house's flat
  `/v2/account/{provider}` dev convention never served. `nakama-auth` gains the
  oracle's create-aware cores: `authenticate_with_create` (the `created` flag now
  reports the insert, correcting the house's earlier always-`true`; `create=false`
  against an unknown id is the oracle's NotFound "User account not found."),
  `authenticate_steam_with_create`, `authenticate_email` (lowercased-email lookup,
  salted-password verify, create guard, the users_username_key AlreadyExists
  guard), `authenticate_username` (never creates; the oracle's deliberate
  no-disambiguation of missing-vs-wrong password), `verify_password` (the
  salted-SHA-256 stand-in for bcrypt), and `user_devices`. The Steam core now
  stores the verified steam id on the row (users.steam_id), so GetAccount carries
  it. `account_http` serves the canonical `POST /v2/account/authenticate`
  (generic — always the oracle's NotFound "Authentication provider not found:
  {lowered}" since the house registers no runtime providers), the
  `{custom,device,email,steam}` provider routes with the oracle's exact API-layer
  validation messages and order, the five external providers short-circuit to the
  not-configured precondition, and the session-gated `GET`/`PUT`/`DELETE
  /v2/account` (GetAccount in the oracle's field vocabulary — slim `user`, wallet
  as a JSON string, `devices`, `custom_id`, steam-only `providers`; UpdateAccount
  with the username 1-128 guard and the tri-state nullable columns; DeleteAccount)
  plus `GET /healthcheck`. The flat house route coexists (the `http.rs` catch-all
  excludes the `authenticate` segment). Divergences documented in the module
  header: offline steam trusts the client-presented identity (RE-observed wire =
  the query username, plus the house's body `id`); no disable column, so the
  oracle's "User account banned." checks have no counterpart; an unparseable
  `create` falls back to the default (house bool-query convention). 8 nakama-auth
  unit tests (created flag, create=false NotFound, email create/verify/guards,
  username-clash AlreadyExists, username login, verify_password, user_devices) + 9
  live-TCP tests (custom create + GetAccount gate, custom/device/generic
  validation, steam offline + providers, external not-configured, email
  create/login/username-login, update+delete, healthcheck) green.

- **Playtest grounding (2026-12-22):** the lobby/stat-sync RPCs the client
  calls by plain name landed as real handlers — `masterstartfunction` now
  returns the profile the lobby loads (stored `playerstats`/`cosequipped`/
  `gifts` collections in the game's `{key, value}` shape + `servertime`),
  `statChangeArray` accumulates deltas into the account's metadata (new
  `Account.metadata` + `AuthService::apply_stat_deltas`), `getbuildinfo`
  keeps the game's `maintenence` misspelling verbatim, `getsteaminfo` echoes
  avatar/nick. `masterstartfunction` left the fixed-response literal RPC list.
  Boot seeds the six stat boards the client writes verbatim (`TotalSP`,
  `TotalPlayKD`, `TotalPres`, `TotalCash`, `TotalXP`, `TotalStash` —
  documented divergence: the oracle 404s writes to undefined boards and
  creates them via console/migrate; a fresh self-hosted server has no console
  history, and the native surface only writes non-authoritative boards).
  New `playtest_smoke` bin replays the offline client's recorded request
  sequence (healthcheck → steam authenticate → account → storage write →
  storage lists → masterstartfunction → statChangeArray → getbuildinfo →
  leaderboards) against a live server; 11/11 green on the release binary.
  Walkthrough: docs/PLAYTEST.md.

- **PGOS social-backend seam (2026-12-22 night):** the offline client's
  `pgos_client.dll` dials the house stand-in instead of Tencent PGOS
  (pvemode rewrites `pgos_res/pgos_config.ini` to the bridge port). Wire
  contract recovered from the `pgos_client.dll` decomp (exe-re-specs/extracts/):
  envelope `{"result": <int>, "message": <str>, "data": {...}}`, result 0 =
  SDK success; `AuthenticationRsp` data fields from FUN_18033ccf0. The old
  responder's envelope lacked `result`, so the SDK silently rejected auth and
  its state machine never settled; the fixed envelope was accepted live (auth →
  `player/set_one_player_kvdata` + `group/get_group_list` burst, GUILD bar
  rendered natively — docs/shot-wake-6*.png). Fold: the contract now lives in
  `nakama-protocol::pgos` (`is_pgos_path` + `body_for`), mounted on the client
  port as `nakama-server/src/pgos_http.rs` (both editions answer identically);
  `pgos-standin` reuses the same functions. 2 protocol tests + 100 nakama-server
  tests green.
- **Lobby UI forensics outcome (MODE/REGION "-" + empty crew slots):** Kismet
  disasm (pak-extracted/functions/mainmenu_kismet_disasm.txt 34716-35315) shows
  `Txt_REGION`/`Txt_ModeTypeMessage` are written only by the launch widget's
  init branch, which reads `MatchmakeSettings.sav` (region present on disk, no
  type field; `isCrewsVersion` is written by C++, not Kismet). Live probes
  (bridge dir_eval v17-v20) proved the game's own `SetMatchmakingRegion`/
  `SetMatchmakingType`/`Construct` run (pcall-true) on every reachable
  `MM_LaunchToMatchMain_C`/`Crew_LaunchToMatchBtn_SubWidget_C` instance yet the
  drawn row never changes — the drawn "-" row is not patchable from the mod Lua
  surface. The settle path stays vanilla: the matchmaking settings screen
  (save write + `ED_MatchmakingSettingSelected` delegate) and the interaction-
  triggered social flow. No widget hacks (vanilla-parity rule); probes kept
  light after the 2026-12-22 crash (EXCEPTION_ACCESS_VIOLATION @ ~708s during a
  heavy TextBlock scan).

- **Social-layer settle via synthetic nav clicks (2026-12-22 night):** xdotool
  top-nav clicks land after calibration (tab step ~180px: TRADE@848, PLAY@1028,
  CONTRACTS@1208, SOCIAL@1388, SETTINGS@1568 at y≈22, left-monitor game). With
  SOCIAL opened, the guild panel renders fully native (guild "Marauders",
  captain, officers, crew mates, 13/50) and the bottom GUILD bar shows its
  label (docs/shot-social-4-small.png, shot-after-social-crop.png); SDK burst
  `player/set_one_player_kvdata` captured. The SETTINGS tab highlights and
  dials one request but its panel never renders offline (matches the hidden
  SIGIS_MatchmakingSettings_Widget finding). MODE/REGION "-" and empty crew
  slots persist; settings-screen save-write via
  `SIGIS_MatchmakingSettings_Widget::MatchMakingSettingChanged`/`MatchmakingTypeChanged`
  (probe v21) rewrites MatchmakeSettings.sav through the game's own path and
  survives restarts (pvemode slots only manage backend/state.json).

### 2026-12-22 night — "-" row bisect (probes v24-v31), parked state, stuck tick

- **v26 falsified "drawn row = MM widgets":** collapsing `MM_LaunchToMatchMain_C`
  instances 3/4 left the drawn "-" row untouched. v27 restored all four
  instances (`SetVisibility(0)` true x4), undoing the collapse.
- **v27: the game's own captain-cancel is Lua-callable.** `Force_CancelMatchmaking_Captain`
  (LocalVirtualFunction on `SIGIS_MenuMain_C`, disasm 72036-72131) returned true
  — widget-blueprint function graphs ARE exposed to Lua in this build — yet the
  parked visual (spinner arc, "-" row, no "+" slots) did not clear. The searching
  state is not a cancelable matchmaking search.
- **v28/v29: "-" is the universal placeholder.** `GetText()` returns FText userdata
  (v28's `== "-"` scan was a false negative; `:ToString()` needed). v29 found 204
  TextBlocks reading "-". The MM3/4 member texts read `STANDARD MODE` / `USA EAST`
  live — members hold real values and are NOT the drawn row; the drawn value cells
  are separate widgets waiting on a writer that never runs offline.
- **Network is not the differentiator:** this session's WinHTTP traffic all lands
  on nakama-server :7350 (steam auth, /v2/account, storage, getbuildinfo rpc)
  200-answered; capture/pgos-probe.log shows the identical PGOS pattern in every
  session (auth -> `mylook` kvdata -> `/group/get_group_list` poll ~every 30s,
  empty-ok). The 15:12 settled session predates the pgos probe, so no capture diff.
- **State enum:** `CurrentMatchmakeState` (switch at disasm ~11600 gating
  Border_Start/Cancel/Ready/CrewMatchmaking, states 0-4) reads back as a UObject,
  not a number — not directly readable from Lua.
- **Stuck session -> restart:** after the probes the mod Lua tick stopped logging
  (last UE4SS line 16:45:31 "profiler on") and stopped consuming new dir_eval
  files while the game thread spun; session was also poisoned by the parked state.
  Full restart (`pvemode.py direct-run --sid save-1`) taken for a clean baseline;
  observing whether the row settles on its own like the 15:12 stable shot
  (docs/shot-stable-1512-crop.png).
- **v34 scan CRASHED the build** (user-reported dialog; pvemode exit 3, folder
  restored). GetParent-walk scans are now banned in probes; use GetFullName
  strings only. The 16:45-17:45 "stuck tick" session and this crash are the two
  data points that ended the live-bisect era.
- **ROOT CAUSE (v36 + disasm):** the drawn row is `SIGIS_MenuMain`'s
  `Txt_PGOS_Matchmaking_WhichMode`/`Txt_PGOS_Matchmaking_WhichRegion` (+ the
  `_CrewMemberView`/`_CrewMember` variants), not the MM_LaunchToMatchMain
  widgets: v36 GetFullName bisect over all 205 "-" textblocks named them; v35
  (correct `Collapsed` enum — v26's `SetVisibility(4)` was
  SelfHitTestInvisible and still drew, invalidating that falsification) left the
  row up with the package shells collapsed. The writer branch
  (disasm ~101560-101700) reads `BP_Savegame_Functions:Load_CrewsMatchmakingType`
  / `Load_MatchmakingRegion` -> `MatchmakingTypeToPrettyName` /
  `MatchmakingRegionToPrettyName` and renders the crew-slot "+" boxes; the
  not-in-crew reset (`PGOS_RefreshNotInCrewLook`) writes "-" and sets
  `LoadingImage01_MIC` — the spinner arc. Offline the PGOS crew/lobby push that
  triggers the refresh never arrives, so neither branch runs and the row parks.
- **FIX (v38 + splash.lua):** `FORCE_CrewDataUpdate_NoCaptainCheck`,
  `PGOS_RefreshMyCurrentCrewInfo` and `New_RefreshCrewInfo_OldSystem` are
  Lua-callable game functions on MenuMain; calling them settled the row live
  (docs/shot-v38-crop.png: STANDARD MODE / USA EAST / three "+" boxes / ship
  thumbnail, spinner gone). splash.lua now triggers the trio once after the
  matchmaking area is up (game's own writers, offline glue — the mod only pulls
  the trigger, same category as `SetAndSaveRegionSelect`). Vanilla-parity end
  state stays on the backend: answer the crew queries (get_group_list with a
  self-crew) so the game's own PGOS callback fires the refresh itself; that is
  the next backend item, contract now concrete from disasm ~101560-101700.

### 2026-12-22 night — left cluster vanilla parity (READY bar, START RAID, bottom strip)

User report: the left ready bar "looks different to the vanilla ready bar".
Three deltas vs the vanilla reference (docs/cmp-vanilla-left.png): the row drew
the READY look (checkbox + READY), the label read START RAID, and an extra
orange strip sat under the cluster.

- **Probe v40/v41:** the four state borders (`Border_StartMatchmaking` /
  `_CancelMatchmaking` / `_isReady` / `_CrewisMatchmaking`) live on
  `Crew_LaunchToMatchBtn_SubWidget_C`, and there are TWO transient copies
  (Captain + Crewmember, siblings under `MainMenuOptions.WidgetTree`, NOT under
  the MM_LaunchToMatchMain instances). v41 census: both transient copies drew
  (`self=1`); the extra orange strip was the Crewmember copy. The solo MM twin
  was already collapsed and was never the cause.
- **Root cause (game's own Kismet, disasm 100599-100690):**
  `SIGIS_MenuMain::PGOS_CrewOrCaptainView(isCaptain)` is the view switch —
  captain: Captain copy + `Btn_ModeTypeSelect`/`Btn_RegionSelect` visible,
  Crewmember copy collapsed; crewmember: the reverse. Offline it never runs (no
  PGOS crew push), so both copies stack and the button parks in the ready look.
  The Captain copy's own idle state is `ChangeMatchmakingState(0)` (disasm
  11571): the START MATCHMAKING border.
- **FIX (splash.lua one-shot glue, the game's own functions as triggers):**
  `PGOS_CrewOrCaptainView(true)` on the live MenuMain +
  `ChangeMatchmakingState(0)` on the transient Captain copy.
- **Keep-alive regression (v41b):** `showMatchmakingArea`'s hidden-node walk
  tracks `P.cbtn`; caching the FIRST transient copy (Crewmember) made the
  keep-alive read it hidden after the view switch collapsed it and show it
  back — the bottom strip returned. `P.cbtn` now prefers the Captain copy.
- **Label:** lobbylabel.lua's `START RAID` relabel was a mod deviation;
  removed — the button keeps vanilla's START MATCHMAKING (offline the raid
  still loads through a searching beat, so the vanilla label is accurate). The
  guide's dead-video texts that said "press START RAID" say START MATCHMAKING.
- **Verify:** fresh boot, docs/cmp-ours-v42.png matches the vanilla crop —
  orange top / START MATCHMAKING / dark gradient, no READY, no bottom strip.
  Log lines: "crew-data refresh called" + "captain view + idle launch state
  set". Backend crew-fill (get_group_list self-crew) remains the vanilla-parity
  end state for the whole cluster; this glue is the offline bridge until then.

**Same night, user reports:** clicking the REGION box opens nothing; the "+"
boxes open the hire menu (PvE bots) instead of inviting friends; the left social
rail is still absent.

- **Probe v43:** `Btn_ModeTypeSelect`/`Btn_RegionSelect` read `enabled=false`
  offline — a click reaches nothing. The game's own idle handler
  `PGOS_IsMatchmakingLook(false)` (disasm 101205-101290) enables them on the
  captain path, but its captain branch also needs `PGOS_I_Am_Captain`, unset
  offline, so the call took the crewmember path. Glue now calls it, re-asserts
  the Captain idle state, and enables both buttons directly as a logged
  fallback (log: "MODE/REGION buttons enabled by hand").
- **Probe v44:** with the buttons enabled, `RunMatchmakingAndRegionSelect(false)`
  still leaves the page collapsed: the page's region rows are built in the
  type-select widget's Construct from `GetPingsForMatchMaking` (disasm
  12199-12350), and the ping list never populates offline — no dial for it
  reaches the PGOS stand-in or the nakama capture. So the REGION page needs the
  backend responder's region-ping answer before it can show anything.
- The "+" → hire-menu wiring is crewlobby.lua's offline crew-fill stand-in
  (hooked slot presses open the hire page); real invites need the friends/party
  graph the backend must supply (slice30 social families). The rail is the same
  missing social handshake. All three fold into the backend PGOS responder
  workstream: region pings, friends, groups/invites, handshake+push.

**Crew-fill first increment (same night):** `nakama_protocol::pgos::body_for`
now answers `/group/get_group_list` with a self-crew envelope (superset of
plausible group/member keys — the SDK's wire shape is unrecovered, the live
client is the acceptance test); protocol tests updated and green; stand-in
rebuilt and restarted. **Live check:** the current game session never dials
get_group_list at all (the polls in the capture are older sessions) — the
client's social subsystem that owns the poll (and the rail, the pings, the
friends) never initializes offline. So the envelope waits for a dial that only
happens once that subsystem comes up; the gate is the pgos_client.dll
init/handshake (slice30 Route A). Next t8 step: RE the dll's social-subsystem
init to learn what establishes it (WS handshake? ticket validation?), then the
backend completes it and the whole family (poll, rail, pings, friends) follows.

## Same night, continued: the persistent-conn gate (Route A RE results)

slice30 Route A landed the shape of the social-subsystem gate in pgos_client.dll:

- `PersistentConn::Impl::RealStart`'s auth callback (FUN_1807bfb20) calls
  `WsConnect` (FUN_1807c9cc0, persistent_conn.cpp:482) on a result==0 auth rsp.
  WsConnect dials `GET /wsproxy?player_id=..&player_session=..&websocket_ticket=..&title_region_id=..&os=..`
  as an RFC6455 WebSocket (GUID string + Sec-WebSocket-* headers confirmed in the dll).
- On WS success, `OnWsConnSuccess` (FUN_1807c3340) logs "websocket connect success"
  and fires the game-side interop event `ConnectSuccess` / `sdk_persistent_conn_connect`
  (FUN_1807c7870) — that event is the trigger the social UI (rail, invites, pings) waits on.
- WS messages are JSON envelopes keyed on `MsgType` (incl. `gamecustom`, `kickout`
  dispatch in OnWsMsgReceived FUN_1807c3490).

The captures show the auth dials we answer are the BUSINESS layer's login-manager
retry loop (~6 min cadence), NOT PersistentConn's own auth: `PersistentConn::Start`
(FUN_1807c8af0) has no offline caller, so WsConnect never fires and the whole social
family stays dead. That is the gate for REGION rows / "+" invites / left rail.

Shipped this increment (pgos-standin + nakama-protocol):
- Real RFC6455 handshake for any request carrying Sec-WebSocket-Key (hand-rolled
  SHA1+base64; unit-tested against openssl ground truth incl. the RFC 6455 §1.3 key),
  WS frame logging (op/len/payload) with ping->pong, so the client->server message
  bank lands in capture/pgos-probe.log once anything dials.
- `/dsm/` whitelisted; `/dsm/get_pingsvr_list` answered with a superset ping list
  (interval / first_ping_pkg_cnt / normal_ping_pkg_cnt / items[] with every plausible
  row key) — the region page's rows, ready for when the client asks.

Live check after a fresh boot (glue fired, lobby exposed, probe called the game's own
`RunMatchmakingAndRegionSelect(false)`): still no /wsproxy and no /dsm/ dial. Consistent
with PersistentConn never starting. Next t8 step: find the GAME-side caller of
PersistentConn::Start — prime suspect is conditioning on the game's own nakama realtime
WS session, which stalls offline (pvenet.log floods `ws-slot-unmatched` from
nakama-cpp.dll; see marauders-playtest-realtime-socket-stall).

Config check (same night): the rewritten pgos_res/pgos_config.ini carries
`socket_base_url = ws://127.0.0.1:7352` and `http_base_url = http://127.0.0.1:7352` —
both legs already point at the stand-in. If PersistentConn ever started, its WS dial
would land here. It never does, so the gate is client-internal: the business auth
callback (FUN_180327d20) proceeds only when its session object (FUN_18033e320) is
non-null, and nothing offline sets it. Next RE target: what creates/sets that session
object (the SDK init the game runs at startup). Note: pvenet's inline trampoline is
default-OFF (Denuvo detects it), so capture is IAT-only — fine for HTTP, and the WS
dial would still be seen if it ever fired.

## Same night, part 2: the SDK init path, the vtable, and the live wire (t8)

Export surface of pgos_client.dll (7 exports) and how the game reaches it: the exe
dynamically resolves ONLY `GetSDKInstance` + `DestroyDefaultSDKInstance`
(FUN_140e8b710 loads "pgos_client" and fills the pointer table at DAT_145806870;
thread-safe accessor FUN_140e78a90). 312 game wrappers go through that accessor and
vcall slots 0x8..0x70 — none of them ever calls slot 0.

CClientSDK vftable recovered at 0x180f0ac00 (objdump on the constructor; the
decompiler's own rip-rel comments confirm). Slot map: 0x0 = `CClientSDK::InitSdk`
(FUN_18065d840; logs "pgos_path=..., sdk_version=..." and "Init pgos finished."
from client_sdk.cpp), 0x8 = observer register, 0x10 = impl passthrough,
0x18 = cleanup loop, 0x20 = id query, 0x28/0x30 = `OnAppEnterForeground` /
`OnAppEnterBackground`.

InitSdk (FUN_18065d840) builds, unconditionally: EventBus at +8 (FUN_1806696b0,
RTTI `pgos::EventBus`), PersistentConn at +0x38 (FUN_180669850, RTTI
`pgos::client::PersistentConn`), four more managers at +0x28/+0x48/+0x58/+0x68;
if +0x38 != 0 it pre-wires PersistentConn via FUN_1807b36c0. It also registers the
`/auth/authentication` + `/auth/refresh_player_ticket` endpoints. The gated
post-auth handler (FUN_180327d20, reached via dispatcher FUN_1803380c0 which passes
SDK+8) copies the shared_ptr at manager+0 — the EventBus — and SILENTLY RETURNS when
null: no session fields parsed, no PersistentConn start, no WS. That null-check is
the whole social dead zone.

Live wire evidence (capture/pgos-probe.log): the auth dial is the dll's own stack —
headers `ProtoVersion:1`, `SDKVersion:0.22.1.1220`, `TitleId:5cxdjr`,
`TitleRegionId:nasv_5cxdjr_828`; body carries the user's real Steam open id
(76561190000000000), an encrypted `account_token`, `secret_id:"FV16"`, a signature
and timestamp. So the HTTP layer runs with the REAL title id (not the empty ini one)
even offline. The client re-dials /auth/authentication on a minutes cadence and the
whole endpoint menu across sessions is only {/auth/authentication,
/group/get_group_list, /player/set_one_player_kvdata, /dsm/describe_battle} — no
/wsproxy, no /party, no /friend.

Native file logging: the dll writes `Saved/pgos/logs/clientsdk_*.ploge` (ctlog-
encrypted; deterministic header, not worth cracking). The console leg never reached
our launch stdout even with log_to_console_enable=1. pvemode now forces
log_level=3 + log_to_console_enable=1 anyway (harmless, keeps the option warm).

Shipped this increment: stand-in echoes `Seq` / `ProtoVersion` / `SDKVersion`
response headers (the client tags requests with Seq; if its HTTP manager correlates
on it, missing echo = timeout = the observed auth retry loop). Live experiment
pending: watch whether the retry loop changes shape (stops / advances to other
endpoints / fires the WS dial) against the Seq-echoing stand-in.

## Same night, part 3: memory peek kills the gate-null theory; group wire shape recovered (t8)

Live-process memory peek (wine process maps + /proc/pid/mem, no restart needed):
the pgos_client.dll image is split (header page file-backed, code/rdata via
memfd:wine-image, .data as an anonymous rw chunk sized exactly to .data's va
span). Reading the SDK singleton global (RVA 0x13195f8) gave a live heap
pointer, and dumping the CClientSDK object showed: +0x00 relocated vftable,
+0x08 EventBus pair NON-NULL, +0x38 PersistentConn pair NON-NULL, +0x78 init
flag == 1. InitSdk RAN. The "gate fails on null EventBus" theory is dead —
the gate's inputs are fine, so the failure sits upstream (the auth response
never reaching the gate, or the game never triggering the social connect).

Seq-echo experiment result: NULL. No dial reached the Seq-echoing stand-in at
all during the following session; the auth re-dials seen earlier were not an
autonomous retry loop (likely UI-triggered). The dll does not parse the Seq
response header either (its only "seq" code is the SQLite message cache).

ploge cryptanalysis again abandoned (known-plaintext XOR vs the 18:56:02
ParseSecretKey warn text shows no repeating keystream). Console leg emits only
WARN level even with log_level=3 forced (the ini has no console-toggle key;
config parser keys: account_channel, account_provider, http/socket_base_url,
secret_key, title_id, title_region_id, log_level, log_max_size*, ...).

Group rsp wire shape recovered from the dll parsers:
FUN_1805908f0 reads data.{recommend_group_list, group_list, next_offset,
total_num}; items carry group_brief + player_info_map (FUN_180596dc0); member
items read player_id / display_name / group_nickname / joined_time / remark
(FUN_180595700). The crew envelope in nakama-protocol now carries the
recovered keys (guessed superset keys kept as harmless extras). Stand-in
rebuilt + restarted; the live lobby is the acceptance test for the rail.

## Same night, part 4: the session is read; the ticket/start hop is the silent break (t8)

Every client request carries `Connection: Upgrade, HTTP2-Settings` +
`Upgrade: h2c` (the dll bundles nghttp2). The stand-in answers HTTP/1.1 200 and
the client still reads the bodies (the auth response strings are present in the
live process heap), so 1.1 responses are tolerated.

Heap scan of the live process found our auth envelope strings
(offline-session-1, offline-player-ticket-1) present — the response body is in
memory — but NO websocket-ticket dial and NO /wsproxy dial ever fire.
PersistentConn::Impl::RealStart (persistent_conn.cpp, FUN_1807bfb20) shows the
sequence: session established -> HTTP "get websocket ticket" call -> only then
the WS dial. That ticket call is the hop that never happens offline, so the
social/region/WS chrome stays dead while the lobby itself works through the
mod's own matchmaking hooks (launch.lua/mappick.lua).

UE4SS.log timestamps are UTC (the "18:2x" lines were the 19:2x CET session).
Shipped tonight: Seq echo, crew envelope on recovered keys, describe_battle
branch with recovered battle-list keys. Watcher runs for any new dial.

## 2026-12-23: the saves API landed (dedicated save authority, lane 7 first step)

`saves_http.rs` on the client port: `GET/POST /saves/<id>/state` serving
`<MARAUDERS_SAVES_DIR>/<id>/state.json` — the launcher's `backend/saves/` layout,
so the host's dir is the one copy of truth (SAVE-AUTHORITY.md). Empty saves_dir =
disabled (404); `MARAUDERS_HOST_API_KEY` set = the same `x-raid-ai-key` header is
required; ids outside [A-Za-z0-9_-] rejected so none escapes the dir. The lane's
second step landed the same day: `POST /saves/<id>/settle` books one closed raid's
tally (raidsummary vocabulary: outcome/kills/loot_count/loot_worth) into the
authoritative `user.metadata` — Matches/Escapes/Deaths/K_*/Looted/TotalCash
accumulate the way `statChangeArray`'s apply_stat_deltas does — written tmp+rename
so the authoritative copy never tears. 5 live-TCP tests green (roundtrip + id
guard + key gate + settle wiring + tally math) in the crate's 107. Remaining for
the lane: the sender side (client raid tally reaching the host) and the
dedicated-client settle() no-op once that path is live end-to-end.
