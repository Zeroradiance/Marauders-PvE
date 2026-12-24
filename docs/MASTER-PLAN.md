# Marauders self-host — master plan (state + open lanes)

**As of 2026-12-24.** The whole-project picture: what works, what is open, in what order.
Backend port detail stays in [`PORT-PLAN.md`](PORT-PLAN.md) (authoritative for the backend);
the in-game/native plan lives in [`NATIVE-CONTROL-PLANE.md`](NATIVE-CONTROL-PLANE.md).
**Cold-start handoff (read this first if a session died): [`HANDOFF.md`](HANDOFF.md).**

## Goal (unchanged)

Self-hosted backend + offline PvE "as close to vanilla as possible", plus the extras the
upstream PvE mod has (bots, vendors, tuning) and our own additions (server-side AI,
upscaling, native settings control plane).

## What works (verified)

- Boot → lobby through our launcher + backend redirect + UE4SS mod; auto-play drops the
  title without a physical click.
- Rust boot watchdog (`crates/pve-watchdog`) replaced the bash stopgap; kills + relaunches
  on a stale heartbeat, stands down on a healthy boot or normal exit.
- Splash / post-raid handling on the game's own controller-class flip (afb67879). The
  post-raid black-screen fix still needs ONE raid in/out to verify (lane 1 below).
- Backend: full Nakama→Rust port through the editions phase (lite/full), 61 of 78 game RPCs
  wired with truthful code-5 misses for the rest, server-side AI brain + `/raid-ai` host API
  + `pve-bridge` daemon. Detail: PORT-PLAN.md.
- Docs landed: save authority (`SAVE-AUTHORITY.md`), upscaling research
  (`UPSCALING-FRAMEGEN-RESEARCH.md`), launcher gap audit (`LAUNCHER-GAP-AUDIT.md`),
  playtest logs (`PLAYTEST-2026-12-22.md`).
- **Own Windows Steam-emulator DLL cross-built (2026-12-24).** The GBE overlay fork's
  `steamclient64.dll` builds from source on this PC (clang + mingw target files, all
  deps cross-built) and the launcher injects it (falls back to the extracted release).
  CORRECTION the same night: marker-file evidence proved the offline game never
  *executes* it — it never dlopens steam_api64/steamclient64 at all (the earlier
  "live-verified" meant present-and-swapped, not loaded). The DLL stays as harmless
  attribution. Every cross-build patch and the exact repro recipe live in
  `INGAME-OVERLAY-PLAN.md` (clone patches mirrored there).

## Open lanes, ranked

Active lane outside the numbered ranking below: **in-game UI door** (named 2026-12-24).
The options-page contract is extracted and the page source exists (raid conditions, AI
presets, skip-intro, auto-raid — writes the SAME `config/*.txt` + `bridge/*` files the
mod reads, schema-driven from `config/settings_schema.json`), but the two render doors
are blocked/unresolved in this install: (1) PROVEN dead — the GBE overlay never runs
because the offline game never loads the steam client at all; (2) a UE4SS C++ mod sharing the loader's live
imgui context loads, draws, and stays stable — but UE4SS's DX11 GUI backend window was
never *observed* surfacing (render-thread gate found + opened via `GuiConsole*` ini
keys; a second decisive pass 2026-12-24 ~04:40 found observation itself blocked — see
status below, so this door is deferred, not closed). Evidence, door tests, and the three
candidate theories (wine-side DX11 backend debug / UMG widget route / external egui
surface) all in [`INGAME-OVERLAY-PLAN.md`](INGAME-OVERLAY-PLAN.md). One decisive pass per
theory; no fix-restart cycles. The mod's F8–F11 retire into the page once a door lands.
Status 2026-12-24 ~04:40: theory (a) DEFERRED pending an unlocked-session visual pass
(observation blocked by the session lock; the shipped DX11 backend is silent by design;
the earlier negative evidence was a game-window crop, not a full desktop). The lane
moves to theory (c) — the external egui surface — via the Rust GUI port (egui) lane
below; the options-page contract is door-agnostic and rides whichever door lands.
Status 2026-12-24 11:45 (door v2): the "never observed" clause is superseded — the 10:38
re-check capture showed the DX11 Debugging Tools window surfacing, and the 11:44 relaunch
with the v2 DLL (`register_tab` instead of the cross-thread on_update draw; fixes the
`g.WithinFrameScope` assert) shows the "PvE Options" tab in its tab bar with no assert.
Tab content renders only when selected (GUI.cpp:179-185). CONFIRMED LIVE ~11:55: the user
clicked the tab and the page renders inside it (test text + proof button), no assert —
the UE4SS tab is the live carrier for the options surface; theory (c) stays parked.

1. **Verify the post-raid fix** — one raid in/out; UE4SS.log must show
   "raid ended (controller back to menu)" then "re-running the menu-open".
2. **Native C++ control plane** — extern-C loadlib spike VERIFIED 2026-12-23 (pvecp.dll
   loads + calls under the live game). CppUserModBase route UNBLOCKED + LIVE-VERIFIED
   2026-12-23: C++ spike compiled in CI against the shipped loader vintage (d935b5b
   headers + vendored UnrealFramework pseudo-headers + imgui v1.89/TextEditor), loaded as
   Mods/PveNativeSpike/dlls/main.dll, logged `SPIKE: object name = Class
   /Script/CoreUObject.Object` — native object access proven; porting lanes away from Lua
   are unlocked (each port deletes its Lua in the same commit).
   Read-pass correction: the loadlib door has no Lua API, so hook-bound concerns
   (splash/post-raid) stay thin Lua; the native port goes hook-free concerns first
   (bridge/settings). Concern 1 (settings store `config/control_plane.txt` +
   `bridge/cp_state.json` mirror, `pvecp_cp_tick()` wired into onTick) landed AND load-verified
   2026-12-23. See NATIVE-CONTROL-PLANE.md.
3. **T9 upscaling step 1** — screen-percentage / sharpen path (no injection needed); concrete
   test order in UPSCALING-FRAMEGEN-RESEARCH.md. Step-1 baseline (boot-25, lobby): ~110-113 fps,
   CPU-bound, so the GPU delta needs a raid scene (lane-1 verify pass); the UE4SS Lua sandbox has
   no console global and PC:ConsoleCommand calls error (sandbox quirk) — use the game's own
   settings-UI slider for the raid measurement. Overlay-product scope recorded below (item 9).
4. **Backend social + account lane** — username/password registration, avatar in the rail,
   friends→crew via the backend graph. This lane also owns the lobby's bottom spinner and
   the "slow connection" toast: the game's online-gated widgets stay pending until a PGOS
   crew/lobby push arrives, and our backend has neither those endpoints nor that push (the
   Rust backend answers auth/storage/buildinfo in milliseconds — verified 2026-12-23; the
   wait is for endpoints we have not built). The Dec-22 splash "trio" clears the visible
   spin once but not the dll's pending state (PLAYTEST-2026-12-22.md, "spinner/slow
   MODE+REGION box is a backend workstream"). Permanent fix = this lane — BUT the wire-push
   half is closed as of 2026-12-23 (wire lane verdict, HANDOFF.md: three boots, single auth
   dial, no non-auth requests; the exe never asks, so no backend push can reach it). The
   lane's permanent fix is now the feed-based rail (backend graph → `bridge/social.txt` →
   pvesocial.lua); the spinner/dll-pending state has no wire fix short of dll-internal RE.
   Steps 1-3 landed 2026-12-23: host-account seed (`MARAUDERS_HOST_STEAM_ID`, launcher
   passthrough from `bridge/server.txt`), `you=NAME|STATUS|AVATAR_URL` with the self in
   the friends-panel header, and the accepted friend edge flowing native-surface→feed
   (test); crate at 110 tests; registration's native password cores already exist in
   `account_http`; remaining = the crew side of friends→crew (design pass
   2026-12-23, `docs/CREW-SIDE-DESIGN.md`: no dead plumbing yet — the
   invite/accept flip + `crew=` feed lines land together when the co-op leg is
   proven; offline friend-as-stand-in slots only if asked).
5. **Left-side menu (social rail) actually functional** — wire every rail entry to the backend
   so the game builds its own UI (vanilla parity, no widget hacks): portrait = profile stats
   (`masterstartfunction` landed); friends/invites = Steam-side shim (`steam_api64` DLL or IAT
   translation to backend RPCs) + PGOS nakama friends/crew ops; chat = DMs + crew chat
   (nakama channels landed; deferred — no offline writer, revisit with the co-op leg);
   paper = announcements (landed 2026-12-23: console `announcement` setting →
   `news=` feed lines → NEWS section in the panel; writer = console dashboard or
   api key); mail = backend mail (notifications/mailbox landed); cog = local
   settings (the native CP store already is that surface). Mail wired 2026-12-23:
   notification store → `mail=` lines → MAIL section in the panel. Gate correction 2026-12-23: the "game builds the rail
   itself" wire gate is CLOSED (wire lane verdict, HANDOFF.md — the exe never asks post-auth
   offline); the rail stays feed-based (pvesocial.lua from `bridge/social.txt`); a vanilla
   exe-built rail needs dll-internal pgosproxy RE (slice31 §3b/§3c), deprioritized. The
   Steam friends half needs our shim/IAT translation (user's choice over a Goldberg fork).
   Icon textures never load offline — hand-drawn glyphs are the guaranteed path. Feeds lane 4.
6. **Matchmaking speed** — capture the live matchmaking click to find the un-answered
   endpoint (backend currently only receives auth pings; pvenet.log shows ws-slot-unmatched).
7. **Dedicated-mode save authority** — plan in SAVE-AUTHORITY.md; saves API (fetch/upload) AND
   the launcher Play-path switch landed 2026-12-23 (headless-tested roundtrip + fail-open);
   START SERVER now passes MARAUDERS_SAVES_DIR=backend/saves under remote authority;
   host-side raid settlement landed (POST /saves/<id>/settle, 5 tests in the crate's
   107); remaining = the sender side + the dedicated-client settle() no-op.
8. **Settings surface** — bots / server / upscaler / frame-gen settings in the native control
   plane + `/raid-ai` bridge wiring. Bridge-wiring check 2026-12-23: wire complete
   server→daemon (pve-bridge ↔ `/raid-ai`, live-verified); the mod-side step consumer /
   feed writer defer until in-game action execution lands (PvEBridge stays the dev bridge);
   remaining = the settings fields themselves. User directive 2026-12-23: the F-key surface
   (F9 debug menu, F10 AI tuning, F11 crew) lives in OUR injector / ReShade-style upscaler —
   the loader-loaded DLL door (Denuvo tolerates loader-loaded DLLs; the ReShade-style proxy
   is the upscaling door). Upstream F-key Lua stays only until that UI owns the settings.
9. **Top-bar vanilla tabs (GIFT / PRESTIGE)** — the bar must carry the vanilla tabs (user
   2026-12-23: "the top menu should have the gift and prestige ... its what the vanilla game
   has and we need to have this functionality with our server as well"). Backend grounding
   already partial: `masterstartfunction` stores the `gifts` collection + seeds `TotalPres`
   (PORT-PLAN playtest grounding). Remaining: find what gates the client's gift/prestige tab
   build (decomp artifacts: PGOS account/crew data?), and the responder feeds it so the game
   builds the tabs itself — vanilla-parity rule, no widget hacks. The DEBUG tab is NOT part of
   this: it was our pvemenu tab, dropped 2026-12-23 (7456dc40); F9 stays the debug door.
   Vanilla bar composition (user asked 2026-12-23 "does vanilla have settings/quit in that
   bar?"): NO — vanilla keeps settings (cog) + exit at the BOTTOM OF THE LEFT SOCIAL RAIL
   (docs/shot-vanilla-friends-panel-rail.png); the top bar is GIFT PRESTIGE|LOADOUT TRADE
   PLAY CONTRACTS SOCIAL. Our top-bar SETTINGS/QUIT tabs are stand-ins for rail entry points
   that never build offline; when the backend responder builds the rail, drop them for parity.
   Same lane owns the bottom spinner / state-establish delay the user reports 2026-12-23:
   the backend must answer the crew/lobby push endpoints (item 6 / slice30) so the game's own
   matchmaking state machine settles and the rail draws.
   - Blink fix (verified 2026-12-23 15:36): the game's own gate collapses PRESTIGE below player
     level 50 (kismet ~423120); our 2 s keep-alive re-showing it against that writer was the
     sawtooth. showTitleBar now skips PRESTIGE keyed on the widget name (`TabBtns_Prestige`) —
     single writer = the game's gate. First attempt keyed on `Txt_Main` text was dead code
     (`tostring(FText)` = "FText: <ptr>", never the label). Live: `TabBtns_Prestige=1` stable
     across probes, no blink; other tabs keep the re-show.
   - Closed 2026-12-23: `guild_getinfo` registered (answers empty `group_list` = the kismet
     not-in-guild default; kills the Guild-text blink retry storm); boot now imports the launcher
     save (`MARAUDERS_SAVE_STATE`) so the host account serves the saved profile (107 objects).
   - Remaining on this lane (boot9, 2026-12-24): the lobby profile pull now rides the storage
     wildcard/caller-own fix (`GET /v2/storage/public` returns the 107 imported objects), GIFT is
     back (blinks), and the lobby RPC surface (masterstartfunction/playerstats/guild_getinfo) is
     fully registered — so the remaining PRESTIGE gate is the game's own level-50 XP seed lane
     (s2), not a missing op.
   - h2c/PGOS wire (2026-12-23, runs 36-41): the dll's nghttp2 stack sends `Upgrade: h2c` +
     `HTTP2-Settings` with every request; pgos-standin now honours it (101 → preface → h2 session in
     `crates/pgos-standin/src/h2.rs`, tests green). Ground truth run40: the client completes the
     SETTINGS exchange (client SETTINGS + ACK of ours + WINDOW_UPDATE) then RST_STREAMs stream 1
     WITHOUT ever sending HEADERS — the SDK never submits the request over h2, consistent with the
     dll RE verdict that its ticket fetch is never issued. run41 decoded the RST: code 5
     (STREAM_CLOSED) — the client's own nghttp2 kills its upgraded stream before submitting it, so
     no server-side framing change can complete this lane.
     Lane stays closed as a verification lane: stand-in answers h2 for parity, 1.1 path remains the
     default; one relaunch per answer variant, N≥2 boots per variant (dll post-auth progression is
     boot-nondeterministic).
   - Realtime socket (2026-12-23, exp11-18): nakama-cpp (TLS) resolves the cloud name through
     pvenet's getaddrinfo hook; the hook rewrites svc 443 -> the TLS relay port (7443, witness +
     socat OPENSSL-LISTEN -> plain gateway) because nakama's connect rides an unpatched ordinal
     slot and the resolved sockaddr must carry our port. exp17-18 witness (`scripts/realtime-probe.rs`,
     `capture/realtime-probe.log`) ground truth: full TLS1.3-capable ClientHello with correct SNI;
     relay answers a sane TLS1.3 flight (system s_client completes on 1.3 and 1.2 -> server sane);
     client then retries a second ClientHello (P-256 key_share) and closes, ~7 dials at ~2s then
     gives up. Probe-socket confounder dead: real dials, not no-bytes probes. Decomp: boost lane
     calls set_default_verify_paths + verify callback lambda; WinHTTP lane does real chain
     validation -> cert trust is live on both lanes. exp19-21: a TLS1.2-pinned terminator
     (`scripts/openssl-tls12.conf` via OPENSSL_CONF) rejects 1.3 / accepts 1.2; the client's
     517 B CH lane closes on the TLS1.2 flight after ~7 retries; a flight byte-compare proved the
     s_server vs socat flights structurally identical, so the completing pure-1.2 lane seen once
     (exp19) was client-side boot nondeterminism. `SSL_CERT_FILE=<backend cert>` (boot3-4) fixes
     the flight close (it was cert rejection): TLS1.2 completes and the WS upgrade reaches the
     gateway, 101 goes out, connection stays open — but the client then sends zero frames (boot4
     gateway telemetry) and the lobby stays establishing. Remaining lever: RE what NRtClient
     expects from the server right after the handshake (decomp FUN_18018a3b0: connect builds
     `format=protobuf` + NRtClientProtocol_Protobuf vftable); the static-OpenSSL lane honors
     SSL_CERT_FILE, so the Wine/SChannel CA path is moot for it. Profile pull (POST /v2/storage)
     unblocks when the client proceeds past the handshake.
   - boot6-9 (2026-12-24): receive-side schema proven from the real proto —
     references/nakama/.../rtapi/realtime.proto Envelope oneof field numbers, and the decomp of
     NRtClient::onTransportMessage (FUN_18018cf90) dispatches on that field number, dropping
     empty/unknown oneofs silently (why the first guessed-schema push drew nothing). ws.rs now
     pushes proto-correct match_data + match envelopes + a ping probe; boot6-9 telemetry: probes
     go out, client STILL sends zero frames — the send-side trigger is the open unknown; the
     nrtparse RE sub-session is on it.
   - boot5 (2026-12-24): settle-404 root-caused (manual backend restart lacked the launcher env:
     MARAUDERS_SAVES_DIR/MARAUDERS_SAVE_STATE/MARAUDERS_HOST_STEAM_ID) — relaunch with the env
     contract gives pvecp settle 200s and the top-bar GIFT. NRtClient RE landed: the client waits
     for a SERVER-FIRST match handshake Response (MatchData f1, match_id f2, presences f3 with
     user_id/status/handle/platform/online/invisible/avatar/userdata); ws.rs now pushes that
     envelope (hand-rolled protobuf codec, 113 tests green) unprompted after the 101 and logs a
     wire-walk of any inbound binary frame. boot5 telemetry: REST flow advances (steam auth ->
     GET /v2/storage/public -> /v2/account -> getbuildinfo -> /ws?format=protobuf) but the client
     STILL sends zero frames after the push -> receive-path schema/gate mismatch. Focused RE
     sub-session (nrtparse) dispatched on the WS receive handler + PGOS OnWsMsgReceived.
   - Save-authority state (updated 2026-12-24 boot9): `backend/state.json` IS imported into the
     host account's storage at boot (MARAUDERS_SAVE_STATE) and the saves API is live when
     MARAUDERS_SAVES_DIR is set (settle 200s on boot5). The client's lobby profile pull now
     returns (storage wildcard + caller-own fix; 107 objects verified via curl). Remaining gap:
     the XP-for-level-50 curve is unknown — calibrate empirically via masterstartfunction
     playerstats / GetPlayersLevel, then seed (lane s2) so PRESTIGE shows natively.
   - boot12-13 (2026-12-24): XP seeded to 211030 (level 50 on the game's own curve) AND the
     list-order fix landed (playerstats rides the client's single limit=100 page-1). The mod's
     live probe still reads `GetPlayersLevel()=0`: the client never loads the XP into player
     state from the REST pull — the profile sync rides the realtime session, which the client
     never completes. PRESTIGE and the lobby-establish latency are both downstream of h3
     (nrtparse send-side trigger); the seed is necessary but not sufficient.
   - boot14-15 (2026-12-24): h3 narrowed by direct RE + live telemetry. (a) WS upgrade headers
     captured: clean RFC6455, NO Sec-WebSocket-Protocol, UA "Nakama C++ 2.5.0",
     GET /ws?token=...&status=true&format=protobuf — subprotocol hypothesis dead. (b) The client's
     receive dispatch (FUN_18018cf90 if/else chain) equals the vendor proto's oneof numbers:
     11,5,10,14,18,20,23,27,30,31,34,39,42,44,47,48,50 — but NOT match(12), NOT ping(32), NOT
     channel(2): our earlier match+ping probes were "Unknown message received" -> onTransportError.
     (c) NRtClient has NO onTransportConnected callback and its send path (FUN_18018af70) is an
     ungated queue insert: the client's first frame is an explicit game-API call, never a transport
     event. (d) E1 experiment (boot-15): handshake-only push (dispatched case-14 frame only) —
     client STILL sends zero frames; unknown-frame/error-state hypothesis dead; the lobby idles
     silent by design. (e) The client never issues a REST self-storage read (sequence is
     authenticate -> GET /v2/account -> GET /v2/storage/public -> WS, then silence + settle
     heartbeats only). (f) The EXE registers a UE "Nakama" subsystem (FUN_14060f670, wide-string
     L"Nakama") over createDefaultClient boot glue (FUN_1408ede70: NLogger::init + client). Next
     h3 target: the Nakama subsystem vtable / its BP event surface — what the lobby listens to for
     profile/level — and the native GetPlayersLevel feed; nrtparse sub-session still open.
   - boot20-21 (2026-12-23 evening, user at the screen): playtest closed two user reports
     (PLAYTEST Follow-up 13). (a) Spacegate digit glitch: raidtime.lua was fighting the HUD's own
     ~1 Hz rewrite with a value recomputed from the game's moving TimeTillEvacSpawn; default gate
     now writes nothing, configured gate counts from a captured baseline at <=1 Hz; verified
     monotonic (3:40 -> 3:36). (b) "2 objectives at spawn" = the game's own two inspect-type raid
     missions (A8_SpaceInvader, K19_LostFound) dumped live via bridge/dir_eval.lua — vanilla
     parity, o1 lane separate. (c) "8 fps is the machine baseline" was WRONG and is withdrawn
     (2026-12-23 night, user challenge): boot-23 clean-boot measurement shows the menu at ~70
     ticks/10 s with all debug flags removed; the low-fps boots had agent instrumentation in
     them. See the fps root-cause bullet below and PLAYTEST Follow-up 14.
     (d) Input lane: XDG portal exposes InputCapture v2 + RemoteDesktop (capabilities 7,
     ConnectToEIS) — sanctioned Wayland input path verified live; Rust portal driver is the next
     input item. (e) Gotchas: UE4SS log clock ~62 min behind wall under Wineland; dir_eval.lua is
     the one-shot in-raid eval hook.
   - h3 addendum (same night, post-report RE pass): the profile/level feed is now localized.
     (a) The lobby BP (pak-extracted/functions/mainmenu_kismet_disasm.txt) calls
     GetPlayersLevel + GetXPForLevel as FinalFunctions on SIGISPlayerController; the PRESTIGE-side
     gate is level >= 10 (GreaterEqual 10 -> Border_GuildCreateBlocker visibility) and the rank
     text is Conv_IntToText(level+1) with a GetXPForLevel curve. (b) Those names exist NOWHERE in
     the EXE decomp bodies and nakama-cpp.dll's getLevel/setLevel are NLogSinkInterface (log
     level) — so the level is game-internal native state, not a nakama export. (c) Live probe via
     dir_eval: pc:GetPlayersLevel() == 0 and GetXPForLevel(0) == 0 in-raid (boot-21) — the native
     call surface works from the mod; the value simply never gets populated offline. (d) The
     subsystem registration FUN_14060f670 writes a small vtable (PTR_FUN_14454f198/144053610 +
     LAB_140b2c070). (e) Boot-23 night RE pass: FUN_1408ee0e0 = client init (default host
     127.0.0.1:443, hardcoded key, createDefaultClient → subsystem+0xfd0) and it registers a 0.1 s
     pump FUN_1408ee800 (client vtable+0x28); send side = pump + explicit game-API calls. The EXE
     references named Nakama:: APIs ONLY in that init path; everything later goes through the
     client handle. The main-menu kismet graph does NOT call storage: its Nakama surface is
     account/crew pulls (NakamaMyCurrentCrew x49, NakamaAccountInfo_MyAccount x18, NakamaRefresh,
     NakamaBP_SetPlayerReadyNotReady); the storage reflection surface
     (NakamaStorageObjectListSIG) exists but no menu graph calls it. nakama-cpp.dll has NAccount
     but no crew class → crew is a game/PGOS layer over nakama. The EOS ExternalAccountInfo bodies
     (140c8ca10..cf50) are red herrings. (f) Boot-25 wire probe (SSL_CERT_FILE restored — the
     boot-23/24 relaunches had dropped it and the realtime lane died on cert rejection; the witness
     showed 517B ClientHello → server flight → c2s eof on those boots): with the cert env back, the
     WS upgrade completes, ws.rs pushes land, and for the first time the client SENDS app-data
     frames. Yet firing the game's own crew/account pulls (FORCE_CrewDataUpdate_NoCaptainCheck /
     PGOS_RefreshMyCurrentCrewInfo / New_RefreshCrewInfo_OldSystem, all ok=true) produces ZERO
     client-originated REST/RPC traffic, dead session or live. The client's data flow is push-only:
     the backend-owned feed for s2/PRESTIGE must be server-push envelopes on the open realtime
     session (or storage the client reads once at boot), not endpoints it asks for. Next h3 step:
     identify which realtime oneof/notification shape the PGOS layer uses for profile/level sync
     (nrtparse / pgos OnWsMsgReceived handlers), then ws.rs pushes the seeded level-50 XP in that
     shape.
   - h3 receive-dispatch mapping BANKED (2026-12-24 night, saved C on the RE branch;
     `exe-re-specs/h3-receive-dispatch-mapping-2026-12-24.md`): oneof 5 = NChannelMessage
     (channel rides 5, not 2), 10 = channel presence, 11 = ERROR case (not a data carrier),
     14 = the case our handshake envelope rides (listener vtable+0x38), 18 = NNotification
     vectors (the custom-content carrier), 20 = NMatchmakerMatched; 12/32 confirmed NOT
     dispatched (the match/ping probes are dead weight). run42 wire verdict for slice30 m1:
     the HTTP lane stalls on BOTH group fills (auth → kvdata → group poll → auth retry; no
     dsm/ticket/wsproxy) — the acceptance wall is exe/BP state, so no more shape cycles on
     the stand-in HTTP lane. Next bounded h3 step: parser bodies FUN_18003a120/FUN_18003a1a0
     + the EXE-side listener the PGOS layer registers, then ws.rs pushes the seeded level-50
     XP in the proven shape.
   - boot26 (2026-12-23 late, autonomous): wire-shape fix + live re-verify. (a) Golden
     masterstartfunction shape BANKED from upstream backend/seed.json: records {key, value} with
     value a PARSED object {"value": "..."}; imported saves carry the game writer's stringified
     form, so the old as-is passthrough silently dropped every row. collection_kv now unwraps
     string rows (95cfeb6c, 113 tests green). (b) The live backend process carried NO env
     contract (no MARAUDERS_SAVES_DIR / SAVE_STATE / HOST_STEAM_ID) — relaunched with the
     launcher's env set. (c) Live boot via bridge/auto_play.txt title-drop: GIFT tab STABLE in
     the top bar across two captures (no blink); PRESTIGE still absent; bar reads $0 / LVL 0.
     (d) This boot's client sequence: auth -> storage/public -> account -> WS upgrade -> our
     pushes -> silence + settle heartbeats only; masterstartfunction NOT called at lobby boot —
     the wire fix is necessary, not sufficient; the displayed numbers stay downstream of h3.
     (e) h3 RE dispatched as a sub-session; findings bank to
     exe-re-specs/h3-profile-feed-findings.md (the doc the pending lane referenced never existed
     — the earlier nrtparse results were never banked).
   - fps root cause (user challenge, boot-22): the 4-8 fps was NOT a clean machine baseline. Two
     agent artifacts were real and are removed/fixed: bridge/profile_on (my profiler flag, wrote
     multi-MB every 10 s on GameThread) and splash.lua gatePlay's FindAllOf("SIGIS_LoginWidget_C")
     at 4 Hz forever (~1/3 of GameThread; its stop condition never fires offline). gatePlay now
     stops at the raid world / 120 s and runs 1 Hz. The boot-22 "~5 fps still" reading was taken
     with instrumentation still present and is WITHDRAWN (user: the drop is me leaving debug/Lua
     logs running, not wine/linux). boot-23 (2026-12-23 ~19:36 wall): removed the last debug
     flags (capture_on, pgos_api_dump_on, pgos_drive_on, region_probe, cluster_dump) and measured
     clean — the mod's own frames line reads ~695 ticks/10 s on the menu, director Lua ~4% of one
     core. The one remaining hot item was mine: splash.clickPlay's 10 Hz beat reran
     FindAllOf("SIGIS_LoginWidget_C") whenever the cached loginPath was stale (92 scans/10 s ≈
     25% of GameThread). Fixed with a 2 s rate-limited findLogin(); boot-24 verifies. Boot-22
     native-spin probes (gpu_busy 13%, sockets clean, eu-stack inside the exe image) stay an
     UNVERIFIED hypothesis lane, re-opened only if a zero-instrumentation boot still shows
     saturation. T9 upscaler scope restated by the user: an OVERLAY product (OptiScaler/ReShade/
     AMD NR kind) living inside the Marauders-PvE settings + F9 + launcher functions — a build
     lane, not a cvar toggle.

10. **Config JSON migration (j1)** — the user's repeat ask ("why are we still using txt ...
    wouldnt json be better?"). Landed 2026-12-24: `config/settings.json` is the source of truth
    for the server-ops surface (backend address, socket/console/punch ports, host_steam_id,
    gate_time); launcher reads via load_settings() (JSON first, txt fallback) and writes via
    save_settings() which compiles the legacy txt views (bridge/backend.txt for pvenet.c,
    bridge/server.txt, config/gate_time.txt for raidtime.lua) so C/Lua consumers that cannot
   parse JSON keep working. Slice 2 (2026-12-24): the pve-bridge AI wire moved to JSON-lines —
    `steps.jsonl` (Rust→mod) dual-written beside the `steps.txt` view, `feed.jsonl` (mod→Rust)
    primary with `feed.txt` read-both fallback; 5 tests green. cmd.txt/out.txt stay text (the
    send.sh interactive relay, not config).
11. **Hangar owned-ships feed** — user report 2026-12-23: the hangar shows no purchased ships.
    The game's list builder is `SIGIS_ShipManagement_Widget::Refresh_List`
    (mainmenu_kismet_disasm.txt:104131); the seeded `backend/loadout.json` carries gear rows but
    zero `*_Ship` rows and the backend seeds no ship ownership at all. Fix = backend seeds owned
    ships in the row/save shape the widget reads, game builds the list itself (vanilla parity).
    First RE the ownership source — the kismet builder collapses into ExecuteUbergraph ints.
    Same backend account-data family as item 9 / the h3 push lane.
    RE progress 2026-12-23: `GetShips` is a native FinalFunction on **MenuPlayerController_C**
    (kismet 53943: DynamicCast MenuPlayerController_C -> GetShips(-262)); backend `state.json`
    has `storage.playerstats.shipsleft` but NO owned-ships array; the native GetShips body is not
    in the decomp shards. Capability confirmed against the shipped DLL export table:
    `FindFirstOf`, `HookProcessEvent`, `UObject::ProcessEvent` all exported -> spike v2 = live
    observe/dump the ship list through the native door (ProcessEvent hook logs the game's own
    GetShips sequence when the hangar opens; backend then seeds the discovered source).
    Spike v2 LIVE 2026-12-23 (dll ce7947fe): the loader installs the ProcessEvent detour itself
    at startup (UnrealInitializer.cpp:485); the mod pushes pre/post callbacks into the EXPORTED
    callback vectors — shipped element type is `std::function` per the export table, while uf
    master drifted to raw-pointer declarations and the pinned UEPseudo commit is no longer
    publicly fetchable, so the mod skips their Hooks.hpp via its include guard and declares the
    shipped shape. Boot pre-builds and OBSERVES the hangar widget family (SIGIS_ShipWidget_C
    StarterShip, SIGIS_ShipAttachmentSlots/Row, SIGIS_ShipStatsRow_SubWiget Stat1-7,
    SIGIS_ShipShopWidget) but `GetShips` has NOT fired yet: the list refresh runs when the
    hangar screen is actually opened (main menu is mouse-only — Enter does nothing; synthetic
    pointer warps unreliable -> user clicks PLAY to trigger). Evidence:
    native/cppmod-spike/spike2-observations-2026-12-23.log.
    Shop feed FOUND 2026-12-23 night (user report: shop panel reads "SHIP SHOP / RESTOCK IN
    ... / NONE FOR SALE / WAIT TILL RESTOCK"; user's read confirmed — the shop stock is
    server-owned). Evidence chain: (a) spike v2 live log has ZERO GetShips /
    GetAvailbleShipsToBuy / ship-RPC calls even with the ship page open — the page sits in
    its widget empty-state default; (b) exe string table names the feed: server->client pushes
    `ClientShowShopInventory` / `Client_AddShopItem` / `Client_RemoveShopItem`, native
    `GetAvailbleShipsToBuy` (-316 on MenuPlayerController_C) returns the local cache member
    `CurrentShipsAvailible` (FName-adjacent to `Refreshshipshop`), buys go through
    `BuyShipFromShipShop`, restock clock via `AwsN_GetServerTimeShop` (already registered in
    game_rpc.rs), `ENakItemAction::BuyShipItem` exists; (c) kismet: the inventory widget's
    shop refresh calls GetAvailbleShipsToBuy, `length <= 0` shows `SizeBox_NoShipsForSale`,
    rows read the CLIENT-side `DT_ShipInfo` catalog and price-check `MenuPlayerController.Cash`
    (so the catalog is vanilla client data; only the "for sale" rotation is backend-owned);
    (d) backend log: shop-page open bursts storage PUTs + 2x
    `GET /v2/storage/public?limit=100&user_id=` (public-read channel, route returns
    permission_read objects — seedable); storage doc has no shop/owned-ships collection and
    offline owned-ships default to Rustbucket without any server call.
    BLOCKER (payload shape): the Client_ push handlers are native in the exe; the open
    framework's reflection API does NOT link against the shipped loader (export table is a
    different vintage: `ForEachProperty/Function` take no callable and return a
    `Generator<T>`, `GetClass`/`GetOuter` unexported) — spike v3 reflection-dump attempt
    failed LNK2019 (run 51437234143; f163bd56/25a6fd2c recorded). h3 push-shape findings file
    still absent. NEXT: targeted Ghidra decompile of the two push handlers (xref the
    `Client_AddShopItem` / `ClientShowShopInventory` FName strings in the existing marauders122
    DB; small funcs, RAM-aware, only when the game is not being played) to recover the payload
    keys, then the backend implements the push family + `BuyShipFromShipShop` + owned-ships
    seed in the discovered shape (vanilla parity: backend owns the feed, the game builds the UI).
    UPSTREAM ANSWER 2026-12-23 night (user: "how does upstream get this?"): they DON'T. Upstream
    `master` has `backend/nakama_standin.py` (storage echo + settle logic) + `backend/seed.json`
    (account/cosequipped/inventory/playerstats incl. `shipsleft` = dash-joined DT_ShipInfo rows,
    `shiprotation` = last-restock date). ZERO shop/ship-shop handling anywhere in their mods,
    tools, launcher, or docs — their offline build leaves the rotating shop in its default state.
    Owned ships in their stand-in are inventory objects whose value contains `_Ship-`
    (stand-in lines 389-400: SET AS ACTIVE SHIP writes equip true). So the grounded owned-ships
    shape = inventory `_Ship-` items; the shop rotation stays native-gated (restock timer /
    Client_ pushes) unless the Ghidra lane lands. NEXT EMPIRICAL STEP: capture the game's own
    ship-item write (hangar SET AS ACTIVE / USE button PUTs the item to /v2/storage) to get a
    real `_Ship-` value sample, then backend-seed owned ships in that exact shape.
    Prestige slot-unlock screen captured 2026-12-23 (user clicked the + on Slots 0/3): popup
    "SHIP SLOTS PRESTIGE UNLOCKS — Spend Prestige Points To Permanently Increase Your Ship
    Storage Slots", balance 0, three "1 EXTRA SHIP SLOT" cards at 5/10/20 pts. Kismet:
    `PrestigeUnlocks_Widget::RefreshPrestigePointsMenu` sets `Txt_AvailablePrestigePoints` from
    native `GetPrestige` (-64 on the controller); UNLOCK buttons call `UnlockPrestigeUnlock`
    (-66); rows come from the client-side `DT_PrestigeUnlockInfo` catalog; `SIGIS_MainOverlay`
    owns `CalculateAndGiveNextLevelPrestigePoints` + `PrestigePointsCurve` (prestige XP curve).
    Balance reads 0 because our storage carries NO prestige key (`playerstats.points`=9 is a
    different stat) — another backend-owned account surface in this lane / lobby-parity feed.
    Same capture: shop restock timer renders "***" while the feed is empty (client cannot
    compute a countdown without `CurrentShipsAvailible`), and MY SHIPS draws the active-ship
    detail card (RUSTBUCKET, from the loadout) while the owned/custom list stays
    "NO CUSTOM SHIPS / 0/3 slots" — consistent with the missing `_Ship-` inventory items.
    Capture hygiene confirmed: `capture/` is git-ignored (.gitignore:9), never tracked, never
    pushed to GitHub.
    HANDLER TABLE LOCATED 2026-12-23 night via two-hop string xref on the marauders122 Ghidra DB
    (`scripts/ghidra-query/share/XrefStrings.java`; evidence
    `exe-re-specs/disasm/shop-xref-2026-12-23.txt`): the exe carries (name_ptr, handler_ptr)
    pair tables — Client_AddShopItem -> FUN_140a62710 (6-param thunk), Client_RemoveShopItem ->
    FUN_140a63970 (1 param), ClientShowShopInventory -> 0x1418f3920 (NOT in saved-C sweep or
    recovery shards; targeted retry needed), BuyShipFromShipShop -> FUN_140a73170 (1 param),
    GetSecondsTillShipShopRefresh -> FUN_140a764b0 (no params, returns int4). Saved C for 4/5
    handlers is already banked in the `full-decomp` sweep and shows the UE native-RPC
    marshalling pattern (per-param type-getter reads -> vtable dispatch). Kismet pins
    BuyShipFromShipShop's single param = `ShipDTName` (a DT_ShipInfo row name) and reveals native
    `GetPresigeShipSizeIncrease` (-328 on MenuPlayerController_C — the game's own typo) as the
    slot-count source the hangar compares against GetShips length; that plus the missing
    prestige-points key explains the "Slots 0/3" + 0-balance unlock screen. The Client_ push
    names appear in NO kismet script (pure native notification handlers), so the exact push
    payload param names remain open; next empirical step = trace the table-reading dispatcher
    (hop-3 xref) or a live-game UFunction param dump.
    PARAM TYPES DECODED 2026-12-23 night (banked saved-C, no new runs): the handler type-getters
    are UE property singletons — FUN_141c2a250=L"FStrProperty", FUN_141c29d80=L"FNameProperty",
    FUN_141c298b0=L"FIntProperty", FUN_141c2a300=L"FStructProperty" — so Client_AddShopItem reads
    (FString, FName, int, int, FString, Struct) positionally from the payload stream;
    Client_RemoveShopItem=(FString); BuyShipFromShipShop=(FName); GetSecondsTillShipShopRefresh
    =() -> int. masterstartfunction parser FUN_140915320 (banked) reads keys servertime,
    raidertime, prestige, cosequip, playerstats, gifts — our reply already carries all six;
    "prestige" must be an ARRAY of 80-byte records (5 wide-string fields; consumer FUN_14093ca00
    keys one field "presunlocks"); our empty {} = zero unlocks, consistent with the 0-point
    screen. OPEN for backend work: the six-push payload key names (dispatcher trace) and the
    prestige-record field meanings (for seeding real slot unlocks); both have concrete next
    probes in the banked saved-C.

## Standing rules

- All tooling in Rust. No Python, no questions.
- Docs + commit + push as we go. Push destinations: the Zeroradiance fork only
  (`rust-backend` / `linux-launcher` / `reverse-engineering`). NEVER push to upstream
  HaywireHayley/Marauders-PvE.
- ONE game instance; the agent may launch/close/drive the game autonomously.
- Vanilla parity: service-gated features belong in the backend, not mod widget hacks.
  Upstream Lua stays untouched; our sync path is a file-level overlay, never a git merge.
- Before touching a system: read upstream `AGENTS.md` / `AI_DESIGN.md` /
  `docs/KNOWN_ISSUES.md` / `docs/notes/` / `docs/internals/` + decomp artifacts + existing
  mod patterns first — AUTOMATICALLY at the start of every work item, not when asked.
- **DECOMP-FIRST, inside the working turn:** every game-behavior question (UI, state, network,
  native handlers, payload shapes) is answered from the banked artifacts BEFORE any hypothesis
  or queued step: grep `exe-re-specs/disasm/full-decomp/` saved C (names appear as WIDE
  `L"..."` literals — try loose fragments too), `pak-extracted` kismet disasm, names census;
  trace string→code with `scripts/ghidra-query/share/XrefStrings.java` against the marauders122
  DB (minutes). New decompile runs only after these are exhausted. (User rebukes 2026-12-22/23:
  "you should be doing it automatically", "why are you not checking the decomp data while
  working on our stuff".)

## Branch map

| branch | carries |
|---|---|
| `rust-backend` | the backend port + this branch's docs (this repo's default working branch) |
| `linux-launcher` | game mod, launcher, pvemode scripts (the offline/PvE playtest surface) |
| `reverse-engineering` | Ghidra decomp artifacts, pak extracts, the 78-RPC specs (orphan branch) |
| `main` | local-only history, no remote |