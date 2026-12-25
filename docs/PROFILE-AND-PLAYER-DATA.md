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
- **Unit tests only:** extraction, F9 Extract now, quit mid-raid.
- **Known gaps:** the real `public` collection is not served; the types of `masterstartfunction`'s `messages`,
  `prestige` and `raidertime` differ from upstream's strings and are unchecked against `FUN_140915320`.
