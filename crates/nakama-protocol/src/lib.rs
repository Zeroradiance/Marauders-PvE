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
/// response is the envelope {"result": <int>, "message": <str>, "data": {...}};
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
    }

    /// Envelope body for a request path: the full typed AuthenticationRsp for
    /// /auth/authentication, empty-but-valid for the social reads, not-found
    /// for anything else under a PGOS prefix.
    pub fn body_for(path: &str) -> String {
        match path {
            "/auth/authentication" => serde_json::to_string(&json!({
                "result": 0,
                "message": "success",
                "data": {
                    "is_first_login": true,
                    "player_id": 1000001,
                    "player_ticket": "offline-player-ticket-1",
                    "valid_time": 7200,
                    "session_id": "offline-session-1",
                    "websocket_ticket": "offline-ws-ticket-1",
                    "voice_app_id": "0",
                    "ban_info": {},
                    "account_platform": 5
                }
            }))
            .unwrap_or_default(),
            // The crew fill: a self-crew group list so the game's own group callback settles the
            // lobby natively (vanilla parity). Wire shape recovered from the dll's rsp parsers:
            // data reads group_list / recommend_group_list / next_offset / total_num
            // (FUN_1805908f0); each item carries group_brief + player_info_map (FUN_180596dc0);
            // member items read player_id / display_name / group_nickname / joined_time / remark
            // (FUN_180595700). The recovered keys are present; the earlier guessed superset keys
            // (name/members/member_list/...) are kept alongside as harmless extras. Member ids
            // match the auth handshake's player id. The live client is the acceptance test.
            "/group/get_group_list" => serde_json::to_string(&json!({
                "result": 0,
                "message": "success",
                "data": {
                    "total_num": 1,
                    "next_offset": 0,
                    "has_more": false,
                    "cursor": "",
                    "group_list": [{
                        "group_id": "1000001",
                        "id": "1000001",
                        "group_name": "Marauders",
                        "name": "Marauders",
                        "group_desc": "Offline crew",
                        "group_description": "Offline crew",
                        "owner_id": 1000001,
                        "owner": 1000001,
                        "creator_id": 1000001,
                        "member_count": 1,
                        "max_members": 4,
                        "unread_count": 0,
                        "group_brief": {
                            "group_id": "1000001",
                            "group_name": "Marauders",
                            "group_desc": "Offline crew",
                            "group_icon": "",
                            "member_count": 1,
                            "owner_id": 1000001
                        },
                        "group_members": [{
                            "player_id": 1000001,
                            "display_name": "Freebooter",
                            "group_nickname": "",
                            "joined_time": 1797962167,
                            "remark": ""
                        }],
                        "muted_members": [],
                        "player_info_map": {
                            "1000001": {
                                "player_id": 1000001,
                                "display_name": "Freebooter",
                                "account_open_id": "76561190000000000"
                            }
                        },
                        "members": [{
                            "player_id": 1000001,
                            "user_id": "1000001",
                            "account_open_id": "76561190000000000",
                            "display_name": "Freebooter",
                            "steam_id": "76561190000000000",
                            "avatar_url": "",
                            "is_owner": true,
                            "owner": true,
                            "member_type": 0,
                            "role": 1,
                            "nickname": ""
                        }],
                        "member_list": [{
                            "player_id": 1000001,
                            "user_id": "1000001",
                            "display_name": "Freebooter",
                            "is_owner": true,
                            "owner": true
                        }]
                    }],
                    "recommend_group_list": []
                }
            })).unwrap_or_default(),
            // Region pings for the matchmaking region page. The SDK's rsp parser
            // (pgos_client.dll CRegionLatencyMgr) reads interval / *_ping_pkg_cnt /
            // items[]; the per-item field parser reads via data pointers so the
            // exact item keys were never recovered — same SUPERSET trick as the
            // crew fill: every plausible key at once, the live page is the test.
            "/dsm/get_pingsvr_list" => serde_json::to_string(&json!({
                "result": 0,
                "message": "success",
                "data": {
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
                "message": "success",
                "data": {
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
                serde_json::to_string(&json!({"result": 0, "message": "success", "data": {}}))
                    .unwrap_or_default()
            }
            _ => {
                serde_json::to_string(&json!({"result": 404, "message": "not found", "data": {}}))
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
        let d = &v["data"];
        assert_eq!(d["is_first_login"], true);
        assert_eq!(d["player_id"], 1000001);
        assert_eq!(d["player_ticket"], "offline-player-ticket-1");
        assert_eq!(d["session_id"], "offline-session-1");
        assert_eq!(d["account_platform"], 5);
        assert!(d["ban_info"].is_object());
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
        assert_eq!(v["data"]["group_list"][0]["members"][0]["is_owner"], true);
        let v: serde_json::Value = serde_json::from_str(&pgos::body_for("/auth/refresh_player_ticket")).unwrap();
        assert_eq!(v["result"], 0);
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