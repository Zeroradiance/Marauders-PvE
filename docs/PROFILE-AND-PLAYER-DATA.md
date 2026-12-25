# Profile and player data: how the game loads and saves it

Each point is **proven** (read in the decompile, pak or a log) or **guess**. Sources: `exe-re-specs/disasm/full-decomp/`,
`pak-extracted/misc/kismet_disasm.txt`, `pak-extracted/levels/payloads_out_v2/payloads.jsonl`, `backend/nakama.log`,
upstream `backend/nakama_standin.py`. No game files are committed.

## Reply formats

- **Proven:** the game parses Nakama REST replies as protobuf JSON and drops a whole reply on a wrong type.
  `api.StorageObject.value` and `api.Rpc.payload` are strings, times are RFC3339 strings, permissions are integers.
- **Proven (captured):** an RPC request body is a JSON string that holds the arguments.

## The load chain

1. **Proven:** authenticate, then account and `storage/public`.
2. **Proven:** the public-storage handler `FUN_14093bb50` sends `getbuildinfo` (`FUN_1409322a0`); its reply handler
   `FUN_14091c2d0` fires the title's version, maintenance and ban delegates.
3. **Proven:** `social/created` (`POST /v2/storage`) is read; `FUN_140970be0` creates it if missing
   (`FUN_140926010`), else `FUN_14092af80` to `FUN_14092b160` sends `masterstartfunction` and, 0.6 s later, lists
   the inventory.
4. **Proven:** `masterstartfunction`'s reply goes `FUN_1409706d0` to `FUN_140915320` (server time, raider time,
   prestige, cosmetics, playerstats, gifts, messages) to `FUN_140943300` and `FUN_1409d5360`, which reads deaths,
   escapes and kills and writes them to PGOS kvdata (`SetMyKVData`, `FUN_140967f40`).
5. **Proven (in game, 2026-12-25):** the title's real PLAY handler starts step 3. After it, header money, skill
   points and level match the save. Calling `WaitingForLogIn()` from a probe is not the same and loads nothing.
6. **Proven:** `FUN_140a04350` (to `FUN_1408cf400`) runs only with `-Drone` on the command line (`FUN_1409f8ab0`),
   so it is not the player's path. An earlier guess here said otherwise.

## The profile card (PGOS)

- **Proven (decompile):** `pgos_client.dll` (`FUN_1803e91a0`, `FUN_18006f450`, `FUN_1800726a0`) reads each kvdata
  entry as `{"type": number, "value": string}`. A bare string arrives empty.
- **Proven (in game):** with bare strings the exe handler `FUN_14091a1c0` filled the card with zeros; with the
  wrapped form it shows raids, deaths, escapes, level, guild and gear names.
- **Proven (seen):** right after a raid the card is one death behind until the next lobby load. **Guess:** the game
  writes kvdata from `masterstartfunction` before it books the death.

- **Fixed, seen in game (2026-12-25): the ring at top left of the card.** It is `img_CrewMemberAvatarImage`
  (`PgosOverlay_QuickViewFrame_WBP`). **Proven (pak):** `UpdateWithPlayersInfo` puts `LoadingImage01_MIC` on it and
  calls `SIGISGameInstance.GetPlayerInfo` (exe `FUN_140a53c80` to `FUN_14095b2c0`). `GetPlayerInfoSuccess` splits
  `avatar_uri` at every `"`, takes piece 3 and calls `DownloadImage` with it; only that node's two results replace
  the ring. `pgos_client.dll` `FUN_180072920` reads `avatar_uri` from the `get_player_info` reply.
- **Proven (hooks in game):** the callback came back with an empty `avatar_uri`, and neither download result fired.
  With `{"url":"http://127.0.0.1:7352/avatar/<id>.png"}` the download fired success and the picture showed.
- The stand-in serves that picture (`crates/pgos-standin/src/avatar.rs`): yours is Steam's cached one
  (`<Steam>/config/avatarcache/<id in config/player_id.txt>.png`), bots and anyone without one get a plain shape.
  Not tried: the bots' pictures on screen, Windows.

## Where each shown value comes from

- **Proven:** profile card (`PgosOverlay_GenericPlayerView_WBP`): rows are filled by name from cached EOS stats,
  then the PGOS `get_player_group_kvdata` reply overwrites level, DIED (= `deaths`), TOTAL RAIDS
  (= `deaths` + `Escapes`, not `Matches`), guild and the gear look (`mylook`). FIRST LOGIN and PLAYER KILLS rows are
  hidden in the blueprint.
- **Proven:** main menu stats widget: died = total raids - escaped.
- **Proven:** worn gear is the stash objects with `equip: true` (12 in this save).
- **Proven:** in the first 2026-12-25 run (PLAY never pressed) the game wrote only `mylook` to kvdata.
- **Guess:** header money, level and skill points come from `masterstartfunction` and the inventory list.
- **Proven:** the kill rows come from the game's cached stats (`EOS_GetCachedStats`), not from kvdata.

## Saving

- **Proven (in game):** raid results are booked by the game with the `statChangeArray` RPC. After a death, deaths,
  matches and XP changed in `state.json` and were still there after quit and restart.
- **Proven (code):** the bound save's `state.json` is now the player's storage (`crates/nakama-storage/src/save.rs`),
  in upstream's `storage.<collection>.<key>` layout; the `public` collection stays in the server's own store.

## Gear in a raid

- **Proven (files):** the mod loads worn gear from `backend/loadout.json`, lists the ids in `checkout.txt`, and
  reports the end in `ship_lost.txt`, `ship_keep.txt`, `ship_gate.txt`. Nothing read these after the Python
  stand-in was gone, so raids got stale gear and a death lost nothing.
- **Fix:** `crates/nakama-server/src/raid.rs`, a port of upstream `watch_checkout`.
- **Proven (in game):** 12 worn items left the stash at raid start; after a death and a restart the card shows
  every gear slot empty and the items are not in `state.json`.
- **Proven (in game, 2026-12-25):** all three other endings give the right stash. F9 Extract now and a piloted ship
  into the space gate (`Client_GetOutWithLootAndShip`) end with all 84 items and 12 worn, none added or removed.
  Quitting mid-raid leaves the 12 out until the next login, which gives them back.
- **Proven (in game, fixed):** extracted gear used to be lost. The lobby writes it back under the same ids, but
  `write_objects` looked for the old object in the server's own store (`data/storage.json`), not in the bound save.
  An identical old copy there made the write be skipped as "unchanged". Now every lookup goes through the save.
- **Test shortcut to avoid:** calling `EnterEvacRaidVolume` with the player on foot inside the ship shows
  "YOU ESCAPED" but writes no loot (normal play reaches the gate piloting or by pod). Test the gate by possessing
  the ship (`pc:Possess(interior.SpaceshipToPairTo)`) and moving it onto an `EscapeZoneSpaceGate_C`.
- **Proven (log):** the mod's own raid summary says "Left" after a piloted gate escape: it only hooks
  `Client_GetOutWithLoot`.
- **Known gaps:** the types of `masterstartfunction`'s `messages`, `prestige` and `raidertime` differ from
  upstream's strings and are unchecked against `FUN_140915320`.

## Gifts, stolen ships, found items

Port of the rest of upstream `watch_checkout`, in `raid.rs`.

- **Proven (in game):** an item name in `backend/gifts_in.txt` becomes a gift and shows on the GIFT page, still
  there after a restart. Found items (`raid_found.txt`) of a raid that never ended show up as gifts at the next
  login (the test file was written by hand; a real mod-written one was not tried).
- **Unit tests only:** a stolen ship (`ship_stolen.txt`), settling the ship, and the guard that stops cash, XP and
  points going down during a raid.
- **Proven (code + files):** starting a game copies the save folder over `backend/state.json`, so a gift dropped
  while no game runs is lost. The mod only writes these files during a game.

## Public storage and score replies

- **Proven (decompile):** the game lists `/v2/storage/public` and looks keys up by name: `titleType`,
  `titleVersion`, `titleNews`, `titleNewsImage` (`FUN_14093bb50`), `permMessage` (`FUN_14093b8b0`). The server
  answered with every one of the player's objects instead; now it lists the `public` collection, which lives in
  the save (upstream's layout).
- **Proven (pak):** only the Guide widget reads the title news in Blueprint (`GetTitleInfo`), for a live-video row.
  **Seen:** no guide row showed a test string, and no `permMessage` popup appeared with a test value, so no visible
  effect is confirmed.
- **Fixed, not seen in game:** leaderboard and tournament replies now use Nakama's protobuf JSON shapes
  (`nakama-server/src/wire.rs`): RFC3339 times, 64-bit numbers as strings, and string scores are read (they were
  stored as 0). No screen that shows them was tried, and the server keeps the records in memory only (**guess**:
  they are gone after a restart).

## End-of-raid screen

- **Proven (in game, 2026-12-25):** kills, stats, XP and completed missions show. A finished kill contract showed its
  title and reward, and CONTINUE then wrote the cash (+5000) and faction XP into the save. The contract stayed on the
  board (**guess**: the game rerolls it weekly). The events were sent by hand (`Client_CheckMissionEvent`), with
  in-raid contracts put into the save for the test.
- **Not tried:** a non-zero loot count. The screen reads it from the same stat list as the kills (pak,
  `CheckMatchStats`); nothing was looted, since that needs a player at a station.
- **Proven (in game, fixed):** leaving by the pause menu's Main Menu, then EXIT, shows "YOU DIED" and books XP
  (`DeathToMainMenu`), but never runs `Client_DiedCloseInv`, the death call the director listens for. No
  `ship_lost.txt` was written, so the 12 worn items came back at the next raid, against the game's own warning. The
  Rust mod now writes the note when EXIT is pressed (`crates/pve-mod/src/leave.rs`); seen: gear stays lost.
- **Proven (in game):** ending with the reason DISCONNECT shows "SERVER DISCONNECTED" with the **previous** raid's
  kills, length and XP, and that XP was added again (+878, twice 439). Nothing on a normal solo exit sends this
  reason; only the off-by-default `KEEP_PROGRESS_ON_DEATH` and a real lost connection would. Left as is.
  **Guess:** this path never copies the raid's stats to the game instance.

## Stash rules taken from upstream (#370)

`crates/nakama-server/src/stash.rs`, ported from upstream `backend/nakama_standin.py`.

- The stash is listed containers first, so no page holds an item whose bag comes on a later one. **Upstream says** the
  lobby otherwise showed those bags empty. **Not reproduced here:** with 194 items (two pages) and the old listing, the
  worn vest still showed its ammo from the first page. Bags lying in the stash were not opened.
- A new item in the same place as one already there (every field but the key) is not stored, and that key is refused
  from then on. The game is told it was written.
- After a raid, the first write of new items refuses any put into a bag or box that stayed in the stash (30 minutes).
- At server start, twins already in a save are removed, with `state.before-twins-<time>.json` kept beside it.
- **Proven (in game, 2026-12-25):** the game names some items twice in one write after a gate escape. The first
  version of the port took the second for a copy and black-listed all the worn gear keys; fixed, and a later gate
  escape ended with all 84 items unchanged and nothing refused.
- Unit tests only: a real copy or stray item from the game was never seen here.
- **Not ported:** upstream's `repair_inventory` (#239, items on top of each other).

## The mod's raid tally

- **Proven (code, log):** `main.lua` writes `bridge/raid_tally.json` and `native/pvecp.c` posts it to
  `/saves/<id>/settle`. Our server answers 404 there (no `MARAUDERS_SAVES_DIR`), so it changes nothing.
  **If that is ever set, a solo raid is booked twice** (the game's own `statChangeArray` and the tally).
