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
5. **Proven:** step 3 is started by `FUN_1408cf400` (to `FUN_1408cff10`, `FUN_1408cfc10`, `FUN_140934230`), called
   from `FUN_140a04350`, which also binds the title's `LoginReturned` when `gameinstance+0x5e0 < 1`.
6. **Guess (the next thing to check):** our mod calls `LoginReturned(true)` itself (`crates/pve-mod/src/login.rs`),
   so the native path in step 5 never runs.

Seen in game 2026-12-25 after the reply fixes: `getbuildinfo` is asked again; after PLAY there is still no
`social/created`, `masterstartfunction` or inventory request. On 2026-12-23 the whole chain did run.

## Where each shown value comes from

- **Proven:** profile card (`PgosOverlay_GenericPlayerView_WBP`): rows are filled by name from cached EOS stats,
  then the PGOS `get_player_group_kvdata` reply overwrites level, DIED (= `deaths`), TOTAL RAIDS
  (= `deaths` + `Escapes`, not `Matches`), guild and the gear look (`mylook`). FIRST LOGIN and PLAYER KILLS rows are
  hidden in the blueprint.
- **Proven:** main menu stats widget: died = total raids - escaped.
- **Proven:** worn gear is the stash objects with `equip: true` (12 in this save).
- **Proven:** the game itself wrote only `mylook` to kvdata in the 2026-12-25 run (no deaths or level).
- **Guess:** header money, level and skill points come from `masterstartfunction` and the inventory list.

## Saving

- **Proven:** raid results are booked by the game with the `statChangeArray` RPC. Until 2026-12-25 our server read
  the string body as plain text and applied nothing, so results were lost. Fixed; not yet seen with a raid.
- **Proven (code):** the bound save's `state.json` is now the player's storage (`crates/nakama-storage/src/save.rs`),
  in upstream's `storage.<collection>.<key>` layout; the `public` collection stays in the server's own store.
- **Known gaps:** gear is not taken from the stash at raid start, so death loses nothing (upstream uses
  `backend/checkout.txt`); the real `public` collection is not served; the types of `masterstartfunction`'s
  `messages`, `prestige` and `raidertime` differ from upstream's strings and are unchecked against
  `FUN_140915320`.
