# Marauders — Network & Server Reverse-Engineering Feasibility

**Date:** 2026-12-08 · **Game:** Marauders (Steam app 1789480, Small Impact Games, Unreal Engine 4.26) ·
**Question asked:** is it possible to RE the game's network and server, following the project-fika pattern, in Rust?

---

## Bottom line

**Yes — and most of the hard mapping is already done.** The account/meta backend is small, standard, and fully
mapped by the existing Marauders-PvE project. The genuinely new RE work is the game's own AWS layer (its private
HTTP/GraphQL stack and matchmaking websocket), which nobody has captured yet. The one piece that is **not**
realistically RE-able from scratch is the raid gameplay server: it speaks Unreal Engine's replication protocol
over plain UDP, and reimplementing that in Rust would be a research project, not an app. The realistic answer for
raids is "run the real UE server or host on the client" — not "write a fake one."

A Rust backend is a good fit for everything *except* the raid server. Details per layer below.

---

## 1. What the game's network actually is (verified)

The game talks to five different backends. Probes below were done 2026-12-08 from this machine, unauthenticated,
one request each.

| Service | What it does | How the client reaches it | Status (probed today) |
|---|---|---|---|
| **Nakama** (Heroic Labs managed, `marauderea2.us-east1.nakamacloud.io`) | Accounts (Steam auth), stash/inventory (key-value storage), custom RPCs, realtime socket (parties, matchmaker, notifications) | `nakama-cpp.dll` over WinHTTP | **ALIVE** — returns real Nakama error JSON (`{"code":16,"message":"Auth token required"}`) |
| **AWS API Gateway** (`1lv5atybp2.execute-api.eu-central-1.amazonaws.com/prod/`) | REST/GraphQL ("ApiUrl" GameInstance property) | The **game exe's own HTTP stack** — *not* WinHTTP; never captured | **ALIVE** — API Gateway answers `403 Missing Authentication Token` |
| **AWS GameLift + Lambda/Dynamo/Cognito** | Dedicated raid servers, session allocation | `aws-cpp-sdk-core` over WinHTTP (capturable with existing tooling); exe also carries the GameLift *server* SDK | Fleet state unknown; exe-side SDK confirmed in binary |
| **Tencent PGOS** (`pgos_client.dll`) | Crew/matchmaking UI, crew launch | Own sockets + TLS, CEF web views; config in `Binaries/pgos_res/pgos_config.ini` | Not probed |
| **AwsWs** (game's own AWS websocket) | Solo matchmaking (`AwsWs_StartMatchMaking`, `AwsWs_StartSoloMatchMaking`) | Inside the game exe's stack | Not captured |

Also present: Vivox voice (`mtu1xp.api.vivox.com`, DNS still resolves), Sentry, GameAnalytics, Team17 auth, and
**Denuvo Anti-Cheat** (see correction below — earlier drafts claimed a separate "Anti-Tamper" product):

> **Evidence correction (2026-12-18, `exe-re-specs/slice17-mod-surface.md`):** a re-scan of the exe found that
> **every Denuvo string is "Anti-Cheat"** — `Denuvo Anti-Cheat stub notice`,
> `Global\DenuvoAntiCheatUpdateServiceLauncherMutex`, `\\.\pipe\DenuvoUpdateService`, `denuvo-anti-cheat.sys`,
> `denuvo-anti-cheat-api-stub.dll`, `denuvo_dl`. **`ANTI-TAMPER`/`AntiTamper` = 0 hits**, and there is no
> standalone Denuvo file in the install. The previously-listed "Denuvo Anti-Tamper" was an *inference* from
> "Exe is Denuvo-protected" + code appearing moved/virtualized — but Denuvo Anti-Cheat itself also
> virtualizes/moves code, so the two were conflated. **Only Denuvo Anti-Cheat is evidenced.** The practical
> constraints below still hold (code is moved/virtualized; a syscall-stub patch got the process killed, exit -1;
> IAT patching is not detected) — they are just attributable to Anti-Cheat, not a separate Anti-Tamper product.

- **Denuvo Anti-Cheat** — `denuvo-anti-cheat-runtime.dll` loaded + "Denuvo Anti-Cheat Update Service" running while
  the game is up; its components are "never to be touched" and challenges are never answered. Some code is
  moved/virtualized (why static scans find the pak key / `MYTurret` readers only in "moved code"), and a
  syscall-stub patch got the process killed (exit -1). IAT patching (what `pvenet.dll` does) is **not** detected.
  The `ServerChallenge(TokenReturn, TokenReturn2)` RPC is plausibly its channel (unproven; desk research
  downgraded it as the join-bounce cause). Constrains *going online* with a modded client; offline analysis of
  the protected code is fine per the project's rules.
- EasyAntiCheat is also present, but its services are Stopped and it's skipped by launching the exe directly;
  EOS anti-cheat is loaded but its functions are never used.

**Important correction to the existing project's docs:** `backend/README.md` says "the servers are gone," but its
own diagram marks the Nakama host "live," and today's probes confirm Nakama and API Gateway still answer. The game
shows ~3 concurrent players on Steam right now (last official news: 2026-04-21). So this is a *dying-but-not-dead*
service, not a dead one. That matters for risk (below), not for feasibility.

**Raid gameplay networking** (from the game's own config, `Config/DefaultEngine.ini` in the paks):
`IpNetDriver` — plain UDP, no Steam/EOS networking, `RaidReplicationGraph`, 60 Hz tick, join is literally
`open <ip>:7777`, `MaxPlayers 51`. The shipping exe contains the GameLift server SDK and a
`AGameLiftPlayerController` (`ServerAcceptPlayer`/`ServerRemovePlayer`). Server-only content exists (navmesh/
whitebox levels are not in the client paks), and there is **no dedicated-server app on Steam** — the server build
is private (GameLift-only).

---

## 2. What is already known (don't redo this)

The HaywireHayley/Marauders-PvE project (very active — 667 PRs, commits today) is **not** a network-RE project in
the fika sense; it's an offline PvE mod. But it did serious RE work along the way, recorded in `NOTES.md` (6,400
lines):

- **Full Nakama surface used by the client.** Menu load = 14 requests; menu clicking = 78. Auth flow
  (`POST /v2/account/authenticate/steam`), storage collections (`inventory` = the stash, `public`, `twitch`),
  RPCs (`getbuildinfo`, `masterstartfunction`, `getsteaminfo`, `statChangeArray`), all mapped with real captured
  payloads (the capture itself is gitignored — it contains live tokens).
- **The stash item format, fully decoded:**
  `<guid>-<Row>-<Stack>-<Condition>-<Col>-<Row>-<Rotated>-<Container>[-7 attachment slots]`
  e.g. `13043956-BandageAid-3-1-2-6-0-Stash`. Gun "Stack" = rounds loaded. Equip slots are container names
  (Prim, Head, Rig, PocketLeft…).
- **The backend is a client-authoritative key-value store.** Shops, contracts, quests and stats screens make *no*
  server requests — the client builds them from its own data tables. Buying = client writes cash + inventory
  object + one RPC. This is why a stand-in is so feasible: there is very little server-side game logic in the
  meta layer.
- **Raid loadout handoff:** server calls `Client_GetEquippedItems`, client answers
  `Server_AwsN_EquippedItemsReturned(json)` — the exact shape is known.
- **Working local replacement:** `backend/nakama_standin.py` (Python stdlib, 127.0.0.1:7350) + `pvenet.dll`
  (rewrites WinHTTP import tables to point `*.nakamacloud.io` at the stand-in with TLS dropped). The whole menu
  login sequence is served locally today.
- **RE tooling already built** (`native/`, MinGW C): `pvenet.dll` (WinHTTP redirect+logger), `pveudp.c`
  (UDP sendto/recvfrom logger with call stacks), `pvetrace.dll` + `tracelaunch.exe` (IAT tracer/launcher),
  `pvestacks.c` (stack decoder), `vtprobe.c` (vtable object finding, hardware breakpoints), `tools/profile/disasm.py`
  (capstone disassembly at RVAs), `tools/offline-audit` (Blueprint dumping), `scripts/capture_seed.py`.
- **What the live raid flow looks like at the edges:** matchmaking via `AwsWs_StartMatchMaking` (solo) or PGOS
  crews (captain); GameLift allocates a server; join is `open <ip>:7777` with URL options
  `PID UPN SHIP CREW CPT PNAME NUM EOS GUILD player_id player_battle_session_id code error`; end-of-raid goes
  through `SendEndMatchInfo` / `ExtractedLoot` / `DisconecttedLoot` (names known from the binary, payloads not).

---

## 3. What is NOT known (the actual RE frontier)

1. **The game exe's own HTTP stack.** ApiUrl REST/GraphQL does not go through WinHTTP, so it was never captured.
   First RE step is identifying that stack (static import analysis of the exe — their existing tooling does this)
   and then either hooking it or MITM-proxying it (depends on whether it pins certificates — unknown).
2. **AwsWs matchmaking websocket** — protocol shape entirely unknown.
3. **GameLift session flow** — how the client turns a matchmaking result into a server IP + PlayerSessionId.
   Capturable: `aws-cpp-sdk-core` uses WinHTTP, which `pvenet.dll` already hooks. (But capturing it means
   matchmaking traffic — see ground rules, §6.)
4. **The raid UDP payload transform.** Capture showed login packets in the clear and everything else
   "high-entropy: some packet transform; not decoded." Whether that's UE's standard packet header/order compression
   or something custom is the open question that decides how hard a proxy/relay would be.
5. **PGOS protocol** — Tencent proprietary, own TLS stack. The existing project bypasses it entirely (the mod does
   crews/matchmaking in Lua), which is probably the right call forever.
6. **Server-only content** — the navmesh/whitebox levels and any server-side Blueprints. Without these, running an
   official server build is guesswork; with them, real raids become possible.

---

## 4. The fika pattern, and how it maps

Project fika (for Escape from Tarkov) is the model the user wants to follow. What it actually is:

| Fika piece | What it does | Marauders equivalent |
|---|---|---|
| **Fika-Plugin** (BepInEx, C#) | Client-side hooks: redirects the game's network calls to a private server, adds interpolation, DNS support | Already exists and is *better suited*: **UE4SS** (Lua) + `pvenet.dll`/`pvepatch.dll` do import-level redirection for a UE game. BepInEx is the .NET equivalent; UE4SS is the UE equivalent |
| **Fika-Server-CSharp** (C#/.NET 9, fork of SPT.Server, Docker) | Reimplements EFT's backend protocol (Aki) so a vanilla client can play against it | The Nakama + AWS layer — see §5. This is the part a Rust rewrite would replace |
| **Fika-ServerTools** (LiteNetLib) | NAT punching, relay networking for dedicated servers | Marauders-PvE already ships ZeroTier/Hamachi scripts (`docs/COOP.md`); a NAT-punch relay is optional polish |
| **Fika-Headless** | Headless client to off-load AI | No equivalent needed — the PvE mod runs AI in-client; a headless *server* variant would require the UE server build |

**The structural difference that matters (verified against fika's wiki, 2026-12-08):** what SPT/fika actually
reimplemented is EFT's *backend* — a custom, bounded protocol ("Aki": profiles, stash, flea market, matchmaking)
that the community fully reverse-engineered and rewrote (spt-server → Fika-Server-CSharp), so a vanilla client
treats it as the real backend. For **raids**, fika does *not* speak EFT's Unreal replication either: its wiki
describes a "Client <-> Server <-> Client UDP networking model" in which the **host's game process listens** (the
BepInEx plugin "hosts the networking functionality for the raid"), the C# backend only forwards the host's
IP:Port list, and joiners connect **directly to the host** — "a direct connection between game clients … not a
connection that is routed through the backend server" — over Fika's own networking layer (id-Tech-3-inspired
interpolation) with headless clients off-loading AI.

So the honest version of the claim: *the backend is the replicable part in both games; the engine's raid netcode
is the part nobody fakes — everyone works around it* (fika with its own client-to-client layer; Marauders-PvE
with client-hosted listen servers). Marauders' backend is *standard infrastructure* (Nakama + AWS — easier than
EFT's), so the fika pattern maps cleanly onto the meta layer here too; the raid layer is worked around the same
way in both games, not replicated in either.

**Verified component assembly — both references, side by side (2026-12-08).** Checked the actual repo layouts
(Marauders-PvE locally; fika's four repos via the GitHub API). Both assemble the same three pieces, plus fika
has two extra utilities:

| Piece | fika (EFT) | Marauders-PvE |
|---|---|---|
| **Client-side mod** (hooks the game process) | `Fika-Plugin` (C#, BepInEx, `Fika.Core`) — redirects network calls, hosts raid networking | UE4SS + `mods/PvEDirector` (**100+ Lua modules**: `main.lua` director, `bots.lua`, `rivals.lua`, `ai.lua`, `launch.lua`, `loadout.lua`…) + `mods/PvEBridge` (loads native DLLs, takes external commands) + `native/` C DLLs (`pvenet` redirect, `pvepatch`) |
| **Backend server** (replaces the game's online backend) | `Fika-Server-CSharp` (C#/.NET, Docker, + `FikaWebApp`/`frontend`) — reimplements EFT's Aki protocol | `backend/nakama_standin.py` (Python, 127.0.0.1:7350) — replaces Nakama; `pvenet.dll` redirects to it |
| **Raid simulation + replication** | Stays in EFT (UE) — client-hosted; backend only forwards IP:Port lists | Stays in UE — client-hosted listen server |
| *(fika-only)* NAT / relay | `Fika-ServerTools` (essentially one `FikaServerTools.cs` + `Networking/`) | — (ZeroTier/Hamachi scripts instead) |
| *(fika-only)* AI off-load | `Fika-Headless` (+ `AssetNuker`) — a headless **game client** | — (AI runs in-client, in Lua) |

**What this confirms for the Rust plan:** the *backend* is the one piece both references actually reimplement as
a separate server (fika in C#, Marauders in Python) — so a Rust backend there has clear precedent. But
**neither reference puts raid simulation in a non-engine language, and neither puts bot AI outside the game
process** (fika's AI off-load answer is a headless *game client*, not another language). So the "Rust AI brain"
goes *beyond* both references — buildable through the existing `PvEBridge` command channel (the plug point
already exists and is documented), but pioneering, not copied. Caveat: fika's plugin/headless are licensed
**CC BY-NC-SA 4.0** (verified from their `LICENSE.md`, 2026-12-08 — the GitHub API's `NOASSERTION` tag was
imprecise); patterns transfer, code may not (see the §12 "Don't").

---

## 5. Rust: where it fits, where it doesn't

| Layer | Rust? | Why |
|---|---|---|
| **Meta backend (Nakama-compatible)** | ✅ Good fit | Small, fully-mapped API surface. Two options: **(a)** run the *real* open-source Nakama in Docker and port the custom RPCs (`masterstartfunction` etc.) to Nakama modules — least work, and you get realtime sockets, parties and Nakama's built-in matchmaker for free, which the current project hand-rolls in Lua; **(b)** write a "nakama-lite" in Rust (axum + tokio-tungstenite) — no public Rust Nakama *server* exists, so this is a genuine contribution, single binary, no Docker; the realtime WS protocol (protobuf) is the biggest chunk of work |
| **AWS API/GraphQL + AwsWs shim** | ✅ Good fit | Once captured, it's ordinary HTTP/WS service work — axum/tokio. This is the greenfield RE+build project |
| **GameLift shim** | ✅ OK | The client's GameLift API calls go through WinHTTP (already hookable). A Rust service mimicking the few endpoints the client calls is feasible; you are *not* reimplementing AWS, just the slice the client touches |
| **NAT punch / relay tooling** | ✅ OK | Rust equivalent of fika's LiteNetLib tools, or just keep ZeroTier |
| **Raid server (UE replication)** | ❌ Wrong tool | Speaking UE 4.26 replication (actor channels, property serialization with net indices, RPC marshalling, movement replication, package maps) from scratch in Rust is a multi-month research effort with no public precedent against a shipping client — and Denuvo sits on top. **Don't.** See §6 for what to do instead |

---

## 6. The raid-server problem (the hard part) and the realistic options

Current state from the existing project's logs: the client **can** host a raid as a listen server
(`open /Game/Maps/...?listen`), and early co-op over ZeroTier **works** (host + joiner aboard the same ship,
tested on one PC). But a *clean* join is blocked: ~3 s after login the **host** closes the connection in native
code. Candidates, all unresolved: a native GameLift `AcceptPlayerSession` check (server SDK is statically linked,
can't be IAT-hooked), a Denuvo challenge/response, or an engine-level replication failure during the joiner's
world load. The project explicitly rules out working around anti-cheat.

Realistic options, best first:

1. **Keep the client-hosted (listen server) model and solve the join bounce.** This is the fika-equivalent of
   "server" for a game with no public dedicated server. The RE work is in the binary (what check closes the
   connection), using tooling that already exists (`vtprobe.c` hardware breakpoints, `pveudp.c` packet logs).
   Note the ground-rule boundary: if the answer turns out to be "Denuvo challenge," the sustainable move is to
   stop, not to circumvent.
2. **Obtain and run the real server build.** The shipping exe contains the GameLift server SDK and server game
   modes; server-only content exists but is not in the client paks, and there's no Steam DS app. If a server
   build + content ever becomes available (dev leak, GameLift build pack), real raids with real replication
   become a *deployment* problem, not an RE problem. This is the single highest-value unknown.
3. **Do not write a UE replication server in Rust.** Even a partial implementation would not get a shipping
   4.26 client to join, and the maintenance surface (every UE subsystem the game touches) is effectively the
   whole engine.

---

## 7. Risks and ground rules (read before touching live anything)

- The service is **partially alive** (verified today). The existing project's ground rules exist for good reason:
  *offline only, never take a modded client into a live match, never touch Denuvo components, never commit game
  files/captures/tokens.* Those rules keep the project shippable and its contributors un-bannable.
- Capturing the uncaptured layers (AwsWs, GameLift flow, end-of-raid) **requires live traffic**, which the ground
  rules forbid for modded clients. Alternatives: pure binary RE (strings/disassembly — their tooling does this),
  or a stock client against a dead-ish backend (3 concurrent players) — the latter still carries ToS/AC risk and
  should be a conscious, informed choice, not a default.
- A private-server project for a game that is still sold is a gray area (same category as fika/SPT for EFT, but
  Marauders is smaller and Denuvo-protected, so the risk profile is less forgiving). Keep the project offline-first
  and it stays defensible; make it depend on live infrastructure and it inherits the game's legal posture.
- Cloud costs: everything above runs locally (the user is cost-sensitive about cloud). The only cloud-ish need
  would be hosting a public server for friends — a cheap VPS, or ZeroTier between players' PCs (free, already
  supported).

---

## 8. Recommended path (if you build this)

1. **Don't fork the protocol work — extend it.** The Nakama surface, stash format, and tooling in
   Marauders-PvE are the foundation. A Rust backend that drops in beside `nakama_standin.py` (same port, same
   pvenet redirect) is a clean, reviewable contribution to that project, or a standalone spinoff.
2. **First build decision — real Nakama vs nakama-lite:**
   - *Real Nakama (Docker) + Lua/Go modules:* fastest to "working private backend," frees the client from the
     stand-in's guessing, gives realtime/parties/matchmaker free. But the custom logic lands in Nakama's module
     languages, not Rust.
   - *Rust nakama-lite:* the "better way" if ownership and a single binary matter. Scope: auth (Steam-ticket
     verification or the unsigned-JWT shortcut the stand-in already uses), storage CRUD, ~6 RPCs, optionally the
     realtime WS. Weeks, not months, because the surface is mapped.
3. **Then the greenfield RE:** identify the exe's HTTP stack (static imports first — free), then AwsWs and the
   GraphQL ApiUrl. Build the Rust shims as you capture. This is the fika-style "reimplement the server" work and
   the most interesting part.
4. **Raids:** stay client-hosted. Contribute to solving the join bounce *within the ground rules* (binary RE to
   identify the check; if it's anti-cheat, document and stop). Watch for a server-build leak — that's the jackpot.
5. **Keep fika's tooling ideas, not its code:** NAT-punch/relay and headless-AI concepts transfer; the protocol
   reimplementation does not (different engine, different backend).

---

## 9. Replicating the protocol WITHOUT live capture (REA + a local model)

**Short answer: yes — and for a private server you don't need live capture at all.** The spec you must replicate
is *what the client sends and expects*, and that lives in the binary and paks. Live traffic is a shortcut and a
verification aid, not a requirement — the existing project's working stand-in was built mostly from client-side RE
plus one capture.

**The tool: REA** (`morluto/rea`, MIT, rea.tools — verified 2026-12-08). It connects your coding agent (via MCP)
to binary-inspection backends — Ghidra, Hopper, IDA or Kuna (commercial ones must be legally yours) — covering
native binaries, JS/Electron apps, .NET assemblies, Android, firmware, **and recorded runtime/network activity**.
You ask a question; REA inspects and returns code + evidence + unknowns. That is exactly the shape of the
remaining Marauders RE work: recover `AwsWs_StartMatchMaking`'s message format, the GraphQL queries embedded in
the exe, the GameLift SDK call sequence, and the join-handshake logic from `RaidGame-Win64-Shipping.exe` and its
DLLs.

Three evidence sources combine (this is what the existing project did manually): REA static analysis + the
captures already taken (`capture/winhttp-*.jsonl`, `pveudp.c` UDP logs) + UE4SS runtime hooks. REA can ingest
recorded network activity directly.

**Marauders-specific caveats:**
1. **Denuvo Anti-Tamper walls off protected code statically** — code is moved/virtualized (static scans find
   nothing; native readers sit in "Denuvo-moved code"). Not all game code is virtualized (UE4 C++ and Blueprints
   are mostly plain), so REA *complements* the runtime tooling — it doesn't replace it.
2. **The pak is encrypted** — the key was recovered only at runtime (read-only memory sampling during raid load).
   Blueprint-level RE (URL options, much game logic) needs the key → `tools/offline-audit`. REA can't crack paks.
   The user pointed at `Cracko298/UE4-AES-Key-Extracting-Guide` (verified 2026-12-08: MIT, 488 stars, pushed
   2024-04-25). Its method is **static**: Steamless strips Steam DRM from `Shipping.exe`, then AES Key Finder
   scans the DRM-less exe for the hardcoded key, then Umodel/FModel decrypts the paks. That static step is exactly
   what Denuvo blocks on this game — the project's own record: "Static exe scan for the `mov [reg+off], imm32`
   key pattern: nothing (Denuvo)" (NOTES.md). So on Marauders the guide's route likely fails, and the project's
   harder **runtime** extraction already won the key anyway (FAES tables in plain engine code, `keysample.py`
   thread sampling during raid load → `backup/keys/pak.key`, 60,657 files listed via `tools/offline-audit`).
   Either way UE4 AES is never "cracked" — the key is found where the engine already holds it. And the key only
   unlocks the *client* paks: server-only content (navmesh/whitebox levels) is not in them, so this does not
   change the dedicated-server math (§11).
3. **Ghidra version pinning** — per the 2026-12-07 blog, REA accepted only Ghidra 12.1; a same-day upgrade to
   12.2 broke it and the agent wrote its own disassembler instead. Check rea.tools for current requirements
   before installing.
4. **The raid UDP layer is mostly public knowledge** — UE 4.26's net stack (packet headers, zlib compression) is
   engine source, not a secret; the "high-entropy" raid packets are likely standard UE compression. Decoding the
   wire format is engineering, not RE. Speaking it as a *server* is still §6's wall.

**The local-model reality check** (from the same blog — Fernando Anacleto ran **Qwen4-35B-A3B**, the same model
family as the local Strata Qwen 4 35B, on a 48-hour RE project with REA):
- Left alone, the small model did **24 hours of perfect-rule-following "archaeology" and shipped nothing** (0.6%
  of the ROM catalogued, no deliverable), and kept ending turns with "session complete… next steps".
- The fix was structural: an **owner-ordered queue of vertical slices**, each with an **external gate** (an oracle
  the model doesn't control), a parking lot for curiosities, time-boxing by time *and* commits, harness-enforced
  continuation, and a context budget. With that: one queue item closed per commit, visible output in ~6 hours.
- Lesson for Marauders RE: you (or a frontier supervisor) order the slices — e.g. "slice 1: recover the AwsWs
  call sequence + message format; evidence = disassembly + strings; deliverable = spec doc + Rust types".
  "RE the network" as a single instruction reproduces phase A.
- Reasoning effort: Qwen 4's default is already `high`; `xhigh` *hurts* long-horizon work (rabbit holes, context
  churn) and helps closed local puzzles (bit math, codecs, table layouts). Cap thinking for open-ended RE.
- Cost: REA (MIT) + Ghidra (free) + local model = **$0**, consistent with the no-cloud preference.

**Verdict:** replicating the meta + AWS layers without live capture — yes, and REA is the right accelerator.
Replicating the raid *server* — still no (§6); but decoding its wire format is feasible with engine source + REA.

---

## 10. Open-source replacement candidates — verified verdicts (2026-12-08)

The user surfaced `heroiclabs/nakama` plus a pasted research list of open-source AWS-ish alternatives and PGOS
details. Each checked against its own repo (GitHub API / raw files, 2026-12-08):

| Candidate | Verified state | Fit for Marauders |
|---|---|---|
| **Nakama** (`heroiclabs/nakama`) | Apache-2.0, Go, 13,833 stars, pushed 2026-12-04, Docker image `heroiclabs/nakama` | **Direct fit — the real find.** Not an "alternative": the client *already speaks Nakama* (nakama-cpp.dll). Self-hosting = drop-in replacement for account/stash/RPC, plus realtime sockets (parties, matchmaker, notifications) the mod currently hand-rolls in Lua. Custom RPCs (`masterstartfunction` etc.) become Nakama runtime modules (Lua built-in, or Go plugin). **Caveat:** stock Steam auth verifies the client's ticket server-side against Steam, needing a Steam Web API key tied to app 1789480 — which you don't own. The client does *not* verify JWT signatures (the stand-in's unsigned JWTs work), so a small Go patch to the auth handler covers a private deployment. Cost: $0, local Docker, no cloud. |
| **Spinifex** (`mulgadc/spinifex`) | AGPL-3.0, 450 stars — "open-source, AWS-compatible cloud for bare-metal, edge and on-premise" | **Wrong layer.** It runs *existing AWS workloads* on your own metal. Marauders' client doesn't call generic AWS APIs — it calls specific custom endpoints (API Gateway `/prod/` routes, GameLift session APIs, Cognito) whose handlers **you** write (in Rust). An AWS emulator that doesn't know your API shapes adds nothing the client can see. AGPL also spreads to anything you ship derived from it. |
| **Floci** (`floci-io/floci`) | MIT — "The AWS Local Emulator alternative" (+ Azure/GCP emulators, CLI, web UI with MCP) | **Wrong layer**, same reason as Spinifex. The paste's license claim: accurate. |
| **LocalStack** (`localstack/localstack`) | 65,091 stars; license field = `NOASSERTION` (custom license now) | **Wrong layer**, same reason. The paste's "legacy-only open source / unified image needs an auth token" matches the custom-license state (the exact March-2026 date was not independently verified). |
| **OpenStack** | Apache-2.0 private-cloud IaaS | **Not relevant** — compute/network/volume orchestration; nothing to do with the game client's protocol. |
| **Agones** (`googleforgames/agones`) | Apache-2.0 — "library for hosting, running and scaling dedicated game servers on Kubernetes" | **Conditional fit** — the open-source GameLift analog. Useful *only if* a real UE server build ever surfaces (§6's highest-value unknown); with client-hosted raids there is nothing to orchestrate. |
| **AccelByte SDKs** | Open-source game-backend SDKs | **Wrong layer** — the game speaks Nakama + custom AWS, not AccelByte. |
| **Tencent PGOS** | Proprietary closed managed BaaS; SDKs via Tencent Cloud portal (paste matches repo evidence) | ~~Bypass is the only sane path~~ **REVISED 2026-12-22 — overlay UI IS wanted**: the Lua bypass stays for crews/matchmaking (`pgos_config.ini` → `127.0.0.1:1`), but the PGOS overlay chrome (friends/mail/guild rail, `PgosOverlay_BP`) is part of the vanilla-parity goal, so replicating the social handshake is now in scope. **Route B preferred** — intercept the client's PgosSDK calls in our native layer (extend pvenet/PvE DLL or a shim) and answer from the Rust backend, keeping the client 100% vanilla and letting it build its own chrome; Route A (RE the proprietary TLS wire protocol, serve it server-side) is the fallback. Evidence: the game only constructs the rail after a completed PGOS handshake; offline the login title is dropped so the chain never runs; force-creating the widget draws it empty AND dials social (toast pulse); `coverage.json` shows the stand-in never sees PGOS traffic. |

**On "AwsWs" specifically:** it is not an AWS product you can swap — it's the game's *custom* matchmaking
websocket (`AwsWs_StartMatchMaking`, inside the game exe's own HTTP/WS stack). You either RE it (an REA slice,
§9) or bypass it (the mod already does matchmaking itself). None of the pasted tools apply to it.

**Net:** of everything pasted, **Nakama is the one that matters** (it *is* the protocol the client speaks);
**Agones matters only with a real server build**; the rest are infrastructure at the wrong layer — the client's
expectations are custom endpoints you implement yourself. All free/local; no cloud spend.

---

## 11. The dedicated-server goal — "bots and server logic in Rust so the client doesn't handle it" (2026-12-08)

**In plain terms first (the "Lua is slow, so Rust is fast" question).** The premise has real evidence — but
it's about the *mod's AI layer*, not the game itself. NOTES.md records the mod at **27 bots → ~20 fps with
stutters**, director updates spiking to **100-368 ms**, and Lua GC stepping **~2,480 ms per 10 s**. The
project fought that with Lua-level tricks (park far bots, cap awake bodies, throttle distant animation, cache
FindAllOf: 67-77 → 89-96 fps on one test route; GC down to 360-500 ms) and by replacing UE4SS reads with
**native C++ ones** ("aim: native bot reads on" — the old UE4SS reads were too slow). So at high bot counts
the Lua director *is* heavy — and a Rust decision layer, computed off the game thread and pushed back over the
bridge, is the principled version of that same fight. **The ceiling:** that Lua cost is the *mod's*. Unreal's
own simulation — movement, collision, 60 Hz replication of every actor — is separate compiled C++ that runs
in the client process either way, and every joiner still runs their own copy. Rust makes the decision layer
fast and yours; it does not thin the clients. A headless UE server does (§6 option 2).

The user's clarified goal: a dedicated server that runs the raid — bots and server logic — **in Rust**, so
joining clients only render. Taking it seriously, layer by layer:

**The architecture instinct is right; the language assignment is the problem.**

- A dedicated server is exactly the right shape for "clients don't simulate": one process owns the raid
  simulation, joiners connect and render. That is the standard model — and what the live game did (GameLift
  allocated UE servers; players joined via `open <ip>:7777`).
- But in Unreal, **the dedicated server *is* a UE process** — the same engine simulation (movement, collision,
  replication, behavior trees) running headless. Joining clients accept nothing but UE replication, so a Rust
  process cannot *be* the server. That is §6's wall aimed at the goal: no public precedent for a non-UE server
  fooling a shipping UE 4.26 client, and Denuvo sits on top.

**What Rust can own (real, buildable):**

1. **The whole backend/meta layer** — accounts, stash, RPCs, matchmaking, session orchestration (§5, §10). This
   is the fika layer, and it is where a Rust rewrite is a genuine upgrade over `nakama_standin.py`.
2. **The bot *decision* layer, via a bridge** — the project already proves the pattern: `pvenative.c` is an
   external-process command file "for reading and calling things the Lua side can't"; commands go in, Lua
   executes on the game thread. A Rust "AI brain" could own tactics, targeting, loot spawns and raid state
   machines, emitting commands like "spawn bot at X, engage Y". The logic is Rust; the UE process still
   executes and replicates those decisions. Note fika's own answer to "AI shouldn't run in the raid client" is
   Fika-Headless — a headless *game client*, not an external language.

**Two routes for the Rust bot brain — bridge vs in-process DLL (added 2026-12-08).** The user surfaced
`shadowmint/ue4-static-plugin` (+ `ue4-sample-project`) from a Reddit post — verified 2026-12-08: MIT, 205
stars, created 2015-03-22, **last pushed 2017-03-06** (UE 4.7-era; the concept is evergreen, the code is not).
It links a Rust static library into UE4 via fake C headers + `extern "C"`, through a `TestPlugin.Build.cs`
built with UBT. **Crucial distinction:** that plugin is for a UE4 game *you build from engine source* — you
own the `.uplugin`, the `Build.cs`, the project. It cannot be added to Marauders: the client is a shipped,
Denuvo-protected binary (no Build.cs, no UBT, no plugin slot). **But the technique already lives in this
project:** `native/README.md` shows the mods loading native DLLs (pvenet.dll, pvepatch.dll) into the running
shipping game via `package.loadlib(path, "*")`, and NOTES.md records the project replacing slow UE4SS Lua reads
with **native C++ reads** ("aim: native bot reads on"). So a Rust `cdylib` with `extern "C"` exports — exactly
shadowmint's pattern, including his README's warning that the header must wrap exports in `extern "C" { }` —
could be loaded the same way (UE4SS's C++ mod API is the cleaner 4.26 route). That gives **two** homes for the
Rust brain:
   - **External bridge** (pvenative command file): isolated, crash-safe, slower (IPC + Lua hop). Proven.
   - **In-process native DLL** (loaded via UE4SS/package.loadlib): direct engine access, no IPC — the principled
     endgame of the "native bot reads" the project already built. Faster, but a crash takes the game down, and
     you're adding code inside the Denuvo-protected process (loading your own DLL is established project
     practice; touching Denuvo components remains off-limits).
   Neither route breaks §6's wall: Rust *inside* the process still can't make the client accept a Rust *server*,
   and neither can modify the game's own compiled code.

**What stays UE no matter what:** the per-frame *simulation* — pawn movement/collision, perception, animation,
replicating dozens of actors at 60 Hz. A Rust brain offloads decision CPU, not simulation CPU; simulation is
the expensive part. It makes bots smarter off-client; it does not make the client stop simulating.

**The piece that actually delivers "the client doesn't handle it":** a **headless UE server process** (the game
binary in `-server` mode + the server-only navmesh/whitebox content). Joiners then render only. That needs the
private server build (§6 option 2 — the highest-value unknown), and even then the simulation inside is UE
C++/Blueprints + Lua mods, not Rust.

| Piece | Language | Notes |
|---|---|---|
| Backend (accounts/stash/RPC/matchmaking) | **Rust** (or real Nakama) | §5/§10 — the clean win |
| Session/server orchestration | **Rust** | GameLift shim or plain process manager |
| Bot AI decisions | **Rust** via bridge | Optional — logic leaves the client, simulation doesn't |
| Raid simulation + replication | **UE** (unavoidable) | Client-hosted today; headless UE server if the build surfaces |
| Client | UE — thin *only if* a server exists | "Doesn't handle it" = headless server, not Rust |

**Bottom line:** Rust *surrounds* the UE process — backend, orchestration, optionally the AI brain feeding it
commands. It never *replaces* it. "Clients don't handle the raid" comes from running the raid in a headless UE
server process (needs the private build); until then the ceiling is client-hosted raids — exactly how fika does
it.

**The dedicated-machine topology you're describing (2026-12-08).** Your target — bots + AI director + "server
logic" + backend in Rust, on a *separate machine* from the client, with the client only rendering — is the
correct architecture; it is exactly what a dedicated server is. The dedicated machine runs three things:
**(1)** a Rust backend (accounts/stash/matchmaking); **(2)** a Rust AI brain (bot decisions, raid state)
feeding the server over the bridge; **(3)** one **UE server process** — the piece clients actually connect to
and watch. Item (3) is the only thing that can't be Rust: bots-as-visible-actors, physics, loot, and the 60 Hz
state sync *are* UE replication — the one protocol the shipping client accepts. So Rust owns everything around
the UE server; the UE server is the door clients walk through. The catch: that UE server process needs the
private server build + server-only content (§6 option 2) — which is precisely what unlocks "dedicated machine,
thin client." Without it, the simulation is client-hosted (the host player's PC runs it) — today's ceiling, and
fika's model too.

**A proven precedent for "dedicated machine, thin client" — fika's headless (verified 2026-12-08).** Fika-Headless
is a BepInEx plugin running a *second game instance with graphics rendering disabled* on a separate machine to
host the raid and run the AI. Fika's wiki: offloading AI + resource-heavy tasks to a separate PC gives **~25-50%
FPS gains** on the gaming PC; all players (including the host) become clients; no GPU needed; a VPS won't work.
Two nuances: (1) it is **not** a true dedicated server — still a full game client (all game files + heavy RAM,
32 GB / ~120 GB SSD recommended), just not rendering; (2) the AI it offloads is still **in-engine** (EFT's code +
mods), so it solves "get the simulation off my gaming PC," not "make the AI faster than the engine's." It proves
the *placement* (separate machine, thin client) is real and shipped; the simulation's language stays the engine's.
**Note what fika's headless is *not*: it is not a dedicated-server build.** EFT has no public dedicated server
either; fika hosts raids with a headless *client* instance (the game you already own, rendering off). So there
are **two** routes to a "separate machine": (1) a *true dedicated server* — the binary in `-server` mode +
server-only content — lean, but needs the private Marauders server build; (2) *headless client hosting* (fika's
model) — no server build needed, just the client, heavier (~32 GB RAM, full game files). For Marauders, route
(2) is viable in principle, but gated on the **join-bounce** — the native check that closes joiners ~3 s after
login — which blocks *all* client-hosting, headless host or not. So the practical unlock for "separate machine
+ friends join" is solving the join-bounce (binary RE — the project's `vtprobe.c`/`pveudp.c` tooling already
targets it), not hunting a server build; the build only buys a leaner true dedicated server.

---

## 12. Component-level teardown — how each piece actually works (verified 2026-12-08)

Read the real component docs/code in both repos (Marauders-PvE locally; fika's repos + wiki). This is the mechanics
behind the §4 assembly table, and it is what the "how to move forward" choice rests on.

### Marauders-PvE — how the pieces run

| Component | Mechanics (verified) |
|---|---|
| **PvEDirector (Lua AI)** | `main.lua` hooks the game tick (`ReceiveTick`): per-frame `onTick` + a 0.5 s `update()` (navmesh, bots, rivals, crew, loadout, missions…). **Everything runs on the game thread**; key binds / async threads only *queue* work (`table.insert(pending, fn)`) — calling game objects off-thread crashes or hangs. Per-raid state lives in `raid`, rebuilt on every world change. 100+ modules, one system each (`bots`, `ai`, `rivals`, `rivalcombat`, `shipnav`, `launch`, `loadout`…). This is the "heavy Lua": decisions + engine calls on the game thread, competing with the game. |
| **PvEBridge (the plug point)** | Loads `pvenet.dll` at start, polls a command file: `scripts/send.sh "lua <code>"` → `bridge/cmd.txt` → bridge runs it **on the game thread** → reply appended to `bridge/out.txt`. Commands: `status`, `lua <code>`, `get <Class> <Prop>`, `find <Class>`, `raid <Map>`, `bot`, `spawn <ClassPath>`, console commands. **This is exactly the channel a Rust brain would use.** Caveats: bad probes (null/freed objects) crash the game and `pcall` can't catch it; the *release* build ships a smaller bridge without the command loop (it is a dev surface). |
| **nakama_standin.py (backend)** | Python stdlib `ThreadingHTTPServer` on 127.0.0.1:7350. Answers authenticate / account / storage CRUD / ~6 RPCs / tournaments from `state.json` (seeded from `seed.json`). **Raid stash hand-off is file-based**: stand-in writes `loadout.json` + `cosmetics.json` (mod reads at raid start); mod writes `checkout.txt`, `ship_*.txt`, `raid_found.txt`, `gifts_in.txt`. Unknown endpoints answer `{}` and are counted in `coverage.json` — that count *is* the spec of what is still missing. Co-op = `--dir` per player (own state + port). |
| **pvenet.dll (redirect)** | Rewrites the WinHTTP entries in every loaded module's **import table** to wrappers; logs host/verb/path/headers/body/status/response (WinHTTP does its own TLS, so logs are plain text). `offline_backend` flag: `*.nakamacloud.io` → 127.0.0.1:7350, every other host → `/_ext/<host>/<path>`, `WINHTTP_FLAG_SECURE` dropped, non-local DNS fails. Re-scans import tables every 3 s (nakama-cpp loads on demand). |
| **launcher (orchestration)** | Tkinter window: saves/settings/difficulty, **starts the stand-in + launches the game offline**, restores the game folder to stock on close. `report.py` builds a PII-scrubbed zip. This is the orchestration a Rust tool would replace. |

### fika — how the pieces run

| Component | Mechanics (verified) |
|---|---|
| **Fika-Plugin (C#/BepInEx)** | `Fika.Core` = `Main/`, `Networking/`, `Modding/`, `UI/`, `ConsoleCommands/`, `Bundles/`. Has its **own packet layer** (`NetPacketProcessor`, `RegisterPacket<T>`) + an **event system** (`SubscribeEvent<T>`; `FikaNetworkManagerCreatedEvent` hands out `IFikaNetworkManager`) — a modding API on top of BepInEx. Redirects the client's network calls; the host's client listens for the raid. |
| **Fika-Server-CSharp (C#/.NET)** | "Server-side changes to make multiplayer work" — reimplements EFT's Aki backend (profiles/stash/flea/matchmaking), Dockerized, + `FikaWebApp`/`frontend`. The backend both references actually rewrite. |
| **Fika-Headless** | A second game instance, **rendering disabled**, on a separate machine, auto-hosting raids. Offloads AI → **~25–50% FPS** on the gaming PC; all players (incl. host) become clients. **Not** a true dedicated server (full game files, 32 GB RAM, ~120 GB SSD, no GPU, no VPS). AI stays in-engine. |
| **Fika-ServerTools** | Essentially one `.cs` + `Networking/`: NAT-punch rendezvous (public server records client IP:port, introduces peers, both punch, then direct P2P). Symmetric NAT blocks it. Optional polish. |
| **Launcher / orchestration** | **No single player launcher** — the role is split: `Fika-Installer` (setup), `Fika-Headless-Manager` ("Launcher for the headless client"), + in-game `FikaConfig` menu. (Backend also exists as **two** repos — `Fika-Server` TypeScript ★236 and `Fika-Server-CSharp` C# ★55; which is primary is not pinned, but both prove "reimplement the backend as a separate server.") |

### What this settles for "how to move forward"

1. **Rust backend = the clear first build.** Both references reimplement the backend as a separate server; the
   stand-in's endpoint list + `coverage.json` + file hand-offs *are* the spec. Drop-in: same port, same pvenet
   redirect. Lowest risk, highest clarity. (Refines §8 step 2.)
2. **Rust AI brain = pioneering, but the plug point is verified.** PvEBridge's command channel + the game-thread
   tick model mean a Rust brain computes decisions *off-thread* and injects them on the game thread. Start
   external (safe), one module at a time (e.g. rival-crew or soldier targeting), verify with `send.sh`. In-process
   DLL later only if the bridge costs too much.
3. **Dedicated-machine placement = proven by fika headless, open for Marauders.** The *concept* (separate machine,
   thin client, FPS gain) is shipped by fika — using a headless *client*, **no server build**. For Marauders the
   same route (headless client hosting) is gated on the **join-bounce**, not on a build. Keep watching for the
   build too, but it only buys a leaner true dedicated server.
4. **Raid simulation = UE, unchanged.** Neither reference touches it; not a decision point.

**Order of work:** Rust backend → Rust AI brain (bridge, one module) → orchestration → (in-process DLL only if the
bridge costs too much). **Don't:** write UE replication in Rust; expect a Marauders dedicated machine until the
join-bounce is solved (headless-client hosting needs no server build — §11); copy fika's code (CC BY-NC-SA 4.0 is copyleft) — copy the patterns.

---

## 13. Locked target architecture (settled 2026-12-09)

The full stack the user specified, settled across the Q&A. Everything **we write** is Rust (+ Tauri for the UI
apps). No Python, no Lua.

```
SERVER MACHINE  (hosted; dedicated box or a player-host)
  ├─ UE raid process ─────────── runs the raid world (the engine; clients join THIS)
  │    └─ native glue (shim) ───── the only way Rust reaches into the game
  ├─ Rust AI brain ──────────── bot DECISIONS ("the brain"); runs on the server,
  │                             fika-style option; in-client mode for single-player
  ├─ Rust backend (nakama-lite) ─ accounts/stash/RPC/matchmaking + admin API;
  │                             replaces nakama_standin.py on the same port (7350);
  │                             serves the web dashboard
  └─ Web dashboard ──────────── admin/player UI, opens in any browser

CLIENT MACHINE  (thin)
  └─ UE client ──────────────── renders + input only. No AI, no backend logic.

DESKTOP APPS (Tauri = Rust core + webview UI) — the two things humans touch:
  ├─ Dashboard (desktop version of the web UI; optional)
  └─ Launcher / orchestrator ── replaces launcher.pyw: starts the server stack,
                                launches the game pointed at the server, pre-raid settings
```

**Locked decisions:**
1. **Backend = Rust "nakama-lite"** — a Rust server speaking Nakama's REST/WS API (the client already speaks it via
   `nakama-cpp.dll`). Replaces the Python stand-in; drop-in on the same port + `pvenet` redirect. `nakama-rs`
   (heroiclabs, archived 2023) is a **client** SDK, not a server — useful only as an API-shape reference (its
   codegen/types map Nakama's surface). No public Rust Nakama *server* exists.
2. **AI = Rust brain + UE hands** — the brain (decision computation, the slow part that is Lua today) runs
   off-thread; the hands (moving the bots) live in the UE raid process via the glue. On a dedicated setup both sit
   on the server machine; the client only renders.
3. **AI-on-server is one mode** — fika-style: the server hosts the raid (headless client) + the AI; single-player
   can run the AI in-client. The gate for "friends join a server-hosted raid" is the **join-bounce** (native check
   drops joiners ~3 s after login) — an RE task, not an architecture change.
4. **Dashboard = web-first** — served by the Rust backend, opens in any browser (no install). The Tauri desktop
   app is an optional wrapper over the same UI. UI language: JS-in-webview (common) or all-Rust Leptos/Dioxus
   (WASM) — deferred, not blocking.
5. **Launcher = Tauri app** — replaces `launcher.pyw` (Python/Tkinter): starts the Rust backend + AI + raid
   process, launches the game pointed at the server (not localhost), pre-raid settings (difficulty / bots / map).
6. **Unchanged / not Rust:** the UE raid sim + replication (the engine — already fast C++, not ours to write);
   UE4SS as the mod loader / injection door (third-party C++).
7. **Platform = cross-platform, Windows + Linux, for everything we write** (user directive 2026-12-09, re-confirmed
   after I mis-framed it as Linux-only: "this should work on windows and linux"). nakama-lite, the AI brain, both
   Tauri apps and telemetry (§16) build and run natively on **both** Windows and Linux — Rust, Tauri and SQLite are
   all cross-platform; the dedicated machine can be Windows or Linux, and so can the client. The game client is not
   Windows-only either: release `public-test-20261202.56` (2026-12-02, verified via GitHub API) fixes the Linux /
   Steam Deck launch — UE4SS's DLL search-path calls (`SetDefaultDllDirectories`/`AddDllDirectory`) that Wine/Proton
   choke on are renamed to harmless ones in the game folder's UE4SS.dll copy; Windows unchanged; the patch is tested
   under Proton + unit-tested on Windows/WSL (release notes thank "the Linux player who traced the root cause").
   `pvenet.dll`/`pvepatch.dll` are Windows binaries but load fine under Proton. Side effects of the rename (user's
   caveats, 2026-12-09): UE4SS **cpp** mods that relied on `AddDllDirectory` to locate their own DLL deps may fail
   to load them; **Lua mods are unaffected** — and our two DLLs load from Lua (`package.loadlib`), so the rename
   doesn't touch them; with the search-path calls gone, DLL resolution reverts to standard order (exe dir, system
   dirs, PATH). Upstream permanent fix still pending (UE4SS#345 open since 2024-02), so install-time rename stays
   the practical route. Build rules: portable paths, no Windows-only crates/assumptions, test on both OSes.
   Unchanged gate: a UE *server* process on Linux would need a Linux private-server build — same gate as the
   join-bounce RE, not a new blocker.

**Order of work (unchanged):** Rust backend (nakama-lite — REST half first, realtime WS as a marked TODO) → Rust AI
brain via PvEBridge (one module at a time) → launcher + dashboard → (in-process DLL only if the bridge costs too
much).

---

## 14. nakama-lite data model & storage (designed 2026-12-09)

**Engine: SQLite (WAL) via `sqlx` — CONFIRMED by user 2026-12-09.** One dedicated server = one
file, no daemon, copy-to-backup; `sqlx` keeps a Postgres swap a connection-string change if we ever go
multi-server. Ruled out as the *primary store* after checking sources: **DuckDB** — its own README: "a
high-performance analytical database system" (columnar/OLAP: built to scan/aggregate millions of rows; the
kdnuggets 1M-row benchmark, 2025-10-10, measures exactly that analytical race — pandas fastest there because it
holds everything in RAM). nakama-lite runs the opposite race: millions of small transactional point reads/writes
(logins, stash saves, guild joins, credit debits) that must be atomic and concurrent-safe. **pandas** — a Python
in-memory library, not a database (no persistence/transactions/concurrency; Python is out by directive anyway).
DuckDB may return later as an *analytics sidecar* for dashboard stats — the race it actually wins.

**Principle: the API surface is Nakama's; the schema is ours.** The unmodded client speaks Nakama REST/WS (§1), so
nakama-lite mirrors Nakama's object shapes — accounts, wallets, storage, groups, leaderboards — but the tables
behind them are free. Everything below is SQL that runs unchanged on SQLite and Postgres.

**Core tables (shapes the client already expects):**
- `accounts` — id (UUID), username, password_hash (argon2id), display_name, status (active/banned), created_at,
  last_login_at. `sessions` — token, account_id, expires_at (REST + WS auth).
- `wallets` — account_id, currency, balance, version. Wiki: guild creation costs **100,000 credits** → credits
  are a wallet currency, debited server-side.
- `storage` — owner (account|guild), collection, key, value (JSON), version, updated_at. **The player stash lives
  here** — Nakama's exact per-player data model, so client code paths don't change.
- `leaderboard_records` — board, owner, score, metadata. (Wiki: the Command Tower has "a leaderboard for kills".)

**Guild tables (constants from the wiki, saved at `references/marauders-wiki/`):**
- `guilds` — id, name, tag, creator_id, join_policy (**open|invite|closed** — three types per `guild.lua`'s edit
  panel, one more than the wiki implies), tags (max 5, E_GuildTags names), badge patch as "design-primary-secondary"
  colours (how `guild.lua` stores it), level (0–4; wiki rank 5 = "more unlocks coming"), badge_balance,
  **guild_xp + guild_unlocks** (the Nakama-side guild fields the client actually calls — §15.4), created_at.
  Creation gate: player **level 10** + 100k credits.
- `guild_members` — guild_id, account_id, role (**captain | officer | crew_mate** — wiki's three roles),
  joined_at. Cap **50 members** (wiki), enforced app-side.
- `guild_badge_ledger` — guild_id, delta, source (wiki: badges come "from dead members of other guilds, and
  extracting in regular raids"), created_at. Server-authoritative earn log → balance; dashboard-auditable.
- `guild_upgrade_defs` — rank, name, badge_cost, unlocks (JSON). Wiki constants: **1 Kill House = 15 badges,
  2 Armoury+ = 45, 3 Command Tower = 105, 4 Armoury++ = 225, 5 (future) = 465**. Data-driven → dashboard can
  tune costs without code changes.
- `guild_announcements` — guild_id, author_id, text, created_at (wiki: captain-only announcement to all members).

**Hideout = ephemeral instance state, not DB state.** Wiki: six instances active at once ("one on each different
server region"), each its own game; loadouts don't enter (players spawn empty), equipped items don't leave via
the Escape Pod, death respawns at the start area, hideout gear is infinite. That is raid-process/in-memory state
(§6), like raids; only the guild's **level** (which content is unlocked) and the per-level gear lists (static
JSON config taken from the wiki's unlock tables) are persistent.

**`server_config`** — key/value (JSON) dashboard-editable tunables: raid difficulty, bot counts, map rotation,
guild creation cost/level gate. Boot-critical settings (ports, DB path) stay in a file.

**Open questions (RE, not design):** (1) **answered by the §15.4 teardown:** guilds were split across two live
services — PGOS (membership, members, chat, hideout servers) and Nakama (guild XP/progression, via
`GUILD_Get_NakamaGuild_Info({GuildXP, GuildUnlocks, numOfActiveServer})`); nakama-lite owns the Nakama half and
must become the membership source (PGOS is dead). (2) Guild messaging — was PGOS chat; v1 defers it or ships a
simple WS channel. (3) Hideout instance ownership — per-guild vs shared regional hub (wiki ambiguous;
`numOfActiveServer` hints at instance count); decides lobby/matchmaking design.

---

## 15. Marauders-PvE full codebase teardown — functions & placement (2026-12-09)

**Scope & method.** Whole repo at `444756c`: 401 tracked files, ~46,600 lines (108 Lua, 77 Python, 10 C, 10 PS1,
7 sh, 1 pyw, 80 md). Read in full: every folder README, `nakama_standin.py` (all 1,073 lines), `seed.json`,
`AI_DESIGN.md`, `AGENTS.md`, `guild.lua`, `ai.lua`, `pvebackend.lua`, the `launcher/saves.py` function map, and
NOTES.md (6,410 lines, 284 sections) — its "Online backend", "Backend capture" and "Local Nakama stand-in"
sections plus a heading sweep. The big gameplay modules (rivals.lua 2,193 lines, main.lua 1,627, bots.lua 1,567,
…) are mapped through PvEDirector's module table + AI_DESIGN.md rather than line-read.

### 15.1 What it is, in one paragraph

A UE4SS Lua mod (**PvEDirector**, ~95 modules in `mods/PvEDirector/Scripts/`) that turns Marauders into a
single-player PvE game. A local Python server (**`backend/nakama_standin.py`**, 127.0.0.1:7350) answers for the
dead Nakama backend; **`native/pvenet.dll`** rewrites the game's WinHTTP imports so `*.nakamacloud.io` lands on
the stand-in (plain HTTP) and every other live host is blocked or sinkholed (`/_ext/<host>/…`); **`native/pvepatch.dll`**
patches client-only code paths that never fire when the game is its own server. The Tkinter **launcher** manages
saves, switches the game folder between offline/online (`scripts/mode.ps1`), and starts stand-in + game. All AI
runs in Lua **on the game thread**. Co-op (early) runs a second game instance with its own stand-in and save
folder. Persistence is 100% files (state.json, per-save crew.lua, config/*.txt) — **no database anywhere today**.

### 15.2 Persistence inventory — what would go into the database

Everything the project stores today, and where it lands in nakama-lite:

| Today (files) | Holds | → DB (§14) |
|---|---|---|
| `backend/state.json` (+ .bak, schema+migrations) | account user record, every storage collection, masterstartfunction cache (messages, prestige, raidertime), raid_out (gear taken into a raid), ship_out, home_containers, dropped_twins, leaderboards, cheat flag | accounts, storage, wallets (cash), leaderboards, raid-state |
| `backend/saves/<id>/` + meta | save slots (each a state folder), stash rows, per-save `crew.lua` (+ before-last-raid copy for Undo) | accounts/saves, crew |
| `config/guild.txt` | offline guild: announcement, public, join type, patch colours, tags | guilds, guild_announcements |
| `config/ai_tuning.txt`, `kits.json`, `raid_conditions.txt`, `unlock_all_looks.txt`, `contract_refresh.txt` | AI tuning overrides, KITS presets, raid conditions, cosmetics-unlock toggle, contract re-roll toggle | server_config (+ item_defs / kit presets) |
| `assets/saves/items.json` | item row → grid w/h (extracted from the paks via `tools/offline-audit/itemsizes.py`) | item_defs seed data |
| `cover/*.txt` (7 maps) | baked cover points: navmesh grid, 8-direction traces at crouched+standing eye height → full/low cover, lean-out corners | AI-brain nav data (static, ships with the brain) |
| `backend/coverage.json` + `server.log` | unanswered endpoint/RPC counts across sessions; every request | dashboard: live status + feature-gap tally |

### 15.3 The live backend surface — nakama-lite's target API (evidence-based)

From NOTES "Backend capture" (2026-10-30, pvenet WinHTTP logger; 14-request menu load + 78-request menu-clicking pass):

- Menu sequence: `POST /v2/account/authenticate/steam?create=true&username=<steamid>` → `GET /v2/storage/public` →
  `GET /v2/account` → RPC `getbuildinfo` → `POST /v2/storage` (read social/created) → RPC `masterstartfunction` →
  `GET /v2/storage/inventory?user_id=…` → RPC `getsteaminfo` → `GET /v2/storage/twitch` → `PUT /v2/storage`
  (cosequipped head/body — the game writes these itself on menu load).
- RPCs seen: `masterstartfunction` (login payload: cosequip, gifts, playerstats [cash, xp, chapterprogressions,
  contracts, contractstarttime, shiprotation, shipsleft, cosmeticsunlocked], prestige, raidertime, servertime,
  messages), `getbuildinfo` ({branch:{maintenence,version}, vtoken}), `getsteaminfo` (avatar, nick),
  `statChangeArray` ({arrayIn:[{stat:"TotalCash",amount}]}; account metadata = Deaths, Looted, Matches,
  PirateGameRank, TotalCash, claimdate).
- **The backend is a mostly client-authoritative key-value store**: shops/contracts/quests/stats screens make ZERO
  requests (the client builds them from the masterstartfunction payload + its own data tables). Buying = client
  writes `playerstats/cash` + a new `inventory` object + `statChangeArray`; selling = `PUT /v2/storage/delete`;
  stash moves = PUT with new col/row; gift claims = delete gifts + put inventory; cosmetics = PUT cosequipped.
- Storage collections: `inventory` (stash), `playerstats`, `cosequipped`, `public` (activeRegions — 14 regions,
  permMessage, titleNews, titleNewsImage, titleType, titleVersion), `gifts`, `social`, `twitch`.
- Item value grammar (decoded): `<guid>-<Row>-<Stack>-<Condition>-<Col>-<Row>-<Rotated>-<Container>[-7 attachment
  slots joined by "!"]`; gun Stack = rounds loaded; `equip=true` items are the loadout, Container = the slot
  (Prim, Head, Rig, PocketLeft…).
- **Not captured (their ground rules forbid live matches):** matchmaking / raid / end-of-raid traffic. That
  surface comes from client-code RE instead (SendEndMatchInfo, ExtractedLoot, DisconecttedLoot,
  AwsWs_StartSoloMatchMaking…). §3's frontier stands for raid-side traffic; the menu side is now fully mapped.

### 15.4 Guild findings (`guild.lua`) — corrects §14

- **Guilds were split across two live services: PGOS (Tencent) = membership, members, chat, hideout servers;
  Nakama = guild XP/progression.** The client's Guild_Widget fills member rows/info from PGOS answers (not
  callable from Lua offline — their structs hold TMaps); the Nakama half is called directly:
  `GUILD_Get_NakamaGuild_Info({GuildXP, GuildUnlocks, numOfActiveServer})` + `GetGuildProgressionStuff` → rank +
  XP bar (`GuildXpToLevel`).
- Inventory has a **`GuildBadge`** one-item slot (nakama_standin.py `ONE_ITEM_SLOTS`) — guild badges are
  equippable inventory items.
- Edit panel: announcement, public flag, **join type has THREE values** (OPEN TO ANYONE / INVITE ONLY / CLOSED TO
  ALL), patch = "design-primary-secondary" colours, **tags max 5** (E_GuildTags names). Roles in the UI: owner /
  admin (officer) / crew (crewmate); MAX_MEMBERS = 50 (matches the wiki).
- Offline, the mod fakes the PGOS half in Lua (keeps `SIGIS_ExampleGameInstance.MyCurrentGuilds` non-empty →
  unlocks the Calico GUILD shop via `Shopkeeper_CheckFactionGuildRankBlocker`; builds member rows directly; hides
  the hideout panel, chat, leave and disband — all PGOS widgets). State kept in `config/guild.txt`.
- ⇒ **nakama-lite must own**: guild XP/unlocks (the Nakama surface the client calls directly) **and** become the
  membership source (PGOS is dead). `numOfActiveServer` ties to the hideout instance count (wiki: six).

### 15.5 Placement map — every current piece → §13 target

| Current piece | Destination |
|---|---|
| `nakama_standin.py` — REST (authenticate/account/storage CRUD/leaderboard/tournament/`_ext` sinkhole), the 4 RPCs, state.json + schema/migrations, the raid-gear file protocol, inventory integrity (twins #370, overlap repair #239/#240, gear-return #49), cosmetics/news/contract board, coverage + logs | **nakama-lite (Rust)** — full replacement; `pvenet.dll` redirect stays as-is (client is unchanged) |
| All file persistence (§15.2) | **SQLite (§14)** |
| File hand-offs: loadout.json + cosmetics.json (out); checkout.txt, ship_stolen/lost/gate.txt, raid_found.txt, gifts_in.txt (in, 1 s poll) | **nakama-lite ↔ raid-process protocol** — files while backend+raid share a host; WS messages when split across machines (§13) |
| `ai.lua` (minds, gain-sight, hearing+dispersion, gunshot radius, profiles rival/boss/guard/soldier, 8 personalities, aim/reaction model), rivals/rivalcombat/shipnav/civilians/missions decision logic, tuning + ai_tuning.txt | **Rust AI brain** — decisions off-thread; senses need engine reads (LoS/positions/velocity), so glue samples → brain decides (§13 brain/hands split) |
| Engine-facing Lua (spawns, movement, animation, UI/minimap, inventory sync, keys) + pvenet.dll + pvepatch.dll + UE4SS + **PvEBridge** | **UE glue — stays in-process.** PvEBridge already IS the brain↔hands channel (bridge/cmd.txt → game-thread exec → bridge/out.txt, polled 4×/s; release ships a smaller bridge) — §13's transport has a working embryo in the repo today |
| launcher.pyw + saves.py (slots, give/kits/cash/XP, undo_last_raid, export/import) + settings/report/update + mode.ps1/pvemode.py + launch scripts + linux/ | **Tauri launcher + dashboard admin** — PLAY flow, save mgmt, give-items/cash/XP, mode switch, REPORT, self-update; dashboard adds coverage.json + server.log status |
| tools/ (offline-audit Blueprint RE, profile memory-RE, female/headfit pak-mesh tools, release builder, space/recoil/armour/launcher test rigs, stand-in tests) + docs/internals + NOTES.md | **dev-only** — never ships; this is the data-extraction pipeline that feeds DB seeds (item rows/sizes, cosmetics rows, cover points) |

### 15.5b Co-op = the existing two-instance prototype

The one place two game instances talk today (NOTES 2026-11-07→11-19; `native/vtprobe.c`): the joiner gets its own
stand-in (`launch-joiner.ps1`, port 7349+N, `backend/joiners/<N>/`, `PVE_BACKEND` env → `pvebackend.lua`), the
host refuses a non-Base64 `PNAME` in the join handshake, one join window per client launch, client RPC hooks fire
but the net connection is unreachable from Lua — found via vtprobe's vtable scans + hardware breakpoints. This is
the join-bounce-adjacent RE the §11 dedicated-server route needs, already underway.

### 15.7 AI brain state

`AI_DESIGN.md` = the full reference design (decision loop, senses, suppression, squads, 8 personalities, difficulty
profiles) + build plan; steps 1–2 landed 2026-10-31 (`ai.lua`: minds, gain-sight vision, hearing with dispersion,
profiles, personalities, aim/reaction model). Later NOTES sections show the decision chain landing piecewise:
reload/heal in cover + Chad-push (2026-11-21, #314), retake squads (2026-11-28, #581), beg/taunt (#316). The brain
module is the direct blueprint for the Rust brain: its engine reads inside `AI.perceive` (positions/velocity/LoS)
are the glue-side sampling that feeds decisions; the knowledge/decision maths is what moves to Rust.

---

## 16. Opt-in debugging & telemetry (direction, 2026-12-09)

**Purpose (user):** when something breaks, the stack assembles diagnostic data about the problem and — *only if
switched on* — submits it somewhere analysable (e.g. a GitHub issue) so devs or AI agents can look at it and fix
things. Opt-in, off by default.

**Existing primitives in the repo — this automates what's already there, no new subsystem:**
- `coverage.json` — unanswered endpoint/RPC counts across sessions (feature-gap tally)
- `server.log` (1 MB rotate) + `standin_err.log` — every request + errors
- launcher REPORT zip — scrubbed logs bundled for sharing (manual today)
- GitHub issues (#370, #49, #663, …) — the project's de-facto bug tracker, written by hand from NOTES.md
- PvEBridge — the file-based game↔backend channel; release ships a smaller bridge

**Design — three layers, all inside the locked stack (§13):**
1. **nakama-lite (Rust backend):** structured JSON logs (machine-readable, so AI agents can parse them) for
   requests/errors/coverage gaps; panic handler that writes a diagnostic bundle (what triggered it, state snapshot
   — save/raid/mods loaded, ring buffer of the last N requests); config flag
   `telemetry = off | errors | full`, default **off**; local `POST /v2/telemetry/report` endpoint so the game side
   can hand bundles in. nakama-lite never phones home unless configured to.
2. **UE glue:** on crash / Lua error, write the bundle to `bridge/telemetry/`; nakama-lite picks it up with the
   existing 1-second poll (same mechanism as `checkout.txt`).
3. **Submission (opt-in):** local queue first — bundles land in `telemetry/queue/` on the server machine and the
   dashboard lists them (live error rate, coverage gaps, recent bundles). GitHub submission optional: with a repo +
   token configured, auto-open an issue (title = error summary, body = structured JSON, logs attached) for humans
   or AI agents to analyse. Default off = nothing leaves the machine; matches the project's ground rules
   (offline-only).

**Scrubbing (default):** failed endpoint/RPC + request shape, stack/panic message, recent requests, state snapshot,
coverage counts. **Never:** Steam IDs, IPs, inventory contents, credentials.

**Build-order impact:** later layer — nakama-lite's first job stays REST + storage (§15.3 spec). Incremental path:
structured logging first (cheap), crash bundles second, GitHub submission last (needs repo + token setup).

**Platform:** file/HTTP-based end to end — runs unmodified on **both** Windows and Linux (locked §13 decision 7).

---

## 17. Deployment — docker compose for the server half (direction, 2026-12-09)

**User's ask:** "for the dedicated server server stuff we can make it a lovely easy to run docker compose?" —
**yes for the Rust half, and it fits both the setup and the cross-platform directive.** Docker behaves identically
on Docker Desktop (Windows) and native Linux (incl. the user's Unraid box, which is docker-native), so *one*
`compose.yaml` satisfies §13 decision 7 for everything we write.

**Containers cleanly today (the server pieces that are ours to write):**
- `nakama-lite` — Rust backend + web dashboard: one static binary, port 7350 (Nakama API) + dashboard port;
  SQLite = a named volume (§14's "one file, copy-to-backup" maps straight onto a volume); config via env/mount.
  The raid-gear file hand-offs (§15.5) also ride a shared volume while backend + raid share a host (WS messages
  when split across machines).
- `ai-brain` — Rust brain: talks to the UE glue over PvEBridge → a shared `bridge` volume (the same file channel
  as today's checkout.txt); cover data + tuning bundled or mounted.
- One docker network (services reach each other by name) + shared `bridge` / `data` volumes.

**The one heavy piece — the UE raid process (§11/§13):** containerizable in principle (game-file volume, game
ports, headless = CPU-only / no GPU — fika-headless proves the placement), but it is gated on the right *server
build*: a native Linux server = clean container; a Windows server binary on a Linux host = Wine-in-container
(heavier, more fragile). Plus the glue/DLL story (pvenet/pvepatch are Windows binaries; pvenet's redirect target
must point at `nakama-lite` by service name on the network). So the Rust half ships in compose now and the
`ue-server` service lands when a server build exists — meanwhile compose runs standalone (backend + brain +
dashboard) for meta/server work.

**Proposed shape (ships with the nakama-lite repo — a `Dockerfile` per Rust service + `compose.yaml`):**
```yaml
services:
  nakama-lite:   # backend + dashboard; 7350 + dashboard port; volume: data (SQLite)
  ai-brain:      # brain; volume: bridge (PvEBridge file channel)
  # ue-server:   # later — game volume + ports + the right build (native Linux or Wine)
```
First atomic commit: `docker compose up` runs nakama-lite; ai-brain joins next.

**Runs without Docker too — and all-local on the client (user requirement, 2026-12-09: "people can run the same
thing without docker? and run it all local on client remember that"):** Docker is *optional packaging*, never a
dependency. nakama-lite and ai-brain are single native binaries that run directly on Windows/Linux; `compose.yaml`
only wraps them for dedicated-box convenience. Two shapes, same binaries:
- **Local single PC (the easy path, no Docker):** the Tauri launcher (§13 decision 5) starts nakama-lite +
  ai-brain + the game on one machine; the backend listens on localhost:7350 and pvenet points the game at it —
  exactly how Marauders-PvE runs today (game + stand-in + launcher on one PC), just Rust pieces instead of
  Python/Lua. Download → run launcher → play. This is the "anyone can run it" path.
- **Dedicated box (Docker optional):** `docker compose up`, **or** run the two binaries natively with no Docker
  at all; clients connect over the network.

Build rule: nothing may assume Docker — the binaries must run standalone, and the launcher must be able to start
the whole stack on the client machine.

---

## 18. Data pipeline — UE4.26 cooked-asset extraction (`ue4parse`) (✅ COMPLETE + audited 2026-12-17)

> **Status 2026-12-17:** this pipeline is closed — whole-tree coverage 27,100/27,100 packages,
> 0 errors, 10,174/10,174 functions byte-exact (0 desync), 177,051 unique names censused, plus a
> same-day completeness audit. Authoritative report: `~/Projects/marauders/PAK_WORK_STATUS.md`
> (verified totals: RaidGame 26,702 pkgs + Engine 398; 871,173 RaidGame exports; 2,314 .ubulk).
> The section below is the 2026-12-09 working record; where its file counts differ from the
> report above, the report is authoritative.

**Goal:** turn the unpacked pak (60,657 entries; **52,837 under `RaidGame/Content`** — 27,063 `.uasset` +
27,100 `.uexp`, plus 3,438 `.res`, 2,314 `.ubulk`, 37 `.umap`, 281 `.png`) into usable game data — item /
contract / loot / cosmetic tables as JSON — to seed nakama-lite's storage (§14) and feed the AI brain's
cover/tuning tables. The pak half is closed (AES key recovered — Evidence index); this section is the
**parser** half. The non-`.uasset`/`.uexp` bulk is engine/client data, not gameplay tables: the 3,438 `.res` are
ICU Unicode localization bundles (all under `Engine/Content/Internationalization/icudt64l/`, `"ResB"`
resource-bundle magic — locale collation/transliteration/supplemental data, 17.6 MB total), and the 2,314
`.ubulk` (4.8 GB) are bulk texture/mesh/built-data companions — every one has a sibling `.uasset`/`.uexp`, the
largest a 272 MB ship-interior `_BuiltData`.

**Tool: `ue4parse` — a purpose-built Rust crate, zero dependencies, in the `ue4parse/` repo (15 atomic commits,
working tree clean).** Why custom: off-the-shelf options don't fit. `rust-uasset` targets *uncooked* assets and
can't read cooked UE4.26 **split packages**; CUE4Parse / UE4View are C# and reference-only (we port the
*format*, not the code — all-Rust directive, §13). So the cooked layout was reverse-engineered byte-for-byte and
validated against real Marauders assets + `references/ue4view/` source. The Python prototypes used to crack the
row layout are preserved under `ue4parse/scripts/` as cross-checks, then superseded by the Rust port.

### 18.1 What Marauders' cooked packages are (all verified against real assets)

- **Split packages, V11.** `.uasset` = summary header + name table + import map + export map; `.uexp` = the
  export property payloads. An export's `SerialOffset` is **relative to the start of the `.uexp`** (not the
  `.uasset`), and the `.uexp` ends in the package magic trailer `c1 83 2a 9e` (last 4 bytes).
- **UNVERSIONED.** UE3 / UE4 / Licensee version fields all read `0` → we substitute `522`
  (`VER_UE4_CORRECT_LICENSEE_FLAG`); `LegacyFileVersion = -7`; `CustomVersionContainer` count = 0. This is why
  generic parsers reject the file outright.
- `PKG_FilterEditorOnly` (`0x80000000`) **is set** → `LocalizationId` is stripped from the header.
- **Name-table entry:** `[i32 len incl. trailing null][len bytes chars][u32 hash]`, stride = `len + 8`.
  **UTF-16 names:** `len < 0` means `|len|` UTF-16 code units (2 bytes each) incl. the trailing null — UE4
  writes non-ASCII names this way (verified 2026-12-09: `BP_MainMenu_Functions` closes its table with 5 such
  entries decoding to ´ ß ä ö ü, and the walk lands exactly on `import_offset`). **FName refs** are
  `[i32 nameIndex][i32 number]` (8 bytes).
- **`FObjectImport` = 28 bytes, confirmed across every file:** `ClassPackage(FName)` + `ClassName(FName)` +
  `OuterIndex(i32)` + `ObjectName(FName)`.
- **`FObjectExport` — 36-byte prefix confirmed for single-export assets:** `ClassIndex` + `SuperIndex` +
  `TemplateIndex` + `OuterIndex` + `ObjectName(FName)` + `save(i32)` + `SerialSize(i32)` + `SerialOffset(i32)`.
  `save` is **not** constant (11 in DataTables/SoundCue, 8 in StaticMesh — likely object-flags / version-related).
  **Stride — solved 2026-12-09 (commit `8e25e9d`):** multi-export entries are **104 bytes** each (the 36-byte
  prefix above + 68 trailing bytes, mostly zero — dependency/editor-only fields, skipped). Derived empirically
  with `scripts/solve_export_stride.py` (brute-force over [36,256), scored by valid package indices + disjoint
  serial tiling; the 3033-export `SIGIS_InventoryWidget` was the decisive file). All **8,232** multi-export
  packages now parse their export map cleanly (`--scan` verifies, 0 failures). The 68 trailing bytes are
  undecoded but skipped safely.
- **`FPropertyTag` (UE4.26, confirmed):** `Name(FName)` → `Type(FName)` → `Size(i32)` → `ArrayIndex(i32)` →
  type-specific `TagData` → `HasPropertyGuid(flag byte)` → optional `PropertyGuid(16)`. TagData varies:
  Struct→StructName+Guid; Byte/Enum→EnumName; Array/Set→InnerType; Map→InnerType+ValueType.
- **`FText` (confirmed from 3 byte-level samples):** `[i32 flags=0][i32 0x100][u16 0][FString key][FString
  source]` — the `source` FString is the display string. The `u16` pad between the two i32s and the key was a
  real bug (fixed; see 18.3).
- **`UDataTable` export-data layout (confirmed against `references/ue4view/UDataTable.cs` + byte-level):**
  `RowStruct` (FPropertyTag, ObjectProperty, Size=4) → `RowClass` (i32) → separator FName `"None"` → unknown
  i32=0 → `RowCount` (i32) → `RowCount` × { rowName(FName) + tagged-property chain ending in a `"None"` tag }.
  **Rows are tagged** — no `usmap` mapping needed; every row self-describes.

### 18.2 The robustness trick — resync-to-`Size`

After reading any property tag, its value payload is exactly `Size` bytes, so the reader **seeks the cursor to
`value_start + Size`** after each value — skipped when `Size == 0`, because then there is no payload to skip.
That guarantees alignment even for types we don't fully decode, so an unknown/complex property degrades to
`null` instead of corrupting the rest of the row. This is what lets the parser run cleanly over real assets
with exotic schemas. One corollary of the UE4.26 tag format: **BoolProperty has no value payload at all** —
the bool value is a `BoolVal` byte stored *inside* the tag, just before the has-property-guid byte
(`references/ue4view/FPropertyTag.cs`).

### 18.3 Status — working end-to-end on real DataTables (re-verified 2026-12-09)

`ue4parse <file.uasset> --datatable` emits compact JSON on stdout (diagnostics on stderr). Validated on two real
Marauders assets:
- `Data/Loot/BasicLootTable.uasset` — 3 rows (`LootList` row struct), consistent 45-byte rows, each
  `{"WEIGHTING":10}`.
- `Blueprints/Missions/DT_ContractMissions.uasset` — **134 rows, 19-property schema** (Text / Int / Enum / Name /
  Array / SoftObject / Str properties). After fixing the FText `u16`-pad bug, **134/134 rows** decode their
  ContractTitle / ContractBody / InMatchSummary. Build clean, **4 unit tests pass** (dependency-free JSON
  writer: scalars, escaping, object-order, non-finite floats).

**Batch mode — `ue4parse --batch <in_dir> <out_dir>` (2026-12-09).** Scans a directory tree, identifies
DataTables as single-export packages whose export's class resolves to the `DataTable` UClass import, extracts
each to `<out_dir>` mirroring the relative path, and writes a `manifest.json` (table / row_struct / row_count /
source / json). Full run over `pak-test/unpacked/`, re-verified after the BoolProperty fix (2026-12-09):
**scanned 27,063 `.uasset` → 165 DataTables → 165 extracted, 0 failed**; 8,232 multi-export skipped (the
stride limitation above — none are DataTables). The 10 tables that previously failed with `FName index out of
range` were a BoolProperty desync: UE4.26 stores a bool's value as a `BoolVal` byte *inside* the property tag
(UE4View's FPropertyTag), and the parser was consuming that byte as the has-guid flag — so a `true` bool
(0x01) triggered a bogus 16-byte "guid" skip that swallowed the next tag. Fixed by reading BoolVal in the tag
reader (`TagData::Bool`, commit `398b139`); DT_PlayerAppearance now decodes 97 rows with genuine true/false
values. Output lives at `<workspace>/datatables/` mirroring the pak tree (game data under
`RaidGame/Content/…`). Confirmed valuable tables: **AIGoals** (55 AI-behavior goals — `G_CoverAndFire`,
`G_PurposefulMovement`, `G_Rush`, …), **DT_AiNames** (313 rows), **AIActionsTable** (17), plus the loot/weapon
tables. Complex-typed fields were the last `null` holdouts: `SoftObjectProperty` → asset path and enum/scalar
array elements now decode (commit `7d01d29`, §18.4 item 1); struct arrays still need the row-struct schema.

**Multi-export layout solved + `--scan` (commit `8e25e9d`, 2026-12-09).** The export map now parses for **all
8,232 multi-export packages**: stride **104 bytes** per entry (36-byte verified prefix + 68 trailing bytes,
mostly zero — dependency/editor-only fields, skipped), derived empirically with
`scripts/solve_export_stride.py` (the 3033-export `SIGIS_InventoryWidget` was the decisive file). `--scan` walks
the tree and verifies every multi-export package: **27,063 scanned, 0 summary failures, export parse OK=8232
FAIL=0**. Also fixed UE4 **UTF-16 name-table entries** (negative length = `|len|` code-units incl. NUL) — the
last 3 holdouts were BP widget BPs with single non-ASCII names (´ ß ä ö ü). None of the 8,232 are DataTables
(all single-export), so `--batch` is unchanged at 165/165. What's parsed but not yet *read*: these packages'
export **payloads** (tagged property bags in `.uexp`) — the next slice toward "as much of the pak readable as
possible".

**Payload recon (2026-12-09, post-`8e25e9d`) — `serial_offset` is NOT a payload pointer here.** These
multi-export assets are **BlueprintGeneratedClass + CDO (`Default__…`) pairs** (e.g. `PgosTextDecorator_BP` =
80 B class + 8 B CDO; 80+8 = the payload before the trailer; the 8 B CDO is just an `FName("None")` terminator
= an empty property bag). Two findings that shape extraction: (1) `FObjectExport.serial_offset` reads 0 /
overlapping for every export — the 3033-export widget scores **`disjoint=False`** in `solve_export_stride.py`
while `serial_size` is exact (sizes tile the `.uexp` payload, **`coverage=1.000`**). Working hypothesis: payloads
are stored **sequentially in export order** (cumulative sizes) — to verify. (2) The payload format is UE object
serialization (UClass + CDO tagged-property bags), not the clean DataTable row-bag — it needs its own decoder.
The stride-104 commit is unaffected (that's the export-*map* layout; indices + sizes all validate).

**Payload extraction built (2026-12-09, commit `8cbdbc3`) — sequential layout verified, coverage measured.** The
working hypothesis above is confirmed: slicing `.uexp` payloads by **cumulative `serial_size` in export order**
tiles every package exactly — `--payload-scan` reports **`size_mismatch=0` across all 27,063 packages** (the
unreliable `serial_offset` field is bypassed entirely). New tooling: `--payloads <file>` dumps each export's
payload as a tagged property bag to JSON; `--payload-scan <dir>` measures coverage tree-wide. The DataTable row
loop was generalized into `parse_property_bag` (works for any UObject payload, with a `saw_terminator` flag for
coverage accounting). Full-tree numbers: **120,713 exports** — 1,664 complete property bags (15,026 properties),
**118,881 partial** = `[property prefix]["None" terminator][binary bulk]` (383,617 prefix properties; **0
pure-binary, 0 desync**), 165 DataTable row bags, 3 errors (`CtrlRig` anim blueprints). The 15.4 GB of unread
trailing is **mesh/collision/level bulk data** (e.g. `Terraformer_Exterior.uexp` = 361 MB: `BodySetup.AggGeom`
240 KB + `StaticMesh.LightMapResolution`/`LightmapUVDensity` decode as real values, then ~360 MB vertex bulk) —
client rendering data a dedicated server doesn't need. Readable-data picture: structurally 100% sliceable, and
the property/object data that matters for the server (CDOs, tables, protocol schemas, mesh metadata) is exactly
what the bag decoder reaches.

**Recursive struct decoding (2026-12-09, commit `79d6b45`) — the chat/guild network protocol is now readable.** A
struct's serialized value is itself a tagged property bag (fields terminated by `"None"`), self-describing against
the *local* name table — no cross-package schema needed. `read_struct_value` parses the value sub-slice recursively
into a nested JSON object (fallback to `Null` on any failure; the caller's resync keeps the outer bag aligned, so
it's regression-safe). Verified on `Chat_Uobject` (SIGISPlugin chat widget): the **full chat/guild protocol schema**
decodes — `ClientChatMsgInfo` (6 fields), `PlayerInfo` (10: `player_id`/`display_name`/`gender`/`avatar_uri`/
`account_provider`/`account_platform`/`account_id`/`account_open_id`/`os`/`custom_info`), `ClientChatMsgContent`,
`ClientGroupMsgInfo` (7), `ClientGroupMsgEventContent` (10), `ClientGroupMember` (8), `ClientPlayerPresence`, and
every group event type — **35 struct instances, all `complete=true`**. This is exactly the message/guild data a
dedicated server needs to speak the chat protocol. Full-tree `--payload-scan` unchanged (no panics, coverage
identical). Note: enum values now resolve to member names (commit `0252fac` — item 2); DataTable *struct arrays*
remain blocked — their elements are raw fixed-layout, not tagged bags (item 1).

**CtrlRig "3 errors" triaged (2026-12-09) — client-only RigVM bytecode, not a readability gap.** Re-verified the
standing error note with a fresh tree-wide `--payload-scan` (scope `RaidGame/Content/`, now `.umap`-aware: **25,215
packages, 844,917 exports**): `file_errors=0`, `size_mismatch=0`, **`export decode errors=3`** — all three the `VM`
export (`/Script/CoreUObject/RigVM`) of `RaiderChar01_CtrlRig` / `_HitReacts` / `_Recoil_CtrlRig`, each `FName index
out of range at 0x8`. A hexdump of the failing slice shows **compiled ControlRig VM bytecode** (raw instruction
operands, not `[len][chars][hash]` FName tags) — the documented "binary payload fails on the first tag" case in
`parse_property_bag`, client-side anim runtime a dedicated server never executes. Each package's `Default__*` CDO
(`WeaponControlRigSettings` recoil/ADS/sway tuning) decodes as a **complete** property bag, so no server-usable data
is lost — the three errors are expected client-only binary and the claim stands. Operational note: `--payloads`
degrades gracefully (records a `decode_error` entry and still exits 0), so its exit code is **not** a cleanliness
signal — `--payload-scan` is the honest measurement.

### 18.3b — Level packages (`.umap`) + actor transforms (2026-12-09, commits `84582f8`, `8c9c32e`, `c9fe972`)

**Raw simple-struct decoding (commit `84582f8`).** UE's built-in "simple" USTRUCTs serialize as **raw fixed-layout
bytes, not tagged property bags** — `Vector`/`Rotator` = 3×f32, `Plane`/`LinearColor`/`Quat` = 4×f32, `IntPoint` =
2×i32, `IntVector` = 3×i32, `Guid` = 4×u32. Routing these through the bag parser fails (float bits read as giant
FName indices → `Null`). `read_simple_struct()` decodes them as named raw fields (falling through to bag parsing on
unknown struct/size mismatch), unlocking **every actor/component transform** in the levels.

**Level data model.** Actor exports do **not** carry transforms — they carry component refs (`RootComponent`,
`CapsuleComponent`, `WorldMesh`, …). An actor's world transform lives on its **RootComponent** (a separate export):
`RelativeLocation`/`RelativeRotation`/`RelativeScale3D`. To get a placed actor's position, follow the RootComponent
ref to the component export and read its transform.

**`.umap` support (commit `8c9c32e`).** `collect_packages` now gathers `.uasset` **and** `.umap`, so every tree-walk
mode (`--scan`/`--payload-scan`/`--batch`) sees levels. `.umap` parses with **zero code changes** (same summary
format; the dumper derives the `.uexp` from the path).

**Maps sweep.** `RaidGame/Content/Maps` = **75 packages** (37 `.umap` levels + 38 `_BuiltData`/`LayerInfo` `.uasset`),
**751,788 exports**, **1.53 GB** payload, **0 parse errors**, stride-104 export parse **OK=55 FAIL=0**. Volume is
dominated by a `Maps/Raids/` subdirectory of large gameplay raid maps (50K–69K exports each): `Planet_Killer_01`
(68,877 exports / 64 MB), `Asteriod_Mine_Large_01` (65,784), `Navy_Outpost_01` (59,865), `Mini_Mine_01` (57,845),
`Rebel_Base_01` (54,923), `Colony_Cruiser_01` (50,532), plus `MoonBase_01`, `Penal_Colony_01`, `Spaceport_01`,
`fortress_01`, `MerchantShip_01`, `Asteriod_Mine_01`, and `Ships/*` interiors. (The 3 `.uasset` under
`Engine/Content/Maps/Templates/Thumbnails/` are editor template thumbnails, not gameplay maps.)

**Raid-map analysis — `Planet_Killer_01.umap` (68,877 exports).** Transform decode generalizes: `RelativeLocation`
=33,821, `RelativeRotation` =29,232, `RelativeScale3D` =22,263 all decode as `{X,Y,Z}` floats; property-byte
coverage **76.8%** (consumed 49.2M / 64.2M). **92% is client-only geometry** (`StaticMeshComponent` 32,040 +
`StaticMeshActor` 31,411 = 63,451; keyword `Mesh`=63,760). **But the server-relevant actors are present and
readable**: spawners (`UA_Mine_Spawner_C` 33, `Common_SingleSpawner_C` 14), loot containers (`SIGIS_Container_*` —
127 matching exports), doors (`Door_BlowTorch_C` with `RaidLockVolume_*`/`SM_Vault_Latch_*`/`Timeline_*` refs),
`AINodeStart_C` (19), `00_UA_Exploder_Base_C` (14), `WorldSettings` (`GlobalGravityZ=-1400`, `DefaultGameMode`=
import ref), `NavigationSystemModuleConfig`. **Caveat:** the 491 "Nav" keyword hits are mostly **false positives**
— the *Navy* theme (`SM_Navy_Ammo_Rack`, `SM_Navy_Bridge`), not navigation; the only real nav config is
`NavigationSystemModuleConfig_1`.

**Level-vs-blueprint split (the key structural finding).** Level `.umap` instances are **thin** — placement +
transforms + component refs, **not** gameplay tables. Gameplay logic/defaults live in the **blueprint `.uasset`
CDOs** (`Default__*` exports): e.g. `Common_SingleSpawner.uasset`'s CDO carries `TimeBetweenSpawnShifting=1`,
`DistanceTOCheckForPlayers=1000`, `DisablePhysicsOnPickups=true`, `LootTable=<import ref>`. The data chain is
**level instance (position) → blueprint CDO (class defaults + table refs) → imported table package (the actual
data, e.g. LootTable)**. Blueprint spawners live under `Content/Blueprints/Useables/` (the `*_SingleSpawner*`
family — 19 packages: Food/Metal/Medic/Ammo/GoldRing/NuclearMaterial/StarterShip/Rare/Common/…).

**Loot-spawn chain validated end-to-end (2026-12-09).** The abstract chain concretizes on `Common_SingleSpawner`:
its CDO's `LootTable=-11` (a raw `FPackageIndex`) resolves via `--maps` to import 10 = `DataTable CommonLootTable`,
whose outer package = **`/Game/Data/Loot/CommonLootTable`** — present on disk, and `--datatable` extracts **41 rows**
(`row_struct=LootList`). `UE4PARSE_TRACE/HEX` confirm `LootList` is exactly `{WEIGHTING: IntProperty}` per row
(45 B = row-name FName 8 + tag 25 + value 4 + `"None"` terminator 8) and the **row name is the item id**
(`SyntheticScrap`, `GoldCoin`, `null`=125 "nothing" entry) — no hidden fields; the loot spec is a complete weighted
item→weight list. The pak holds **45 loot tables** (`Data/Loot/*`) and **47 `*Spawner*` packages** (item
`*_SingleSpawner` blueprints, boss/AI spawners, `AiLoadoutTables/`), all following this same CDO→import→table
pattern — so a dedicated server can authoritatively resolve "which spawner drops what, at which weight" entirely
from readable assets.

**`Data/` tree surveyed end-to-end (2026-12-09).** A `--batch` sweep of `Content/Data/` (59 assets) extracted
**56 DataTables, 0 failed**; the 3 leftovers are not tables. Composition by `row_struct`: **52 loot tables**
(all `LootList` — 45 under `Loot/`, 7 under `Loot/AILoot/`; biggest `WeaponCommonLootTable`=105 rows,
`StashLootTable`=102, `WeaponRareLootTable`=68, `UnCommonLootTable`=54); **`DT_PlayerAppearance`** →
`UnlockCosmeticData` (**97 rows** — the authoritative cosmetic-unlock/cost table: `ItemName`, `Cosmetic`,
`CosmeticIcon`, `CosmeticSlot`+`CosmeticCatogry` (enums decode), `UnlockRequirementStatName`+`Amount`,
`UnlockCostAmount`, `PrestigeUnlock`/`PrestigeRow`, `ChapterUnlock`); **`ShipData`** → `ShipDataRow` (5 rows,
`{ItemName,ItemIcon,ItemCost,ItemBP}` — ship size → `ShipStaticUseable*_C` + cost tier); **`FrigData`** →
`FrigateDataRow` (30 rows, `{ItemBP,CinematicActor}` — frigate class → interior blueprint; 4 rows `ItemBP=None`:
Merchant/Colony/Mini_Mine/Fortress); **`Guild/DT_GuildUnlocksInfo`** → `S_GuildUnlocks` (6 rows). The 3 non-tables:
`Guild/S_GuildUnlocks.uasset` = `UserDefinedStruct` (the row-struct *definition* the table above references, 347 B),
and `Curve_GUILD_XP_To_Level` + `Curve_GUILD_Level_To_XP` = `CurveFloat` (guild XP curves). Readability note: the
CurveFloats' `FloatCurve.Keys` arrays decode as `null` (key-point extraction not yet implemented — small gap; the
curve objects parse, `consumed=624/628`). Net: the whole curated `Data/` tree — loot, cosmetics, ships, frigates,
guild — is machine-readable from the pak; batch output (manifest + 56 row-JSONs) kept at `data_survey_out/`.

**Full-tree DataTable inventory (2026-12-09).** A `--batch` sweep of the whole `Content/` tree (25,215 packages;
7,548 multi-export skipped — the batch only extracts single-export DataTable assets) found **141 DataTables,
0 failed** — the complete readable config/balance landscape. By directory: `Data/`=56, `Blueprints/`=51,
`Sounds/`=21, `UI/`=5, `AI/`=4, `Characters/`=3, `Ships/`=1; `LootList` dominates (91 of 141). Beyond `Data/`'s
loot/cosmetics/ships/guild, the server-relevant core is: **`Blueprints/NodeSystem/`** (42 tables) — the world-spawn
backbone: `MasterAILoadouts` (AILoadOuts, 137), `MasterNodeSpawns` (NodeSpawnDataRow, 59), `MasterGroupSpawner` (3),
plus 22 `AiLoadoutTables/*_Spawner_Table*` + 17 `NodePointTables/*` (all `LootList`); **`DT_ContractMissions`**
(Contract, 134 — mission definitions); **`AI/`** — `DT_AiNames` + `DT_AiNamesFor_Keycards` (313 each), `AIGoals`
(AIPlans, 55), `AIActionsTable` (17); **`DT_PrestigeUnlockInfo`** (13), **`RaiderModeStartingItems`** (15),
**`DT_FactionShops`** (5), **`DT_ShipInfo`** (26) + `DT_RandomShipNames` (55), **`DT_EndMatchXP`** (18),
**`RealisticProjectiles/`** ballistics. Client-only bulk: `Sounds/` (21 tables, ~1,260 rows of audio cues) +
`Characters/` (anim/ControlRig). Full inventory extracted to `fulltree_dt_out/` (manifest + 141 row-JSONs).

**DataTable decoding-coverage audited (2026-12-09).** A null-field scan of all 141 extracted tables maps exactly
where decoding stops short: **114 decode 100% clean; 27 carry `null` fields — every one struct/array-typed** (the
parser's known boundary). Three tiers: **(a) server-usable, one cosmetic gap** — `MasterAILoadouts` (137) +
`RaiderModeStartingItems` (15): weapon slots (`{DataTable,RowName}` refs), `AIHardness` enum, `AICharacter` BP path,
`MaxHealth`, `RespawnTime`, `AIActionsRowname`, `TeamNumber`, `StatIDForCharacter` all decode; only the `Loot` array
is `null` in *every* row (even the sole `bRandomLoot=true`/`RandomLootAmount=3` row) — a runtime-populated or unused
optional field, not blocking. **(b) row-names-only** — `AIGoals` (55), `DT_FactionShops` (5), `AIActionsTable` (17):
their *sole* content field (`GoalFinishingConditions` / `FactionChangePerLevel` / `actions`) is a `null` struct array
— the same shape as the documented native-C++-USTRUCT limitation (`Contract.RequiredFactionLevels`), so only row
names survive. **(c) client-only** — `VoiceSets` (`VoiceLines`, ×14), `DT_ShipInfo` (`AttachmentCameraOffsets`),
`DT_LevelAreaUI_Info` (`Difficulty`), `MainHitEffects` (`HitInfos`), one `DT_GuildUnlocksInfo` row (`Unlock_Desc`)
— `null` but not server-relevant. Net: AI-equipment, starting-gear, mission, loot, ship, and progression tables are
all readable; the GOAP goal/action *condition* arrays + faction-shop-per-level curve are the notable server-side gaps.

**New tooling (commit `c9fe972`).** `scripts/analyze_payloads.py` (class histogram + transform coverage +
server/client keyword hits + transform examples) and `scripts/extract_actors.py` (extract exports by class/name
substring, print tagged properties) — both reusable across any `--payloads` dump.

### 18.4 Known v1 limitations (honest scope)

1. **Complex types — mostly filled 2026-12-09** (commit `7d01d29`): `SoftObjectProperty` decodes to its asset-path
   string (FName + trailing i32 — `ContractImage` → `/SIGISPlugin/Textures/Icon_Junk_01.Icon_Junk_01`, unset →
   `"None"`), and enum/scalar arrays decode element-wise; Marauders' enums are **8 bytes wide** (confirmed on
   single `EnumProperty`s), so ~~`RewardsType` emits `[240, 238, 239]`~~ enum *array elements* now resolve to
   member names too (commit `0252fac` — item 2). **Struct values now decode recursively**
   (commit `79d6b45` — §18.3): a struct value is a self-describing tagged bag, so `ClientChatMsgInfo` & co. emit
   nested objects with no cross-package schema. **Still `null`** (resync keeps alignment): DataTable *struct
   arrays* (`RequiredFactionLevels`, `FactionLevelRewards` — byte analysis 2026-12-09 via
   `scripts/analyze_struct_array.py` showed the elements are **raw fixed-layout** with mixed field sizes: bool
   members cause 1-byte misalignment and odd 131-byte totals, no terminator — **not** the self-describing tagged
   bags an earlier draft assumed. The blocker is now precise: these are **native C++ USTRUCTs** — the import map
   proves `Contract` is imported as `/Script/CoreUObject::ScriptStruct` (outer=`/Script/SIGISPlugin`, a *module*
   package, not `/Game/`), so their field schema is runtime reflection metadata in the compiled game module,
   **not in any cooked package**; pak-only decoding would take binary RE of the SIGISPlugin module. The struct
   names `FactionLevel`/`FactionLevelRequirementRange`/`FactionName` are in the name table and the faction values
   inside resolve (132=`EFactionType::K`), but the field layout does not — and `RequiredFactionLevels`'s faction
   byte just duplicates the already-decoded `FactionFor`. Also still `null`: `MapProperty` (contents unobserved — `read_property_value` has no Set/Map arm, so the value is skipped as null; tree-wide audit 2026-12-09: 165 pkgs use MapProperty, 5,246 use SetProperty). An earlier draft of this item mislabeled `RewardsType` as a struct array; it is an
   enum array (and its elements now resolve).
2. ~~**Enum values emit raw integers** (e.g. `127`, `132`), not member names — resolving needs the enum's own
   definition read from imports/exports.~~ **Resolved 2026-12-09** (commit `0252fac`): Marauders serializes enum
   values as **name-table indices** pointing at `"EnumType::Member"` entries — no cross-package enum definition
   needed. `resolve_enum_name()` checks the referenced name against the property's enum-type prefix (single
   enums) or `"::"` containment (array elements), emitting the member string on a match and the raw int
   otherwise. Verified: `ContractType=127`→`EContractType::Guard`, `FactionFor=132`→`EFactionType::K`; 16 tables
   with resolved members, zero raw-int enum fields remaining tree-wide.
3. ~~**Multi-export assets** still fail the 36-byte stride~~ **Resolved 2026-12-09** (commit `8e25e9d`): stride
   **104** verified on 8,232/8,232 packages; export *maps* parse everywhere. ~~Remaining: the multi-export
   *payloads* aren't extracted to JSON yet~~ **Payloads now extract** (commit `8cbdbc3`, `--payloads` /
   `--payload-scan`): CDOs + mesh/BodySetup property prefixes decode as tagged bags. ~~Still open: struct *values*
   need cross-package UStruct schemas~~ **Struct values decode recursively** (commit `79d6b45`). ~~Still open: the
   UClass export's trailing records (the `FName("None")` + class-data pattern) aren't decoded~~ **Characterized
   2026-12-09**: the generated-class export's payload is an *empty* property bag (`FName("None")` terminator at
   offset 0, `consumed=8`) followed by a small class record (274 B on `Chat_Uobject_C`) declaring the class's
   property schema — the same `StructProperty`-typed fields the CDO carries as values (`ChatMsg`/`ChatMsg_Guild`,
   `indexInList`/`isGuildMsg` nested). Redundant with the fully-decoded CDO, so no dedicated decoder earns its
   keep. The 68 trailing bytes per export-map entry remain skipped safely.

*(Resolved 2026-12-09, formerly item 4: 10 of 165 DataTables failed batch extraction with `FName index out of
range` — DT_PlayerAppearance, MasterAILoadouts, MasterNodeSpawns, RP_MaterialProperties,
Player_HealingAnims_DT, DT_GuideInfo, 3× SIGIS_Example*, DT_ShopKeeperUI_info, DT_MatchTypesInfo. Root cause
was the BoolProperty `BoolVal`-in-tag desync; fixed in commit `398b139` (see §18.3) — all 165 extract.)*

### 18.5 Where this feeds

The JSON is nakama-lite's seed data (§14 storage collections) and the AI brain's cover/tuning tables. Once a batch
of DataTables converts cleanly, nakama-lite's first data load is mechanical. **Parked:** the `nakama-lite`
scaffold itself (pending explicit green light).

### 18.6 Config/ INI — the game's own declared rules & server config (2026-12-09, commit `4bf175f`)

The unpacked game ships plaintext INI loose files (not cooked payloads). Fully read and dumped by
`ue4parse/scripts/ini_config.py` → `ini_out/` — **full tree: 39 INIs, 477 sections, 5,063 entries** (line numbers +
`+`/`-`/`!` array ops preserved; bare lines without `=`, e.g. `FilterPlugin.ini` globs, kept as raw `key=None`
entries). The **6 game INIs** (`RaidGame/Config/`, the source of every finding below) are the server-relevant core;
the other 33 are stock engine config (27, `Engine/Config` + `Engine/Plugins/*/Config`) and plugin packaging (6:
5×`FilterPlugin.ini` DLL globs + `DefaultPgosOverlay.ini` UI CoreRedirects — no server value). This is the game's
own declared config — no guessing. Server-relevant findings:

**Match rules** (`[/Script/RaidGame.RaidGameMode]`): WarmupTime=15 s, **RoundTime=1500 s (25 min)**,
TimeBetweenMatches=15 s, **KillScore=2, DeathScore=-1**, DamageSelfScale=0.3, MaxBots=1.
**Session caps** (`[/Script/Engine.GameSession]`): **MaxPlayers=51, MaxSpectators=40**, push-to-talk required.
**Server mode & map** (`[/Script/EngineSettings.GameMapsSettings]`): `GlobalDefaultServerGameMode` =
`/Game/Blueprints/Game/SpaceGameMode.SpaceGameMode_C` — the BP a headless server instantiates;
`ServerDefaultMap` = `/Game/Maps/Space_Raider_02`; GameInstanceClass = `SIGIS_ExampleGameInstance_C` (the SIGIS
plugin's example game instance IS the shipped one); GameDefaultMap = MainMenu. The cook list also contains two
server-only maps: **`ServerInital`** and **`EmptyServerLoad`**.
**Map list** (`MapsToCook`, 37 entries): MainMenu; Space_Alpha/Beta/Charlie/Delta; Space_Solo_01/02;
Space_Raider_01/02; 12 raid maps (Asteriod_Mine_01 + _Large_01, Colony_Cruiser_01, MerchantShip_01, MoonBase_01,
Navy_Outpost_01, Penal_Colony_01, Spaceport_01, Mini_Mine_01, Fortress_01, Rebel_Base_01); 10 ship interiors
(Starter/Light-dock/Fast/Merchant/Scout×2/Capital×2/Strike×2); Main/ShipBlockOut; 2 test arenas
(Arena_Deathmatch + _PlanetKiller); Guilds/Guild_Base_Alpha_01.
**Networking** (DefaultEngine.ini): IpNetDriver with `ReplicationDriverClassName=/Script/RaidGame.RaidReplicationGraph`;
**60 Hz everywhere** (NetServerMaxTickRate / LanServerMaxTickRate / MaxNetTickRate / NetClientTicksPerSecond);
MaxClientRate = MaxInternetClientRate = 200 000 B/s; InitialConnectTimeout=160 s, ConnectionTimeout=80 s;
`DefaultPlatformService=`**Null**; Steam subsystem **disabled** (`bUseSteamNetworking=false`, AppId 1789480);
EOSCore enabled. Custom CVars: **`net.MagicHeader=1110`** (a custom packet magic header), MaxRPCPerNetUpdate=10,
MaxNetStringSize=64 MiB, MaxChannelSize=655350, UseRecvMulti=1 (capacity 8192), IpNetDriverUseReceiveThread=1,
IpConnectionUseSendTasks=1, PartialBunchReliableThreshold=4, MaxConstructedPartialBunchSizeBytes=131072,
DoPacketOrderCorrection=1, DelayUnmappedRPCs=1. `[/Script/Engine.NetworkSettings]`:
p.EnableMultiplayerWorldOriginRebasing=True, **n.VerifyPeer=False**. Movement deltas (GameNetworkManager):
0.05 s moving / 0.066 s throttled / 0.0833 s stationary; throttling above 24 players or NetSpeed 10000;
movement-time-discrepancy detection & resolution **off**.
**EOS dev credentials** (`[/Script/OnlineSubsystemEOSCore.EOSCoreSettings]`, DefaultEngine.ini:86): a full
dev-sandbox set shipped in plaintext — ProductId / SandboxId / DeploymentId / ClientId all present; **ClientSecret
present (value masked here — it lives at that file line; the local `ini_out/` JSON keeps it verbatim)**;
EncryptionKey is a placeholder of 64 `'1'`s; bEnableRTC=False.
**Dedicated-server hints**: `bLoadWidgetsOnDedicatedServer=True` (UMG loads even headless);
DemoNetDriver + `DemoSpectatorClass=/Script/Raidgame.RaidDemoSpectator` (replay/spectator path); custom
`/Script/RaidGame.RaidEngine` GameEngine subclass, `RaidGame.RaidLocalPlayer`,
`SIGISPlugin.SIGISGameViewportClient`; class redirects RaidGameInfo→RaidGameMode, RaidCamera→RaidPlayerCameraManager;
K2 field redirect **Pawn.Health→RaidCharacter.Health** (confirms the health property path).
**Gameplay surface** (collision channels): custom trace channels **Weapon** (ECC_GameTraceChannel1), Projectile,
Pickup, WeaponObstruction, SoundBlock, Mantle; AI `DefaultSightCollisionChannel` = the Weapon channel; nav agent
radius 35 / height 144; Recast CellSize=19, max slope 44°, step 35; **15 physical surfaces** (Concrete, Dirt,
Water, Metal, Wood, Grass, Glass, Flesh, Plastic, Fabric, Mud, Gravel, MetalThin, Pipe, MetalCreaky); physics
MaxPhysicsDeltaTime=0.0333 (30 Hz), error-correction PingExtrapolation=0.1 / PingLimit=100 /
MaxLinearHardSnapDistance=400 / PositionLerp=0 / AngleLerp=0.4; bEnableEnhancedDeterminism=False.
**Gameplay tags** (DefaultGameplayTags.ini, 5 total): Ability.BlocksInteraction / BlocksLooking / BlocksMovement,
Event.Pilot.ManTurret, Event.Pilot.PossesShip; FastReplication=True.
**Item/inventory** (`[/Script/SIGISPlugin.SIGISGameSettings]`): ItemDataTable =
`/SIGISPlugin/ExampleBlueprints/SIGIS_ExampleItemData` — ties this config to the 433-row catalog already dumped;
InventoryGridSlotSize=60.
**`.uproject`**: modules RaidGame (Runtime) + RaidGameLoadingScreen (ClientOnly); **42 plugins enabled**, notably
**Nakama** (config-level confirmation of the live backend), **NetworkPrediction + NetworkPredictionExtras** (UE's
client-prediction framework is on — relevant to replication RE), **ReplicationGraph**, EOSCore, GameplayAbilities,
SIGISPlugin, OnlineFramework, ApexDestruction, VivoxCore, WebBrowserWidget; `EngineAssociation` = custom-build
GUID `{0B00F548-4C38-EA5A-C599-17A006103D67}` (not a stock launcher 4.26 entry); TargetPlatforms =
WindowsNoEditor + WinGDK.
**Input** (DefaultInput.ini): debug exec bindings (L=ToggleInfiniteAmmo, T=ToggleMatchTimer, Ctrl+T=ForceMatchStart)
and the full action surface (Fire/Reload/Jump/Lean/Melee/QuickLoot/QuickDiscard/Salvage/TacticalWalk/PodFire,
Voice01–08) — client-only, but it enumerates the actions the server must tolerate.
**Not present:** `Binaries/pgos_res/pgos_config.ini` (referenced in §1/§12) is **not** in the unpacked tree — the
unpacked root is only `AssetRegistry.bin` + `Config/` + `Content/` + `Plugins/` + `RaidGame.uproject`. PGOS config
lives in the live install only.

### 18.7 Localization — `.locres` (FTextLocalizationResource), all 65 files / 6 domains (2026-12-09, commits `b8ed342`, `445249f`)

The unpacked tree carries **65 `.locres` files (7.8 MB)** across **6 localization domains**. The UE 4.26 binary
format is fully reverse-engineered and implemented by **`ue4parse/scripts/locres_dump.py`** (commits `b8ed342`,
`445249f`), and **all 65 files now parse and validate (65/65)**. The earlier "engine format variant, not cracked"
diagnosis was wrong: it was an over-strict key validator (rejecting `\n`-bearing keys) plus a genuinely different
*second* layout for the online plugins — not an uncracked format.

**Format (verified).** `[50-byte header]` — first 16 bytes a constant magic
`0e147475674a03fc4a15909dc3377f1b`, the rest varies per file and is not needed for parsing → `[key table]` →
`[value table]`. Key records are `[u32 keylen][key bytes incl NUL]` + a trailer: a **12-byte** `[hashA][value_idx]
[hashB]` trailer marks a *translatable* key (`value_idx` indexes the value table); an **8-byte** `[x][hash]`
trailer marks a *namespace/UI header* (no value linkage — verified they introduce no value not already used). Keys
are either 32-char uppercase-hex GUIDs (hashes of source strings) or bare readable identifiers (`CANCEL`,
`EscapePod`, `hud_*`). Value records are `[i32 len][string][u32 flag]`: `len>0` = ANSI (`len` bytes *including*
NUL), `len<0` = UTF-16LE (`2·|len|` bytes including NUL); `flag` is a value-type tag (1 = plain literal,
overwhelmingly dominant). The key/value boundary is found by walking keys until lookahead fails; the FINAL key
record's trailer size is resolved by whichever candidate makes the value walk land exactly on EOF (this fixed a
final-record dropout that had 9 of 13 Game cultures failing). Validation = EOF reached + all `value_idx` in range
+ translatable keys cover the whole value table.

**Results — all 65 files parse and validate (65/65):**

| Domain | Cultures | Valid | Layout | Content |
|---|---|---|---|---|
| **Game** (`RaidGame/Content/Localization/Game/`) | 13 | **13/13** | walk | item / mission / UI / combat text |
| **PgosOverlay** (`RaidGame/Plugins/PgosOverlay/…`) | 13 | **13/13** | walk | lobby / party / channel / connection strings |
| OnlineFramework (`Engine/Plugins/Online/…`) | 11 | **11/11** | count-prefixed | online-framework UI strings |
| OnlineSubsystem (`Engine/Plugins/Online/…`) | 11 | **11/11** | count-prefixed | online-error / presence strings |
| OnlineSubsystemUtils (`Engine/Plugins/Online/…`) | 11 | **11/11** | count-prefixed | online-subsystem utils strings |
| Engine (`Engine/Content/Localization/Engine/`) | 6 | **6/6** | walk | engine / editor strings |

**Game** (the main localization, `locres_out/`): each culture carries **~2,900–3,200 key records** (2,877–3,164
translatable + 26–27 namespace headers; mostly GUID keys + ~41 bare) resolving to **~2,100–2,460 values**. EN is
the richest (3,191 keys / 3,164 translatable / **2,463 values** = 2,445 ANSI + 18 UTF-16); CJK/Slavic run
predominantly UTF-16 (ja-JP 2,229/2,241, ko 2,155/2,157, ru-RU 2,248/2,249, zh-Hans 2,181/2,182). All 13 pass
full validation. Bare-key examples: `CANCEL`, `EscapePod`, `CantUseWhenDocked`, `PurgeSalvage`,
`MustBeDockedToUseAirlock` — the client's UI/command surface in 13 languages.

**PgosOverlay** (the PGoS networking-overlay plugin, `locres_out/pgos/`): 13 cultures, all valid; en = 346 records
(333 translatable + 13 namespace headers; 32 GUID + 314 bare) → **301 values**. This is the
**lobby/party/channel/connection** text surface — `PlayerWasKickedOut`, `SendMessage`, `Game`/`Lobby`/`Party`/
`Team`, `WaitForConnected` ("The channel is connecting. Please wait…"), `ReconnectForBrokenChannel` — directly
relevant to the nakama-lite lobby/networking RE.

**Engine + online-plugin domains (39 files) — cracked; two real findings.** The prior "format variant, not
cracked" note was a misdiagnosis, corrected in commit `445249f`:

- **Engine (6 files, walk layout).** The walk *was* the same format as Game all along — the parser's key validator
  rejected any key byte `< 32`, so it stopped at the first multi-line source string. Engine/en carries 3 such keys
  (`Provider: Subversion\nEnabledLabel`, `Provider: Git\n…`, `Provider: Plastic\n…` — source-control provider
  labels). Relaxing validation to accept `\t`/`\n`/`\r` walks Engine/en to **12,303 keys** (was 9,229) with the
  value walk landing on EOF. All 6 Engine cultures now validate; content is engine/editor strings (landscape /
  lighting / post-process terms) plus the source-control labels.
- **Online plugins (33 files, count-prefixed layout).** OnlineFramework / OnlineSubsystem / OnlineSubsystemUtils
  are a genuinely *different* layout: a shorter header, then **sections** of `[u32 keylen][name\0][u32 count]`
  followed by `count` records `[u32 keylen][key\0][u32 hash][u32 value_idx]`, then an explicit `[u32 value_count]`
  and `[i32 len][string]` values (no flag byte). E.g. OnlineSubsystem/en has sections `OnlineError` (18 records:
  `AccessDenied`→"Access denied", `CantParse`→"Cannot parse results", …) and `OnlinePresence` (6: `Away`, `Chat`,
  `DoNotDisturb`, …). All 33 validate (EOF + full `value_idx` coverage). These are online-subsystem error/presence
  strings — client/engine UI, low server value, but now fully extracted.

`parse_locres()` auto-detects: walk layout first, fall back to count-prefixed. Output is `{domain}_{culture}.json`
(the old `{culture}.json` collided across domains sharing culture dirs).

**`.locmeta` companions (6 files, fully decoded).** Each localization domain also ships a tiny `<Domain>.locmeta`
(43–59 B): a 16-byte constant magic (`4fee4ca1…507c`), a constant `00 03 00 00` header, then a NUL-terminated
culture (`en` in all 6) and `[u32 len][NUL-terminated path]` → `en/<Domain>.locres`. It's the localization
service's **default-culture pointer** — only `en` is listed even for the 13-culture Game domain — not a full
culture table (the culture→file mapping lives in the cooked packages). Trivial, but it confirms the base culture
to fall back to per domain.

**Positioning.** `.locres` is **client display localization** — the game's full text catalog (item/mission/UI names
+ PGoS networking strings) in 13 languages. With DataTables, CDO stats, level actors, AssetRegistry, Config INIs,
`.umap` extraction and the `.uplugin` plugin registry (§18.8), this **completes the pak's readable surface**: every
server-relevant readable file type in the unpacked tree is now extracted; what remains unread is only
client-rendering bulk (mesh/collision/font/ICU/Oodle). The text catalog is a reference for server-side naming/IDs
and any server-emitted messages — not a gameplay-stat source.

### 18.8 Plugin descriptors — `.uplugin` registry (2026-12-09, commits `5c3fb70`, `97cc6e0`)

The unpacked tree carries **106 `.uplugin` plugin descriptors** (plaintext JSON loose files): **20 game plugins**
(`RaidGame/Plugins/`) + **86 engine plugins** (`Engine/Plugins/`). `ue4parse/scripts/uplugin_dump.py` (commits
`5c3fb70`, `97cc6e0`) consolidates all 106 into `uplugin_out/registry.json` + a manifest with per-plugin module
types, platform whitelists, and **dependencies** — **0 errors** after teaching the tool UE's non-standard
**trailing commas** (found in `ChaosSolverPlugin`/`GeometryCollectionPlugin`). Fix `97cc6e0`: dependencies live
under the **`Plugins`** key, not `Dependencies` — the registry had been silently recording 0 deps; it now carries a
**25-plugin dep graph**. Module-type census across the set: **Runtime 106, Editor 54, UncookedOnly 12,
RuntimeNoCommandlet 10, RuntimeAndProgram 6, ClientOnly 1**.

**Every one of the 20 game plugins has a runtime-loadable module** — a dedicated server loads the game's *entire*
plugin surface (the only ClientOnly module in the tree is engine-side `OnlineFramework` → `LoginFlow`).
Server-relevant findings (module `Type`; `WhitelistPlatforms` empty = all platforms):

- **The game uses AWS GameLift** — `GameLiftFramework` v1.0.0's Runtime modules `AWSCore`/`GameLift`/
  `GameLiftServerSDK`/`Lambda`/`DynamoDB` (platforms incl. Linux) → the live backend provisions dedicated servers
  via **AWS GameLift**, distinct from the Nakama match/lobby service.
- **Backend/networking stack, Linux-server-capable**: **Nakama** v2.5.0 (Heroic Labs live backend;
  Linux/LinuxAArch64/Win64), **JWTPlugin** v1.0 (auth; same platforms), **EOSCore** v1.9.2.5
  (`OnlineSubsystemEOSCore`/`EOSCoreWeb`), GameAnalytics v4.3.14, RadarChart v3.0, SDFutureExtensions v1.0
  (Linux+Win64). **PgosSDK** v0.22.1 (`PgosSDKCpp`/`PgosSDKBp`) + **PgosOverlay** v0.4.8p2 (`PgosWeaver`/
  `PgosWeaverWebView`/`PgosWeaverPlatformMisc`) — the PGoS networking middleware, all-platforms.
- **Platform constraints**: **VivoxCore** v5.21.0 is Runtime but **Win64-only** → voice is unavailable on a Linux
  server; **Sentry** v0.1.1 excludes Linux (client crash reporting).
- **Gameplay-adjacent Runtime plugins**: **CoverGenerator** v1.1 (AI cover generation — relevant to the bot/AI
  brain), **OodleNetwork** (`OodleHandlerComponent` — network compression), **SIGISPlugin** v1
  (`SIGISPlugin`/`SIGISPluginPre` — the item/inventory system), plus ACLPlugin v2.0.6, Ping, ProfanityFilter,
  AsyncLoadingScreen, SkinnedDecalComponent, OodleData (`RuntimeAndProgram`).

**Positioning.** The `.uplugin` registry is packaging metadata — it confirms *which* subsystems a server process
loads (all game plugins are runtime) and *where* they run (platform whitelists), independently corroborating the
§18.6 Nakama/GameLift/EOS/PGoS backend stack from the `.uproject`. The build-time **`.upluginmanifest`**
(106 entries) cross-checks **106/106** against the tree descriptors with **0 orphans and 0 version/module
mismatches** — the registry is exactly the build's plugin set. With this, **every readable loose-file type in the
unpacked tree is extracted** — `.ini` + `.uproject` (§18.6), `.locres` + `.locmeta` (§18.7), `.uplugin` +
`.upluginmanifest` (here); §18.9 is the full 26-extension census. What remains unextracted is binary object data
(parsed) and client-rendering bulk / engine-i18n / Oodle dictionaries (no server gameplay data).

### 18.9 Full loose-file census — the readable surface, closed (2026-12-09)

An exhaustive per-extension census of the unpacked tree (**60,657 files, 21.7 GB, 26 extensions**) verifies
§18.1–§18.8 from the ground up: every readable loose-file type is extracted, and everything left unextracted is
binary object data (parsed) or client-rendering / engine-i18n / compression bulk.

| Class | Extensions (count) | Treatment |
|---|---|---|
| **Readable loose files — extracted (server-relevant)** | `.uplugin` (106) · `.locres` (65) · `.ini` (39) · `.locmeta` (6) · `.upluginmanifest` (1) · `.uproject` (1) | §18.6–§18.8 → `ini_out/`, `locres_out/`, `uplugin_out/` |
| **Readable but client-only — not extracted** | `.tps` (3) · `.txt` (1) | Slate font-subset XML + font license; no server value |
| **Binary object data — parsed** | `.uexp` (27,100) · `.uasset` (27,063) · `.umap` (37) · `.bin` (2) | §18.1–§18.3b parsers; `.bin` = AssetRegistry (extracted) + GlobalShaderCache (client) |
| **Game binary — architecturally significant** | `.udic` (2) | Oodle network dictionaries — note below |
| **Client-rendering bulk — no server value** | `.ubulk` (2,314) · `.png` (290) · `.ufont` (127) · `.ttf` (17) · `.cur` (13) · `.psd` (5) · `.ani` (2) | mesh / collision / texture / font / cursor data |
| **Engine i18n — no server value** | `.res` (3,438) · `.brk` (12) · `.dict` (5) · `.icu` (4) · `.nrm` (3) · `.cfu` (1) | ICU data under `Engine/Content/Internationalization/` |

**`.udic` — Oodle network compression dictionaries (game-supplied).** `RaidGame/Content/Oodle/` holds
`RaidGameInput.udic` (4.5 MB) + `RaidGameOutput.udic` (4.6 MB), both opening with the constant magic `d4 ac 1b 1b`.
From the path, the Input/Output naming, and the shipped **OodleData** / **OodleNetwork** plugins (§18.8), these are
**trained Oodle compression dictionaries for the network stream — one per direction** (client→server / server→
client). They are binary training data (not readable text), but architecturally significant: the wire protocol is
**Oodle-compressed**, so a nakama-lite that interoperates with the real client (or decodes captures) must implement
Oodle decompression with these dictionaries. Flagged for the networking-RE phase.

**Positioning.** This census is the definitive close-out of the readable-surface question. Of the 26 extensions:
**6 are server-relevant readable loose files — all extracted** (§18.6–§18.8); 2 more (`.tps`, `.txt`) are readable
but client-only; 4 are binary object data (parsed); and the remaining 14 are client-rendering bulk, engine i18n, or
binary compression dictionaries. **The pak's server-relevant readable surface is fully extracted.**

---

## 19. ORBIT + SAIN reference, and the nakama / headless-client clarifications (2026-12-21)

> The self-contained working guide for the backend branch is **`docs/BACKEND-REFERENCE.md`** on the
> **`rust-backend`** branch (commit `b03050e` — rebuilt 2026-12-21 as a clean, backend-only orphan branch; the
> mod lives on `linux-launcher`, RE research here on `reverse-engineering`). This section is the durable-record
> entry; the full ORBIT clone is at `references/orbit/` (gitignored).

### 19.1 ORBIT — the MIT-licensed precedent, read in full

**Chazut/ORBIT v3.6.0** (github.com/Chazut/ORBIT), **MIT-licensed** (c) 2026 Chazu + Phobos MIT notice — unlike
Fika's CC BY-NC-SA, code *and* patterns are reusable with attribution. An EFT/SPT 4.1.x bot mod (solo & Fika):
bots pursue objectives, loot, upgrade gear and extract; **Ghost Mode** keeps distant bots cheap for high FPS.
Built on Phobos advection-field routing (Janky, MIT, explicit permission); the looting layer was rebuilt from
scratch after a permissions mishap (Looting Bots code removed, not reused). Read in full 2026-12-21 (1,102 files,
9.3 MB); cloned at `references/orbit/`.

**Stack (mirrors §13):** (1) a client BepInEx plugin — hard deps BigBrain + Waypoints + **SAIN**, soft Fika —
registering `OrbitBrainLayer` (BigBrain custom layer, **priority 19: below SAIN Combat 20, above PatrolAssault
0**; enemy contact preempts to SAIN, ORBIT owns idle/loot/quest); (2) an **SPT server mod** (`Orbit.Server`,
runs inside SPT.Server via DI/IOnLoad) with a **Blazor/Razor web dashboard at `/orbit`** (17 pages — Ghost Mode,
zone editor 1,106 lines, personalities, factions, looting, extraction…) and `ConfigRouter` serving the active
preset at boot + raid start; (3) an **embedded Fika bridge** (resource DLL, reflection-loaded only when Fika is
present) syncing ghost gunfire, doors/switches, scope views, car extraction and final bot pose; (4) shared
config types. `OrbitManager` is the per-frame orchestrator (ECS agents/squads, utility-scored actions
GotoObjective/Loot/Extract/Guard/Surgery + squad strategies).

**What it validates:** server-side config mirror + browser dashboard + thin client (§13-4/§14); telemetry
drain-queues + diagnostic storage (§16 — `OrbitTelemetry` stable DTO surface, capped queues, Raid Review as the
consumer); and the Fika sync surface our co-op netcode needs. **What it does not do:** ORBIT's AI runs *in the
game process*, not on a separate machine — so our Rust-brain-on-server (§11/§13) goes beyond ORBIT, as beyond
Fika. Testing: 83 .NET + 47 Python harnesses, source-linked (they test production code, not copies), portable
runner needs no SPT install; 3.5.0 baseline 83/83 + 47/47.

### 19.2 SAIN — already adapted in our ai.lua

SAIN (Solarint, MIT, maintained at ArchangelWTF/SAIN) is ORBIT's hard-dep **combat** layer. `CREDITS.md`
confirms our `mods/PvEDirector/Scripts/ai.lua` **adapts SAIN's default values** — bot personalities (names +
chance, gear-power window, hold-ground/search values), gear-power scores, per-type difficulty modifiers and the
hearing-dispersion rule. No SAIN *code* is included; our bot AI is written from scratch in Lua. So the "AI
improvements using SAIN" are already shipped as value adaptations; the next step (§15.7) is moving the decision
maths off the Lua game thread into the Rust brain via PvEBridge. ORBIT reads SAIN's per-bot personality by
reflection and maps it to 5 archetypes (Timmy/Cautious/Average/Aggressive/VeryAggressive), each a full behaviour
tuning block — a clean model for our brain's personality layer.

### 19.3 Ghost Mode — the third AI placement

ORBIT's **Ghost Mode** puts distant bots to sleep (body deactivated) while still driving supported activity
(ghost movement/looting/gunfire investigation), simulated off-screen fights, and hearing-based wakes, with
min/max awake-bot limits. It is an in-process FPS lever — the same goal as Fika-Headless (§4/§12) but without a
second machine. It is a *third* AI placement alongside in-client and server-machine-brain, not a replacement
for the dedicated-server plan.

### 19.4 Nakama is open source; what the decomp holds

**Verified 2026-12-21:** the Nakama server is open source — `heroiclabs/nakama`, **Apache-2.0**, Go, ~14k stars
(active); the client SDK `nakama-cpp` is also Apache-2.0. Already §10's "the real find". The exe decomp captured
the **client-side calling surface** (incl. the 78 `AwsN_*` native C++ RPCs, slice2) — not `nakama-cpp.dll`'s
internals (the exe shows only NClient *usage*), and never the Nakama server logic (Go, AWS-side). But the engine
is open source anyway and the 78 RPCs are fully spec'd, so nothing is missing. **§13 still locks nakama-lite**
(Rust, single binary, no Docker); real-Nakama-Docker remains the §8/§10 fallback (Steam-auth caveat: the client
does not verify JWTs, so a small auth-handler patch covers a private deployment).

### 19.5 Headless client — in the plan, sequenced

§13 decision 3 includes the server-hosted raid via **headless client** + server AI — not skipped, sequenced after
backend → brain → launcher. Marauders has **no UE server build**, so the server-machine raid host is a headless
client (full game files, rendering off — Fika-style, ~25–50% FPS off-load); the official dedicated path was
**AWS GameLift** (slice2), which a self-host replaces with our own raid hosting. **Join-bounce gate CLEARED
2026-12-21** (loopback join PASSED, no kick — the bounce was the official online/anti-cheat layer, which a
self-host backend does not run). The three AI placements: in-client (single-player, works today) /
headless-client + server-brain (dedicated) / ORBIT-style in-process dormancy (FPS lever).

---

## Evidence index

- Repo cloned at `./Marauders-PvE` (commit `444756c`, 2026-12-08): `NOTES.md` §"Online backend", §"Backend
  capture", §"Co-op" (Denuvo anti-tamper vs anti-cheat details, join-bounce candidates); `backend/README.md`;
  `native/README.md`; `docs/COOP.md`; `AGENTS.md` (ground rules).
- Live probes 2026-12-08 (unauthenticated, single requests): Nakama `/v2/account` → 401 Nakama JSON; API Gateway
  `/prod/` → 403 APIGW JSON; Vivox DNS resolves; Steam news API (last post 2026-04-21); Steam player count API
  (3 players); Steam store search (no dedicated-server app).
- Fika repos via GitHub API 2026-12-08: `Fika-Plugin` (BepInEx, README), `Fika-Server-CSharp` (C#/.NET 9, fork of
  SPT.Server NCSA, LiteNetLib, Dockerfile, main branch, pushed 2026-12-05), `Fika-ServerTools` (LiteNetLib NAT
  punch/relay), `Fika-Headless`.
- **fika cloned locally 2026-12-09** at `references/fika/` (shallow): `Fika-Plugin`, `Fika-Server-CSharp`,
  `Fika-Headless`, `Fika-ServerTools`, `gitbook-wiki` — for reading/examining while we build. Reference only;
  never committed into the `nakama-lite` build repo (keeps our tree clean + avoids dragging fika's CC BY-NC-SA
  into it). `Marauders-PvE` stays at `./Marauders-PvE` (commit `444756c`).
- `project-fika/gitbook-wiki` (main), 2026-12-08: `General-information.md` ("SPT is the back-end server";
  "Client <-> Server <-> Client UDP networking model");
  `faqandguides/advanced-how-fika-establishes-raid-connections.md` (host's client plugin listens; backend
  forwards IP:Port list; joiners connect **directly to the host**, not through the backend).
- akitaonrails.com blog post 2026-12-07 ("Trying to Use Qwen 4 35B on a Reverse Engineering Project with REA"):
  REA + Qwen4-35B-A3B 48h experiment; owner-ordered task-queue methodology; Ghidra 12.1 pinning; reasoning-effort
  findings.
- `morluto/rea` README via GitHub raw, 2026-12-08: MCP agent connection, Hopper/Ghidra/IDA/Kuna providers,
  supported targets (native, JS/Electron, .NET, Android, firmware, recorded runtime/network activity), MIT.
- GitHub verification 2026-12-08 (API + raw files) for the user-pasted open-source list: `heroiclabs/nakama`
  (Apache-2.0, Go, 13,833 stars, pushed 2026-12-04); `mulgadc/spinifex` (AGPL-3.0, 450 stars, self-hosted
  AWS-compatible cloud); `floci-io/floci` (MIT, AWS local emulator + az/gcp/cli/ui); `localstack/localstack`
  (license field `NOASSERTION`); `googleforgames/agones` (Apache-2.0, K8s dedicated game servers). Verdicts in §10.
- `Cracko298/UE4-AES-Key-Extracting-Guide` via GitHub API + raw README, 2026-12-08: MIT, 488 stars, pushed
  2024-04-25; method = Steamless → AES Key Finder (static scan of the DRM-less exe) → Umodel/FModel. Verdict in
  §9 caveat 2: the static route is likely blocked by Denuvo on this game; the project's runtime extraction
  already recovered the key.
- Linux launch-fix sources, verified via GitHub API 2026-12-09 (user-linked; user assisted the fix): release
  `public-test-20261202.56` (published 2026-12-02 by `dmchaledev`; installer + ue4ss + 6× deps-female zips) —
  notes: the Linux/Steam Deck "Unable to load library steamclient64.dll" box is gone; root cause = UE4SS changes
  the process's DLL search path at startup, which Windows tolerates but Wine doesn't, so the game's own
  steamclient64.dll load failed; fix = the offline switch renames those three calls in the game folder's
  UE4SS.dll copy; "Windows is unchanged"; tested under Proton + unit-tested on Windows/WSL; credits "the Linux
  player who traced the root cause" (#161, PR #624). `UE4SS-RE/RE-UE4SS#345` — "[BUG - Release] Steam Deck
  crashes on startup" (UE4SS 3.0.0, Persona 3 Reload/UE4.27, SteamOS), opened 2024-02-06, **still open**, 13
  comments: same family of issue. Captured in §13 decision 7.
- Pak-tool evaluation — `panzi/rust-u4pak`, verified via GitHub API + raw source 2026-12-09 (user-linked): crate
  `u4pak` v1.4.0, MPL-2.0, 165★, last push **2023-02-01** (stale ~2.5 yr), not on crates.io → git install. Reads
  UE4 paks incl. **version 11 = UE 4.26–4.27 (read ✔, write ❌)**. CLI: check / info / list / mount (Linux FUSE) /
  pack / unpack. **AES-256** via `--encryption-key` (decrypt.rs uses `Aes256`; the CLI help's "16 byte" wording is
  stale — code is 256-bit), but the exact full-pak-index scheme needs testing on real paks. **Limitation:
  compression = None + Zlib only — no LZ4, no Gzip** (UE 4.26 game paks commonly use LZ4 → may not unpack
  Marauders' contents). Compare: **`trumank/repak` stays primary** (maintained v0.2.3, native Linux binary, Rust
  lib, LZ4/Zlib/Gzip + AES, read+write); rust-u4pak = handy secondary (FUSE `mount`, `check`, `info`) or clean
  reference. **Note:** neither pak tool parses `.uasset` into game-data fields — for item/cosmetic/contract tables
  you still need a uasset parser or memory-read; the repo's `tools/offline-audit/itemsizes.py` reads DataTables
  from **live process memory** (procmem/gbase), not from paks. **Test status (2026-12-09):** both tools built
  cleanly on Linux (`~/.cargo/bin/{repak,u4pak}`, cargo-from-git, `env -u LD_LIBRARY_PATH`); repak parses the real
  10.2 GB pak keyless and confirms **v11 + encrypted** (probe log: "pak is encrypted but no key was provided"),
  while u4pak's `info` fails keyless ("failed to fill whole buffer") — one more point for repak. The LZ4 worry is
  **moot**: the dev's NOTES.md documents this pak as v11, AES-encrypted index+data, **zlib**. Blocker = the **AES
  key**: not on this machine (repo rules exclude it), and the static `scripts/find_aes.py` exe scan **failed** here
  (5 candidates in the 235 MB exe; Denuvo packs the key code — matching NOTES.md's earlier "static scan: nothing
  (Denuvo)"; the method that worked was runtime `tools/profile/keysample.py`, Windows-only). NOTES.md's sole git
  author = **David McHale (`dmchaledev`**, repo owner; the dev the user helped with the Linux fix). Key routes:
  (1) ask him — the user has a direct line; (2) port the runtime key-schedule sampling to Linux/Proton
  (`/proc/<pid>/mem`). Once the key lands: `repak -a <key> list` + a sample unpack vs u4pak completes the decisive
  test in minutes.
- `ue4parse` commit `8e25e9d` (2026-12-09): multi-export stride solver `scripts/solve_export_stride.py` +
  `--scan` mode. Scan of `pak-test/unpacked/`: 27,063 packages, 0 summary parse failures; export-count histogram
  18,831 single / 8,232 multi (4,919×2-4, 1,629×5-9, 1,367×10-49, 270×50-199, 47×200+); stride-104 export parse
  **OK=8232 FAIL=0**.
- `ue4parse` commit `8cbdbc3` (2026-12-09): payload dumper `--payloads` + coverage scan `--payload-scan`.
  Full-tree scan: **size_mismatch=0** (sequential cumulative-size layout confirmed on all 27,063 packages —
  `serial_offset` bypassed); 120,713 exports → 1,664 complete property bags (15,026 props) + 118,881 partial
  `[prop prefix]["None"][bulk]` (383,617 prefix props; 0 pure-binary, 0 desync) + 165 DataTables + 3 errors
  (`CtrlRig` anims). 15.4 GB unread trailing = mesh/collision/level bulk (client-only). Verified on
  Chat_Uobject, PgosTextDecorator_BP, Terraformer_Exterior (361 MB mesh: BodySetup AggGeom + StaticMesh
  LightMapResolution decode as real values).
- `ue4parse` commit `79d6b45` (2026-12-09): recursive `StructProperty` decoding — struct values are self-describing
  tagged bags, decoded recursively into nested JSON objects (no cross-package schema). Chat_Uobject's full
  chat/guild protocol schema decodes (`ClientChatMsgInfo`/`PlayerInfo`/`ClientGroupMsgInfo`/… 35 structs, all
  `complete=true`). 8/8 tests; full-tree scan unchanged.
- `ue4parse` commit `0252fac` (2026-12-09): enum member-name resolution — enum values are name-table indices into
  `"EnumType::Member"` entries; `resolve_enum_name()` emits member strings for single enums and array elements
  (raw-int fallback on mismatch). 16 tables resolved, zero raw-int enum fields remaining; 8/8 tests, 165/165 batch.
- `ue4parse` commit `84582f8` (2026-12-09): raw simple-struct decoding — UE's built-in Vector/Rotator/Plane/
  LinearColor/Quat/IntPoint/IntVector/Guid serialize as raw fixed-layout bytes (not tagged bags);
  `read_simple_struct()` decodes them as named fields, unlocking every actor/component transform. 9/9 tests.
- `ue4parse` commit `8c9c32e` (2026-12-09): `.umap`-aware tree-walk — `collect_packages` gathers `.uasset` +
  `.umap`, so `--scan`/`--payload-scan`/`--batch` see levels. `RaidGame/Content/Maps` scan: 75 packages,
  751,788 exports, 1.53 GB payload, 0 parse errors, stride-104 export parse OK=55 FAIL=0.
- `ue4parse` commit `c9fe972` (2026-12-09): raid-map analysis scripts — `scripts/analyze_payloads.py` +
  `scripts/extract_actors.py`. `Planet_Killer_01.umap` (68,877 exports): transform decode verified
  (`RelativeLocation=33,821`), 76.8% property coverage, 92% client-only geometry, server-relevant actors
  (spawners/containers/doors/nav) readable. Level-vs-blueprint split confirmed (level = placement + refs;
  blueprint CDO = gameplay defaults + LootTable imports).

**Update 2026-12-09 — key recovered, blocker cleared.** Route (2) won: the Linux/Proton port
(`pak-test/keysample-rs/`) caught the key live. A raid deploy put a thread inside the AES routine (window
base+0x19fcb80–0x19fdde0); the 60-word key schedule was lifted from its registers/stack and verified against the
pak index. Key saved to `~/marauders-pak.key` (local only, per repo rule — the user chose self-sufficiency over
route 1). **repak then passed the decisive test:** `info` → V11 + encrypted index + Zlib + mount point `../../../`
(path-hash seed CEB0AD70, encryption GUID all zeros); `list` → **60,657 file entries** (27,063 .uasset + 27,100
.uexp, 3,438 .res, 2,314 .ubulk, 281 .png, 127 .ufont, 37 .umap; 52,837 under RaidGame/Content — full list in
`pak-test/pak-list.txt`); `get` → `BaseEngine.ini` decrypts+decompresses to clean text and a sample `.uasset`
carries the UE4 magic `c1 83 2a 9e` at full length. AES + zlib pipeline confirmed end-to-end; the u4pak comparison
is moot. Operational note: boot-time sampling scored 0 hits — **raid load is the decrypt trigger**; the post-hit
attach wall is transient. Next: bulk extraction + a .uasset/.uexp parser for the item/contract/cosmetic data.

**Update 2026-12-09 — parser built; DataTable extraction working.** The "next" above is now a tool: **`ue4parse`**,
a zero-dependency Rust crate in the `ue4parse/` repo (9 atomic commits), parsing Marauders' cooked UE4.26 split
packages into DataTable JSON. Confirmed byte-level against real assets + `references/ue4view/`: unversioned V11
packages, 28 B `FObjectImport`, 36 B single-export `FObjectExport` prefix, UE4.26 `FPropertyTag`, `FText`
(`[i32=0][i32=0x100][u16=0][key][source]`), and the `UDataTable` row layout; a resync-to-`Size` rule keeps
undecoded types from corrupting a row. `--datatable` validated on `BasicLootTable` (3 rows) and
`DT_ContractMissions` (134 rows, 19 props, all Text decoded). v1 gaps: enum ints not names; complex types landed
the same day (commit `7d01d29`: SoftObjectProperty → asset path, enum/scalar array elements; 6 unit tests, batch
still 165/165), and the multi-export stride closed the same day too (commit `8e25e9d`: 104-byte entries + UTF-16
name-table entries — all 8,232 multi-export packages parse their export map, `--scan` verifies OK=8232 FAIL=0).
Struct arrays + maps remain null; multi-export *payloads* now extract too (commit `8cbdbc3`: `--payloads` /
`--payload-scan` — sequential layout verified `size_mismatch=0` tree-wide, ~400k properties decoded, the 15.4 GB
of unread trailing is mesh/collision bulk a dedicated server doesn't need). Remaining RE targets: struct *values*
(needs cross-package UStruct schemas) + the UClass export's trailing records. Full write-up in **§18**.

**Update 2026-12-09 — trailing bulk classified by export class: ~99% client rendering, not server data.**
`--payload-scan` extended (commit `24406f9`) to attribute each post-`"None"` bulk region to its export class
(resolved via the import table) and emit a sorted histogram. Tree-wide scan of `RaidGame/Content/` (25,215
packages / 844,917 exports / **0 size mismatches** / 3 `CtrlRig` FName errors): **15.67 GB of trailing bulk
across 812 classes**, lopsided toward client asset types — `StaticMesh` **11.39 GB** (3,492 exports), `BodySetup`
**1.98 GB** (collision convex, 7,376), `SkeletalMesh` 0.61 GB, `MapBuildDataRegistry` 0.49 GB (prebuilt lighting),
`TextureCube`+`Texture2D` 0.64 GB, `SoundWave` 0.17 GB, then MIC/Destructible/Morph/Anim/Material ~0.21 GB. That
tier is **~15.5 GB ≈ 99%** of the trailing: mesh geometry, collision, textures, lighting, audio — client
rendering/physics, **no server gameplay state**. The count-heavy tail inverts it: `StaticMeshComponent` **347,770**
+ `StaticMeshActor` **336,262** (~684K placement exports, ~0.1 GB combined) — level-placement references whose
property *prefixes* (transforms, refs) already decode; their trailing is negligible. The only marginally
server-relevant trailing is navigation — `RecastNavMesh` **0.03 GB** (10 exports) + `NavCollision` 0.01 GB — worth
revisiting **only** if the dedicated server bakes its own navmesh for AI pathfinding. **Verdict: the ~15.7 GB
trailing bulk is NOT where server data hides** — this settles the "largest remaining unknown." Raw histogram:
`payload_scan_tree.txt` (workspace root).

**Update 2026-12-09 — property-type coverage audit: Set/Map/delegate gaps quantified (corrects "maps
unobserved").** `--payload-scan` extended (commit `3109331`) to scan every package's name table for
`*Property` names (the UE property-type suffix) and tally per-type package counts — a no-decode coverage
probe. Across 25,215 packages: **30 distinct property types.** Well-covered core: `ObjectProperty` 21,849 /
`FloatProperty` 21,442 / `IntProperty` 20,314 / `ByteProperty` 19,462 / `StructProperty` 13,829 /
`ArrayProperty` 11,711 / `BoolProperty` 9,371 / `NameProperty` 7,873 pkgs. The **gap** the probe surfaced:
`read_property_value` has arms for Array/Struct but **none for Set or Map**, so those values fall through to
`JsonValue::Null` (the caller resyncs past them by `size`, so bags stay aligned — no desync, just silent
data loss). Counts: **`SetProperty` 5,246 pkgs**, **`MapProperty` 165 pkgs** — maps are therefore *not*
"unobserved"; they exist and are being nulled. Also nulled (mostly runtime/editor bindings, likely not game
data): `DelegateProperty` 126 / `MulticastInlineDelegate` 49 / `MulticastSparseDelegate` 17 /
`InterfaceProperty` 75 / `ClassProperty` 51 / `LazyObjectProperty` 2 / `SoftClassProperty` 1. (Two benign
false positives in the tally: the bare name `Property` and an autogenerated `…MainMenu_RefProperty`.)
**Set/Map relevance resolved — not worth decoding (commit `89d7547`).** The gap-type dir histograms + field
inspection show both are client/editor metadata, **not** server gameplay. `SetProperty` (5,246) is **100%
`Sounds/`** — every set is a `SoundCue.ConcurrencySet` (audio concurrency). `MapProperty` (165, **zero in
`Data/`**) splits into: AnimBP animation blueprints **114** (Weapons/Ships/Characters/Ships_Extras/
InMatchCinematics — inspected `AnimBP_Wpn_Uzi` → `OrderedSavedPoseIndicesMap`, animation engine metadata),
`UserDefinedEnum` `DisplayNameMap` **40** (ProMainMenu `EInputType`, UI `E_Languages` — editor display names),
WidgetBlueprint/MovieScene **11** (`ObjectBindings` — UI/cinematic). **Verdict: no server gameplay data hides
in Set/Map; decoding them is moot.** Raw histograms + per-dir examples: `payload_scan_tree.txt` (workspace root).

**Update 2026-12-09 — external `.ubulk` bulk data: client rendering/lighting; the pak's bulk is client-side
end to end.** Filesystem survey of `RaidGame/Content/`: **2,267 `.ubulk` files, 4.78 GB total.** Size profile is
entirely client rendering: one outlier `Maps/Ships/Merchant_Frigate_01_Interior_BuiltData.ubulk` **272.7 MB**
(MapBuildDataRegistry — prebuilt lighting/lightmaps), then texture mips (`dp28_Normal` 22.4 MB,
`T_SparkCore_2X2` 22.3 MB), then a long tail of 11.2/5.6 MB `*_D`/`*_N`/`*_ORM`/decal maps across
Weapons/Ships/Raid_Source/VFX. By top-level dir: Raid_Source 1,057 / Characters 392 / Weapons 303 / VFX 168 /
UI 76 / Ships 56 / Effects 45 / BallisticsVFX 30 / … — **zero gameplay-data dirs**. The two raid-map
companions are small (`MoonBase_01.ubulk` 4.3 MB, `Rebel_Base_01.ubulk` 0.3 MB — lighting/HLOD scale); a
`built|nav|collision` name grep returned only false positives (Naval_Mine textures, NavyOutpost decals).
**Full bulk accounting: 15.67 GB trailing inside `.uexp` + 4.78 GB external `.ubulk` ≈ 20.4 GB of the ~21 GB
pak is client rendering/physics/audio/lighting.** The server-relevant readable surface that remains: 141
DataTables (extracted), ~3.28M decoded property-prefix values, and **level actor/placement data across 37
`.umap` files** (12 raid maps in `Maps/Raids/`, 4.2–9.7 MB each, plus ship interiors/guild/menu) — the next
target; tooling `scripts/extract_actors.py` (commit `c9fe972`, demonstrated Planet_Killer_01 76.8% coverage).
Raw survey: `ubulk_survey.txt` (workspace root).

**Update 2026-12-09 — level actor extraction done: 37 `.umap` maps → 41,360 server-relevant actors with
placement joins (commit `395abdb`).** Every `.umap` (12 raid maps, ship interiors, 6 `Space_*`, guild, menu,
`ServerInital`, `EmptyServerLoad`) dumped via `--payloads` → `level_payloads/` (**289 MB** with imports) +
per-map censuses → `level_reports/`: **751,062 exports, 60.0% property coverage tree-wide** (raid maps 31–97%:
Mini_Mine 96.8%, Planet_Killer 76.8%/68,877 exports, MoonBase 31.5%). **Dumper v2**: exports now carry `index` +
`outer` (raw FObjectRef) and the dump carries the top-level **imports table**. Object refs verified **1-based**
(`WorldSettings.NavigationSystemConfig=40` → `exports[39]`=NavigationSystemModuleConfig_1; 0-based would hit a
volume). **`outer` semantics verified**: placed actor → `PersistentLevel`; component → owning actor (capsule
`outer=46` → `exports[45]`=RaiderModePlayerStart10_13, which refs it back as `RootComponent` — doubly
consistent). Negative refs resolve through imports: **`WorldSettings.DefaultGameMode=-6` → `RaiderGameMode_C`**.
Class census (**438 distinct**): placement mass `StaticMeshComponent` 346,570 + `StaticMeshActor` 336,258;
**every custom gameplay actor is a `/Script/Engine/*_C` blueprint class** — `SIGIS_Container_*` loot family
(~1,200 over 16 maps: Rare 219/Basic 147/Toolbox 144/Common 139/Ammo 122/Vault 64/Medic 67/DeadMiner 26/
DeadSecurity 15…), `LootableCon_*` (~450: PlasticBarrel 119/Locker 98/FileCabinet 62…), typed spawners
(`Common_SingleSpawner` 207, `UA_Mine_Spawner` 176, Pistol/Food/Metal/Rare/Medic/MotorOil/NuclearMaterial),
`Contract_*` mission actors (RepoMan 41, HiddenStash 29, Hold_ScoutingParty/StationInvasion/BehindLockDoors/
VaultRaider…), `Door_*` (LockedItem/LockedContainer/UPDown_Mine_Locked), nav (`AINodeStart_C` 246/19 maps,
`NodePoint_C` 475/6 `Space_*` maps, `SplineNav`, `EvacSpawnPoint`, `RaidAINodeStart`), interactives
(`StationAirlockDockingAreaAbility` 90, `DropPodHatch` 40, `ShuttleToFrigateControl` 20, SafeCode/JukeBox/
Gramophone buttons, `Vendor_Ration` 16), harvest (`UA_OreVein_Nickel` 62), `UA_Exploder_Barrel01` 92,
`ShipInside_Damage*` events (Explosion 101/DebrisFall 44/Steam 43), `BP_CoverGen`, `ReplicationVolume_C` 132,
`ResourceManagerBP`. **Extraction** (`scripts/aggregate_levels.py extract` → `level_actors/`, **33 MB** +
manifest): each matched actor carries `transform` (via RootComponent/CapsuleComponent/DefaultSceneRoot/
BrushComponent ref), `components` (outer join, with transforms), `resolved_refs` (curated import keys) and the
full property bag — **31,998/41,360 (77%) with transforms**. Verified: ServerInital's 7
`RaiderModePlayerStart_C` all carry world coords + `GYM_AI_RaiderMode_Spawner` + `BP_CoverGen` +
WorldSettings{DefaultGameMode→RaiderGameMode_C}; Asteriod_Mine_01's 1,477 matches (SIGIS_Container_Rare ×11,
LootableCon_PlasticBarrel ×10, Common_SingleSpawner ×22, Contract_Int_RepoMan ×3) all placed. **Container
actors carry no inline loot-table ref — the loot tier *is* the actor class; contents live in the 141
DataTables** (level↔DataTable split confirmed). Enums decode to names in payload bags
(`SpawnCollisionHandlingMethod="ESpawnActorCollisionHandlingMethod::AlwaysSpawn"`). Maps of note:
`ServerInital` (119 exports — spawn/lobby map: PlayerStarts, AINodeStarts, spawner, nav config, covergen),
`EmptyServerLoad` (5 exports: World/WorldSettings/Level/Model/NavConfig only), `Space_*` (NodePoint route
graphs ~80/map). Raw outputs: `level_payloads/`, `level_reports/` (`_census.txt`, `_classes_union.txt`,
`_extract.log`), `level_actors/`.

**Update 2026-12-09 — Plugins/ tree + stats taxonomy: master item table, real combat stats in BP CDOs,
backend stack disclosed.** The `Plugins/` tree (never previously scanned — every prior sweep walked only
`RaidGame/Content/`) holds **1,487 packages / 26,256 exports / 54.4 MB payload, 0 errors**; `--batch` on it
extracts **24 DataTables** (`plugins_out/dt/`) — the earlier 141-table sweep missed them because they live
outside `RaidGame/Content/`. The crown jewel: **`SIGIS_ExampleItemData` — master item catalog, 433 rows,
23 MB** (`plugins_out/SIGIS_ExampleItemData.json`, from `Plugins/SIGISPlugin/Content/ExampleBlueprints/`):
price/weight/durability/ammo/rarity/heal fields + an `ItemBP` pointer into `/Game/Blueprints/…`. **Stats
taxonomy is now fully mapped** (catalog → UI → real): (1) item catalog `SIGIS_ExampleItemData` (433); (2)
UI/display scores `WeaponStatsTable` (**65 rows**, `WeaponStats` = Damage/Recoil/Capacity/Mobility/FireRate/
ADSSpeed on a display scale; RowNames match the item table, e.g. `1911Pistol`) + `WeaponModStats` (70);
(3) **real combat stats live in BP CDOs** — `Default__Pistol_1911_Child_C` carries a full `WeaponConfig`
struct: **Damage 28, FireRate 350, AmmoPerClip 7, ProjectileVelocity 12000**, plus FullRecoil/Spread/Burst
settings. The CDO's `WeaponDataTableName="Colt1911Pistol"` is an **anim/control-rig key** (resolves in
`DT_Weapon_ControlRigSettings`/`Player_Anims_DT`), not the stats table. **Armor stats also in BP CDOs**:
`Chest_M1FlakRig_C` → `ArmourDamageMitagation 7 / ArmourConcusDamageMitagation 1 / ArmourMesh`;
`Helmet_Leather_Cap_C` → 5/1. **Consumables have no ItemBP** (`BandageAid` = None) — their stats live
entirely in the item table. Ships: `DT_FrigateStats` (26: Speed 250/TurnRate 50/**Armour 285/Hull 250**/
EscapePods 2/GunPlatformDamage 70), `DT_Turret_Info` (10), `Frigate_AttachmentsStats` (9),
`DT_Frigate_ScrappingCosts` (26). Crafting: `SIGIS_ExampleRecipeist` (**74 recipes**: RecipeTime,
ItemData→product, RequiredItem1–5). Missions: `ChapterMissionsTable` (54), `DT_CoreMission_ViewerInfo` (54);
`DT_MatchTypesInfo` (3). **Config INIs are directly readable text** — `Config/DefaultGame.ini`:
RaidGameMode `RoundTime=1500`, `KillScore=2`; GameSession `MaxPlayers=51`; net settings + map refs.
**Backend stack disclosed by the plugin list**: Nakama, PGoS SDK/Overlay (networking middleware),
GameLiftFramework, EOSCore, Sentry, Vivox, GameAnalytics, JWT, PingPlugin, RadarChart — corroborates the
nakama-lite direction. Remaining server-relevant surface: the **multi-export BP packages (7,548 Content +
640 Plugins) whose CDOs hold the real stats** — next target; plus AssetRegistry.bin (name→path registry).

**Update 2026-12-09 — CDO extraction done (commit `15fa206`): every `Default__*` bag in the pak,
1,686/1,686 complete, 0 decode errors.** New `--cdos` mode walks a tree and extracts every export whose
name starts with `Default__` (prefix detection = exhaustive, no class/keyword heuristics), decoding each
property bag with the same sequential cumulative-size layout as `--payloads`. Results: **Content 25,215 pkgs
→ 1,358 CDOs; Plugins 1,487 → 324; Engine 398 → 4; total 1,686 complete bags / 15,038 properties**
(`cdos_out/{content,plugins,engine}/`, 7.3 MB, per-package JSON + manifest). **Identity verified**: the
Content count equals the full-tree scan's complete-bag count *exactly* (1,358 bags / 13,469 props in
`payload_scan_tree.txt`) — **every complete property bag in the tree is a CDO bag, and `--cdos` captures
100% of them**; Plugins/Engine are net-new surface on top. This also corrects the earlier estimate: the
"7,548 multi-export packages" figure was wrong — only 1,358 actually carry `Default__` exports
(multi-export ≠ has-CDO). Header `package_name` reads `"None"` for split packages (UE stores the real name
in the file path; `source` is the identifier). **`scripts/aggregate_cdos.py` joins the dumps to the plugin
DataTables** → `cdos_stats/` (572 KB): **weapons.json** — 81 `WeaponConfig` CDOs, **78/81 catalog-joined**
(75 via `HumanReadableNameforEndScreen`, 3 via `ItemBP` asset path; the 3 unjoined are ship-mounted
`InGame_BowGun_50Cal`/`InGame_BowGun_Bazooka`/`BaseWeapShip`, correctly absent from the player catalog; UI
stats join 63/81). Full `WeaponConfig` verified on 1911Pistol: **Damage 28, FireRate 350, AmmoPerClip 7,
ProjectileVelocity 12000, RealProjSettings{InitialSpeed 25000, TerminalVelocity 19000}**, FiringSpread
10→20 (in-air max 88), VerticalRecoil 2.5/ADS 2.25, HorizontalRecoil ±1, angle ±55, recoilModifier
Moving 1/Crouch 0.75, NumberBurstShot 1 + catalog price 1525. **armor.json** — 63 Armour* CDOs, **63/63
catalog-joined** via the `ItemBP` path reverse index (armor CDOs carry no display name — name join was
0/63); M1FlakRig verified end-to-end (mitigation 7/1). **items_cdo.json** — 171 `ItemInfo` interaction
configs (`InteractionText`/`ReachOutAnimName` — doors/vendors). **Coverage audit: 0 unmatched** — every
`ItemBP` pointer in the 433-row catalog resolves to an extracted CDO. Remaining readable surface:
AssetRegistry.bin (name→path registry) and organizing the ~843K partial-bag prefixes (~3.28M values,
bulk-adjacent).

**Update 2026-12-09 — full file-type census: every extension in the unpacked tree is now accounted for.**
Census of `pak-test/unpacked/` (27,100 packages = Content 25,215 + Plugins 1,487 + Engine 398 — reconciles
exactly with the scan baselines; 27,100 `.uexp` = 27,063 `.uasset` + 37 `.umap`): `.uexp` 16.3 GB (parsed),
`.ubulk` 4.8 GB (client, verified), `.uasset` 72 MB (parsed), `.umap` 106 MB (levels extracted), `.ini` 39
(read), `.uplugin` 106 (backend stack). **Previously unexamined types, now triaged**: **`.ufont` 127 files /
297 MB** — payload carries raw OpenType table tags (`GDEF`/`GPOS`/`GSUB` visible in the header) = client
font data, zero server value; **`.res` 3,438 / 17.6 MB** — all `Engine/Content/Internationalization/`,
`"ResB"` magic = ICU resource bundles (engine i18n); **`.udic` 2 / 9.1 MB** — `Content/Oodle/`, magic
`d4ac1b1b` = **Oodle compression dictionaries** (compression infra, not gameplay);
**`GlobalShaderCache-PCD3D_SM5.bin`** 6.5 MB = D3D shader cache (client); **`.upluginmanifest`** = readable
JSON plugin descriptors (corroborates the Nakama/PGoS/GameLift/EOS stack); `.png`/`.ttf`/`.cur`/`.ani`/
`.psd` = UI assets (client); **`.locres` 65 / 7.8 MB** — **plaintext UTF-16** localized display strings
(keys are 32-char GUID hashes; de-DE sample shows mission text: "VERLIERST DU ALLE GEGENSTÄNDE &
AUSRÜSTUNG!") — client display reference, parseable if ever needed. **`AssetRegistry.bin` (13.5 MB) is
plaintext** (not zlib — test fails at every offset): header anchors found — u32 **27,102 @ +28** (≈ the
27,100 on-disk packages), FString `"Map"` @ 0x54 + `"/Game/Maps/EmptyServerLoad"` @ 0x68, **70,855**
`/Game/` path occurrences, **1,686 `BPTYPE_` entries — exactly the CDO count**; the 16-byte prefix +
summary layout still needs RE → **the last major unanalyzed binary, next slice** (global name→path +
dependency graph, including soft refs absent from per-package import tables). Engine-side misc
(`.dict`/`.icu`/`.brk`/`.nrm`/`.cfu`/`.tps`, all `Engine/Content`) = engine resources, not gameplay.

**Update 2026-12-09 — AssetRegistry.bin RE: record format cracked, file is two sections.** Empirical
probing (hex walks + field-walker) establishes: **header** = 16-byte non-FString prefix, u32 `7`, u32
**7,840,302 = section-2 offset**, u32 0, u32 **27,102 = package count** (≈ the 27,100 on disk), then
u64s 1/2/3/4 + u32s 3/5/0 (semantics TBD) before record 0 at 0x54. **Record prefix cracked** (verified on
EmptyServerLoad @ 0x54 and MainMenu @ 0x421d, identical): `[FString type="Map"][u64 6][FString path]
[u64 7][FString timestamp "2023.09.28-21.01.16"][FString "" empty][~59-byte structured block][dependency
FStrings…]`. Dependencies are length-prefixed FStrings in `ClassName'PackagePath.ObjectName'` form
(e.g. `BlueprintGeneratedClass'/Game/Maps/MainMenu.MainMenu_C'`, `Class'/Script/Engine.LevelScriptActor'`),
followed by tags (`BPTYPE_LevelScript`) and a numeric string (`12847636` — size/id, semantics TBD). The
per-record block holds structured counts/flags (0, 0x08000200, 0, 1, 0, 2, 0, 9, 0, 10, 0, 12, 11, 0…).
**Section 2 (7,840,302 → EOF) cracked**: a sequence of `[u32 hash][FString]` entries — a global
name/string table (~82K entries; package object paths like `/Game/Maps/EmptyServerLoad.EmptyServerLoad`,
directories `/Game/Maps`, object names `World`). **Open for the parser slice**: record-boundary anchoring
(do dependency lists precede the type FString for records after the first? MainMenu's deps appear between
EmptyServerLoad's block and its own type FString), the block's field semantics, and the meaning of the u64
6/7. The dependency-edge list (source package → referenced objects) is the prize; section 1 spans 0x54 →
7.84 MB, section 2 the remaining 5.6 MB.

**Update 2026-12-09 (parser landed, commit 8f2d5a9).** `ue4parse/scripts/asset_registry.py` (modes
names|maps|all) now extracts everything cleanly-parseable into `asset_registry_out/`: **names.json** = the
full section-2 `[u32 hash][FString]` name table (82,120 entries, walks to EOF with bad=0); **maps.json** =
the 37 anchored Map records (path + timestamp + deps/tags — 22 carry deps=3, 15 are header-only with
141–209-byte spans, so their dep/tag region is genuinely empty); **deps_all.json** = the complete
dependency-edge set across all of section 1 (21,854 edges, 2,387 unique — e.g.
`AnimBlueprintGeneratedClass'/Game/Characters/MainPlayer/...'`, `Class'/Script/RaidGame.RaidDamageType'`).
The record-boundary question resolved partially: the 37 maps are the **only** records with a type-FString
anchor; everything after the last map (0x25b05 → 7.84 MB, ~7.7 MB) is a **non-map package table** of
`[dep FStrings][id/flags][name]` records — blueprint records carry a constant id `4524048` + `BPTYPE_*` +
bool + flags + name, mesh/prop records differ (`SmallProp`, `24x33x4` dims). That region is extracted as the
unattributed edge set above. **Still open**: per-record source attribution in the non-map table (variable dep
counts, no explicit boundary marker), the 59-byte block's field semantics, and the u64 6/7 meaning. The
dependency edges are soft/cook references — hard imports for every package are already in the parsed .uexp
files, so this registry adds the soft-ref graph + the global name/hash table.

**Update 2026-12-09 (non-map table cracked — complete dependency graph, commit 7322858).**
`parse_nonmap()` resolves the per-record attribution question: the 7.7 MB non-map region (0x25b05 →
section 2) is a sequence of records, each = **repeated `[FString][u64]` field pairs terminated by a footer**
(56 bytes for 99.4% of records). Record name = the last non-dep field; deps = the `ClassName'/path.Object'`
FStrings among the fields; the u64 companion after each FString appears to be a name-table index (semantics
TBD, not needed for dep extraction). Result: **26,617 records** (25,066 named, 18,084 with deps),
**21,788 dep edges attributed to package names**. Reconciliation is exact: non-map deps (21,788) + map deps
(66) = **21,854 = the flat section-1 edge set** — every dependency in the registry is now attributed to a
source package. ~5.8% of records land on a non-identifier last field (bool/flag) — kept as-is rather than
dropped, so coverage is complete. `asset_registry.py` gains a `nonmap` mode; `all` mode writes
`nonmap_records.json` + the reconciliation line. **Remaining open** (no longer blocking the dep graph):
u64-companion semantics, the 59-byte map-block field semantics, u64 6/7 meaning. The AssetRegistry is now
fully parsed — the registry slice is done.

**Update 2026-12-09 (u64-companion semantics cracked — named property records, commit e44ee85).** The u64
attached to each non-map FString is a **section-2 name-table index that names the FString that FOLLOWS it**.
Hexdump of record 0 (@ 0x25b05) + cross-schema verification establish the true record layout:
**`[self FString]` + a run of `[u64 name-index][FString value]` pairs + footer** — the leading *self* is the
package's primary object ref (e.g. `BlueprintGeneratedClass'/Game/DmgType_Explosion.DmgType_Explosion_C'`),
and each subsequent value carries its property name. `parse_nonmap` was rewritten to emit `self` +
`fields:[{name,value}]`. Result: **230,042 fields, 100% named, across 130 distinct property names**, in
three record schemas — **blueprint** (`ParentClass`, `NativeParentClass`, `ClassFlags`, `BlueprintType`,
`IsDataOnly`, `NumReplicatedProperties`, `NativeComponents`, `BlueprintComponents`, `BlueprintPath`),
**static-mesh** (`Materials`, `Triangles`, `MinLOD`, `NeverStream`, `LODGroup`, `UVChannels`, `ApproxSize`,
`CollisionPrims`, `LODs`, `SectionsWithCollision`, `DefaultCollision`, `CollisionComplexity`), and
**sound** (`SoundClassObject`, `PitchMultiplier`, `VolumeMultiplier`, `TotalSamples`, `MaxDistance`,
`SampleRate`, `bLooping`, `CompressionQuality`, `NumChannels`, `bMature`). The dep graph is unchanged and
still reconciles (21,788 + 66 = 21,854). The non-map table is now fully queryable: package → named
properties → dep edges. **Remaining open** on the registry is now only the map-record internals (the 59-byte
block's field semantics, the u64 6/7 meaning) — neither affects the dep graph. The registry slice is
complete.

**Update 2026-12-09 (`--payloads-tree`: partial-bag prefixes surfaced tree-wide, commit e17dc2d).** The
last named open item — "organizing the ~843K partial-bag prefixes into queryable form" — is done. New
`--payloads-tree <in> <out>` mode walks the tree, decodes every export payload, and writes one JSONL line
per export `{source, export, class, index, outer, size, consumed, trailing, kind, properties}` plus a
`manifest.json` (by-kind, partial-by-class, exports-by-dir) — surfacing the prefix properties
`--payload-scan` measured but discarded. Full RaidGame tree (Content+Plugins): **26,702 packages, 871,173
exports, 16.3 GB payload**. by_kind: **complete=1,682, partial_trailing=869,323, datatable=165, error=3**;
**3,355,741 partial prefix properties decoded (554 MB)** are now queryable in `payloads_out/payloads.jsonl`
(355 MB; all 871,173 lines validated, bad=0). The **15.7 GB trailing bulk** is attributed by class
(StaticMesh 11.39 GB/3,492, BodySetup 1.98 GB/7,690, SkeletalMesh 0.61 GB/298; then the high-count/low-byte
StaticMeshComponent 347,777 + StaticMeshActor 336,262, Function 10,169, SoundNodeWavePlayer 10,372,
DecalComponent/Actor ~8.8K each, RecastNavMesh 10/32.8 MB). Reconciles exactly with `payload_scan_tree.txt`
(Content: 1,358/843,415/141/3) plus Plugins (324 CDOs, 24 DataTables). **Both remaining items (AssetRegistry
+ partial-bag organization) are now complete** — the pak's readable object data is fully extracted; what
remains unread is only the raw fixed-layout mesh/collision bulk (client-render geometry, blocked by design).