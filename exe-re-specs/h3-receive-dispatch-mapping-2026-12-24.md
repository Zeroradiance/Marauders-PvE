# h3 — NRtClient receive-dispatch mapping (banked 2026-12-24 night)

Source: `origin/reverse-engineering` branch,
`exe-re-specs/disasm/dll-decomp/nakama-cpp.dll/decomp-all-000.jsonl`,
functions `FUN_180186f80` (NRtClient ctor: wires the transport callbacks) and
`FUN_18018cf90` (`NRtClient::onTransportMessage`, 4687 bytes). Read from saved C;
no new decompile runs.

## What the ctor wires (FUN_180186f80)

The transport's slot at +200 (bytes offset, as wired) receives
`FUN_18018cf90` — the receive dispatch. Slots +0x8, +0x88, +0x48 take the
message/disconnect handlers; the game attaches its own listener object later
(`param_1+0x30` in the dispatch is that listener).

## Receive dispatch case table (FUN_18018cf90, `local_1c4` = Envelope oneof code)

| oneof code | parsed type (saved C) | listener vtable slot | meaning |
|---|---|---|---|
| 11 (0xb) | NRtError string path | +0x18 | **error** case — logged `onTransportMessage` Error, NOT a data carrier |
| 5 | `NChannelMessage` (FUN_1800396b0) | +0x20 | channel message — channel rides code 5, NOT 2 |
| 10 | `NChannelPresenceEvent` (FUN_180039950) | +0x28 | channel presence |
| 14 (0xe) | FUN_18003a120 parser | +0x38 | **the case our ws.rs handshake envelope rides** (field 14) |
| 18 (0x12) | FUN_18003a1a0 parser, two `NNotification` vectors (0x88-byte records) | +0x40 | notifications carrier — the custom-content push shape |
| 20 (0x14) | `NMatchmakerMatched` (FUN_18003a1f0) | +0x30 | matchmaker matched |

Not dispatched at all (consistent with boot14-15 "Unknown message received" →
onTransportError): 12 (match), 32 (ping), 2. The boot-13/14-15 "accepted" list
(11,5,10,14,18,20,23,27,30,31,34,39,42,44,47,48,50) is confirmed, with the
correction that 11 is the error case and channel is 5.

## Consequences for the h3 lane

1. The ws.rs handshake push (oneof 14) lands in a real dispatched case — good;
   the match/ping probes (12/32) are confirmed dead weight and stay only as
   telemetry noise unless removed.
2. A profile/level/crew sync push must ride an ACCEPTED case. The two live
   candidates: 14 (what the handshake rides; parser FUN_18003a120 unread) and
   18 (NNotification vectors — nakama's custom-content carrier). Which one the
   PGOS/game layer actually consumes is decided by the listener the GAME
   registers (EXE side), not by nakama-cpp.dll.
3. Next bounded RE steps (all in banked saved C, no new runs):
   a. FUN_18003a120 + FUN_18003a1a0 parser bodies (same jsonl) — recover the
      wire keys each case reads.
   b. The EXE-side listener implementation (the PGOS `OnWsMsgReceived` handler
      named in the boot-25 addendum) — which vtable slot the game fills and
      what it forwards to the PGOS layer.
   c. Only then: ws.rs pushes the seeded level-50 XP in the proven shape.

## Parser-body probe (same night — do NOT re-read these two)

Both case parsers are thin dispatchers over ALREADY-PARSED protobuf structs
(generated-code offsets), not raw wire-key readers:

- `FUN_18003a1a0` (case 18, 65 bytes): reads the nested oneof tag at +0x40 →
  `FUN_18003b140`; two sub-list parsers `FUN_180037d90` at +0x10 / +0x28.
  So case 18 is a nested oneof (the notifications envelope carries two lists).
- `FUN_18003a120` (case 14, 97 bytes): oneof tag at +0x10 → `FUN_18003b140`;
  string at +0x28; sub-parser `FUN_18003afa0` at +0x20; tag at +0x18.

Consequence: the wire keys live in the generated protobuf for the nested types,
so the next hop is (a) the right proto vintage — upstream nakama
`rtapi/realtime.proto` 404'd on both main and master on 2026-12-24 (repo layout
changed; try tags / the nakama-cpp client repo) — and (b) the EXE-side listener
the PGOS layer registers (which vtable slot it fills and what it forwards).
Until (b) is known, a case-18 push is a superset guess like the dsm fills were;
the accepted-case table above is the solid ground.

## Wire cross-check (run42, capture/pgos-wire-run42.log)

The m1 HTTP responder lane stalls identically on both group fills: per boot
auth → kvdata×2 → get_group_list poll (~30 s cadence, Seq climbs) → auth retry;
no dsm / get_gme_ticket / wsproxy dials ever. The acceptance wall is exe/BP
state (slice31 §3o/§3p), not response fields — no more shape cycles on the
stand-in HTTP lane.