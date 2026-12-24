# h3 realtime — proto vintage pass (2026-12-24)

Companion to `h3-receive-dispatch-mapping-2026-12-24.md` (the saved-C oneof table from
FUN_18018cf90). This pass pins the message shapes the dispatched cases carry.

## Sources (fetched 2026-12-24, Apache-2.0, in `references/nakama-cpp-core-rt/`)

- `NRtClientProtocol_Protobuf.h` — thin serialize/parse wrapper; proves nakama-cpp's RT
  layer is protobuf-generated-message driven (no hand-rolled wire format).
- `NChannelMessage.h` / `NChannelMessageList.h` — field shape of the case-5 payload.
- `NRtClientListenerInterface.h` — the full client event surface (16 callbacks), which is
  the upstream mirror of the server RT envelope's oneof.

The Go server repo's `rtapi/realtime.proto` remains unobtainable (nakama repo restructured;
code-search for `message NChannelMessage` / `message NMatchmakerMatched` returns empty).
The vintage therefore stands on nakama-cpp's data classes + the saved-C dispatch table;
the two agree on every dispatched case's message family.

## Mapping (saved-C oneof case → nakama-cpp data class)

| oneof case | saved-C name (FUN_18018cf90) | nakama-cpp data class | dispatched? |
|---|---|---|---|
| 5  | NChannelMessage        | `NChannelMessage` (fields: channelId, messageId, code, senderId, username, content, createTime, updateTime, persistent, roomName, groupId, userIdOne, userIdTwo) | yes |
| 10 | NChannelPresenceEvent  | `NChannelPresenceEvent` (rtdata header) | yes |
| 11 | error                  | `NRtError` (rtdata header) | yes |
| 14 | handshake case         | (link/handshake reply; not a listener callback) | yes |
| 18 | NNotification vectors  | `NNotificationList` | yes |
| 20 | NMatchmakerMatched     | `NMatchmakerMatched` (rtdata header) | yes |
| 12, 32 | (undispatched)      | `NMatchData` / party family exist upstream but the game's receive dispatch ignores them | NO |

The listener interface additionally names `NMatchData`, `NMatchPresenceEvent`, and the
whole party family (`NParty*`, `NStatusPresenceEvent`, `NStreamPresenceEvent`,
`NStreamData`) — none of which the game's saved-C receive dispatch reaches. That is the
wire-side confirmation that the PGOS layer only consumes the six cases above.

## What this buys for ws.rs (level-50 XP seed push)

- The envelope oneof numbers are already wire-proven (the game's own dial receives these
  cases): push case 5 (NChannelMessage) or case 20 (NMatchmakerMatched) per the proven
  shape from run42's observed auth → kvdata → poll sequence.
- Inner payload field names/types for case 5 are pinned by `NChannelMessage.h`; the exact
  inner proto field NUMBERS still need one definitive hop: the protobuf descriptor the
  generated code embeds (exe `.rdata` / pgos dll), not the vanished .proto. Bounded next
  hop if a seed push misparses; for shape-matching the data class is sufficient.

## Open (unchanged)

- EXE-side listener the PGOS layer registers (who consumes case 5/20 after dispatch) —
  still parked behind the descriptor hop if needed.