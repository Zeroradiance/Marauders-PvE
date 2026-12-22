# Slice 30 — PGOS Social Boundary Map (vanilla chrome offline)

**Date:** 2026-12-22 · **Status:** first complete map; backend responder is the next workstream.
**Goal:** the vanilla client must build its own social chrome offline — left rail, friends, mail, chat,
announcements — against **our** backend. Supersedes the "bypass/replace, not replicate" scope for the social
UI (slice16 §3, assessment §PGOS row revised the same day): the Lua bypass stays for crews/matchmaking, but
the PGOS overlay chrome is part of the vanilla-parity goal. Standing rule: service-gated vanilla features are
fixed in the backend, never by mod widget hacks.

---

## 1. Why the chrome is absent offline (evidence)

- The game constructs `PgosOverlay_BP_C` only after a **completed PGOS social handshake**. Vanilla chain:
  handshake → `SIGIS_LoginWidget` → `SIGIS_MasterMenu:LogInSuccess()` → `StartMainMenu`
  (`pak-extracted/functions/mainmenu_kismet_disasm.txt`: LoginWidget→LogInSuccess call site ~69712;
  LogInSuccess/StartMainMenu stubs ~77688-77700). Offline the login title is dropped → chain never runs →
  rail **absent, not hidden**.
- Force-creating the widget draws it empty AND dials social → toast pulse ("Failed to connect, social service
  is temporarily unavailable…", `PgosToastMessage_BP_C`); `Initialise_PGOS_Systems` dials the same way.
  Both attempts reverted in the mod (commits 8d8feabd, 753e8f56) — they fought the vanilla gate.
- `backend/coverage.json`: the stand-in has **never seen PGOS traffic** — the client's social dial never
  reaches our server. Every UI gap on the rail side is a backend gap wearing a UI costume.

## 2. Client call chain (the layers a responder must sit behind)

1. **Blueprints** — PgosOverlay plugin: 157 widget CDORs under `pak-extracted/misc/cdos_out/plugins/PgosOverlay/`
   (Friends incl. `ContactsEntries`/`Subview`; Mail under `Chat2/Mail`; Chatting conversations/emoji/group
   members; Announcements; Account incl. `PgosAccountService_WBP` + `PgosOverlayLoginEntry_WBP`; Elements).
   CDORs carry CDO class refs only; the call graph lives in blueprint bytecode
   (`pak-extracted/functions/functions_out/functions.jsonl`, 10,174 records).
2. **Native managers** — 567 exe `UPgos*` classes, family-mapped in slice16 §2 (chat / contacts-friends /
   announcements / avatar / account-auth / actions-registry / menu-chrome) + `PgosBlueprintFunctionLibrary`
   + the `/Script/PgosSDKCpp` script module (names census: 26 / 13 / 17 package refs).
3. **pgos_client.dll** (21 MB) — proprietary TLS + own sockets + CEF web views. Recovered C confirms the
   native surface from the other side: `pgos::client::CMatchmakingRaw::Impl::{AcceptMatchedBattle,
   CancelMatchmaking,RejectMatchedBattle,RejectMatchmaking}` + `rds::foundation::ThreadPool` (slice29 §3;
   stage132 recovery 7/7 ok).
4. **Wire** — `wss://{lc}.ws.pgos.intlgame.{com}` + `https://{lc}.client.pgos.intlgame.{com}`
   (`pgos_res/pgos_config.ini`, read-only check).
5. **Auth anchor** — t17os launcher token: `FUN_1408ffad0` → `POST …/auth/get-token` → `Currentt17osToken`
   gates the PGOS/raid session (DISASM-EVIDENCE §6).

## 3. Server contract — the `PgosClientAPI*` endpoint surface

Full list: **`exe-re-specs/pgos-clientapi-endpoints.txt`** (220 endpoints + the bare `PgosClientAPI` label;
extracted 2026-12-22 from the saved-C shards `disasm/full-decomp/decomp-all-00{0..4}.jsonl` with
`grep -ohP 'PgosClientAPI[A-Za-z0-9_]*' | sort -u`; slice28 counted 218 with a tighter regex — the file is
authoritative). Families: friends/social ~20 · groups ~45 · chat/messaging ~25 · parties/lobbies/worlds ~30 ·
matchmaking/battle ~25 · mail ~8 · KV data ~30 · progression ~6 · store/economy ~10 · account/auth ~10 ·
presence/privacy ~10.

**Handshake-critical subset** (what must be answered for the client to build its own chrome):
`Login` / `LoginPGOS` / `AutoLogin` / `RefreshToken` / `ReLoginPGOS` / `UpdateAccountToken` / `GetGmeTicket`,
then `GetMyInfo`, `GetMyPresence`, `GetFriendList`, `GetReceivedFriendRequests`, `GetMyGroupList`,
`GetMailBadgeNum`.

## 4. Interception routes (client stays 100% vanilla)

- **Route B (preferred) — answer at the client's SDK boundary.**
  - **B1 proxy `pgos_client.dll`:** a drop-in that implements the same native API (the `pgos::client::*`
    pimpl surface) and answers social calls from the Rust backend. Needs the exe's import surface from
    `pgos_client.dll` (PE import directory — static read; Denuvo guards runtime sections, the import table
    is standard — verify with a small Rust dumper).
  - **B2 pvenet IAT seam:** `pvenet.dll` already redirects nakama ordinal imports; extend to the PGOS dial.
    Note: the PGOS TLS stack lives *inside* the DLL, so a dial redirect alone can't answer protocol — B2
    only works paired with B1 or a wire terminator.
- **Route A — RE the PGOS wire protocol** (pgos_client.dll's TLS stack) and serve it server-side. Fallback;
  largest RE cost; only needed if a client-side boundary hook proves impossible.
- **Route C (rejected for chrome):** Lua/UE4SS widget construction — violates the standing vanilla-parity
  rule; kept for debugging only.

## 5. Evidence gaps + closing paths

| Gap | Closing path | Cost |
|---|---|---|
| exe → `pgos_client.dll` import list | Rust PE import dumper over the game exe (read-only) | cheap |
| `PgosSDKCpp` UFunction list | census grep / UE4SS SDK dump | cheap |
| Per-widget SDK call mapping | decode PgosOverlay package bytecode from `functions.jsonl` | medium, on demand |
| Wire payload shapes | Route A only; **not needed for Route B** (the client's own SDK produces/consumes payloads) | large, deferred |

## 6. Backend responder — next workstream

Rust social service = handlers for the handshake + social/group/mail/KV families over our store; auth = our
t17os-shaped token. **Milestone 1:** handshake completes → the client builds the rail itself (vanilla
`PgosOverlay_BP`, no Lua widgets); friends list served from our store. Toasts disappear because the dial now
succeeds instead of failing.

## 7. Repro

```sh
cd ~/Projects/marauders
grep -ohP 'PgosClientAPI[A-Za-z0-9_]*' exe-re-specs/disasm/full-decomp/decomp-all-00[0-4].jsonl | sort -u
grep -n 'LogInSuccess\|StartMainMenu' pak-extracted/functions/mainmenu_kismet_disasm.txt
ls pak-extracted/misc/cdos_out/plugins/PgosOverlay/Content/BlueprintUI/
```