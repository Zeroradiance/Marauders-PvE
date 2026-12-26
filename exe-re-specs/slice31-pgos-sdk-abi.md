# Slice 31 — PGOS SDK ABI (the game↔pgos_client.dll boundary)

> 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.

**Date:** 2026-12-22 · **Status:** recovered from saved-C decomp + PE tables; proxy stub next.
**Why:** slice30 Route B1 (proxy `pgos_client.dll`, answered by the Rust backend) needs the exact ABI the
exe speaks. Recovered statically this session; no runtime pokes.

## 1. The dll's export surface is 7 names

`x86_64-w64-mingw32-objdump -p pgos_client.dll` export table (ordinal base 1):

| # | name | RVA |
|---|------|-----|
| 1 | DestroyDefaultSDKInstance | 0x662280 |
| 2 | FinishPgosSyncClientApiCall | 0x673780 |
| 3 | GetSDKInstance | 0x662210 |
| 4 | SendPgosClientApiCall | 0x6736d0 |
| 5 | SetPgosEventHandlerBool | 0x673900 |
| 6 | SetPgosEventHandlerOut | 0x673a40 |
| 7 | SetPgosEventHandlerVoid | 0x6737c0 |

The exe does **not** import any of them statically and only resolves two by name
(`GetProcAddress(hModule,"GetSDKInstance")`, `"DestroyDefaultSDKInstance"` in the loader
`FUN_140e8b710`, called from the TLS singleton accessor `FUN_140e78a90` with the global
`DAT_145806870`: `[0]=HMODULE, [1]=GetSDKInstance, [2]=DestroyDefaultSDKInstance`).
Everything else the game does reaches the dll through **function pointers on the SDK instance**.

## 2. The instance ABI (what the exe actually calls)

Per-API proxy-object constructors (`FUN_140dd6910`, `FUN_140dd6a90`, `FUN_140dd6c10`,
`FUN_140dd6d90`, `FUN_140dd6f10`, `FUN_140dd7090`, … — a family, one per API) do, identically:

```c
lVar2 = FUN_140e78a90();                 // loader struct (DAT_145806870)
plVar3 = (**(code **)(lVar2 + 8))();     // GetSDKInstance() -> SDK instance
puVar4 = (**(code **)(*plVar3 + 0x20))(plVar3, ENUM);  // instance vtable slot 4: create api-call(ENUM)
(**(code **)*puVar4)(puVar4, proxyObj + 0x18);         // handle vtable slot 0: attach callback object
```

- The **ENUM** is a small int per API (observed literals: 4, 0xd, 0xe, 0x10, 0x11, 1 …).
- The proxy object is 0xa0 bytes with its own vtable (`PTR_LAB_14425f1b8` family) and two
  per-API handler pointers at +0x10/+0x18 (`PTR_FUN_14425d6f0`/`730` family — .rdata slots whose
  values are exe functions, e.g. 0x14425d6f0 → FUN_140e309f0).
- `FUN_140e309f0` is an async-API UClass exec impl (the "CreatePGOS() API" error string is its
  no-SDK path): it repeats the same vtable[4]/vtable[0] sequence — so the UClass
  `PgosClientAPIGetFriendList`-style objects in `/Script/PgosSDKBp` are thin BP wrappers over
  this ABI, one UClass per API, registered by `FUN_141ae4140("/Script/PgosSDKBp", "<Name>", …)`.

## 3. What a proxy must implement

- `GetSDKInstance()` → a static instance whose vtable slot 4 (`+0x20`) returns a handle whose
  vtable slot 0 attaches the callback; every other instance slot should exist and return NULL
  (the exe treats NULL as "absent" and skips).
- The other 5 exports can log-and-no-op in a stub; milestone 1 routes the handle calls to the
  Rust backend and delivers responses through the callback object.
- Enum→API mapping and per-API payload schemas: read each UClass exec impl's ENUM literal and the
  .rdata handler pointers' target functions (decomp covers FUN_140e… ranges; .xtext has no TEXT
  flag so disassemble with `-j .xtext`).

## 3b. Runtime observation (logging stub, 2026-12-22 ~20:04)

`native/pgosproxy.c` swapped in for `pgos_client.dll` (real kept aside as `.real`); the stub's
vtables logged, then the game self-terminated (exit 5, wine 40010006) ~15-20 s after boot:

- `GetSDKInstance` ~92x (the exe polls the singleton per widget tick).
- `createCall` enums seen: 4, 0xe, 0x11, 0x10, 1, 0xd, 0x17, 0x12, 0xa, 0x1b, 0xc, 0x14, 0x5,
  0x19, 6 — each followed by `attach` whose cb vptr is the exe .rdata vtable
  0x14425D730 / D838 / D8F8 / D9C0 / DA18 / DB00 / DC70 / DEB8 / E1B8 / E268 / E3B0 / E690 /
  E760 (the per-API proxy-object vtables; entries point at exe code, e.g. 0x14425d730 →
  FUN_140e507c0, a mutex-guarded queue insert — the likely `onResponse` push).
- instance slots 0/1 NULL were tolerated early (the game ran on for 140 more log lines).
- enum 0x19 attached a cb whose vptr read as wchar garbage (0x006D006100000002) — that enum's
  second argument is not an object; signature differs per API family.
- death right after `createCall enum=6` with no attach: the exe's own fatal path (CRT/UE throw)
  after ~15-20 s of NULL/empty answers — the stub must deliver real responses to keep the game up.

**Milestone-1 next RE steps:** dump the cbObj vtable qwords at .rdata 0x14425D730 (and siblings)
→ the onResult/onError exe functions → their decomp gives the payload convention (likely
`vt[0](cbObj, data, len, key)` pushing into the FUN_140e507c0 queue); then the parser
(FUN_140e309f0 family) gives each API's JSON schema. Real dll restored in the game folder.

## 3c. Instance vtable, live (pvenet log-only probe, 2026-12-22 ~20:10)

`*(RVA 0x13195f8)` = the SDK instance GetSDKInstance returns; its vtable slots (dll RVAs):

```
 0:65d840  1:65e800  2:65eae0  3:65eca0  4:65ee60 (exe's createCall)  5:65f470
 6:65f6e0  7:65ef40  8:65efa0  9:103f278 10:66cd80 11:66c640 12:66b290
13:58060  14:103f2f8 15:66cdb0
```

Slot 4's body is a wrapper over 0x65f950 with a hidden wider signature — the dll's internal object
model does not map 1:1 onto the exe's 2-arg walk; milestone-1 delivery needs the handle-side vtable
too (attach stores the cb; delivery later calls cb vt slots 0-3 = the FUN_140e507c0 queue push /
FUN_140e509b0 pair seen at .rdata 0x14425d730).

## 3d. Lua-side runtime probe (pgosapi.lua, same launch)

- `FindAllOf("UClass"/"Class"/"ScriptClass")` return nil in this UE4SS build — no class enumeration
  from Lua; use StaticFindObject CDO probes instead.
- CDOs that resolve: `/Script/PgosSDKBp.Default__PgosSDKBp` and
  `/Script/PgosSDKBp.Default__PgosClientAPI` — the game's own PGOS API classes exist in the runtime SDK.
- Update 2026-12-22 20:26 (guarded one-shot scan, post-FPS-fix launch): all ten per-API UCLASS CDOs
  resolve — `Default__PgosClientAPI` + {GetFriendList, GetReceivedFriendRequests, GetGroupInvitations,
  GetMyGroupList, GetMyPresence, DescribeMatchmaking, GetCurrentMatchmakings, LoginPGOS, AutoLogin,
  GetGmeTicket}. These are the handshake-subset classes the proxy must answer; evidence in
  bridge/pgos_api_dump.txt (APICLASS lines).

## 3e. Static dll disassembly of the createCall chain (objdump, 2026-12-22 ~20:16)

Real dll on disk: `PHtest/RaidGame/Binaries/Win64/pgos_client.dll`, ImageBase 0x180000000.

- Instance slot 4 (0x65ee60) is a stack-arg shuffle wrapper: saves the exe's hidden stack args,
  calls the internal createCall 0x65f950 with (rcx=arg1, rdx=&out-local, r8=arg2); on the returned
  internal object it does `callq *0x40(%rax)` — **handle vtable slot 8** — and returns *that* result
  as the value handed back to the exe. So slot 8 = "extract/own the handle".
- Internal createCall 0x65f950: calls 0x18066efc0 (request serializer, rcx = inst+0x90), does a
  vtable-identity type check, then extracts a refcounted pair from internal+0x20
  (`lock incl` refcount +1) and writes {vptr, ptr} to the out param. The exe's "handle" is therefore
  a dll-side refcounted proxy object; its vptr lives in dll .rdata and slot 0 of that vtable is the
  attach the exe performs (matches stub run2).
- 0x18066efc0 is a serialize-into-buffer helper, not a handle factory — handle vtable RVA still
  unlocated (next step: find the constructor that sets internal+0x20's vptr).
- Exe-side cbObj handlers (the .rdata 0x14425d730 family):
  - FUN_140e507c0 (vt slots 0-2), sig (this, p2, p3, p4): forwards via
    `(*(*p4)+0x38)->vtable[2](sub, p2, &p3)` then mutex-locks this+8 and tree-inserts p4 at
    this+0x68 keyed by p4.
  - FUN_140e509b0 (vt slot 3), sig (this, p2, p3): same tree insert, no p3 forward.
  => Delivery = dll calls cb vtable slot 0-3 with (cb, req, payload-ish, callObj-ish); the exe
  records the result in a pending tree and forwards to the request object's +0x38 sub-object.
  The remaining unknowns for milestone-1 are (a) which slot the dll worker uses per event,
  (b) the payload schema (parser family FUN_140e309f0 in the exe is the next static target).

## 3f. Wire-format findings + milestone-1 pivot (2026-12-22 ~20:40)

- Payloads are NOT string-keyed JSON: quoted-string mining of pgos_client.dll and the exe yields only
  installer/manifest strings ("installing", "downloading", "transactionId"…), no PGOS schema keys.
  The wire format is binary (protobuf-style or custom).
- The WinHTTP captures (capture/winhttp-*.jsonl) are nakama-only (port 7350, cpprestsdk UA);
  pgos_client.dll does not use WinHTTP.
- FUN_140e309f0 is the REQUEST-side impl: TLS accessor FUN_140e78a90, "get module failed… CreatePGOS()"
  error path, 0x50 request object with vtable PTR_FUN_14425f198, param serialization FUN_140dd9560.
- **PIVOT:** pvenet logs `connect from pgos_client.dll 127.0.0.1:7352` — the real dll already dials
  LOOPBACK at the stand-in's port. So milestone-1 does NOT require the dll-internal delivery RE:
  make the stand-in speak the PGOS wire protocol on 7352 and let the REAL dll deliver responses
  natively through its own cb vtable. Needed next: (1) capture the dll's request bytes — add raw
  per-connection logging to crates/pgos-standin/src/main.rs (pvenet logs connects only, 0 send/recv
  lines); (2) induce a dial (game relaunch); (3) derive framing/protocol from captured bytes;
  (4) stand-in answers → real dll delivers natively → rail/region/invites build without any proxy.

## 3g. Live handshake progress + the stall point (2026-12-22 ~20:50)

Stand-in capture (capture/pgos-probe.log, current launch) shows the sequence is further than assumed:

```
POST /auth/authentication  (retried until accepted — acceptance works)
POST /player/set_one_player_kvdata  {"key":"mylook",...}
POST /group/get_group_list  (x3, Seq 10004-10006, ~30s apart)
<complete silence 17 min — no further dials, no /wsproxy>
```

Request headers reveal SDK identity: `ProtoVersion:1`, `SDKVersion:0.22.1.1220`, `TitleId:5cxdjr`,
`TitleRegionId:nasv_5cxdjr_828`, `Seq:NNNNN`.

dll rsp-parser key sets (from dll-decomp string extraction):
- group list FUN_1805908f0: data{group_list, recommend_group_list, next_offset, total_num}
- item FUN_180596dc0: {group_brief, player_info_map}; member FUN_180595700 adds
  {player_id, display_name, group_nickname, joined_time, remark, mute_created_time,
  mute_expired_time, operator_display_name, operator_id}
- auth FUN_18033ccf0: {account_platform, ban_info, is_first_login, player_id, player_ticket,
  session_id, valid_time, voice_app_id, websocket_ticket} — NO ws-url key in the auth rsp.

WsConnect (FUN_1807c9cc0; sole caller FUN_1807bfb20) is gated by a dedicated
"get websocket ticket, err_code=(%u)" step — a ticket-fetch call the client never issues after our
group rsp, which is why /wsproxy never appears. The stall is therefore UPSTREAM of WsConnect:
something in the group_rsp (type/shape vs parser expectations) aborts the pipeline.
dll clientsdk_*.ploge logs are encrypted blobs (static size per launch = no plaintext).

Iteration levers for milestone-1: (a) one relaunch per body variant, acceptance = the NEXT request
type appearing (docstring convention); (b) locate the ticket-fetch enum/path and answer it directly.

## 3h. Iteration-2 verdict + full RPC surface + the exe-side gate (2026-12-22 ~21:15)

Iteration 2 (empty-but-valid `get_group_list`, launch ~21:08): IDENTICAL stall — auth, kvdata x2,
group x3, then silence. Both the rich crew fill and the empty list halt after three polls, so the
fill shape is NOT the poison. Empty-but-valid arm kept in `body_for` (satisfies the parser key set).

Full dll RPC surface (unique `"/..."` literals across decomp-all-000/001.jsonl): ~180 paths over
/auth /player /group /party /lobby /friend /mail /matchsvr /dsm /store /inventory /goals /chatting
/pubchatproxy /msgsvr /scfproxy /virtualserver /online /dr /title /statistics /leaderboard.
Telemetry literals `/online/heartbeat`, `/dr/metrics`, `/dr/qos_metrics` carry huge refcounts but
NEVER appear on the wire — the dll's real-time layer never starts at all.

PersistentConn gate: FUN_1807bfb20 = `pgos::client::PersistentConn::Impl::RealStart`
(source `client/network/persistent_conn.cpp`). It receives a ticket-fetch result
(err_code `*param_2`, err_msg `param_2+2`): err 0 -> FUN_1807c9cc0 (WsConnect /wsproxy); else logs
"get websocket ticket, err_code=(%u)" / "start failed, can't get websocket ticket". The ticket RPC
is `/auth/get_gme_ticket` (builder FUN_180635ae0, same request-object pattern as the group builder).
The client NEVER emits it — so the trigger never reaches the dll: the EXE does not start
PersistentConn / call GetGmeTicket. The gate is EXE-side online-layer enablement, not our rsp shape.

Corroboration: the nakama lane (127.0.0.1:7350, nakama-cpp.dll) is healthy in parallel — winhttp
capture of the same launch shows PUT /v2/storage + Bearer auth succeeding. The block is PGOS-only.
Open hypotheses for the exe-side gate: (H-ini) `pgos_config.ini` has `title_id =` empty while the
TitleId header (5cxdjr) is hardcoded elsewhere; (H-mismatch) `Saved/pgos/cache/nasv_5cxdjr_828/
1536701` holds the real online player_id from a Dec-2 session while our auth rsp returns 1000001.

Next evidence: relaunch with game stdout redirected to a file — dll runs with
`log_to_console_enable=1`, so its console lines (login flow, ticket err_code) land in stdout.

## 3i. Iterations 3-4 verdicts, client module map, online-status gate (2026-12-22 ~20:25)

Iteration 3 (rerun of the iteration-2 build): stalls AFTER AUTH — no kvdata at all this time.
Iteration 4 (returning-player story: is_first_login=false, player_id=1536701 matching the
Saved/pgos cache dir; splash completes fully in every run): also auth-only stall. Verdicts:
(a) the first-login vs returning story is NOT the gate; (b) the client's post-auth chain is
NONDETERMINISTIC between runs with an identical server — run B produced kvdata+group, runs C/D
produced nothing — so single-field wire variants need soak windows before verdicts.

Game stdout DOES carry the dll console leg: `direct-run` redirects the game's stdout to
`backend/linux_launch.log`, where each dll line appears wrapped in a wine `warn:seh:
dispatch_exception` trace. Content: only `base_sdk_config.cpp` ParseSecretKey warnings
(secret_key not in ini — benign). Verbose tracing goes to the encrypted `.ploge` files; the
extension literal is not recoverable from the decomp (writer is in a static log lib).

Client module map (dll log source paths, refcount-ranked): friend_raw 357, personal_chat_db 322,
matchmaking_raw 301, websocket 280, personal_chat_raw 252, group_raw 231, http_manager 203,
http_client 182, group_chat_db 168, persistent_conn 161, http_lib 119, metric_reporter 105,
lobby_raw 98, economy_raw 98, cloud_storage 84, timer_task_mgr 70, player_auth_raw 70,
instant_chat_raw 70, battle_raw 70, hardware_info 56, extension_raw 56, region_latency_mgr 49,
http_heartbeat 49, client_sdk 49, blocklist_raw 49.

The chrome gate is the exe-side online-status enum: the exe exposes `/Script/PgosSDKCpp.
EClientOnlineStatus` and `PgosSDKBp.PgosClientAPIGetGmeTicket` + `ClientGetGmeTicketResult`
delegate (FUN_140f18b10 / FUN_140ea0630 / FUN_140ea31e0). The social chrome (rail/region/invites)
waits on that enum; it never flips because the dll never reaches the ticket step, and the dll
never gets there because nothing above it fires. The exe's GetGmeTicket binding exists but is
never called — the trigger chain dies client-side before any further wire request.

Upstream Marauders-PvE (origin/master, OFFLINE_AUDIT.md) never touched PGOS: no reference
implementation exists; this work is first-to-solve.

Next levers, ranked: (1) bounded ploge-decryption attempt (the only client-internal trace);
(2) valid_time-as-unix-expiry variant; (3) opaque-token ticket-format variant; (4) soak 5-10 min
per variant before verdicts (client nondeterminism).

## 3j. LogInSuccess dial experiment — crash anatomy (2026-12-22 ~21:25)

The mod called SIGIS_MasterMenu:LogInSuccess() (the vanilla login-widget success handler; the
account-layer social dial lives on that path, per Kismet ~69712). It returned ok=true, the rail
stayed absent one tick later, then the game crashed (UE4CC-...2963C055). PCallStack, top-down:
nakama-cpp +7c2fc <- nakama-cpp +81617 <- exe +92310f <- +8fafd1 <- +9d5d29 <- +a2ab9a <-
+1ae5cb9 <- +1c2ebc2 <- +1c3583f <- UE4SS (the lua call). Range-mapped into the exe decomp:
FUN_140a2aae0 / FUN_1409d5c80 / FUN_1408faf80 / FUN_140922c50 (the last marshals args and calls
into nakama-cpp). So the account-layer dial is NAKAMA-based, and it null-derefs against our
stand-in — consistent with the standing note that the social graph must be supplied by our Rust
backend's nakama side. Reverted same launch (commit bcf23e3b); game relaunched clean.

Iteration 6 follow-up: moved Saved/SaveGames/RegionSetting.sav (SG_RegionSettings) aside so the
vanilla boot's recommended-region query fires against the backend (our /dsm/get_pingsvr_list arm
answers). VERDICT: the query never fires at this boot stage — no region/pingsvr request on the
wire even with no saved region at launch (the mod re-saves the region at splash anyway). The
region-query trigger is not the missing region save; parked.

Iteration 7 timing note: run7 (same build) reached kvdata mylook x2 at auth+79s (run B: +20s;
runs C/D: nothing within 4 min). The post-auth chain delay is wildly nondeterministic; verdicts
on wire variants need multi-minute soak windows.

### 3k. External trace (user-pasted 2026-12-22 night) + IP-side dial block

A pasted `[HOOK]`-formatted trace shows a Marauders-family nakama client dialing
`127.0.0.1:17350` first, then the live community host by name (`pve.nakama.ingest.sentry.io:443`),
then resolving it to a number (`94.130.16.221`) and connecting by number. Provenance check: no
software on this PC emits that format — grepped every source tree, the whole game install, the
Proton prefix, `references/`, git history (`git log -S "blocked TCP connect"`), swept /tmp + other
Projects dirs; no second game install (find for other pvenet.dll copies: none). So the trace is
external, but it names two leak classes our stack must not have:

1. **Numeric-IP bypass of the name block.** Our DNS hooks refuse live names, but a caller that
   cached an address dials by number and walks past them; the inline trampoline (which would catch
   cached connect pointers) is OFF by default (Denuvo integrity-scan risk). Hardened in `pvenet.c`:
   `gateConnect` now returns -1 (refuse with `WSAECONNREFUSED`) for any offline AF_INET dial that
   is not loopback and not the configured backend host, logging the caller module. CI-built DLL
   deployed to `native/pvenet.dll` (source 52b33d8e, artifact commit c20b9938); active from the
   next game launch (the running process keeps its old mapping).
2. **Port preference 17350.** The traced client prefers a local Nakama on 17350 before any cloud
   fallback. Our stand-ins listen on 7350 (nakama) / 7352 (pgos) and pvenet rewrites nakama dials
   onto 7350, so a numeric local 17350 dial on THIS machine would still miss. Left as-is pending
   confirmation the traced client family is the one we serve; if it is, adding a 17350 listener is
   a small bind change in the nakama server crate.

### 3l. Nakama crash offsets range-mapped (2026-12-22 ~21:45)

`dll-decomp/nakama-cpp.dll/decomp-all-000.jsonl` range scan (entry+size_bytes), extracts kept as
`disasm/dll-decomp/nakama_fn_18007c270.txt` / `nakama_fn_180081460.txt`:

- +7c2fc = FUN_18007c270: the "append `Bearer ` + session token to a request header" helper. It
  derefs `param_3[0]` (the session/token provider) unconditionally — NULL session = the crash PC.
- +81617 = FUN_180081460 = `Nakama::RestClient::writeStorageObjects` (NLogger "RestClient"
  line says the name; `/v2/storage/` literal; per-object proto field tags 0x…4a0/460/2d0/2d4/
  470/478/488). It builds the storage-write request, then calls FUN_18007c270 with `*param_2` =
  the client's session pointer.

VERDICT: the account-layer dial that crashed under forced LogInSuccess is a nakama STORAGE WRITE
issued on a client instance whose session was never established (the Lua dial path skipped
authenticate on that instance). The normal flow authenticates on 7350 and the storage PUT + Bearer
succeed there (run6 winhttp capture), so there is NO backend gap on the healthy lane; the crash is
an artifact of the forced-Lua experiment, parked with the rest of it. The chrome still waits on the
exe-side PGOS online-status enum (§3i), so the 7352 stall remains the critical path.

### 3m. Iteration-8 verdict + route decision (2026-12-22 ~22:00)

Iteration 8 (`valid_time` = 2147483647, unambiguously alive under a unix-expiry reading): the
post-auth chain NEVER started — auth x2 then ~7 min of silence at verdict time (worse than run B/7,
which emitted kvdata mylook at +20s/+79s). Together with the 7200 runs (expired under a unix reading, also
stalled), `valid_time` semantics is NOT the gate under either reading. The ticket arm
(`/auth/get_gme_ticket`, 91ad66b0) is committed for later iterations but stayed unused.

AutoLogin already fires naturally: the exe's BP registration shims (FUN_14061dc30
"UPgosClientAPIAutoLogin", exec FUN_140ef9730 -> FUN_140eb0da0) show the exe's AutoLogin builds
the same request-object family the dll's createCall consumes — the `/auth/authentication` on the
wire IS that path. So the client trigger is not missing for auth; it is missing for everything
after auth (ticket, region, matchmaking).

Route decision: (1) a 30-minute soak on the current build to test for late nondeterministic
progression (runs C/D were silent at 4 min; nobody has soaked past that); if silent, (2) milestone-1
pgosproxy (slice30 Route B) becomes the remaining mechanism-backed lane — our native layer answers
the exe's own SDK ABI with the now-known JSON bodies, independent of the exe's undocumented
post-auth trigger. Hardened pvenet verified clean on this launch: 0 `blocked connect` lines, all
raw dials loopback pgos probes (t8n).

### 3n. pgosproxy milestone-1 — delivery conventions and the two crash families (2026-12-22 late)

The proxy impersonates pgos_client.dll (same export surface, GetSDKInstance etc.): instance vtable
slot 4 = createCall(enum) returns a per-call handle; handle vtable slot 0 = attach(cb); delivery is
a synchronous cb-vtable call with the success body `{"result":0,"message":"success","data":{}}`.

Run9 (13 deliveries): the (cb, json, len, 0) shape was TOLERATED by the FUN_140e507c0 handler
(25 clean deliveries across runs); enum 0x19 delivered to a wchar-garbage "vtable"
(0x006d006100000002) -> crash on deref. Fixed by range-checking vtbl into [0x100000000,
0x200000000) (103c3f8a).

Run10 (range-check build): crash moved — UE4CC-4AC62328, PCallStack top exe+e509c3, i.e. +0x13
inside FUN_140e509b0. That handler's signature is (this, p2, p3) (§3e) and it faults on our string
payload; the enum-22 cb vtable slot 0 pointed at it. So the cb-vtable family is heterogeneous:
e507c0 tolerates the 4-arg shape, e509b0 does not.

Whitelist fix (73e7d7fe): deliver only when vt0[0] == 0x140e507c0; skip + log everything else
(`skip delivery enum=%d vt0[0]=%p (not the e507c0 handler)`).

Post-hoc decomp re-read (§3e + full-decomp jsonl) explains BOTH runs: e507c0's whole body is gated
on p4 != 0 — with our 4th arg 0 it forwards nothing and touches no tree, i.e. run9's 25 clean
deliveries were NO-OPS; and e509b0 keys its tree on p3, so len-as-p3 derefs a small integer ->
run10 fault. The real dll's slot-4 wrapper (0x65ee60) forwards the exe's second register arg into
the internal createCall: the exe hands the callObj at createCall time and expects the dll to
return it as p4 on completion — e507c0 then forwards the payload via
`(*(*p4+0x38))->vt[2](sub, payload, &p3)` (the BP-layer delegate) and tree-keys p4.

Run11 = whitelist + p4 = createCall's third arg (stored per Call, pointer-range guarded).
Run11 verdict: the whitelist held (every delivery e507c0, zero crashes, zero new dumps) BUT the
exe passes NO third arg to createCall — `req=0` on all 10+ enums, so p4 stayed 0 and every
delivery was again a no-op. The exe's request object is built dll-side from the enum (slot-4
wrapper -> 0x65f950 -> serializer 0x18066efc0), never handed over at createCall or attach; with
no-op answers the login manager gives up ~6s after main-menu tick and the process exits 5
(last_game.log shows menu ReceiveTick hooks then silence; the cpprestsdk WinHttp "connection
reset" line predates it and also occurred on healthy runs). Proxy-lane milestone-1 therefore ends
here: delivery shapes cannot be completed without the dll-side handle layout. PIVOT to the wire
lane (t8c): real dll restored in the game folder, raw per-connection capture added to
pgos-standin, and the dll's own native delivery code becomes the responder instead of our guess.

Logs: bridge/pgosproxy.log (pvlog). Dumps: compatdata/1789480/.../Saved/Crashes/UE4CC-*/
CrashContext.runtime-xml; exe ImageBase 0x140000000.

### 3o. Wire-lane verdicts + the hybrid gate (run12/run13, 2026-12-22 late)

Real dll restored; stand-in answered on 1.1 with the recovered envelope. Wire facts now firm:

- Transport is plain HTTP/1.1 JSON. The dll's h2c attempt (captured once: preface + SETTINGS +
  PING, no HEADERS/DATA ever) is passive; after no h2c response it falls back to 1.1 on a fresh
  connection. h2c is NOT the stall.
- Acceptance is slow and rare: iter-7 shows the post-auth progression (set_one_player_kvdata x2 +
  get_group_list x3 at ~30s cadence) landing ~9 min after launch, interleaved with pure auth
  retries at 90-300s cadence. run12/run13 (fresh captures pgos-wire-run12/13.log) reproduce the
  single-auth-then-silence pattern inside short windows; the stand-in now answers the moment the
  body lands (Content-Length scan) — no acceptance change in 3 min, late window pending.
- The dll contains NO response JSON keys (only the endpoint table, recovered in full: auth/
  refresh_player_ticket/get_gme_ticket, ~40 player/group/friend/lobby/matchsvr/dsm paths). The
  response parser lives elsewhere (BP assets in the PgosSDK plugin, per Engine.ini Paths).
- Hybrid gate (name census, memory marauders-social-layer): the left rail + launch-cluster show
  gate (FirstLoginToMainMenu_ShowMatchmakingArea) require BOTH the PGOS handshake and the Steam
  friends side; the user's live friends are Steam-side. Offline runs kill the Steam side, so even
  a perfect PGOS answer may not light the chrome.
- Steam surface the exe touches (decomp enumeration, small): SteamInternal_ContextInit,
  SteamInternal_FindOrCreateUserInterface, SteamAPI_Init/RegisterCallback/RunCallbacks/
  UnregisterCallback/Shutdown/RestartAppIfNecessary/GetHSteamUser, SteamUser020 (GetSteamID,
  GetAuthSessionTicket), SteamFriends017 (list/presence/names), SteamUtils009, plus lobby/
  matchmaking interfaces declared but sparse. The exe's import table is Denuvo-packed against
  objdump (0 DLL Name lines); Ghidra resolved the imports by name.

Route per user decision (2026-12-22): option 1 = make the game light its OWN chrome; the
Steam-side shim (own steam_api64.dll or IAT hooks translating to backend RPCs) is part of that
handshake, mod-rendered chrome deferred as a revisit.

### 3p. Wire-lane close + steam shim kick-off (run14, 2026-12-22 night)

- P1 echo probe verdict: SILENT. run14 (PGOS_STANDIN_ECHO=1) recorded exactly one auth across an
  11-minute window (iter-7 progressed ~9 min in); no kvdata/group, no ws dial, no get_gme_ticket.
  The echo variant changed nothing; default-body runs (12/13) behave the same.
- The lobby spinner delay is NOT an external hang: `ss -tn` during the spinner shows zero SYN-SENT
  and the game process holds no non-loopback TCP sockets. The delay is the exe's internal
  wait/retry ladder over an unaccepted handshake; when it exhausts, the basic chrome (region)
  renders from local state — which is what the user sees.
- Both lanes are config-covered: pgos_config.ini (Binaries/pgos_res) carries socket_base_url
  ws://127.0.0.1:7352 AND http_base_url http://127.0.0.1:7352 — the WS dial would land on the
  stand-in, yet never appears. The original backup template uses {lc} wss/https intlgame hosts;
  title_id is empty in both original and ours.
- The dll auth-rsp parser (FUN_18033ccf0) reads exactly our nine data fields (is_first_login,
  player_id, player_ticket, valid_time, session_id, websocket_ticket, voice_app_id, ban_info,
  account_platform) and tolerates missing keys — the dll-side parse of our envelope is
  satisfied. The stall is downstream, at the game-side trigger that would issue get_gme_ticket:
  RealStart (FUN_1807bfb20) only reaches WsConnect after ticket err 0, and WsConnect
  (FUN_1807c9cc0) builds /wsproxy?player_id=&player_session=&websocket_ticket=&title_region_id=
  &os=. Neither appears: the exe never gets a completed auth story, so wire-shape bisection is
  exhausted — the missing acceptance lives in exe/BP state, not in response fields.
- The exe-side login state leaves no plaintext trace: Saved/Logs (cef3.log) has no login/pgos
  lines; the Saved/pgos/logs .ploge blobs are byte-identical across runs (static, not a runtime
  log); game stdout is silent.
- Steam shim kick-off (option-1 half #2): export surface enumerated from the game's
  steam_api64.dll strings (standard Steamworks set) plus the exe decomp reference census:
  SteamInternal_ContextInit (88 refs), SteamInternal_FindOrCreateUserInterface (12),
  SteamAPI_Init (36) / Shutdown / RegisterCallback / UnregisterCallback / RunCallbacks /
  GetHSteamUser / RestartAppIfNecessary; versioned interfaces requested by name: SteamUser020,
  SteamFriends017, SteamUtils009, SteamNetworking006, SteamMatchMaking009,
  SteamMatchMakingServers002. Scaffold: native/steamshim.c (those exports + versioned vtables,
  generic null responder for un-modelled slots, CSteamID 76561190000000000); CI target added to
  native.yml. Vtable slot order is best-effort public-header order; live playtest proves it
  (crash call-site -> exe decomp offset -> slot fix).

### 3q. Steam-shim loaded-path playtest (runs 18-24) + drive-probe verdict

- The exe explicitly LoadLibrary's `Engine/Binaries/ThirdParty/Steamworks/Steamv147/Win64/
  steam_api64.dll` (that path string is in the exe); the `Binaries/Win64/steam_api64.dll` copy is
  NEVER what the steam imports resolve to. Runs 15-17 "boots with shim" were boots with the REAL
  dll; the Win64 swap was inert. /proc/<pid>/maps is ground truth for which copy is live.
- Shim in the LOADED path: run18 exe error box "Unable to find procedure
  SteamAPI_RegisterCallResult" (added 61b3b1b4); run19 pvenet.dll boxes "Unable to find procedure
  CreateInterface" + "Unable to create interface ISteamApps/ISteamUser/ISteamClient" (pvenet
  GetProcs CreateInterface; added 1982b69c: prefix dispatch + apps/client vtables). Runs 20-22:
  game stays headless (no window) regardless of Init value (1 in run20, 0 in run21) and regardless
  of pvenet (2x2: shim + no-pvenet also headless, run22) => the shim alone breaks boot pre-window.
  Working hypothesis: the real SteamInternal_ContextInit FILLS the function table the exe passes
  in; the shim left it zeroed and the exe later calls a NULL entry. Shim PARKED (real dll restored
  at both paths, pvenet restored); retry = fill the passed table with null responders before
  returning the zero ctx.
- UE4SS clock skew: the wine game's clock runs 1 h behind the host. "UE4SS dormant in runs 17/18"
  was a timestamp misread; UE4SS was active in every run. pvemode redeploys UE4SS/dwmapi/Mods
  each launch and removes its ADDED list on clean exit; pvenet.dll is not pvemode-managed (it
  vanished once mid-run19; restored by hand from native/pvenet.dll).
- Drive-probe verdict (run24, after 4437e250 added `require("pgosdrive")` to main.lua — it had
  never loaded because UE4SS runs only the mod entry script): at the lobby there are ZERO live
  PgosSDKBp / PgosClientAPI instances; per-endpoint CDOs resolve
  (Class /Script/PgosSDKBp.PgosClientAPIGetGmeTicket) but property GetInt and GetFunctions fail.
  The PGOS API objects are transient/native-only at lobby time => a Lua-side drive of GetGmeTicket
  is a dead end; the missing ticket/WS trigger stays native (exe login manager / pgos_client.dll),
  which keeps native steering through the pvenet hook layer as the candidate vehicle for option 1.

### 3r. Shim parked; host Steam is real; pvenet exonerated; stall isolated to post-auth (runs 25-28)

- run25/26 (shim with ContextInit table-fill + nonzero ctx, fc6755a9/127459f2 built via CI
  dispatch 51188082059): STILL the fatal box "Unable to initialize SteamAPI. Please make sure
  Steam is running and you are logged into an account entitled to the game." Shim lane PARKED;
  real steam_api64 restored at both paths.
- A REAL Steam client IS RUNNING on the host (steam.sh 59044, steamrt64 59083/59292,
  steamwebhelper 59349+). The "no Steam" premise behind the whole shim lane was wrong: Proton's
  prefix steamclient64 bridges the wine game to the host Steam, so the real steam_api64 gets a
  real identity. The Steam half of the PGOS+Steam hybrid gate is natively satisfiable; the shim
  was never needed for that half. run27's auth request carries a real Steam auth ticket
  (account_token blob) with account_open_id 76561190000000000 = the user's real SteamID.
- run27 (pvenet REMOVED to /tmp/pvenet-stash-run27; real dlls; host Steam running): game boots to
  the same lobby; wire = single /auth/authentication, no follow-up. pvenet EXONERATED as cause of
  the PGOS stall and of the chrome gap; the stall is the game's own post-auth enablement,
  invariant to pvenet +/-, shim +/-, and Steam state.
- run24 probe re-read: the auth wire traffic proves the SDK WAS alive at boot; "zero live
  instances at lobby" means the SDK was torn down after stalling (or is a native singleton the
  UObject scan cannot see). Probe verdict downgraded from "not live" to "stalled after auth".
- The user-visible lobby delay (spinner over REGION/mode) is the exe's internal timeout ladder
  over the stalled chain; the stand-in answers auth in ms (wire timestamps). Delay and missing
  chrome are one symptom pair of the same stall.
- Next discriminator: run28 with PGOS_STANDIN_ECHO=1 (splices the request's account_open_id /
  account_id / secret_id plus server_time into the auth rsp) to test the clock-sync hypothesis;
  if still silent, a focused RE pass over the pgos_client.dll caller of FUN_18033ccf0 (the
  post-auth state machine) is the next lane.

### 3s. Who-issues-auth fact + post-auth RE swamp (run28 tail)

- pgosapi.lua is diagnostic-only (scans class/function names; never calls any API function,
  gated by bridge/pgos_api_dump_on). The auth request on the wire is therefore issued by the GAME
  itself at boot: the game attempts its PGOS login, receives our result-0 AuthenticationRsp, and
  its state machine never proceeds — invariant to pvenet +/-, shim +/-, host-Steam state, and
  eight response iterations (incl. ECHO server_time splice, run28).
- Static RE map so far: envelope FUN_18031f5a0 -> FUN_18031fd30 -> FUN_18033ccf0 (lenient field
  parser); auth request builder FUN_18032b1d0 called from FUN_180339a40, enqueued via
  FUN_18032c9d0 with callback context; ticket builder FUN_180635ae0 called from FUN_180630f20,
  which has NO static caller inside the dll => the continuation lives behind a vtable/callback
  graph or an exe-driven call. The remaining option-1 lane is a full login-state-machine RE
  (open-ended, no bounded deliverable).
- Decision owed to the user per the standing plan ("try 1 first and then we can revisit 2"):
  option 1 (game lights its own chrome) is documented-blocked across wire/shim/probe/isolation
  lanes; option 2 (mod-rendered chrome fed live by our backend's social data) is the bounded
  alternative that delivers the rail/region/invite parity now.

## 4. Repro

```sh
objdump -p pgos_client.dll | sed -n '/Export Table/,/^$/p'
objdump -p RaidGame-Win64-Shipping.exe | grep "DLL Name"   # no pgos_client: dynamic LoadLibrary
grep -Fn 'FUN_140e78a90()' exe-re-specs/disasm/full-decomp/decomp-all-000.jsonl  # ctor family
objdump -d --start-address=0x18065ee60 --stop-address=0x18065ef40 pgos_client.dll   # slot-4 wrapper
objdump -d --start-address=0x18065f950 --stop-address=0x18065fb17 pgos_client.dll   # internal createCall
```