# Marauders Exe-RE Specs — Deliverables Index

**Project:** self-hosted Marauders client-server (own Rust backend, no official servers).
**Target:** `RaidGame-Win64-Shipping.exe` (UE 4.26, Steam appid 1789480, sha256 `eae97d2fc03d…b28`).
**Method:** 100% read-only static RE. **Game install untouched / pristine / playable.** No runtime steps
were taken (join-bounce runtime observation is PARKED for user consent + EAC ground rules).
**Scope:** the two pillars from `PAK_WORK_STATUS.md` §6 — (1) network/GraphQL/GameLift/AwsWs client logic,
(2) MYTurret/replication entry points — plus the pak↔exe cross-reference.

---

## What's here

| File | Slice | What it is | Status |
|---|---|---|---|
| `slice2-nakama-backend-spec.md` | 2 | The Nakama + 78 `AwsN_*` custom backend surface: architecture, protocol surface, all 78 ops categorized with typos preserved, what a replacement backend must serve. | strings-backed ✅ |
| `slice3-matchmaking-flow-spec.md` | 3 | Matchmaking: 3 transports (AwsWs / Nakama MM / GameLift SDK), 3 state machines, MM data fields, join handshake, kick/bounce surface. | strings-backed ✅ |
| `slice5-gamelogic-replication-spec.md` | 5 | Game-logic pillar: `MYTurret` native replication vs pak turret Blueprints, the broader ship/weapon/player replication surface, pak↔exe bind points. | strings-backed ✅ |
| `slice4-join-bounce-static.md` | 4 | Join-bounce (~3 s native close of joiners): 3 static candidates (EOS/EAC, GameLift AcceptPlayerSession, replication failure), disassembly targets, consent gate. | **STATIC ONLY — runtime PARKED** ⚠️ |
| `pak-exe-cross-reference.md` | — | Proves pak↔exe interlock: AwsN 100% native, 327 script↔native bridge functions, sounds via meta-names + asset registry. | ✅ |
| `rust-types/` | 2+3 | **Compiling, tested Rust crate** (`marauders-backend-types`): `AwsNOp` (78-op enum, typos load-bearing), Nakama storage/RPC types, matchmaking enums + `ResolvedMatchSession`. `cargo test` → 5/5 pass. | ✅ tested |
| `disasm/DISASM-EVIDENCE.md` | all | **Disassembly-backed record (§9).** Native RPC registry (2 dispatch tables), backend topology (6 services), DynamoDB-DIRECT + embedded AWS creds, NakRPC passthrough, stubbed ops, t17os auth body, turret/EOS `_Validate` gates. Raw: `disasm/*.json` + `decomp*/` pseudo-C. | ✅ disasm-verified |

---

## The headline findings (recorded in `exe-re.cany`, fnd_10…fnd_14)

1. **The backend is multi-service, not one GraphQL endpoint.** Nakama Cloud (social/RPC/realtime) +
   AWS API Gateway (`1lv5atybp2.execute-api.eu-central-1.amazonaws.com/prod/`) + DynamoDB (game-state CRUD)
   + GameLift (sessions) + a custom AwsWs matchmaking websocket + t17os launcher auth.
2. **The client already speaks Nakama** (nakama-cpp). Self-hosting = run real Nakama or a Rust nakama-lite;
   the client does NOT verify JWT signatures (unsigned JWTs work). The custom logic is the **78 `AwsN_*` RPCs**.
3. **The 78 `AwsN_*` ops are 100% native C++** (0 in pak script). They carry load-bearing typos
   (`DeleteNofications`, `CreateCrewRpcReceaved`, `IsTwichCampaignActive`, `JoingCrewChat`,
   `removeMailboxitem`, `listTournamentRecords`) — a replacement backend must match them byte-for-byte.
4. **Matchmaking has 3 state machines + 3 transports + 2 modes** (`_Normal`/`_Raider`), resolving to a
   GameLift session + player id, then `open <ip>:7777?<opts>`.
5. **Turret/replication is exe-native authority + pak Blueprint assets.** `DrivingTurret` and
   `OnClientFiredTurret` appear on both sides = confirmed bind points. ~980 Server/Client/NetMulticast/OnRep
   replication tokens.
6. **Pak↔exe interlock proven:** 327 pak script functions bridge to exe strings; sounds interact via
   SoundCue/SoundGroup meta names + asset registry (not raw `.uasset` names).
7. **Join-bounce has 3 static candidates**, top one being EOS/EAC anti-cheat session+integrity
   (`EOS_AntiCheat_ProtectMessageSessionKeyRequired`). Runtime confirmation is PARKED for consent.

---

## How to resume cold

### The durable RE state lives in `../exe-re.cany/`
- `investigation/findings.md` — fnd_1…fnd_14 (the settled answers).
- `investigation/handoff.md` — the working handoff (update this when you resume).
- `unknowns/` — 4 open unknowns (see below).
- `evidence/` — the evidence JSONs backing each finding.
- To inspect: `craft-anything-cli --project ~/Projects/marauders/exe-re.cany core_investigation_show`.

### The unknowns — status after disassembly verification (2026-12-17)
- **unk_aef62d8e** — ✅ **RESOLVED.** Nakama RPC *names* are runtime-supplied by the caller (pak/Blueprint).
  `AwsN_NakRPC` (`FUN_140a48700`) is a generic passthrough → `FUN_14093a1d0` → Nakama client vtable RPC (`+0x240`).
  Only `healthcheck_rpc` + `masterstartfunction` are literal in the exe.
- **unk_9d89ae21** — ✅ **RESOLVED: DynamoDB is DIRECT.** Client embeds AWS creds (`FUN_1408e1fb0`,
  `AKIATTSOFIM4F4HX224N` + 41-char secret), `aws-cpp-sdk-dynamodb` linked, builds expressions locally
  (`#playername = :name` on table `Leaderboard`). Self-host needs a DynamoDB-compatible store or SDK redirect.
- **unk_b218ffd1** — ✅ **RESOLVED (with caveat): REST over AWS API Gateway.** Transport is
  `…execute-api.eu-central-1.amazonaws.com/prod/`; ZERO GraphQL protocol tokens; `USIGISGameInstanceGraphQL`
  reads as an internal class name. Residual: confirm the SIGIS request-body builder (GraphQL can ride API Gateway).
- **unk_01ab9c25** — 🟡 **OPEN (narrowed).** No hardcoded `wss://`. `webSocketUrl` is a GameLift *server*-SDK
  field, not the client URL. `AwsWs_StartMatchMaking` (`FUN_140a4ac40`) dispatches via CFG `_guard_check_icall`;
  the URL is assembled at runtime. Next: resolve the CFG indirect target / libwebsockets connect call, or one
  runtime observation (consent-gated).

### Disassembly enrichment — DONE via `scripts/ghidra-query` (2026-12-17)
The assessment §9 standard wants **disassembly-backed**. The Ghidra deep analysis finished 2026-12-17 (2 h 14 m,
2.3 GB DB, persisted + symlinked to `~/Projects/marauders/ghidra-db`). **Key discovery:** Craft Anything's CLI
`native_function_*` tools all use the *builtin* engine (50k-func cap), NOT Ghidra — the ghidra-bridge is
app-only, not one-shot CLI. So verification was done by querying the DB **directly**: `scripts/ghidra-query`
(Rust driver) + `share/CraftQuery.java` on `analyzeHeadless -readOnly -noanalysis`. Result: **`disasm/DISASM-EVIDENCE.md`**
+ raw JSON + per-function pseudo-C. **Since:** the four slice specs were upgraded to point at the disasm evidence
and the NO_HANDLER "data" slots were characterized as unwired placeholders (§7 of DISASM-EVIDENCE.md).
**Remaining:** unk_01ab9c25 (WS URL / CFG) and the GraphQL request-body confirmation.

**tmpfs risk + auto-persist (set up 2026-12-17):** Craft Anything hardcodes its Ghidra work dir under
`XDG_RUNTIME_DIR` (`/run/user/1000/…/ghidra-cache/eae97d2fc03db25e-…`) — a 6.3G **tmpfs** that a reboot
wipes, with no mid-run checkpoints. Not configurable (hardcoded in the binary; `[engines.ghidra]` in
config.toml exposes nothing). Mitigation: `scripts/ghidra-cache-persist` (Rust, std-only) — a watcher
launched detached (setsid) polls every 30 s; when the analysis process is gone (confirmed twice, 60 s
apart) it copies the project dir to `~/Projects/marauders/.ghidra-cache/`, verifies byte/file counts,
removes the tmpfs copy, and symlinks back — project-scoped (keyed by exe sha256 prefix
`eae97d2fc03db25e`), so nothing else in Craft Anything's runtime is touched. Subcommands:
`status` (what's where), `persist` (manual move+link), `restore` (after a reboot wiped the symlink:
re-links the on-disk copy into the runtime dir — run it after the next deep-run attempt recreates the
engines dir). Watcher log: `~/Projects/marauders/.ghidra-cache/watch.log`. If the watcher is dead when
you're back: `~/Projects/marauders/scripts/ghidra-cache-persist/target/release/ghidra-cache-persist status`
tells you everything, and `persist` does the move by hand.

The enrichment targets (`AwsWs_StartMatchMaking` @ `0x1440c7e20`, `AwsN_NakRPC`, `MYTurret`/`ServerReloadTurret`,
`EOS_AntiCheatClient_BeginSession`/`ServerAcceptPlayer`) are all disassembled — see `disasm/DISASM-EVIDENCE.md`
and the per-slice spec sections.

### Key addresses / facts
- `.xtext` section: VMA `0x144000000` ↔ file offset `0x3ffec00` (delta for objdump: `file = VA - 0x140000000 - 0x3FE0C00`).
- Exe string dumps: `disasm/exe_s.txt` (ASCII), `disasm/exe_s16.txt` (UTF-16) — re-derivable with `strings`.
- Pak artifacts: `../pak-extracted/functions/functions.jsonl`, `../pak-extracted/names/names_census.jsonl`, `../pak-extracted/media/sounds_out/manifest.jsonl`.

---

## Ground rules (standing)
- **Game install is read-only/pristine** — all RE is static; never write to the install folder.
- **Runtime steps need explicit user consent** (EAC/EOS present). The join-bounce runtime observation is
  PARKED. If the bounce turns out to be an EAC/Denuvo challenge, document and stop — do not circumvent.
- **All tooling is Rust** (standing directive). The `rust-types/` crate is the start of the backend contract.
- **Offline/solo play already works** (NM_Standalone + PvE mod). The join-bounce only gates *friends joining
  a server-hosted raid*; it does not block solo play.