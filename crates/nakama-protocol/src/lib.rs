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