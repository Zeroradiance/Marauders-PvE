# Crew-side design — the friends→crew half of lane 4 (design pass 2026-12-23)

Lane 4 steps 1-3 landed the friend half (host seed, `you=` line, accepted friend
edges in the feed). This note is the design pass for the crew half: what exists,
what "friends→crew" means in each world we play in, and the order the increments
land in. No code was added by this pass — two of the three increments below would
be dead plumbing until a consumer exists.

## What exists today

**The mod's crew is local.** `hire.lua` (F11, `MAX_CREW = 3`) hires AI stand-ins
into `D.crew` (persisted in config); `crewlobby.lua` shows them on the hangar's
three crew stands and in the crew slots (portraits from the photo booth, meshes
learned once per kit row from a hidden donor); `crew.lua` makes them AI teammates
in a raid. Nothing here touches the backend.

**The backend's crew surface is service-gated and already answered.** The game's
own crew RPCs are wired in `game_rpc.rs` (tested): `AwsN_SetCrewMyLook`,
`AwsN_PollCrewInfo`, `AwsN_Start/StopPollCrewInfo` over nakama-core's crew-look
and poll state. The group store (nakama-match, "the persistent crew") and the
friend graph (FriendStore, feeding `friend=`/`you=` lines) exist. So the
vanilla-parity rule holds: the service-gated crew UI is a backend answer, not a
mod widget hack.

**The rail is feed-based.** `bridge/social.txt` (`friend=`, `you=`, `mail=`) →
`pvesocial.lua`. The wire lane is CLOSED (HANDOFF.md), so any crew information
the mod shows offline arrives on this contract or not at all.

## What "friends→crew" means, split by world

1. **Offline / PvE (bots).** Crewmates are AI stand-ins by nature — there is no
   remote human to crew. "A friend becomes crew" here is cosmetic: a friend could
   occupy a crew slot as a stand-in wearing their own look (the photo booth and
   donor-mesh cache already render any person's kit). No backend change needed.
   Low value; build only if asked.

2. **Co-op (real players).** Crew = backend group membership. The joiner's lobby
   should show the host's crew, and an invite→accept should move a friend edge
   into the group. Backend parts exist (group store, friend edges, crew-look
   RPCs); missing: (a) the invite/accept mutation that flips a friend into a
   group member, (b) a mod-side consumer list — the bounded shape is `crew=NAME`
   feed lines that `crewlobby.lua` merges into the slots, stand-ins filling the
   rest.

## Order the increments land in

1. **Nothing now.** `crew=` lines without a mod consumer are dead plumbing; the
   invite/accept flip is only interesting once the co-op leg is real. The co-op
   leg is raid-gated playtest work (the join path itself is proven: the `join`
   verb, `scripts/launch-joiner.ps1`).
2. **When the co-op leg is proven (or asked for as a backend slice):** the
   invite/accept flip — FriendStore edge → group membership — is a backend-only,
   testable-without-the-game slice. Land it with the `crew=` feed lines in the
   same increment so both halves meet a consumer at once.
3. **Only if asked:** the offline cosmetic slice (friend-as-stand-in crew slots).

Recon sources: `mods/PvEDirector/Scripts/{crewlobby,lobby,hire,main}.lua`,
`crates/nakama-server/src/game_rpc.rs`, `crates/nakama-core/src/lib.rs`,
`crates/nakama-match/src/lib.rs`, `crates/nakama-server/src/social_feed.rs`.
## How the original game's crew screen works (checked 2026-12-25)

Sources: lobby blueprints (`../../pak-extracted/functions/mainmenu_kismet_disasm.txt`, `SIGIS_MenuMain`) and the
`pgos_client.dll` decompile (`../../exe-re-specs/disasm/dll-decomp/`).

Read from the game's code:
- `PGOS_RefreshMyCurrentCrewInfo`: in a party when `GetPartyInfomation` is true; captain when
  `GetMyPGOSPlayerID == leader.player_id`. `leader` and each `members[]` entry are player objects
  (`FUN_180072920`), not ids. The counter is `members / max`.
- `PGOS_CrewOrCaptainView`: captain sees START MATCHMAKING, mode and region buttons, DISBAND CREW; a member sees
  READY, LEAVE CREW, and mode and region as text.
- Slots are filled from the members without you; the rest are cleared to their empty state.
- DISBAND/LEAVE call `/party/dismiss` / `/party/leave` with the party id and refresh on success. For these, invite,
  kick and transfer, the reply's `body` must be `null`.
- Pushes the SDK knows (`FUN_180138500`): member joined, member left, dismissed, leader transferred, inviting,
  custom data changed. There is no "declined" push; an invite success only prints "InviteSent" to the log, and a
  failure prints "BAD REQUEST?" to the log.

Not provable from these (native game code or the lost server): whether the original server listed the creator in
`members` (the client expects it: it removes itself from the list), when the game forgets its party after
leave/dismiss, and what the friends overlay shows for a declined or expired invite.

Upstream PvE (`upstream/master`, checked 2026-12-25) has no `/party/*` server at all, so it says nothing about the
replies. It does show the normal offline lobby: you are "captain of a crew of one" with START MATCHMAKING
(`docs/notes/space.md`), the game never completing the crew path; the three visible slots are Slot01-03 (Slot04 is
collapsed) and the mod's "+" opens hiring, crew max 3 hires (`docs/notes/crew.md`). Crew size: the game itself asks
`/party/create` for `max_player` 5 (wire log), while its help text says you plus up to 3 others.
