//! nakama-protocol — shared API request/response types + realtime envelope.
//!
//! Mirrors the payloads of Nakama's `apigrpc/` + `console/` protos and the
//! `server/api_*.go` request/response structs. This crate is the vocabulary the
//! rest of the port speaks; it grows phase by phase (see docs/PORT-PLAN.md).

use serde::{Deserialize, Serialize};

/// A live session token + the user it belongs to (mirrors Session in api_session.go).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub token: String,
    pub refresh_token: String,
    pub created: bool,
    pub user_id: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// Minimal account record (mirrors core_account / api_account payload).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Account {
    pub user_id: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    // The oracle's updatable account columns (core_account.go updateAccounts);
    // absent = never set, as the SQL NULLs are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    // The oracle's identifier columns the house can hold (core_link.go /
    // core_unlink.go). The social id columns (apple/facebook/facebook-instant-
    // game/gamecenter/google) need a remote social client the house does not
    // have, so those link surfaces answer the oracle's not-configured
    // precondition and the columns never exist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_id: Option<String>,
    /// Salted password record (`salt$sha256hex`, hex) set by LinkEmail; the
    /// house's stand-in for the oracle's bcrypt. Never serialized — the wire
    /// shapes are built field-by-field in the HTTP layer regardless.
    #[serde(skip)]
    pub password: Option<String>,
    #[serde(default)]
    pub wallet: Vec<WalletValue>,
    /// The mod's stat-sync scratch (the oracle's users.metadata equivalent):
    /// statChangeArray deltas accumulate here and the merged map rides back
    /// on the statChangeArray reply, mirroring the stand-in the offline
    /// clients were built against.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub metadata: serde_json::Value,
}

/// One account row update (mirrors core_account.go's internal `accountUpdate`).
/// The string fields are tri-state like the oracle's nullable protos: outer
/// `None` = leave the column alone, `Some(None)` = set NULL (the oracle's
/// empty-string value), `Some(Some(s))` = set the string. `username` follows
/// the oracle's plain-string rule: empty means "no username update".
#[derive(Debug, Clone, Default)]
pub struct AccountUpdateOp {
    pub user_id: String,
    pub username: String,
    pub display_name: Option<Option<String>>,
    pub timezone: Option<Option<String>>,
    pub location: Option<Option<String>>,
    pub lang_tag: Option<Option<String>>,
    pub avatar_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletValue {
    pub id: String,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub value: i64,
}

/// Held while the save file (`backend/state.json`) is read and rewritten, so stats and stash writes cannot
/// lose each other's change.
pub static SAVE_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Wall-clock milliseconds as the RFC 3339 text protobuf JSON wants for a time.
pub fn rfc3339(millis: u64) -> String {
    let secs = millis / 1000;
    // Howard Hinnant's civil_from_days
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (secs / 3600 % 24, secs / 60 % 60, secs % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// The reverse, for `YYYY-MM-DDTHH:MM:SS...`; 0 when it is not that.
pub fn millis_from_rfc3339(text: &str) -> u64 {
    let part = |from: usize, to: usize| text.get(from..to).and_then(|t| t.parse::<i64>().ok());
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) =
        (part(0, 4), part(5, 7), part(8, 10), part(11, 13), part(14, 16), part(17, 19))
    else {
        return 0;
    };
    let year = year - i64::from(month <= 2);
    let era = year / 400;
    let yoe = year - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000).unwrap_or(0)
}

/// Storage object — stash / inventories / profile live here (core_storage).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageObject {
    pub collection: String,
    pub key: String,
    #[serde(default)]
    pub version: String,
    pub value: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_read: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_write: Option<bool>,
    // Wall-clock millis of the row's create/update (the oracle's SQL
    // create_time/update_time columns).
    #[serde(default)]
    pub create_time: u64,
    #[serde(default)]
    pub update_time: u64,
}

/// One persisted channel message (mirrors api.ChannelMessage, which the oracle
/// reads back from its `message` table). Wire keys follow the house's snake_case
/// convention; the per-mode fields (room_name/group_id/user_id_one/user_id_two)
/// are filled in by the listing for the stream the message belongs to, exactly
/// like the oracle's ChannelMessagesList.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelMessage {
    pub channel_id: String,
    pub message_id: String,
    pub code: i32,
    pub sender_id: String,
    pub username: String,
    pub content: String,
    /// Wall-clock nanos of create/update (the oracle's timestamppb columns).
    pub create_time: i64,
    pub update_time: i64,
    pub persistent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id_one: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id_two: Option<String>,
}

/// PGOS (Tencent social backend) wire contract — the seam the offline client's
/// pgos_client.dll dials instead of the real service (scripts/pvemode.py
/// rewrites pgos_config.ini to point it at the house server). Recovered
/// 2026-12-22 from the pgos_client.dll decomp (exe-re-specs/extracts/): every
/// response is the envelope {"result": <int>, "msg": <str>, "body": {...}};
/// the keys are `msg` and `body` (2026-12-25, seen live: with `message` the SDK
/// throws json.exception.out_of_range and hands the game error 200009; with
/// `data` it reports success with a null response and crashes copying from it);
/// result 0 is the SDK's success check (the HttpResponse<AuthenticationRsp>
/// ctor defaults result to 200000 unknown / 200008 network error).
/// AuthenticationRsp data fields (FUN_18033ccf0): is_first_login bool,
/// player_id int64, player_ticket str, valid_time num, session_id str,
/// websocket_ticket str, voice_app_id str, ban_info obj, account_platform int64.
pub mod pgos {
    use serde_json::json;

    /// Path prefixes the SDK dials once auth is accepted: the social/matchmaking
    /// reads the rail, crew slots and guild bar are drawn from. Answering these
    /// empty-but-valid settles the client on "solo, no friends, no guild"
    /// instead of failing its state machine.
    pub fn is_pgos_path(path: &str) -> bool {
        path.starts_with("/auth/")
            || path.starts_with("/player/")
            || path.starts_with("/group/")
            || path.starts_with("/friend/")
            || path.starts_with("/mail/")
            || path.starts_with("/presence/")
            || path.starts_with("/dsm/")
            || path.starts_with("/online/")
            || path.starts_with("/dr/")
            || path.starts_with("/msgsvr/")
    }

    /// The signed-out player every canned body is written for.
    const NOBODY: (u64, &str) = (1_000_001, "Zeroradiance");

    /// `body_for` as the account `number` called `name` sees it.
    pub fn body_for_player(path: &str, number: u64, name: &str) -> String {
        let canned = body_for(path);
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&canned) else { return canned };
        rename(&mut v, number, name);
        v.to_string()
    }

    fn rename(v: &mut serde_json::Value, number: u64, name: &str) {
        use serde_json::Value;
        let nobody = NOBODY.0.to_string();
        match v {
            Value::String(s) if *s == nobody => *s = number.to_string(),
            Value::String(s) if *s == NOBODY.1 => *s = name.to_string(),
            Value::Number(n) if n.as_u64() == Some(NOBODY.0) => *v = number.into(),
            Value::Array(all) => all.iter_mut().for_each(|x| rename(x, number, name)),
            Value::Object(map) => {
                if let Some(x) = map.remove(&nobody) {
                    map.insert(number.to_string(), x);
                }
                map.values_mut().for_each(|x| rename(x, number, name));
            }
            _ => {}
        }
    }

    /// The requests `pgos_client.dll` parses as `HttpResponse<nullptr_t>` (`FUN_180027790`, reached
    /// through the send templates `FUN_1800454e0`, `FUN_1801590e0` and `FUN_18032cbb0`). Anything but
    /// null, even `{}`, throws "type must be null" (`FUN_18001e7c0`) and the game gets error 200009.
    /// The `/party/` ones are answered by `pgos-standin`.
    fn takes_no_data(path: &str) -> bool {
        matches!(
            path,
            "/auth/update_account_token"
                | "/dr/metrics"
                | "/dr/qos_metrics"
                | "/dsm/leave_world"
                | "/dsm/terminate_player"
                | "/friend/add_friend_request"
                | "/friend/del_sent_friend_request"
                | "/friend/remove_friend"
                | "/friend/set_friend_remark"
                | "/friend/subscribe_friend_presence"
                | "/friend/unsubscribe_friend_presence"
                | "/group/batch_remove_members"
                | "/group/clear_group_global_custom_data"
                | "/group/dismiss_group"
                | "/group/leave_group"
                | "/group/remove_member"
                | "/group/revoke_admin"
                | "/group/set_admin"
                | "/group/set_member_remark"
                | "/group/set_my_group_nickname"
                | "/group/transfer_ownership"
                | "/online/logout"
                | "/player/add_to_blocklist"
                | "/player/remove_from_blocklist"
                | "/player/set_one_player_kvdata"
                | "/player/set_player_kvdata"
                | "/player/set_presence"
                | "/player/set_privacy_settings"
                | "/player/update_player_info"
        )
    }

    /// The one guild there is, with you in it.
    const GUILD: &str = "Test Guild";

    fn guild_detail() -> serde_json::Value {
        json!({
            "group_id": "1000001", "name": GUILD, "icon": "", "description": "", "announcement": "",
            "owner_info": {"player_id": "1000001", "display_name": "Zeroradiance", "account_platform": "5", "account_provider": 5},
            "member_count": 1, "max_members": 50, "is_official": false, "is_public": true, "created_time": 1767225600
        })
    }

    /// One player value as the SDK reads it (pgos_client.dll `FUN_1800726a0`): `value` as a string and `type` 0
    /// for a string. A bare string parses to nothing, and the profile card showed zeros and no gear.
    pub fn kv(value: &str) -> serde_json::Value {
        serde_json::json!({"type": 0, "value": value})
    }

    /// Envelope body for a request path: the full typed AuthenticationRsp for
    /// /auth/authentication, empty-but-valid for the social reads, not-found
    /// for anything else under a PGOS prefix.
    pub fn body_for(path: &str) -> String {
        match path {
            // Iteration 4 2026-12-22: the client's own state (Saved/pgos cache dir 1536701,
            // save-1 with an existing character, mylook kvdata writes) all say RETURNING player;
            // a first-login story may branch the exe login manager into a character/region flow
            // that cannot complete offline. Match the cached identity instead.
            "/auth/authentication" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    // BISECTION: reverted to the 2b3993c0 shape (the last build whose handshake
                    // progressed past auth on the wire log). Iteration-4/8 edits (false/1536701/
                    // 2147483647) are the suspects for the post-restart auth loop.
                    // Iteration 10 2026-12-23: returning player. The iteration-4 note's
                    // hypothesis untested in the other direction: is_first_login TRUE may
                    // branch the exe login manager into the character/region flow that
                    // cannot complete offline, which is the exe-side gate on the online
                    // layer (and on the ticket/ws hop everything downstream needs). The
                    // cached identity (save-1 with a character, mylook kvdata writes) says
                    // RETURNING. One variable this iteration.
                    "is_first_login": false,
                    "player_id": "1000001",
                    "player_ticket": "offline-player-ticket-1",
                    // Iteration 8 2026-12-22: 7200 read as a DURATION; the dll may read it as a
                    // UNIX EXPIRY, in which case 7200 = "expired in 1970" and the client should
                    // emit /auth/get_gme_ticket (the call that never appeared in runs B/7/C/D).
                    // 2147483647 = 2038-01-19: unambiguously alive under either reading
                    // (i32 max — the json! macro pins plain literals to i32). BISECTION: back to
                    // 7200 with the 2b3993c0 build; re-raise if the handshake still stalls.
                    // Iteration 9 2026-12-23: it still stalls (run62 wire: auth -> kvdata -> dsm
                    // -> group x4 -> auth retry loop). Re-raised per the note above: 7200 as a
                    // UNIX expiry = expired in 1970 = the session dead the moment it is issued,
                    // which is exactly the retry pattern. One variable this iteration.
                    // Iteration 9b 2026-12-23 (run63): raised to 2147483647 the dll went QUIET
                    // after auth (no kvdata hop at all, run30 wire) — the raise is the poison, so
                    // 7200 stays (it is the shape the progressing bursts ran on). The retry loop
                    // is not the expiry; the wall is downstream (group -> ticket/ws hop).
                    "valid_time": 7200,
                    "session_id": "offline-session-1",
                    "websocket_ticket": "offline-ws-ticket-1",
                    "voice_app_id": "0",
                    "ban_info": {},
                    "account_platform": "5"
                }
            }))
            .unwrap_or_default(),
            // Ticket RPC (builder FUN_180635ae0; rsp parser FUN_18033dcd0 reads
            // {player_ticket, valid_time, websocket_ticket}). PersistentConn::RealStart
            // (FUN_1807bfb20) consumes this to reach WsConnect /wsproxy (FUN_1807c9cc0);
            // err 0 = proceed. The client never emitted this in runs B/7/C/D — if a wire
            // variant triggers it, answer with the same identity as the auth rsp.
            "/auth/get_gme_ticket" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    "player_ticket": "offline-player-ticket-1",
                    "valid_time": 2147483647,
                    "websocket_ticket": "offline-ws-ticket-1"
                }
            }))
            .unwrap_or_default(),
            // Same identity again, or the SDK reconnects its socket with an empty ticket.
            "/auth/refresh_player_ticket" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    "player_ticket": "offline-player-ticket-1",
                    "valid_time": 7200,
                    "websocket_ticket": "offline-ws-ticket-1"
                }
            }))
            .unwrap_or_default(),
            // Who the signed-in player is (rsp parser FUN_1803e7db0; ids are strings).
            "/player/get_player_detail" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    "player_id": "1000001",
                    "display_name": "Zeroradiance",
                    "account_provider": 5,
                    "account_platform": "5"
                }
            }))
            .unwrap_or_default(),
            // The SDK reads no data here and wants `null`, not `{}`.
            _ if takes_no_data(path) => r#"{"result":0,"msg":"success","body":null}"#.to_string(),
            // The friends panel (rsp parsers FUN_18046b7d0 / FUN_18046b690): nobody yet.
            "/friend/get_friend_list" => {
                r#"{"result":0,"msg":"success","body":{"friend_info_list":[]}}"#.to_string()
            }
            // Signed out there is nobody to find (`FUN_18046cd80` reads `info_list`).
            "/player/search_player" => r#"{"result":0,"msg":"success","body":{"info_list":[]}}"#.to_string(),
            "/friend/get_received_friend_requests" | "/friend/get_sent_friend_requests" => {
                r#"{"result":0,"msg":"success","body":{"friend_request_info_list":[]}}"#.to_string()
            }
            // The profile card's stats and look (exe FUN_14091a1c0 reads all of them).
            "/player/get_player_group_kvdata" => {
                let kvdata: serde_json::Map<String, serde_json::Value> = [
                    ("deaths", "0"), ("Escapes", "0"), ("pk", "0"), ("raiderk", "0"), ("commandok", "0"),
                    ("prisonerk", "0"), ("securityk", "0"), ("prestigerank", "0"),
                    ("mylook", "1-None-None-None-None-None-None-None-None--"),
                    ("ship", ""), ("level", "1"), ("factionlevels", ""), ("guildid", "1000001"),
                ]
                .into_iter()
                .map(|(key, value)| (key.to_string(), kv(value)))
                .collect();
                json!({"result": 0, "msg": "success", "body": {"kvdata": kvdata}}).to_string()
            }
            // The crew fill: a self-crew group list so the game's own group callback settles the
            // lobby natively (vanilla parity). Wire shape recovered from the dll's rsp parsers:
            // data reads group_list / recommend_group_list / next_offset / total_num
            // (FUN_1805908f0); each item carries group_brief + player_info_map (FUN_180596dc0);
            // member items read player_id / display_name / group_nickname / joined_time / remark
            // (FUN_180595700). The recovered keys are present; the earlier guessed superset keys
            // (name/members/member_list/...) are kept alongside as harmless extras. Member ids
            // match the auth handshake's player id. The live client is the acceptance test.
            // Iteration 2026-12-22 §3g: the rich crew fill stalled the pipeline after
            // three polls; the empty-but-valid list is the discriminator — if the client
            // proceeds (friends/presence/ws dials appear), the fill shape is the poison and
            // gets re-added incrementally.
            // Iteration 11 2026-12-23: rich self-crew fill re-tried through the free
            // auth-retry loop (no game relaunch needed — the dll re-dials on its own
            // cadence, so one stand-in swap = one variant). Empty list and rich fill
            // each stalled before on different builds; the acceptance rule is the NEXT
            // request type appearing on the wire (ticket/ws/presence).
            "/group/get_group_list" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    "total_num": 1,
                    "next_offset": 0,
                    "has_more": false,
                    "cursor": "",
                    "group_list": [{
                        "group_brief": {
                            "group_id": "1000001",
                            "name": GUILD,
                            "icon": "",
                            "group_name": GUILD,
                            "member_num": 1,
                            "owner_id": 1000001,
                            "join_type": 0,
                            "announcement": ""
                        },
                        "player_info_map": {
                            "1000001": {
                                "player_id": "1000001",
                                "display_name": "Zeroradiance",
                                "group_nickname": "",
                                "joined_time": 1767225600,
                                "remark": "",
                                "mute_until": 0,
                                "operator": 0
                            }
                        }
                    }],
                    "recommend_group_list": []
                }
            })).unwrap_or_default(),
            "/group/get_group_detail" => {
                json!({"result": 0, "msg": "success", "body": {"group_detail": guild_detail(), "badge_num": 0}}).to_string()
            }
            "/group/batch_get_group_detail" => {
                json!({"result": 0, "msg": "success", "body": {"group_detail_list": [guild_detail()], "fails": []}}).to_string()
            }
            "/group/get_group_members" => json!({"result": 0, "msg": "success", "body": {
                "group_members": [{"player_id": "1000001", "display_name": "Zeroradiance", "group_nickname": "",
                    "remark": "", "joined_time": 1767225600}],
                "muted_members": []
            }})
            .to_string(),
            // Region pings for the matchmaking region page. The SDK's rsp parser
            // (pgos_client.dll CRegionLatencyMgr) reads interval / *_ping_pkg_cnt /
            // items[]; the per-item field parser reads via data pointers so the
            // exact item keys were never recovered — same SUPERSET trick as the
            // crew fill: every plausible key at once, the live page is the test.
            "/dsm/get_pingsvr_list" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    "interval": 30,
                    "first_ping_pkg_cnt": 4,
                    "normal_ping_pkg_cnt": 2,
                    "items": [
                        {"server_name": "us-east", "name": "US EAST", "region": "us-east",
                         "region_id": "us-east", "region_name": "US EAST", "title_region_id": "nasv_5cxdjr_828",
                         "ip": "127.0.0.1", "host": "127.0.0.1", "port": 7352,
                         "ping": 24, "latency": 24, "ms": 24, "avg": 24},
                        {"server_name": "us-west", "name": "US WEST", "region": "us-west",
                         "region_id": "us-west", "region_name": "US WEST",
                         "ip": "127.0.0.1", "host": "127.0.0.1", "port": 7352,
                         "ping": 38, "latency": 38, "ms": 38, "avg": 38},
                        {"server_name": "eu", "name": "EU", "region": "eu",
                         "region_id": "eu", "region_name": "EU",
                         "ip": "127.0.0.1", "host": "127.0.0.1", "port": 7352,
                         "ping": 96, "latency": 96, "ms": 96, "avg": 96},
                        {"server_name": "asia", "name": "ASIA", "region": "asia",
                         "region_id": "asia", "region_name": "ASIA",
                         "ip": "127.0.0.1", "host": "127.0.0.1", "port": 7352,
                         "ping": 210, "latency": 210, "ms": 210, "avg": 210}
                    ]
                }
            })).unwrap_or_default(),
            // Battle/matchmaking feed (the mode/region page's source): the game dials
            // /dsm/describe_battle with body "null". dll rsp parsers read
            // battle_data_list + next_offset (FUN_180793510/180721e0) with item
            // fields battle_session_id / configuration_name / fleet_id / ip_address /
            // status / max_players / players / fails (FUN_180793600/180792fd0/
            // 180792c90/1807932c0). Superset of recovered keys; live page is the test.
            "/dsm/describe_battle" => serde_json::to_string(&json!({
                "result": 0,
                "msg": "success",
                "body": {
                    "next_offset": 0,
                    "battle_sessions": [],
                    "world_battle_sessions": [],
                    "battle_data_list": [{
                        "battle_session_id": "offline-battle-1",
                        "battle_created_time": 1797962167,
                        "created_time": 1797962167,
                        "last_updated_time": 1797962167,
                        "configuration_name": "standard",
                        "fleet_id": "us-east",
                        "ip_address": "127.0.0.1",
                        "status": 1,
                        "status_msg": "active",
                        "source_type": 0,
                        "max_players": 4,
                        "players": [{
                            "player_id": 1000001,
                            "player_data": {"display_name": "Freebooter"}
                        }],
                        "fails": [],
                        "brief": {"configuration_name": "standard", "fleet_id": "us-east"},
                        "detail": {"configuration_name": "standard", "region_id": "us-east"}
                    }]
                }
            })).unwrap_or_default(),
            _ if is_pgos_path(path) => {
                serde_json::to_string(&json!({"result": 0, "msg": "success", "body": {}}))
                    .unwrap_or_default()
            }
            _ => {
                serde_json::to_string(&json!({"result": 404, "msg": "not found", "body": {}}))
                    .unwrap_or_default()
            }
        }
    }
}

/// Client RPC request/response (api_rpc.go) — carries the game's custom calls.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    pub id: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    pub id: String,
    pub payload: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_code: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Realtime envelope — one wire message on the websocket (message_router / socket_ws).
/// The concrete `code` variants are added per phase (channel/match/party/status/presence...).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub cid: String,
    pub code: u32,
    #[serde(default)]
    pub payload: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn replies_carry_the_signed_in_player() {
        for path in ["/auth/authentication", "/player/get_player_detail", "/group/get_group_list"] {
            let body = pgos::body_for_player(path, 1000101, "Bob");
            assert!(body.contains("1000101") && !body.contains("1000001") && !body.contains("Zeroradiance"), "{path}: {body}");
        }
        let v: serde_json::Value =
            serde_json::from_str(&pgos::body_for_player("/player/get_player_detail", 1000101, "a\"b")).unwrap();
        assert_eq!(v["body"]["display_name"], "a\"b");
        let g: serde_json::Value =
            serde_json::from_str(&pgos::body_for_player("/group/get_group_list", 1000101, "Bob")).unwrap();
        let group = &g["body"]["group_list"][0];
        assert_eq!(group["group_brief"]["owner_id"], 1000101);
        assert_eq!(group["player_info_map"]["1000101"]["display_name"], "Bob");
    }

    use super::*;

    #[test]
    fn envelope_round_trips() {
        let e = Envelope {
            cid: "1".into(),
            code: 0,
            payload: Some(serde_json::json!({"hello": "nakama"})),
        };
        let s = serde_json::to_string(&e).unwrap();
        let back: Envelope = serde_json::from_str(&s).unwrap();
        assert_eq!(back.cid, "1");
        assert_eq!(back.code, 0);
    }

    #[test]
    fn pgos_auth_envelope_matches_sdk_contract() {
        let body = pgos::body_for("/auth/authentication");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"], 0);
        let d = &v["body"];
        assert_eq!(d["is_first_login"], false);
        // the SDK reads these two as strings and throws on a number
        assert_eq!(d["player_id"], "1000001");
        assert_eq!(d["player_ticket"], "offline-player-ticket-1");
        assert_eq!(d["session_id"], "offline-session-1");
        assert_eq!(d["account_platform"], "5");
        assert!(d["ban_info"].is_object());
    }

    /// The game looks itself up by this id after signing in; an empty body
    /// crashed it (null read in the profile update).
    #[test]
    fn player_detail_names_the_signed_in_player() {
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/player/get_player_detail")).unwrap();
        assert_eq!(v["body"]["player_id"], "1000001");
        assert!(v["body"]["display_name"].is_string());
        assert_eq!(v["body"]["account_platform"], "5");
    }

    /// The SDK rejects an object here ("type must be null, but is object").
    #[test]
    fn friend_presence_subscription_answers_a_null_body() {
        for path in ["/friend/subscribe_friend_presence", "/friend/unsubscribe_friend_presence"] {
            let v: serde_json::Value = serde_json::from_str(&pgos::body_for(path)).unwrap();
            assert_eq!(v["result"], 0);
            assert!(v.as_object().unwrap().contains_key("body"));
            assert!(v["body"].is_null(), "{path}");
        }
    }

    /// The friends panel's lists: present and empty, under the keys pgos_client.dll reads.
    #[test]
    fn friend_lists_are_present_and_empty() {
        for (path, key) in [
            ("/friend/get_friend_list", "friend_info_list"),
            ("/friend/get_received_friend_requests", "friend_request_info_list"),
            ("/friend/get_sent_friend_requests", "friend_request_info_list"),
        ] {
            let v: serde_json::Value = serde_json::from_str(&pgos::body_for(path)).unwrap();
            assert_eq!(v["body"][key], serde_json::json!([]), "{path}");
        }
    }

    /// The profile card reads each of these without a null check (exe FUN_14091a1c0): a missing key
    /// crashed the game on the side bar's profile icon.
    #[test]
    fn the_profile_card_gets_every_key_it_reads() {
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/player/get_player_group_kvdata")).unwrap();
        for key in [
            "deaths", "Escapes", "pk", "raiderk", "commandok", "prisonerk", "securityk",
            "prestigerank", "mylook", "ship", "level", "factionlevels", "guildid",
        ] {
            // each is `{type, value}`, or the SDK reads an empty value (pgos_client.dll FUN_1800726a0)
            let entry = &v["body"]["kvdata"][key];
            assert!(entry["value"].is_string() && entry["type"] == 0, "{key}: {entry}");
        }
    }

    #[test]
    fn the_calls_a_signed_in_sdk_makes_all_succeed() {
        for p in [
            "/online/heartbeat",
            "/dr/metrics",
            "/dr/qos_metrics",
            "/msgsvr/get_im_offline_personal_msg",
            "/player/get_badge_num",
        ] {
            let v: serde_json::Value = serde_json::from_str(&pgos::body_for(p)).unwrap();
            assert_eq!(v["result"], 0, "{p}");
            assert!(pgos::is_pgos_path(p), "{p}");
        }
        // without a new websocket ticket the SDK reconnects with an empty one
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/auth/refresh_player_ticket")).unwrap();
        assert_eq!(v["body"]["player_ticket"], "offline-player-ticket-1");
        assert_eq!(v["body"]["websocket_ticket"], "offline-ws-ticket-1");
    }

    #[test]
    fn pgos_social_reads_settle_empty_and_others_404() {
        for p in ["/player/set_one_player_kvdata"] {
            let v: serde_json::Value = serde_json::from_str(&pgos::body_for(p)).unwrap();
            assert_eq!(v["result"], 0, "{p}");
            assert!(pgos::is_pgos_path(p));
        }
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/group/get_group_list")).unwrap();
        assert_eq!(v["result"], 0);
        // Iteration-11 (2026-12-23): the rich self-crew fill is the shipped shape.
        // The run42 wire shows the same group-poll cadence on both fills, so the
        // acceptance wall is downstream (exe/BP state), not the fill — the test
        // pins the shipped shape; the acceptance rule stays "NEXT request type
        // appearing on the wire (ticket/ws/presence)".
        assert_eq!(v["body"]["total_num"], 1);
        let list = v["body"]["group_list"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["group_brief"]["group_id"], "1000001");
        assert_eq!(list[0]["player_info_map"]["1000001"]["player_id"], "1000001");
        assert!(v["body"]["recommend_group_list"].as_array().unwrap().is_empty());
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/auth/refresh_player_ticket")).unwrap();
        assert_eq!(v["result"], 0);
        // Iteration-8 prep: the ticket RPC answers the FUN_18033dcd0 key set.
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/auth/get_gme_ticket")).unwrap();
        assert_eq!(v["result"], 0);
        assert_eq!(v["body"]["player_ticket"], "offline-player-ticket-1");
        assert_eq!(v["body"]["websocket_ticket"], "offline-ws-ticket-1");
        assert!(!pgos::is_pgos_path("/v2/account/authenticate/steam"));
    }

    #[test]
    fn storage_object_round_trips() {
        let o = StorageObject {
            collection: "stash".into(),
            key: "player-1".into(),
            version: "2".into(),
            value: serde_json::json!({"slots": 10}),
            permission_read: Some(false),
            permission_write: Some(false),
            ..Default::default()
        };
        let s = serde_json::to_string(&o).unwrap();
        let back: StorageObject = serde_json::from_str(&s).unwrap();
        assert_eq!(back.collection, "stash");
    }
}

#[cfg(test)]
mod pgos_envelope_tests {
    use super::pgos::body_for;

    /// The requests whose reply `pgos_client.dll` parses as `HttpResponse<nullptr_t>`: any body but
    /// null throws "type must be null" and the game gets error 200009 (the appearance save did).
    #[test]
    fn requests_with_no_reply_data_get_a_null_body() {
        for path in [
            "/auth/update_account_token",
            "/dr/metrics",
            "/dr/qos_metrics",
            "/dsm/leave_world",
            "/dsm/terminate_player",
            "/friend/add_friend_request",
            "/friend/del_sent_friend_request",
            "/friend/remove_friend",
            "/friend/set_friend_remark",
            "/friend/subscribe_friend_presence",
            "/friend/unsubscribe_friend_presence",
            "/group/batch_remove_members",
            "/group/clear_group_global_custom_data",
            "/group/dismiss_group",
            "/group/leave_group",
            "/group/remove_member",
            "/group/revoke_admin",
            "/group/set_admin",
            "/group/set_member_remark",
            "/group/set_my_group_nickname",
            "/group/transfer_ownership",
            "/online/logout",
            "/player/add_to_blocklist",
            "/player/remove_from_blocklist",
            "/player/set_one_player_kvdata",
            "/player/set_player_kvdata",
            "/player/set_presence",
            "/player/set_privacy_settings",
            "/player/update_player_info",
        ] {
            let v: serde_json::Value = serde_json::from_str(&body_for(path)).unwrap();
            assert_eq!(v["result"], 0, "{path}");
            assert!(v["msg"].is_string(), "{path}");
            assert!(v.get("body").is_some_and(|b| b.is_null()), "{path}: {v}");
        }
    }

    /// The guild's name and members, as `pgos_client.dll` reads them: a brief has `name`
    /// (`FUN_1805916a0`), detail replies wrap `FUN_180591b50`, members are under `group_members`
    /// (`FUN_180591310`).
    #[test]
    fn you_are_in_the_test_guild() {
        let get = |path| serde_json::from_str::<serde_json::Value>(&body_for(path)).unwrap()["body"].clone();
        let list = get("/group/get_group_list");
        assert_eq!(list["group_list"][0]["group_brief"]["name"], "Test Guild");
        let one = get("/group/get_group_detail")["group_detail"].clone();
        let many = get("/group/batch_get_group_detail")["group_detail_list"].clone();
        for detail in [&one, &many[0]] {
            assert_eq!(detail["group_id"], "1000001");
            assert_eq!(detail["name"], "Test Guild");
            assert_eq!(detail["owner_info"]["player_id"], "1000001");
            assert_eq!(detail["member_count"], 1);
        }
        let members = get("/group/get_group_members")["group_members"].clone();
        assert_eq!(members[0]["player_id"], "1000001");
        assert_eq!(members[0]["display_name"], "Zeroradiance");
    }

    /// The SDK reads `result`, `msg` and `body`. Without `msg` it reports error
    /// 200009; without `body` it reports success with no data and crashes.
    #[test]
    fn every_envelope_carries_msg_and_body() {
        for path in [
            "/auth/authentication",
            "/auth/get_gme_ticket",
            "/group/get_group_list",
            "/friend/get_friend_list",
            "/store/nothing_here",
        ] {
            let v: serde_json::Value = serde_json::from_str(&body_for(path)).unwrap();
            assert!(v["msg"].is_string(), "{path}: {v}");
            assert!(v["result"].is_i64(), "{path}: {v}");
            assert!(v["body"].is_object(), "{path}: {v}");
        }
    }
}
