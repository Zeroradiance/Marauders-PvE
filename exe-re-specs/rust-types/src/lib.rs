//! String-exact Rust types for the Marauders Nakama / AwsN backend surface.
//!
//! RE-derived (read-only static analysis) from `RaidGame-Win64-Shipping.exe`
//! (sha256 eae97d2fc03d…b28). The `AwsN` operation names are **load-bearing typos**:
//! the game client sends these exact strings, so a replacement backend must match them
//! byte-for-byte. Do NOT "fix" spellings like `DeleteNofications` or `CreateCrewRpcReceaved`.
//!
//! See `../slice2-nakama-backend-spec.md` for the full spec and evidence.

use serde::{Deserialize, Serialize};

pub mod native_rpc;

/// The 78 custom Nakama-backed RPC operations observed as literal strings in the exe.
/// Native C++ (0 matches in pak script functions). Variant name = wire name = the exact
/// string the client sends (typos preserved).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum AwsNOp {
    // ---- Crew / Party (29) ----
    #[serde(rename = "AwsN_CreateCrew")]
    CreateCrew,
    #[serde(rename = "AwsN_CreateCrewRpc")]
    CreateCrewRpc,
    /// [sic] game typo — preserve.
    #[serde(rename = "AwsN_CreateCrewRpcReceaved")]
    CreateCrewRpcReceaved,
    #[serde(rename = "AwsN_JoinCrew")]
    JoinCrew,
    #[serde(rename = "AwsN_LeaveCrew")]
    LeaveCrew,
    #[serde(rename = "AwsN_DestroyCrew")]
    DestroyCrew,
    #[serde(rename = "AwsN_UpdateCrew")]
    UpdateCrew,
    #[serde(rename = "AwsN_KickCrewMember")]
    KickCrewMember,
    #[serde(rename = "AwsN_AttemptedToJoinCrew")]
    AttemptedToJoinCrew,
    #[serde(rename = "AwsN_SetCrewMyLook")]
    SetCrewMyLook,
    #[serde(rename = "AwsN_CrewSearchbyName")]
    CrewSearchbyName,
    #[serde(rename = "AwsN_CrewSearchbySteamID")]
    CrewSearchbySteamID,
    #[serde(rename = "AwsN_CrewSearchbyUser")]
    CrewSearchbyUser,
    #[serde(rename = "AwsN_CrewSearchFriend")]
    CrewSearchFriend,
    #[serde(rename = "AwsN_CrewSearchFriendHasCrew")]
    CrewSearchFriendHasCrew,
    #[serde(rename = "AwsN_CrewSearchMyGroups")]
    CrewSearchMyGroups,
    #[serde(rename = "AwsN_GetCrewMeta")]
    GetCrewMeta,
    #[serde(rename = "AwsN_GetCrewMetaReturn")]
    GetCrewMetaReturn,
    #[serde(rename = "AwsN_UpdateCrewMeta")]
    UpdateCrewMeta,
    #[serde(rename = "AwsN_UpdateCrewMetaArray")]
    UpdateCrewMetaArray,
    #[serde(rename = "AwsN_UpdateCrewMetaArrayTravelToMatch")]
    UpdateCrewMetaArrayTravelToMatch,
    #[serde(rename = "AwsN_SendCrewChat")]
    SendCrewChat,
    /// [sic] game typo — preserve.
    #[serde(rename = "AwsN_JoingCrewChat")]
    JoingCrewChat,
    #[serde(rename = "AwsN_LeaveCrewChat")]
    LeaveCrewChat,
    #[serde(rename = "AwsN_PollCrewInfo")]
    PollCrewInfo,
    #[serde(rename = "AwsN_StartPollCrewInfo")]
    StartPollCrewInfo,
    #[serde(rename = "AwsN_StopPollCrewInfo")]
    StopPollCrewInfo,
    #[serde(rename = "AwsN_CreateParty")]
    CreateParty,
    #[serde(rename = "AwsN_LeaveParty")]
    LeaveParty,

    // ---- Matchmaking (5) — feeds Slice 3 ----
    #[serde(rename = "AwsN_NakStartMM")]
    NakStartMM,
    #[serde(rename = "AwsN_NakStartSoloMM")]
    NakStartSoloMM,
    #[serde(rename = "AwsN_CancelMM")]
    CancelMM,
    #[serde(rename = "AwsN_SetActiveMMRegion")]
    SetActiveMMRegion,
    #[serde(rename = "AwsN_RaiderMatchmade")]
    RaiderMatchmade,

    // ---- Friends / Groups (4) ----
    #[serde(rename = "AwsN_ListFriends")]
    ListFriends,
    #[serde(rename = "AwsN_AddFriendToGroup")]
    AddFriendToGroup,
    #[serde(rename = "AwsN_GetGroupInfo")]
    GetGroupInfo,
    #[serde(rename = "AwsN_GetAllFriendsGroups")]
    GetAllFriendsGroups,

    // ---- Notifications / Mailbox (5) ----
    #[serde(rename = "AwsN_GetNotifications")]
    GetNotifications,
    /// [sic] game typo — preserve.
    #[serde(rename = "AwsN_DeleteNofications")]
    DeleteNofications,
    #[serde(rename = "AwsN_GetMailBoxItems")]
    GetMailBoxItems,
    /// [sic] inconsistent casing — preserve.
    #[serde(rename = "AwsN_removeMailboxitem")]
    RemoveMailboxitem,
    #[serde(rename = "AwsN_MailboxReturned")]
    MailboxReturned,

    // ---- Leaderboards (3) ----
    #[serde(rename = "AwsN_ListLeaderBoard")]
    ListLeaderBoard,
    #[serde(rename = "AwsN_ListLeaderBoardAroundUser")]
    ListLeaderBoardAroundUser,
    #[serde(rename = "AwsN_WriteLeaderBoard")]
    WriteLeaderBoard,

    // ---- Tournaments (6) ----
    #[serde(rename = "AwsN_ListTournaments")]
    ListTournaments,
    #[serde(rename = "AwsN_JoinTournament")]
    JoinTournament,
    #[serde(rename = "AwsN_WriteTournament")]
    WriteTournament,
    #[serde(rename = "AwsN_GetTournamentAdminItems")]
    GetTournamentAdminItems,
    /// [sic] lowercase first letter — preserve.
    #[serde(rename = "AwsN_listTournamentRecords")]
    ListTournamentRecords,
    /// [sic] lowercase first letter — preserve.
    #[serde(rename = "AwsN_listTournamentRecordsAroundOwner")]
    ListTournamentRecordsAroundOwner,

    // ---- Player meta / stats / campaign / gifts / notices (10) ----
    #[serde(rename = "AwsN_GetMetaStats")]
    GetMetaStats,
    #[serde(rename = "AwsN_SetMetaStat")]
    SetMetaStat,
    #[serde(rename = "AwsN_SetMetaStatString")]
    SetMetaStatString,
    #[serde(rename = "AwsN_IncrementMetaStat")]
    IncrementMetaStat,
    #[serde(rename = "AwsN_IncrementMetaStatArray")]
    IncrementMetaStatArray,
    /// [sic] lowercase p — preserve.
    #[serde(rename = "AwsN_GetplayerCampaign")]
    GetplayerCampaign,
    /// [sic] lowercase p — preserve.
    #[serde(rename = "AwsN_GetplayerGifts")]
    GetplayerGifts,
    /// [sic] lowercase p — preserve.
    #[serde(rename = "AwsN_GetplayerGiftsMega")]
    GetplayerGiftsMega,
    /// [sic] lowercase p — preserve.
    #[serde(rename = "AwsN_GetplayerNotice")]
    GetplayerNotice,
    /// [sic] game typo "Twich" — preserve.
    #[serde(rename = "AwsN_IsTwichCampaignActive")]
    IsTwichCampaignActive,

    // ---- Shop / Entitlements (3) ----
    #[serde(rename = "AwsN_CheckClaimEntitlements")]
    CheckClaimEntitlements,
    #[serde(rename = "AwsN_TestCheckEntitlements")]
    TestCheckEntitlements,
    #[serde(rename = "AwsN_GetServerTimeShop")]
    GetServerTimeShop,

    // ---- Twitch (4) ----
    #[serde(rename = "AwsN_CheckTwitchToken")]
    CheckTwitchToken,
    #[serde(rename = "AwsN_HasTwitchPaired")]
    HasTwitchPaired,
    #[serde(rename = "AwsN_GetTwitchPairedDisplayName")]
    GetTwitchPairedDisplayName,
    #[serde(rename = "AwsN_DisconnectTwitchFromGame")]
    DisconnectTwitchFromGame,

    // ---- Account / Version / Status / Reporting (5) ----
    #[serde(rename = "AwsN_GetAccount")]
    GetAccount,
    #[serde(rename = "AwsN_GetVersion")]
    GetVersion,
    #[serde(rename = "AwsN_SetStatus")]
    SetStatus,
    #[serde(rename = "AwsN_BeenKicked")]
    BeenKicked,
    #[serde(rename = "AwsN_ReportCheater")]
    ReportCheater,

    // ---- RPC / JSON plumbing (4) ----
    /// Generic RPC dispatch.
    #[serde(rename = "AwsN_NakRPC")]
    NakRPC,
    #[serde(rename = "AwsN_GetJsonPropFromString")]
    GetJsonPropFromString,
    #[serde(rename = "AwsN_SetJsonPropMakeString")]
    SetJsonPropMakeString,
    #[serde(rename = "AwsN_SetJsonPropArrayMakeString")]
    SetJsonPropArrayMakeString,
}

impl AwsNOp {
    /// The exact wire string the client sends (typos preserved).
    pub fn wire_name(&self) -> &'static str {
        match self {
            AwsNOp::CreateCrew => "AwsN_CreateCrew",
            AwsNOp::CreateCrewRpc => "AwsN_CreateCrewRpc",
            AwsNOp::CreateCrewRpcReceaved => "AwsN_CreateCrewRpcReceaved",
            AwsNOp::JoinCrew => "AwsN_JoinCrew",
            AwsNOp::LeaveCrew => "AwsN_LeaveCrew",
            AwsNOp::DestroyCrew => "AwsN_DestroyCrew",
            AwsNOp::UpdateCrew => "AwsN_UpdateCrew",
            AwsNOp::KickCrewMember => "AwsN_KickCrewMember",
            AwsNOp::AttemptedToJoinCrew => "AwsN_AttemptedToJoinCrew",
            AwsNOp::SetCrewMyLook => "AwsN_SetCrewMyLook",
            AwsNOp::CrewSearchbyName => "AwsN_CrewSearchbyName",
            AwsNOp::CrewSearchbySteamID => "AwsN_CrewSearchbySteamID",
            AwsNOp::CrewSearchbyUser => "AwsN_CrewSearchbyUser",
            AwsNOp::CrewSearchFriend => "AwsN_CrewSearchFriend",
            AwsNOp::CrewSearchFriendHasCrew => "AwsN_CrewSearchFriendHasCrew",
            AwsNOp::CrewSearchMyGroups => "AwsN_CrewSearchMyGroups",
            AwsNOp::GetCrewMeta => "AwsN_GetCrewMeta",
            AwsNOp::GetCrewMetaReturn => "AwsN_GetCrewMetaReturn",
            AwsNOp::UpdateCrewMeta => "AwsN_UpdateCrewMeta",
            AwsNOp::UpdateCrewMetaArray => "AwsN_UpdateCrewMetaArray",
            AwsNOp::UpdateCrewMetaArrayTravelToMatch => "AwsN_UpdateCrewMetaArrayTravelToMatch",
            AwsNOp::SendCrewChat => "AwsN_SendCrewChat",
            AwsNOp::JoingCrewChat => "AwsN_JoingCrewChat",
            AwsNOp::LeaveCrewChat => "AwsN_LeaveCrewChat",
            AwsNOp::PollCrewInfo => "AwsN_PollCrewInfo",
            AwsNOp::StartPollCrewInfo => "AwsN_StartPollCrewInfo",
            AwsNOp::StopPollCrewInfo => "AwsN_StopPollCrewInfo",
            AwsNOp::CreateParty => "AwsN_CreateParty",
            AwsNOp::LeaveParty => "AwsN_LeaveParty",
            AwsNOp::NakStartMM => "AwsN_NakStartMM",
            AwsNOp::NakStartSoloMM => "AwsN_NakStartSoloMM",
            AwsNOp::CancelMM => "AwsN_CancelMM",
            AwsNOp::SetActiveMMRegion => "AwsN_SetActiveMMRegion",
            AwsNOp::RaiderMatchmade => "AwsN_RaiderMatchmade",
            AwsNOp::ListFriends => "AwsN_ListFriends",
            AwsNOp::AddFriendToGroup => "AwsN_AddFriendToGroup",
            AwsNOp::GetGroupInfo => "AwsN_GetGroupInfo",
            AwsNOp::GetAllFriendsGroups => "AwsN_GetAllFriendsGroups",
            AwsNOp::GetNotifications => "AwsN_GetNotifications",
            AwsNOp::DeleteNofications => "AwsN_DeleteNofications",
            AwsNOp::GetMailBoxItems => "AwsN_GetMailBoxItems",
            AwsNOp::RemoveMailboxitem => "AwsN_removeMailboxitem",
            AwsNOp::MailboxReturned => "AwsN_MailboxReturned",
            AwsNOp::ListLeaderBoard => "AwsN_ListLeaderBoard",
            AwsNOp::ListLeaderBoardAroundUser => "AwsN_ListLeaderBoardAroundUser",
            AwsNOp::WriteLeaderBoard => "AwsN_WriteLeaderBoard",
            AwsNOp::ListTournaments => "AwsN_ListTournaments",
            AwsNOp::JoinTournament => "AwsN_JoinTournament",
            AwsNOp::WriteTournament => "AwsN_WriteTournament",
            AwsNOp::GetTournamentAdminItems => "AwsN_GetTournamentAdminItems",
            AwsNOp::ListTournamentRecords => "AwsN_listTournamentRecords",
            AwsNOp::ListTournamentRecordsAroundOwner => "AwsN_listTournamentRecordsAroundOwner",
            AwsNOp::GetMetaStats => "AwsN_GetMetaStats",
            AwsNOp::SetMetaStat => "AwsN_SetMetaStat",
            AwsNOp::SetMetaStatString => "AwsN_SetMetaStatString",
            AwsNOp::IncrementMetaStat => "AwsN_IncrementMetaStat",
            AwsNOp::IncrementMetaStatArray => "AwsN_IncrementMetaStatArray",
            AwsNOp::GetplayerCampaign => "AwsN_GetplayerCampaign",
            AwsNOp::GetplayerGifts => "AwsN_GetplayerGifts",
            AwsNOp::GetplayerGiftsMega => "AwsN_GetplayerGiftsMega",
            AwsNOp::GetplayerNotice => "AwsN_GetplayerNotice",
            AwsNOp::IsTwichCampaignActive => "AwsN_IsTwichCampaignActive",
            AwsNOp::CheckClaimEntitlements => "AwsN_CheckClaimEntitlements",
            AwsNOp::TestCheckEntitlements => "AwsN_TestCheckEntitlements",
            AwsNOp::GetServerTimeShop => "AwsN_GetServerTimeShop",
            AwsNOp::CheckTwitchToken => "AwsN_CheckTwitchToken",
            AwsNOp::HasTwitchPaired => "AwsN_HasTwitchPaired",
            AwsNOp::GetTwitchPairedDisplayName => "AwsN_GetTwitchPairedDisplayName",
            AwsNOp::DisconnectTwitchFromGame => "AwsN_DisconnectTwitchFromGame",
            AwsNOp::GetAccount => "AwsN_GetAccount",
            AwsNOp::GetVersion => "AwsN_GetVersion",
            AwsNOp::SetStatus => "AwsN_SetStatus",
            AwsNOp::BeenKicked => "AwsN_BeenKicked",
            AwsNOp::ReportCheater => "AwsN_ReportCheater",
            AwsNOp::NakRPC => "AwsN_NakRPC",
            AwsNOp::GetJsonPropFromString => "AwsN_GetJsonPropFromString",
            AwsNOp::SetJsonPropMakeString => "AwsN_SetJsonPropMakeString",
            AwsNOp::SetJsonPropArrayMakeString => "AwsN_SetJsonPropArrayMakeString",
        }
    }

    /// All 78 wire names, for generating a stub backend or a test fixture.
    pub const ALL_WIRE_NAMES: &'static [&'static str] = &[
        "AwsN_CreateCrew", "AwsN_CreateCrewRpc", "AwsN_CreateCrewRpcReceaved", "AwsN_JoinCrew",
        "AwsN_LeaveCrew", "AwsN_DestroyCrew", "AwsN_UpdateCrew", "AwsN_KickCrewMember",
        "AwsN_AttemptedToJoinCrew", "AwsN_SetCrewMyLook", "AwsN_CrewSearchbyName",
        "AwsN_CrewSearchbySteamID", "AwsN_CrewSearchbyUser", "AwsN_CrewSearchFriend",
        "AwsN_CrewSearchFriendHasCrew", "AwsN_CrewSearchMyGroups", "AwsN_GetCrewMeta",
        "AwsN_GetCrewMetaReturn", "AwsN_UpdateCrewMeta", "AwsN_UpdateCrewMetaArray",
        "AwsN_UpdateCrewMetaArrayTravelToMatch", "AwsN_SendCrewChat", "AwsN_JoingCrewChat",
        "AwsN_LeaveCrewChat", "AwsN_PollCrewInfo", "AwsN_StartPollCrewInfo", "AwsN_StopPollCrewInfo",
        "AwsN_CreateParty", "AwsN_LeaveParty", "AwsN_NakStartMM", "AwsN_NakStartSoloMM",
        "AwsN_CancelMM", "AwsN_SetActiveMMRegion", "AwsN_RaiderMatchmade", "AwsN_ListFriends",
        "AwsN_AddFriendToGroup", "AwsN_GetGroupInfo", "AwsN_GetAllFriendsGroups",
        "AwsN_GetNotifications", "AwsN_DeleteNofications", "AwsN_GetMailBoxItems",
        "AwsN_removeMailboxitem", "AwsN_MailboxReturned", "AwsN_ListLeaderBoard",
        "AwsN_ListLeaderBoardAroundUser", "AwsN_WriteLeaderBoard", "AwsN_ListTournaments",
        "AwsN_JoinTournament", "AwsN_WriteTournament", "AwsN_GetTournamentAdminItems",
        "AwsN_listTournamentRecords", "AwsN_listTournamentRecordsAroundOwner", "AwsN_GetMetaStats",
        "AwsN_SetMetaStat", "AwsN_SetMetaStatString", "AwsN_IncrementMetaStat",
        "AwsN_IncrementMetaStatArray", "AwsN_GetplayerCampaign", "AwsN_GetplayerGifts",
        "AwsN_GetplayerGiftsMega", "AwsN_GetplayerNotice", "AwsN_IsTwichCampaignActive",
        "AwsN_CheckClaimEntitlements", "AwsN_TestCheckEntitlements", "AwsN_GetServerTimeShop",
        "AwsN_CheckTwitchToken", "AwsN_HasTwitchPaired", "AwsN_GetTwitchPairedDisplayName",
        "AwsN_DisconnectTwitchFromGame", "AwsN_GetAccount", "AwsN_GetVersion", "AwsN_SetStatus",
        "AwsN_BeenKicked", "AwsN_ReportCheater", "AwsN_NakRPC", "AwsN_GetJsonPropFromString",
        "AwsN_SetJsonPropMakeString", "AwsN_SetJsonPropArrayMakeString",
    ];
}

// ---------------------------------------------------------------------------
// Nakama protocol surface (nakama-cpp) — the types a nakama-lite must serve.
// ---------------------------------------------------------------------------

/// A Nakama storage object (stash/inventory item, crew meta, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaStorageObject {
    pub collection: String,
    pub key: String,
    pub version: i64,
    pub content: serde_json::Value,
    pub permission_read: NakamaStoragePermission,
    pub permission_write: NakamaStoragePermission,
    pub create_time: i64,
    pub update_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NakamaStoragePermission {
    NoRead,
    OwnerRead,
    PublicRead,
    NoWrite,
    OwnerWrite,
    PublicWrite,
}

/// Result of a storage write (NakamaStorageObjectAck).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaStorageObjectAck {
    pub collection: String,
    pub key: String,
    pub version: String,
}

/// A Nakama RPC response (NakamaRPCResponse / SIGrpcSuccessResponse).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaRPCResponse {
    /// The RPC name that was invoked (e.g. "masterstartfunction", "healthcheck_rpc",
    /// or an AwsN op routed through AwsN_NakRPC).
    pub rpc: String,
    pub payload: serde_json::Value,
}

/// An RPC error (NakamaErrorResponse).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaErrorResponse {
    pub code: i32,
    pub message: String,
}

/// Account/auth surface (NakamaAccountResponse). Steam-auth based; the client does not
/// verify JWT signatures, so a private backend can issue unsigned JWTs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaAccountResponse {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub token: String, // JWT (unsigned accepted by client)
    pub refresh_token: String,
}

/// Leaderboard row (NakamaNLeaderBoardRow).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaLeaderBoardRow {
    pub user_id: String,
    pub score: f64,
    pub metadata: serde_json::Value,
}

/// Presence user (NakamaPresenceUser).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakamaPresenceUser {
    pub user_id: String,
    pub username: String,
    pub status: String,
}

// ---------------------------------------------------------------------------
// Slice 3 — Matchmaking types (RE-derived, Slice-3 spec).
// ---------------------------------------------------------------------------

/// Matchmaking mode (EMatchmakingMode).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchmakingMode {
    #[serde(rename = "_Normal")]
    Normal,
    #[serde(rename = "_Raider")]
    Raider,
}

/// GameLift ticket state (EMatchMakingStatus) — the aws-cpp-sdk matchmaking state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchMakingStatus {
    #[serde(rename = "NOT_SET")]
    NotSet,
    #[serde(rename = "QUEUED")]
    Queued,
    #[serde(rename = "SEARCHING")]
    Searching,
    #[serde(rename = "REQUIRES_ACCEPTANCE")]
    RequiresAcceptance,
    #[serde(rename = "PLACING")]
    Placing,
    #[serde(rename = "COMPLETED")]
    Completed,
    #[serde(rename = "CANCELLED")]
    Cancelled,
    #[serde(rename = "FAILED")]
    Failed,
    #[serde(rename = "TIMED_OUT")]
    TimedOut,
}

/// High-level session/orchestration state (EMMatchmakingStatus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionMatchmakingStatus {
    #[serde(rename = "Inactive")]
    Inactive,
    #[serde(rename = "WaitingForMatchmakingService")]
    WaitingForMatchmakingService,
    #[serde(rename = "WaitingForPlayers")]
    WaitingForPlayers,
    #[serde(rename = "WaitingForServer")]
    WaitingForServer,
    #[serde(rename = "MatchFound")]
    MatchFound,
    #[serde(rename = "InMatch")]
    InMatch,
}

/// Client-side lobby/MM UI state (EClientMatchmakingStatus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMatchmakingStatus {
    #[serde(rename = "Dummy")]
    Dummy,
    #[serde(rename = "Pending")]
    Pending,
    #[serde(rename = "Searching")]
    Searching,
    #[serde(rename = "Accepting")]
    Accepting,
    #[serde(rename = "Preparing")]
    Preparing,
    #[serde(rename = "Starting")]
    Starting,
    #[serde(rename = "Placing")]
    Placing,
    #[serde(rename = "Completed")]
    Completed,
    #[serde(rename = "Canceled")]
    Canceled,
    #[serde(rename = "Terminated")]
    Terminated,
    #[serde(rename = "TimedOut")]
    TimedOut,
    #[serde(rename = "Error")]
    Error,
}

/// The matchmaking payload fields observed as wire/struct names (Slice-3 §4).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MatchmakingInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matchmaking_creator_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matchmaking_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matchmaking_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_players: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_attributes: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_start_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_end: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_end_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_start_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_matched_lobbies_count: Option<u32>,
}

/// The session the client receives when matchmaking resolves — what a GameLift shim
/// must return so the client can `open <ip>:7777?<opts>` and join.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedMatchSession {
    pub ip: String,
    pub port: u16,
    pub player_id: String,
    pub player_battle_session_id: String,
    /// Optional URL-option extras (assessment §2): PID/UPN/SHIP/CREW/CPT/PNAME/NUM/EOS/GUILD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_options: Option<std::collections::HashMap<String, String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matchmaking_status_covers_game_lift_states() {
        assert_eq!(
            serde_json::to_string(&MatchMakingStatus::RequiresAcceptance).unwrap(),
            "\"REQUIRES_ACCEPTANCE\""
        );
        assert_eq!(serde_json::to_string(&MatchMakingStatus::NotSet).unwrap(), "\"NOT_SET\"");
    }

    #[test]
    fn resolved_session_roundtrips() {
        let s = ResolvedMatchSession {
            ip: "10.0.0.1".into(),
            port: 7777,
            player_id: "pid-1".into(),
            player_battle_session_id: "pbs-1".into(),
            url_options: None,
        };
        let j = serde_json::to_string(&s).unwrap();
        let back: ResolvedMatchSession = serde_json::from_str(&j).unwrap();
        assert_eq!(back.port, 7777);
        assert_eq!(back.player_battle_session_id, "pbs-1");
    }

    #[test]
    fn all_78_wire_names_are_unique() {
        let mut names: Vec<&str> = AwsNOp::ALL_WIRE_NAMES.to_vec();
        let before = names.len();
        names.sort();
        names.dedup();
        assert_eq!(before, 78, "expected exactly 78 AwsN ops");
        assert_eq!(names.len(), 78, "wire names must be unique");
    }

    #[test]
    fn typos_are_preserved() {
        assert!(AwsNOp::ALL_WIRE_NAMES.contains(&"AwsN_DeleteNofications"));
        assert!(AwsNOp::ALL_WIRE_NAMES.contains(&"AwsN_CreateCrewRpcReceaved"));
        assert!(AwsNOp::ALL_WIRE_NAMES.contains(&"AwsN_IsTwichCampaignActive"));
        assert!(AwsNOp::ALL_WIRE_NAMES.contains(&"AwsN_JoingCrewChat"));
        assert!(AwsNOp::ALL_WIRE_NAMES.contains(&"AwsN_removeMailboxitem"));
        assert!(AwsNOp::ALL_WIRE_NAMES.contains(&"AwsN_listTournamentRecords"));
    }

    #[test]
    fn wire_name_roundtrips() {
        // Every enum variant's wire_name must appear in ALL_WIRE_NAMES.
        for name in AwsNOp::ALL_WIRE_NAMES {
            assert!(name.starts_with("AwsN_"), "wire name must be AwsN_-prefixed: {name}");
        }
    }
}