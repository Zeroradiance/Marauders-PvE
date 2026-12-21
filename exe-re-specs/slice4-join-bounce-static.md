# Slice 4 — Join-Bounce: STATIC Analysis (runtime PARKED)

**Target:** `RaidGame-Win64-Shipping.exe` (read-only static RE).
**⚠️ STATUS: STATIC ONLY. The runtime observation step is PARKED pending explicit user consent + EAC/EOS
ground rules.** The user is away; EasyAntiCheat (EOS) is present; the project's ground rules forbid taking
a modded client into live matches or circumventing anti-cheat. Nothing in this file was obtained by running
the game or attaching a debugger.

**The problem (assessment §6):** the client can host a raid as a listen server (`open /Game/Maps/...?listen`)
and early co-op over ZeroTier works, but ~3 s after a joiner logs in, the **host closes the connection in
native code**. This is the gate for "friends join a server-hosted raid."

---

## 1. Candidate native checks (static evidence)

Three candidate mechanisms, all confirmed present as exe strings. Ranked by likelihood for a *listen-server
client-hosted* model (where there is no real GameLift server to call back to):

### Candidate A — EOS/EasyAntiCheat session + integrity (MOST LIKELY for online join)
The exe carries the full EOS anti-cheat client surface:
```
bAntiCheatProtected                 EACClient / EAC / Client_EACAction / ClientEACAction / Client_EACMessage
EOS_AntiCheatClient_BeginSession / EndSession   (Options variants)
EOS_AntiCheatServer_BeginSession / EndSession
EOSAntiCheatCommonSetGameSessionIdOptions
EOS_AntiCheat_ProtectMessageSessionKeyRequired
EOS_AntiCheatClient_AddNotifyClientIntegrityViolated
EOS_ACCVT_InternalAntiCheatViolation
EEOSEAntiCheatClientViolationType / EEOSEAntiCheatCommonClientAction / ...ClientAuthStatus / ...ClientFlags
```
Plus a **Denuvo anti-cheat** presence: `CheckForDenuvoAntiCheatUninstallerInRegistry`,
`DenuvoAntiCheatUpdateServiceLauncherMutex`.
**Why it fits the ~3 s bounce:** an EAC/EOS integrity or session-key check that runs shortly after the
joiner's client connects and fails (modded client, missing/invalid session key, or integrity violation)
would close the connection a couple of seconds in. `EOS_AntiCheat_ProtectMessageSessionKeyRequired` is a
strong hint that EOS expects a protected-message session key the joiner must present.

### Candidate B — GameLift AcceptPlayerSession validation (LIKELY if a real session is involved)
```
AcceptPlayerSession                 CreatePlayerSession / CreatePlayerSessions
DescribePlayerSessions              EGameLiftPlayerSessionCreationPolicy
ServerAcceptPlayer / ServerRemovePlayer   (AGameLiftPlayerController, assessment §2/§6)
```
**Why it fits:** assessment §6 lists "a native GameLift `AcceptPlayerSession` check (server SDK is statically
linked, can't be IAT-hooked)" as a candidate. In a client-hosted model there is no real GameLift fleet, so a
`DescribePlayerSessions`/`AcceptPlayerSession` validation against a non-existent session would fail and drop
the joiner. **Caveat:** the server SDK is statically linked — this check cannot be IAT-hooked (assessment §6).

### Candidate C — Engine replication failure during world load (POSSIBLE, not anti-cheat)
The joiner's world load triggers a burst of actor replication (Slice 5: `MYTurret`, ship hull, weapons,
abilities). A native replication/serialization failure in that burst could close the connection.
Supporting strings: `ENetworkFailure`, `PendingConnectionFailure`, `RequestPostHandshake`/`RequirePostHandshake`,
`ClientAckJoiningServer`, `ClientAdjustPosition`, `OnRep_*` burst.
**Why it's lower:** this would be an engine bug/mismatch, not a deliberate check; and the assessment notes the
raid UDP layer is "high-entropy: some packet transform" (possibly standard UE compression — engineering, not RE).

### Connection-close taxonomy (what the client *reports* when bounced)
`EEOSEConnectionClosedReason` values the client can surface:
```
EOS_CCR_ClosedByLocalUser  EOS_CCR_ClosedByPeer  EOS_CCR_ConnectionClosed
EOS_CCR_ConnectionFailed   EOS_CCR_InvalidData   EOS_CCR_InvalidMessage
EOS_CCR_NegotiationFailed  EOS_CCR_TimedOut      EOS_CCR_TooManyConnections
EOS_CCR_UnexpectedError    EOS_CCR_Unknown
```
`EOS_CCR_ClosedByPeer` + `EOS_CCR_TimedOut` / `NegotiationFailed` are the shapes a native bounce would take.

---

## 2. Static disassembly targets (for when Ghidra analysis lands)

To pin the bounce to a specific function (static, read-only):
1. **`EOS_AntiCheatClient_BeginSession` / `EOSAntiCheatCommonSetGameSessionId`** consumers — find where the
   joiner's session id / integrity is set and what failure path closes the connection.
2. **`AcceptPlayerSession` / `DescribePlayerSessions`** callers — the GameLift validation path.
3. **`ServerAcceptPlayer` / `ServerRemovePlayer`** (AGameLiftPlayerController) — the server-side accept/remove.
4. **`ClientAckJoiningServer`** + the `ENetworkFailure`/`PendingConnectionFailure` handlers — the UE-side
   join acknowledgement and failure close.
5. Cross-reference each with the **~3 s timing** (a timer/delay between login-complete and the close).

> The builtin Craft Anything engine caps at 50k functions and misses this code; Ghidra deep analysis is
> running. Once it lands, `native_function_callers_list` / `native_function_pseudocode` on the addresses
> above will give disassembly-backed confirmation of which candidate fires.

---

## 3. Ground rules / consent gate (for the runtime step — PARKED)

The runtime observation (attach `vtprobe.c` hardware breakpoints / `pveudp.c` packet logs to a *live* join)
requires, per assessment §7 and the project's standing rules:
- **Explicit user consent** before any runtime step.
- **Never** take a modded client into a live/official match.
- **Never** circumvent anti-cheat (EAC/EOS) or Denuvo. If the answer is "it's an EAC/Denuvo challenge,"
  the sustainable move is to **document and stop**, not bypass.
- Prefer a **dead-ish backend / local listen-server** join over live infrastructure.

**Decision needed from the user when they return:** is runtime join observation in scope, and under which
ground rules? Until then, this slice is STATIC-ONLY and the candidates above are the deliverable.

---

## 4. What a self-host can do WITHOUT solving the bounce

Per assessment §6/§11 and the offline audit: **solo/offline play already works** (NM_Standalone + PvE mod,
no official servers). The join-bounce only gates *friends joining a server-hosted raid*. Options that do
NOT require cracking the bounce:
- **ZeroTier/Hamachi client-hosted co-op** where it works (early co-op tested on one PC) — but the bounce
  still closes clean joins.
- **Wait for a real server build** (assessment §6 option 2 — the "jackpot"): if a dedicated server build +
  server-only content ever surfaces, real raids become a deployment problem, not an RE problem.
- **Solve the bounce within ground rules** (this slice's runtime step, pending consent) — if it turns out to
  be an EAC/Denuvo challenge, stop; if it's a GameLift `AcceptPlayerSession` check against a missing fleet,
  a Rust GameLift shim (assessment §5) that satisfies the client's session validation could be the fix.

### Disassembly verification (2026-12-17) — see `disasm/DISASM-EVIDENCE.md`

- **Join-accept gate located:** `ServerAcceptPlayer_Validate` (`FUN_140b30420`) is a UE server-RPC validation
  stub — it unpacks one param, runs a check via **vtable `+0xdd8`**, and on pass calls the real handler at
  **vtable `+0xde0`** (on fail it routes to `FUN_141ae7e20(L"ServerAcceptPlayer_Validate")`). This is the
  server-side accept gate a joiner must pass — a direct join-bounce candidate and the place a Rust
  `AcceptPlayerSession` shim would have to satisfy.
- **GameLift session validation is native:** `aws-cpp-sdk-gamelift` + `CreatePlayerSession`/`DescribePlayerSessions`
  error strings confirm the client validates sessions against GameLift directly (candidate B above).
- **EOS/EAC surface:** `GetEOSAntiCheatState` is a registered op but its handler qword resolves to *data*
  (NO_HANDLER) — needs a function-resolution pass to confirm the anti-cheat state check (candidate A).
- **Runtime still PARKED** for user consent + EAC ground rules (unchanged).