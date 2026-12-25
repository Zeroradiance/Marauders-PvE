//! The game's custom RPC surface: the 78 `AwsN_*` ops the client sends verbatim
//! (typos preserved exactly — `CreateCrewRpcReceaved`, `JoingCrewChat`,
//! `DeleteNofications`, `IsTwichCampaignActive`, lowercase-p `Getplayer*`,
//! lowercase-l `listTournamentRecords*`), the literal healthcheck RPC, and
//! the four verbatim lobby/stat-sync RPCs the client calls by plain name
//! (`masterstartfunction`, `statChangeArray`, `getbuildinfo`, `getsteaminfo`).
//!
//! Source of truth: `exe-re-specs/slice2-nakama-backend-spec.md` §3 (reverse-
//! engineering branch / RE work home). Names here are copied 1:1.
//!
//! Each handler maps to the ported service that owns that operation (crews are
//! groups, chat is channels, leaderboards are leaderboards, meta/mailbox are
//! storage). Ops that need a subsystem we have not ported yet are deliberately
//! NOT registered — the runtime answers them with its code-5 "RPC function not
//! found" miss, which is truthful, instead of a fake success. The unregistered
//! set and what blocks each is listed at the bottom of this file.

use std::sync::Arc;

use nakama_core::CoreService;
use nakama_match::{MatchMode, Matchmaker, RaidHostRegistry};
use nakama_realtime::MessageRouter;
use nakama_runtime::{CallContext, Json, RpcError};
use nakama_storage::StorageService;
use nakama_auth::AuthService;

/// All 78 custom ops, exact names, typos included.
pub const GAME_RPCS: [&str; 78] = [
    // crew / party (29)
    "AwsN_CreateCrew",
    "AwsN_CreateCrewRpc",
    "AwsN_CreateCrewRpcReceaved",
    "AwsN_JoinCrew",
    "AwsN_LeaveCrew",
    "AwsN_DestroyCrew",
    "AwsN_UpdateCrew",
    "AwsN_KickCrewMember",
    "AwsN_AttemptedToJoinCrew",
    "AwsN_SetCrewMyLook",
    "AwsN_CrewSearchbyName",
    "AwsN_CrewSearchbySteamID",
    "AwsN_CrewSearchbyUser",
    "AwsN_CrewSearchFriend",
    "AwsN_CrewSearchFriendHasCrew",
    "AwsN_CrewSearchMyGroups",
    "AwsN_GetCrewMeta",
    "AwsN_GetCrewMetaReturn",
    "AwsN_UpdateCrewMeta",
    "AwsN_UpdateCrewMetaArray",
    "AwsN_UpdateCrewMetaArrayTravelToMatch",
    "AwsN_SendCrewChat",
    "AwsN_JoingCrewChat",
    "AwsN_LeaveCrewChat",
    "AwsN_PollCrewInfo",
    "AwsN_StartPollCrewInfo",
    "AwsN_StopPollCrewInfo",
    "AwsN_CreateParty",
    "AwsN_LeaveParty",
    // matchmaking (5)
    "AwsN_NakStartMM",
    "AwsN_NakStartSoloMM",
    "AwsN_CancelMM",
    "AwsN_SetActiveMMRegion",
    "AwsN_RaiderMatchmade",
    // friends / groups (4)
    "AwsN_ListFriends",
    "AwsN_AddFriendToGroup",
    "AwsN_GetGroupInfo",
    "AwsN_GetAllFriendsGroups",
    // notifications / mailbox (5)
    "AwsN_GetNotifications",
    "AwsN_DeleteNofications",
    "AwsN_GetMailBoxItems",
    "AwsN_removeMailboxitem",
    "AwsN_MailboxReturned",
    // leaderboards (3)
    "AwsN_ListLeaderBoard",
    "AwsN_ListLeaderBoardAroundUser",
    "AwsN_WriteLeaderBoard",
    // tournaments (6)
    "AwsN_ListTournaments",
    "AwsN_JoinTournament",
    "AwsN_WriteTournament",
    "AwsN_GetTournamentAdminItems",
    "AwsN_listTournamentRecords",
    "AwsN_listTournamentRecordsAroundOwner",
    // player meta / stats / campaign / gifts / notices (10)
    "AwsN_GetMetaStats",
    "AwsN_SetMetaStat",
    "AwsN_SetMetaStatString",
    "AwsN_IncrementMetaStat",
    "AwsN_IncrementMetaStatArray",
    "AwsN_GetplayerCampaign",
    "AwsN_GetplayerGifts",
    "AwsN_GetplayerGiftsMega",
    "AwsN_GetplayerNotice",
    "AwsN_IsTwichCampaignActive",
    // shop / entitlements (3)
    "AwsN_CheckClaimEntitlements",
    "AwsN_TestCheckEntitlements",
    "AwsN_GetServerTimeShop",
    // twitch (4)
    "AwsN_CheckTwitchToken",
    "AwsN_HasTwitchPaired",
    "AwsN_GetTwitchPairedDisplayName",
    "AwsN_DisconnectTwitchFromGame",
    // account / version / status (5)
    "AwsN_GetAccount",
    "AwsN_GetVersion",
    "AwsN_SetStatus",
    "AwsN_BeenKicked",
    "AwsN_ReportCheater",
    // rpc / json plumbing (4)
    "AwsN_NakRPC",
    "AwsN_GetJsonPropFromString",
    "AwsN_SetJsonPropMakeString",
    "AwsN_SetJsonPropArrayMakeString",
];

/// The literal RPC the client calls verbatim (name from the exe's dispatch
/// table). `masterstartfunction` moved out to a real handler in
/// `register_all` — the lobby loads its profile from that reply.
pub const LITERAL_RPCS: [&str; 1] = ["healthcheck_rpc"];

/// The six stat boards the client writes verbatim after every raid (seen in
/// the offline client's request logs). The oracle creates boards through
/// console/migrate, so a fresh self-hosted server seeds these at boot — see
/// the divergence note in main.rs.
pub const GAME_LEADERBOARDS: [&str; 6] = [
    "TotalSP",
    "TotalPlayKD",
    "TotalPres",
    "TotalCash",
    "TotalXP",
    "TotalStash",
];

/// Services a handler needs. Cloneable (all Arcs) so each registration owns one.
#[derive(Clone)]
struct Deps {
    core: Arc<CoreService>,
    storage: Arc<StorageService>,
    auth: Arc<AuthService>,
    mm: Arc<Matchmaker>,
    parties: Arc<nakama_match::PartyRegistry>,
    raid_hosts: Arc<RaidHostRegistry>,
    router: Arc<MessageRouter>,
    runtime: Arc<nakama_runtime::Runtime>,
    server_name: String,
    /// Raid host returned in matchmaking session info (empty = null host).
    raid_host: String,
    /// Raid join port (`open <ip>:<port>`, UE default 7777).
    raid_port: u16,
    /// NAT-punch rendezvous port, advertised in MM results so parties know
    /// whom to punch with.
    punch_port: u16,
}

fn str_field(payload: &Json, key: &str) -> String {
    payload.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

/// Storage collections in the game's KV list shape: [{key, value}], with
/// value the stored object as-is. Imported saves carry the game writer's
/// stringified form ("{\r\n\t\"value\": \"65000\"\r\n}"); the client's record
/// extractor wants the nested object, so unwrap string rows on the wire.
fn collection_kv(d: &Deps, user_id: &str, collection: &str) -> Vec<Json> {
    d.storage
        .list(user_id, collection)
        .into_iter()
        .map(|o| {
            let value = match &o.value {
                Json::String(s) => {
                    serde_json::from_str::<Json>(s).unwrap_or_else(|_| o.value.clone())
                }
                other => other.clone(),
            };
            serde_json::json!({"key": o.key, "value": value})
        })
        .collect()
}

/// Only an explicit `pvp` selects the async versus path (workstream #16);
/// every other mode — including the unknown ones the ungrounded client may
/// send — keeps the proven self-host as-is placement (slice3 §6).
fn mode_of(payload: &Json) -> MatchMode {
    match str_field(payload, "mode").to_lowercase().as_str() {
        "pvp" => MatchMode::PvP,
        _ => MatchMode::PvE,
    }
}

/// Resolve an MM request into the live-style session result the client's join
/// handshake needs (slice3 §5-6): the ticket lifecycle (Searching→Placing→
/// Completed) plus the battle-session fields, the allocated raid host, and
/// the punch rendezvous. One resolution path for all three MM entry points —
/// `NakStartMM`/`RaiderMatchmade` match the caller's party as-is (self-host
/// semantics, no global queue wait), `NakStartSoloMM` the caller alone.
fn session_result(d: &Deps, ctx: &CallContext, payload: &Json, solo: bool) -> Result<Json, RpcError> {
    let mode = mode_of(payload);
    let party = if solo { None } else { d.parties.user_party(&ctx.user_id) };
    let members: Vec<String> = party
        .as_ref()
        .map(|p| p.members.clone())
        .unwrap_or_else(|| vec![ctx.user_id.clone()]);
    let ticket = d.mm.open_ticket(&ctx.user_id, party.as_ref().map(|p| p.id.clone()), mode);
    // PvP (workstream #16): two searching parties face each other in one
    // versus match with opposing sides. Async like the live flow — the first
    // party keeps searching (the ticket vocabulary the client's
    // EMatchMakingStatus expects, slice3 §3.3) and the second call pairs both
    // and completes both. Solo and PvE keep the self-host as-is semantics.
    let mut paired: Option<(String, Vec<String>, Vec<String>)> = None;
    if mode == MatchMode::PvP && !solo {
        if let Some(opp) = d.mm.find_opponent(&ticket.id) {
            let opp_members: Vec<String> = opp
                .party
                .as_ref()
                .and_then(|p| d.parties.get(p))
                .map(|p| p.members.clone())
                .unwrap_or_else(|| vec![opp.user.clone()]);
            paired = d
                .mm
                .pair_versus(&ticket.id, &members, &opp.id, &opp_members)
                .map(|id| (id, members.clone(), opp_members));
        }
        let (id, a, b) = match paired {
            Some(p) => p,
            None => {
                return Ok(serde_json::json!({
                    "matchmaking_status": "SEARCHING",
                    "ticket_id": ticket.id,
                    "mode": "pvp",
                    "party_id": party.as_ref().map(|p| p.id.clone()),
                    "party_name": party.as_ref().map(|p| p.name.clone()),
                    "region": d.mm.region(),
                }));
            }
        };
        let sides: Vec<(String, u8)> = a
            .iter()
            .map(|m| (m.clone(), 0))
            .chain(b.iter().map(|m| (m.clone(), 1)))
            .collect();
        let mut roster = a;
        roster.extend(b);
        return Ok(finish_session(d, &party, mode, id, roster, sides));
    }
    let match_id = match d.mm.resolve_ticket(&ticket.id, &members) {
        Some(id) => id,
        None => return Err(err("matchmaking ticket not active")),
    };
    Ok(finish_session(d, &party, mode, match_id, members, Vec::new()))
}

/// Build the live-style session result (slice3 §5-6) from a resolved match:
/// battle-session fields per player (with the versus team when paired), the
/// allocated raid host, and the punch rendezvous.
fn finish_session(
    d: &Deps,
    party: &Option<nakama_match::Party>,
    mode: MatchMode,
    match_id: String,
    roster: Vec<String>,
    sides: Vec<(String, u8)>,
) -> Json {
    let versus = !sides.is_empty();
    // Raid host: the pool allocator first (the GameLift-shim session
    // allocator, slice3 §6.3), then the single configured default host, else
    // null — the result never carries a fake address. A versus match takes
    // one host for the combined roster.
    let raid = match d.raid_hosts.allocate(roster.len()) {
        Some(h) => serde_json::json!({"host": h.host, "port": h.port}),
        None if d.raid_host.is_empty() => serde_json::json!({"host": null, "port": d.raid_port}),
        None => serde_json::json!({"host": d.raid_host, "port": d.raid_port}),
    };
    let team_of = |m: &str| sides.iter().find(|(u, _)| u == m).map(|(_, t)| *t).unwrap_or(0);
    let sessions: Vec<serde_json::Value> = roster
        .iter()
        .map(|m| {
            serde_json::json!({
                "player_id": m,
                "player_battle_session_id": format!("{match_id}.{m}"),
                "team": team_of(m),
            })
        })
        .collect();
    let teams = if versus {
        let mut t0: Vec<&String> = Vec::new();
        let mut t1: Vec<&String> = Vec::new();
        for (u, s) in &sides {
            if *s == 0 {
                t0.push(u);
            } else {
                t1.push(u);
            }
        }
        serde_json::json!({"0": t0, "1": t1})
    } else {
        serde_json::json!(null)
    };
    serde_json::json!({
        "matchmaking_status": "COMPLETED",
        "match_id": match_id,
        "battle_session_id": match_id,
        "matched_players": roster,
        "versus": versus,
        "teams": teams,
        "mode": format!("{mode:?}").to_lowercase(),
        "party_id": party.as_ref().map(|p| p.id.clone()),
        "party_name": party.as_ref().map(|p| p.name.clone()),
        "region": d.mm.region(),
        "sessions": sessions,
        "raid": raid,
        "punch": {"port": d.punch_port, "peers": roster},
    })
}

fn err(msg: &str) -> RpcError {
    RpcError { message: msg.to_string(), code: 3 }
}

/// Register every `AwsN_*` op this build can serve honestly.
pub fn register_all(server: &crate::Server) {
    let deps = Deps {
        core: server.core.clone(),
        storage: server.storage.clone(),
        auth: server.auth.clone(),
        mm: server.matchmaker.clone(),
        parties: server.parties.clone(),
        raid_hosts: server.raid_hosts.clone(),
        router: server.router.clone(),
        runtime: server.runtime.clone(),
        server_name: server.config.name.clone(),
        raid_host: server.config.raid_host.clone(),
        raid_port: server.config.raid_port,
        punch_port: server.config.punch_port,
    };
    let rt = server.runtime.clone();

    macro_rules! reg {
        ($id:expr, |$d:ident, $ctx:ident, $payload:ident| $body:expr) => {{
            let d = deps.clone();
            rt.register_rpc(
                $id,
                Arc::new(move |$ctx: &CallContext, $payload: Json| {
                    let $d = &d;
                    $body
                }),
            );
        }};
    }

    // --- crew / party ---
    reg!("AwsN_CreateCrew", |d, ctx, payload| {
        let name = str_field(&payload, "name");
        Ok(serde_json::json!({"crew_id": d.core.create_group(&name, &ctx.user_id)}))
    });
    reg!("AwsN_CreateCrewRpc", |d, ctx, payload| {
        let name = str_field(&payload, "name");
        Ok(serde_json::json!({"crew_id": d.core.create_group(&name, &ctx.user_id)}))
    });
    reg!("AwsN_CreateCrewRpcReceaved", |d, ctx, payload| {
        let name = str_field(&payload, "name");
        Ok(serde_json::json!({"crew_id": d.core.create_group(&name, &ctx.user_id)}))
    });
    reg!("AwsN_JoinCrew", |d, ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        Ok(serde_json::json!({"ok": d.core.join_group(&crew, &ctx.user_id)}))
    });
    reg!("AwsN_LeaveCrew", |d, ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        Ok(serde_json::json!({"ok": d.core.leave_group(&crew, &ctx.user_id)}))
    });
    reg!("AwsN_DestroyCrew", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        Ok(serde_json::json!({"ok": d.core.delete_group(&crew)}))
    });
    reg!("AwsN_UpdateCrew", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        let name = str_field(&payload, "name");
        Ok(serde_json::json!({"ok": d.core.update_group(&crew, &name)}))
    });
    reg!("AwsN_KickCrewMember", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        let user = str_field(&payload, "user");
        Ok(serde_json::json!({"ok": d.core.kick_group_member(&crew, &user)}))
    });
    reg!("AwsN_CrewSearchbyName", |d, _ctx, payload| {
        let name = str_field(&payload, "name");
        let groups = d.core.search_groups(&name);
        let crews: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        Ok(serde_json::json!({"crews": crews}))
    });
    reg!("AwsN_CrewSearchbySteamID", |d, _ctx, payload| {
        let steam = str_field(&payload, "steam_id");
        let member = format!("steam-{}", steam);
        let groups = d.core.search_groups_by_member(&member);
        let crews: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        Ok(serde_json::json!({"crews": crews}))
    });
    reg!("AwsN_CrewSearchbyUser", |d, _ctx, payload| {
        let user = str_field(&payload, "user");
        let groups = d.core.search_groups_by_member(&user);
        let crews: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        Ok(serde_json::json!({"crews": crews}))
    });
    reg!("AwsN_CrewSearchFriend", |d, ctx, _payload| {
        let mut crews = Vec::new();
        for friend in d.core.list_friends(&ctx.user_id) {
            for g in d.core.user_groups(&friend) {
                crews.push(g.name);
            }
        }
        Ok(serde_json::json!({"crews": crews}))
    });
    reg!("AwsN_CrewSearchFriendHasCrew", |d, ctx, _payload| {
        let mut has = false;
        let mut crews = Vec::new();
        for friend in d.core.list_friends(&ctx.user_id) {
            for g in d.core.user_groups(&friend) {
                has = true;
                crews.push(g.name);
            }
        }
        Ok(serde_json::json!({"has_crew": has, "crews": crews}))
    });
    reg!("AwsN_CrewSearchMyGroups", |d, ctx, _payload| {
        let groups = d.core.user_groups(&ctx.user_id);
        let crews: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        Ok(serde_json::json!({"crews": crews}))
    });
    reg!("AwsN_GetCrewMeta", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        Ok(serde_json::json!({"meta": d.storage.list(&crew, "crew_meta")}))
    });
    reg!("AwsN_GetCrewMetaReturn", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        let key = str_field(&payload, "key");
        match d.storage.read(&crew, "crew_meta", &key) {
            Some(obj) => Ok(serde_json::json!({"meta": obj.value})),
            None => Err(err("crew meta not found")),
        }
    });
    reg!("AwsN_UpdateCrewMeta", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        let key = str_field(&payload, "key");
        d.storage.write(&crew, "crew_meta", &key, payload.get("value").cloned().unwrap_or(Json::Null));
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_UpdateCrewMetaArray", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        for entry in payload.get("meta").and_then(|m| m.as_array()).cloned().unwrap_or_default() {
            let key = str_field(&entry, "key");
            d.storage.write(&crew, "crew_meta", &key, entry.get("value").cloned().unwrap_or(Json::Null));
        }
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_UpdateCrewMetaArrayTravelToMatch", |d, _ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        for entry in payload.get("meta").and_then(|m| m.as_array()).cloned().unwrap_or_default() {
            let key = str_field(&entry, "key");
            d.storage.write(&crew, "crew_meta", &key, entry.get("value").cloned().unwrap_or(Json::Null));
        }
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_SendCrewChat", |d, ctx, payload| {
        let channel = str_field(&payload, "crew_id");
        let content = str_field(&payload, "content");
        d.core.send_channel(&channel, &ctx.user_id, &content);
        Ok(serde_json::json!({"ok": true}))
    });

    // --- matchmaking (slice3 §6: ticket lifecycle + session allocator on one
    // resolution path, `session_result`) ---
    reg!("AwsN_NakStartMM", |d, ctx, payload| session_result(d, ctx, &payload, false));
    reg!("AwsN_NakStartSoloMM", |d, ctx, payload| session_result(d, ctx, &payload, true));
    reg!("AwsN_CancelMM", |d, ctx, _payload| {
        Ok(serde_json::json!({"cancelled": d.mm.cancel(&ctx.user_id)}))
    });
    reg!("AwsN_SetActiveMMRegion", |d, _ctx, payload| {
        d.mm.set_region(&str_field(&payload, "region"));
        Ok(serde_json::json!({"ok": true}))
    });

    // --- party (transient raid groups; slice3 §4 wire vocabulary) ---
    reg!("AwsN_CreateParty", |d, ctx, payload| {
        let mut name = str_field(&payload, "name");
        if name.is_empty() {
            name = if ctx.username.is_empty() {
                "raider's party".to_string()
            } else {
                format!("{}'s party", ctx.username)
            };
        }
        let p = d.parties.create(&name, &ctx.user_id);
        Ok(serde_json::json!({"party_id": p.id, "party_name": p.name, "members": p.members}))
    });
    reg!("AwsN_LeaveParty", |d, ctx, _payload| {
        let left = d
            .parties
            .user_party(&ctx.user_id)
            .map(|p| d.parties.leave(&p.id, &ctx.user_id))
            .unwrap_or(false);
        Ok(serde_json::json!({"left": left}))
    });
    // RaiderMatchmade: raider-mode MM — same resolution path (party as-is).
    reg!("AwsN_RaiderMatchmade", |d, ctx, payload| session_result(d, ctx, &payload, false));

    // --- crew chat / info (PGOS-bypassed crew surface, slice16 §3: once PGOS
    // is dead the backend is the membership/chat source) ---
    // Chat ops share SendCrewChat's channel naming: the channel IS the raw
    // crew id, so history written by SendCrewChat is what join returns.
    reg!("AwsN_JoiningCrewChat", |d, ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        d.router.streams.lock().unwrap().join(&crew, &ctx.user_id);
        Ok(serde_json::json!({"ok": true, "channel": crew, "messages": d.core.channel_messages(&crew)}))
    });
    reg!("AwsN_LeaveCrewChat", |d, ctx, payload| {
        let crew = str_field(&payload, "crew_id");
        d.router.streams.lock().unwrap().leave(&crew, &ctx.user_id);
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_PollCrewInfo", |d, _ctx, payload| {
        let crew = str_field(&payload, "group");
        match d.core.get_group(&crew) {
            Some(g) => Ok(serde_json::json!({
                "group": g,
                "looks": d.core.crew_looks(&crew),
                "poll_active": d.core.crew_poll_active(&crew),
            })),
            None => Err(err("unknown crew")),
        }
    });
    reg!("AwsN_StartPollCrewInfo", |d, _ctx, payload| {
        d.core.start_crew_poll(&str_field(&payload, "group"));
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_StopPollCrewInfo", |d, _ctx, payload| {
        d.core.stop_crew_poll(&str_field(&payload, "group"));
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_SetCrewMyLook", |d, ctx, payload| {
        let crew = str_field(&payload, "group");
        d.core.set_crew_look(&crew, &ctx.user_id, &str_field(&payload, "look"));
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_AttemptedToJoinCrew", |d, ctx, payload| {
        let crew = str_field(&payload, "group");
        // tell the existing members somebody tried to join; the push would ride
        // realtime on a live client, the notification is the ported surface.
        for m in d.core.group_members(&crew) {
            if m != ctx.user_id {
                d.core.send_notification(&m, "crew_join_attempt", &ctx.user_id);
            }
        }
        Ok(serde_json::json!({"ok": true}))
    });

    // --- friends / groups ---
    reg!("AwsN_ListFriends", |d, ctx, _payload| {
        Ok(serde_json::json!({"friends": d.core.list_friends(&ctx.user_id)}))
    });
    reg!("AwsN_GetGroupInfo", |d, _ctx, payload| {
        let group = str_field(&payload, "group");
        match d.core.get_group(&group) {
            Some(g) => Ok(serde_json::json!({"group": g})),
            None => Err(err("group not found")),
        }
    });
    reg!("AwsN_GetAllFriendsGroups", |d, ctx, _payload| {
        let mut groups = Vec::new();
        for friend in d.core.list_friends(&ctx.user_id) {
            for g in d.core.user_groups(&friend) {
                groups.push(g);
            }
        }
        Ok(serde_json::json!({"groups": groups}))
    });

    // --- notifications / mailbox ---
    reg!("AwsN_GetNotifications", |d, ctx, _payload| {
        Ok(serde_json::json!({"notifications": d.core.list_notifications(&ctx.user_id)}))
    });
    reg!("AwsN_DeleteNofications", |d, ctx, _payload| {
        Ok(serde_json::json!({"deleted": d.core.delete_notifications(&ctx.user_id)}))
    });
    reg!("AwsN_GetMailBoxItems", |d, ctx, _payload| {
        Ok(serde_json::json!({"items": d.storage.list(&ctx.user_id, "mailbox")}))
    });
    reg!("AwsN_removeMailboxitem", |d, ctx, payload| {
        let key = str_field(&payload, "key");
        Ok(serde_json::json!({"ok": d.storage.delete(&ctx.user_id, "mailbox", &key)}))
    });

    // --- leaderboards ---
    reg!("AwsN_ListLeaderBoard", |d, _ctx, payload| {
        let board = str_field(&payload, "board");
        let n = payload.get("n").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        Ok(serde_json::json!({"records": d.core.leaderboard_top(&board, n)}))
    });
    reg!("AwsN_ListLeaderBoardAroundUser", |d, ctx, payload| {
        let board = str_field(&payload, "board");
        let n = payload.get("n").and_then(|v| v.as_u64()).unwrap_or(5) as usize;
        Ok(serde_json::json!({"records": d.core.leaderboard_around(&board, &ctx.user_id, n)}))
    });
    reg!("AwsN_WriteLeaderBoard", |d, ctx, payload| {
        let board = str_field(&payload, "board");
        let score = payload.get("score").and_then(|v| v.as_i64()).unwrap_or(0);
        d.core.submit_score(&board, &ctx.user_id, score, payload.get("metadata").cloned().unwrap_or(Json::Null));
        Ok(serde_json::json!({"ok": true}))
    });

    // --- player meta / stats ---
    reg!("AwsN_GetMetaStats", |d, ctx, _payload| {
        Ok(serde_json::json!({"stats": d.storage.list(&ctx.user_id, "meta_stats")}))
    });
    reg!("AwsN_SetMetaStat", |d, ctx, payload| {
        let key = str_field(&payload, "key");
        d.storage.write(&ctx.user_id, "meta_stats", &key, payload.get("value").cloned().unwrap_or(Json::Null));
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_SetMetaStatString", |d, ctx, payload| {
        let key = str_field(&payload, "key");
        d.storage.write(&ctx.user_id, "meta_stats", &key, serde_json::json!(str_field(&payload, "value")));
        Ok(serde_json::json!({"ok": true}))
    });
    reg!("AwsN_IncrementMetaStat", |d, ctx, payload| {
        let key = str_field(&payload, "key");
        let delta = payload.get("delta").and_then(|v| v.as_i64()).unwrap_or(1);
        let current = d
            .storage
            .read(&ctx.user_id, "meta_stats", &key)
            .and_then(|o| o.value.as_i64())
            .unwrap_or(0);
        d.storage.write(&ctx.user_id, "meta_stats", &key, serde_json::json!(current + delta));
        Ok(serde_json::json!({"value": current + delta}))
    });
    reg!("AwsN_IncrementMetaStatArray", |d, ctx, payload| {
        for entry in payload.get("stats").and_then(|m| m.as_array()).cloned().unwrap_or_default() {
            let key = str_field(&entry, "key");
            let delta = entry.get("delta").and_then(|v| v.as_i64()).unwrap_or(1);
            let current = d
                .storage
                .read(&ctx.user_id, "meta_stats", &key)
                .and_then(|o| o.value.as_i64())
                .unwrap_or(0);
            d.storage.write(&ctx.user_id, "meta_stats", &key, serde_json::json!(current + delta));
        }
        Ok(serde_json::json!({"ok": true}))
    });

    // --- player campaign / gifts / notices (storage-backed) ---
    reg!("AwsN_GetplayerCampaign", |d, ctx, _payload| {
        Ok(serde_json::json!({"campaign": d.storage.list(&ctx.user_id, "campaign")}))
    });
    reg!("AwsN_GetplayerGifts", |d, ctx, _payload| {
        Ok(serde_json::json!({"gifts": d.storage.list(&ctx.user_id, "gifts")}))
    });
    reg!("AwsN_GetplayerGiftsMega", |d, ctx, _payload| {
        Ok(serde_json::json!({"gifts": d.storage.list(&ctx.user_id, "gifts_mega")}))
    });
    reg!("AwsN_GetplayerNotice", |d, ctx, _payload| {
        Ok(serde_json::json!({"notices": d.storage.list(&ctx.user_id, "notices")}))
    });

    // --- shop ---
    reg!("AwsN_GetServerTimeShop", |_d, _ctx, _payload| {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        Ok(serde_json::json!({"time": millis}))
    });

    // --- account / version / status ---
    reg!("AwsN_GetAccount", |d, ctx, _payload| {
        match d.auth.get_user(&ctx.user_id) {
            Ok(account) => Ok(serde_json::json!({"account": account})),
            Err(_) => Err(err("account not found")),
        }
    });
    reg!("AwsN_GetVersion", |d, _ctx, _payload| {
        Ok(serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "server": d.server_name,
        }))
    });
    reg!("AwsN_SetStatus", |d, ctx, payload| {
        d.router.set_status(&ctx.user_id, &str_field(&payload, "status"));
        Ok(serde_json::json!({"ok": true}))
    });

    // --- rpc / json plumbing ---
    reg!("AwsN_NakRPC", |d, ctx, payload| {
        let id = str_field(&payload, "id");
        d.runtime.execute_rpc(ctx, &id, payload.get("payload").cloned().unwrap_or(Json::Null))
    });
    reg!("AwsN_GetJsonPropFromString", |_d, _ctx, payload| {
        let text = str_field(&payload, "json");
        let prop = str_field(&payload, "prop");
        match serde_json::from_str::<Json>(&text) {
            Ok(value) => Ok(serde_json::json!({"value": value.get(&prop).cloned().unwrap_or(Json::Null)})),
            Err(e) => Err(err(&format!("bad json: {}", e))),
        }
    });
    reg!("AwsN_SetJsonPropMakeString", |_d, _ctx, payload| {
        let text = str_field(&payload, "json");
        let prop = str_field(&payload, "prop");
        let mut value: Json = serde_json::from_str(&text).unwrap_or_else(|_| Json::Object(serde_json::Map::new()));
        if let Json::Object(map) = &mut value {
            map.insert(prop, payload.get("value").cloned().unwrap_or(Json::Null));
        }
        Ok(serde_json::json!({"json": value.to_string()}))
    });
    reg!("AwsN_SetJsonPropArrayMakeString", |_d, _ctx, payload| {
        let text = str_field(&payload, "json");
        let prop = str_field(&payload, "prop");
        let mut value: Json = serde_json::from_str(&text).unwrap_or_else(|_| Json::Object(serde_json::Map::new()));
        if let Json::Object(map) = &mut value {
            map.insert(prop, payload.get("values").cloned().unwrap_or(Json::Array(Vec::new())));
        }
        Ok(serde_json::json!({"json": value.to_string()}))
    });

    // --- lobby / stat-sync RPCs the client calls verbatim (grounded in the
    // stand-in's rpc() table and the offline client's request logs) ---
    reg!("masterstartfunction", |d, ctx, _payload| {
        // The lobby loads the whole profile from this reply: the stored KV
        // collections ride back in the game's {key, value} shape. A fresh
        // account simply answers with empty lists.
        let servertime = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|s| s.as_secs().to_string())
            .unwrap_or_else(|_| "0".to_string());
        Ok(serde_json::json!({
            "messages": {},
            "prestige": {},
            "raidertime": 0,
            "servertime": servertime,
            "cosequip": collection_kv(d, &ctx.user_id, "cosequipped"),
            "gifts": collection_kv(d, &ctx.user_id, "gifts"),
            "playerstats": collection_kv(d, &ctx.user_id, "playerstats"),
        }))
    });
    reg!("statChangeArray", |d, ctx, payload| {
        let mut deltas: Vec<(String, i64)> = Vec::new();
        if let Some(entries) = payload.get("arrayIn").and_then(|v| v.as_array()) {
            for entry in entries {
                let stat = str_field(entry, "stat");
                if stat.is_empty() {
                    continue;
                }
                let amount = entry.get("amount").and_then(|v| v.as_i64()).unwrap_or(0);
                deltas.push((stat, amount));
            }
        }
        let account = d
            .auth
            .apply_stat_deltas(&ctx.user_id, &deltas)
            .map_err(|_| err("no account"))?;
        Ok(serde_json::json!({
            "id": account.user_id,
            "username": account.username,
            "display_name": account.display_name.unwrap_or_default(),
            "avatar_url": account.avatar_url.unwrap_or_default(),
            "online": true,
            "metadata": account.metadata,
        }))
    });
    reg!("getbuildinfo", |_d, _ctx, _payload| {
        // The "maintenence" misspelling is deliberate: the game's own code
        // reads that exact key (stand-in parity — fixing the spelling here
        // would break the client).
        Ok(serde_json::json!({"branch": {"maintenence": false, "version": 0}, "vtoken": ""}))
    });
    reg!("getsteaminfo", |d, ctx, _payload| {
        let account = d.auth.get_user(&ctx.user_id).ok();
        Ok(serde_json::json!({
            "avatar": account.as_ref().and_then(|a| a.avatar_url.clone()).unwrap_or_default(),
            "nick": account
                .as_ref()
                .map(|a| a.display_name.clone().unwrap_or_else(|| a.username.clone()))
                .unwrap_or_default(),
        }))
    });
    reg!("guild_getinfo", |_d, _ctx, _payload| {
        // The guild UI polls this on lobby entry (kismet: the guild callback
        // reads `group_list`; length <= 0 takes the stable "not in guild"
        // default). A 400 left the widget stuck in its loading state until the
        // client retried — the Guild-text blink the user saw 2026-12-23. An
        // empty group_list is the well-formed not-in-guild answer.
        Ok(serde_json::json!({"group_list": []}))
    });
}

/// Ops deliberately NOT registered yet, and what blocks each. The runtime
/// answers these with its code-5 miss until the blocking workstream lands.
///
/// (The 9 crew/party RPCs + `AwsN_RaiderMatchmade` landed with the party/raid
/// workstream: parties, crew chat/info, and the MM ticket + session allocator.
/// What remains blocked below is raid *hosting* (headless UE raid) and the
/// other workstreams.)
///
/// - `AwsN_AddFriendToGroup` → audit done 2026-12-22: the exe's client call
///   site was never decompiled (the string only sits in the op-name table;
///   the steamclient64.dll "AddFriendToGroup" hit is the Steam SDK's
///   CClientJobAddFriendToGroup — a false friend), so the payload semantics
///   stay ungrounded and the op stays blocked.
/// - `AwsN_MailboxReturned` → mailbox delivery flow (server pushes, not RPC).
/// - tournaments (6) → the store IS ported (nakama-core `tournament.rs`,
///   oracle-faithful deadlines/join/write/list); the ops stay unregistered
///   until the client payload shapes are grounded (the tournament client
///   funcs were never decompiled).
/// - twitch (4) + `AwsN_IsTwichCampaignActive` → Twitch integration workstream.
/// - `AwsN_BeenKicked`, `AwsN_ReportCheater` → kick/ban registry + reporting
///   flow (server-side moderation) not ported yet.
pub const UNREGISTERED_BLOCKED: [&str; 17] = [
    "AwsN_AddFriendToGroup",
    "AwsN_MailboxReturned",
    "AwsN_ListTournaments",
    "AwsN_JoinTournament",
    "AwsN_WriteTournament",
    "AwsN_GetTournamentAdminItems",
    "AwsN_listTournamentRecords",
    "AwsN_listTournamentRecordsAroundOwner",
    "AwsN_IsTwichCampaignActive",
    "AwsN_CheckClaimEntitlements",
    "AwsN_TestCheckEntitlements",
    "AwsN_CheckTwitchToken",
    "AwsN_HasTwitchPaired",
    "AwsN_GetTwitchPairedDisplayName",
    "AwsN_DisconnectTwitchFromGame",
    "AwsN_BeenKicked",
    "AwsN_ReportCheater",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::Server;
    use std::sync::Arc;

    fn booted() -> Arc<Server> {
        let server = Arc::new(Server::boot(Config::test()));
        register_all(&server);
        server
    }

    #[test]
    fn all_78_names_present_no_duplicates_typos_included() {
        let mut sorted = GAME_RPCS.to_vec();
        sorted.sort();
        let unique: Vec<&str> = sorted.iter().copied().collect::<std::collections::HashSet<&str>>().into_iter().collect();
        assert_eq!(GAME_RPCS.len(), 78);
        assert_eq!(unique.len(), 78);
        assert!(GAME_RPCS.contains(&"AwsN_CreateCrewRpcReceaved"));
        assert!(GAME_RPCS.contains(&"AwsN_JoingCrewChat"));
        assert!(GAME_RPCS.contains(&"AwsN_DeleteNofications"));
        assert!(GAME_RPCS.contains(&"AwsN_IsTwichCampaignActive"));
        assert!(GAME_RPCS.contains(&"AwsN_GetplayerGifts"));
        assert!(GAME_RPCS.contains(&"AwsN_listTournamentRecords"));
    }

    #[test]
    fn no_rpc_can_write_an_account() {
        let server = booted();
        let ctx = CallContext::for_user("steam-7656", "Zero");
        let forged = serde_json::json!({"id": "x.crew_meta.k", "number": 1000101, "username": "Bob",
            "disabled": false, "must_change": false, "created": 0, "password": "1$00$00"});
        let body = serde_json::json!({"crew_id": "system-accounts.players.x", "key": "k", "value": forged});
        let _ = server.runtime.execute_rpc(&ctx, "AwsN_UpdateCrewMeta", body);
        assert!(server.accounts.list().is_empty(), "an RPC wrote an account");
    }

    #[test]
    fn crew_and_leaderboard_round_trip() {
        let server = booted();
        let ctx = CallContext::for_user("steam-7656", "Zero");
        let out = server
            .runtime
            .execute_rpc(&ctx, "AwsN_CreateCrew", serde_json::json!({"name": "raven squad"}))
            .unwrap();
        let crew = out.get("crew_id").and_then(|v| v.as_str()).unwrap().to_string();
        let ctx2 = CallContext::for_user("steam-7657", "Buddy");
        server.runtime.execute_rpc(&ctx2, "AwsN_JoinCrew", serde_json::json!({"crew_id": crew})).unwrap();
        let my = server.runtime.execute_rpc(&ctx, "AwsN_CrewSearchMyGroups", serde_json::json!({})).unwrap();
        assert_eq!(my["crews"][0], "raven squad");

        server
            .runtime
            .execute_rpc(&ctx, "AwsN_WriteLeaderBoard", serde_json::json!({"board": "kills", "score": 10}))
            .unwrap();
        let top = server
            .runtime
            .execute_rpc(&ctx, "AwsN_ListLeaderBoard", serde_json::json!({"board": "kills", "n": 5}))
            .unwrap();
        assert_eq!(top["records"][0]["score"], 10);
    }

    #[test]
    fn nakrpc_passthrough_and_json_props() {
        let server = booted();
        let ctx = CallContext::anonymous();
        let out = server
            .runtime
            .execute_rpc(
                &ctx,
                "AwsN_NakRPC",
                serde_json::json!({"id": "healthcheck_rpc", "payload": {}}),
            )
            .unwrap();
        // execute_rpc returns the handler result verbatim; the HTTP layer adds
        // Nakama's {"payload": ...} REST wrapper.
        assert_eq!(out["status"], "ok");

        let prop = server
            .runtime
            .execute_rpc(
                &ctx,
                "AwsN_GetJsonPropFromString",
                serde_json::json!({"json": "{\"a\": 5}", "prop": "a"}),
            )
            .unwrap();
        assert_eq!(prop["value"], 5);
    }

    #[test]
    fn literal_rpcs_dispatch() {
        let server = booted();
        let ctx = CallContext::anonymous();
        for name in LITERAL_RPCS {
            let out = server.runtime.execute_rpc(&ctx, name, serde_json::json!({})).unwrap();
            assert!(out.is_object(), "{} returned non-object", name);
        }
    }

    #[test]
    fn lobby_profile_and_stat_sync_round_trip() {
        let server = booted();
        let acc = server
            .auth
            .authenticate_with_create(nakama_auth::Provider::Steam, "lobby-steam", None, true)
            .unwrap();
        let ctx = CallContext::for_user(&acc.user_id, "Lobby");
        server
            .storage
            .write(&ctx.user_id, "playerstats", "cash", serde_json::json!({"value": "65000"}));
        // Imported-save form: the game writer's stringified nested JSON.
        server
            .storage
            .write(
                &ctx.user_id,
                "playerstats",
                "points",
                serde_json::json!("{\r\n\t\"value\": \"42\"\r\n}"),
            );

        let profile = server
            .runtime
            .execute_rpc(&ctx, "masterstartfunction", serde_json::json!({}))
            .unwrap();
        let stats = profile["playerstats"].as_array().unwrap();
        assert_eq!(stats.len(), 2);
        let cash = stats.iter().find(|s| s["key"] == "cash").expect("cash row");
        assert_eq!(cash["value"]["value"], "65000");
        let points = stats
            .iter()
            .find(|s| s["key"] == "points")
            .expect("points row");
        assert_eq!(points["value"]["value"], "42");
        assert!(profile["servertime"].as_str().unwrap().parse::<u64>().is_ok());
        assert!(profile["cosequip"].as_array().unwrap().is_empty());

        let synced = server
            .runtime
            .execute_rpc(
                &ctx,
                "statChangeArray",
                serde_json::json!({"arrayIn": [{"stat": "cash", "amount": 500}, {"stat": "xp", "amount": 10}]}),
            )
            .unwrap();
        assert_eq!(synced["id"], acc.user_id);
        assert_eq!(synced["metadata"]["cash"], 500);
        assert_eq!(synced["metadata"]["xp"], 10);

        let build = server
            .runtime
            .execute_rpc(&ctx, "getbuildinfo", serde_json::json!({}))
            .unwrap();
        assert_eq!(build["branch"]["maintenence"], false);
        let steam = server
            .runtime
            .execute_rpc(&ctx, "getsteaminfo", serde_json::json!({}))
            .unwrap();
        assert!(steam["nick"].is_string());
        assert!(steam["avatar"].is_string());
    }

    #[test]
    fn unregistered_ops_miss_with_code_5() {
        let server = booted();
        let ctx = CallContext::anonymous();
        let err = server
            .runtime
            .execute_rpc(&ctx, "AwsN_BeenKicked", serde_json::json!({}))
            .unwrap_err();
        assert_eq!(err.code, 5);
        // every blocked name is also in the 78
        for name in UNREGISTERED_BLOCKED {
            assert!(GAME_RPCS.contains(&name), "{} missing from GAME_RPCS", name);
        }
    }

    #[test]
    fn party_to_match_session_flow() {
        let server = booted();
        let host = CallContext::for_user("steam-h", "Host");
        let buddy = CallContext::for_user("steam-b", "Buddy");

        // host creates a party, buddy joins
        let created = server
            .runtime
            .execute_rpc(&host, "AwsN_CreateParty", serde_json::json!({"name": "raven squad"}))
            .unwrap();
        let party_id = created["party_id"].as_str().unwrap().to_string();
        assert_eq!(created["party_name"], "raven squad");
        assert!(server.parties.join(&party_id, "steam-b"));

        // raider matchmaking resolves the party into a match with session fields
        let mm = server
            .runtime
            .execute_rpc(&host, "AwsN_RaiderMatchmade", serde_json::json!({"mode": "pve"}))
            .unwrap();
        assert_eq!(mm["matchmaking_status"], "COMPLETED");
        let matched = mm["matched_players"].as_array().unwrap();
        assert_eq!(matched.len(), 2);
        assert_eq!(mm["battle_session_id"], mm["match_id"]);
        assert_eq!(mm["sessions"].as_array().unwrap().len(), 2);
        // raid host unconfigured in tests -> null, never a fake address
        assert!(mm["raid"]["host"].is_null());
        assert_eq!(mm["punch"]["peers"].as_array().unwrap().len(), 2);

        // crew chat join/leave + look + poll surface
        let crew_out = server
            .runtime
            .execute_rpc(&host, "AwsN_CreateCrew", serde_json::json!({"name": "raven crew"}))
            .unwrap();
        let crew = crew_out["crew_id"].as_str().unwrap().to_string();
        // chat history written by SendCrewChat is what join returns
        server
            .runtime
            .execute_rpc(
                &host,
                "AwsN_SendCrewChat",
                serde_json::json!({"crew_id": crew, "content": "assemble"}),
            )
            .unwrap();
        let joined = server
            .runtime
            .execute_rpc(&buddy, "AwsN_JoiningCrewChat", serde_json::json!({"crew_id": crew}))
            .unwrap();
        assert_eq!(joined["channel"], crew);
        assert_eq!(joined["messages"].as_array().unwrap().len(), 1);
        server
            .runtime
            .execute_rpc(&buddy, "AwsN_LeaveCrewChat", serde_json::json!({"crew_id": crew}))
            .unwrap();
        server
            .runtime
            .execute_rpc(
                &buddy,
                "AwsN_SetCrewMyLook",
                serde_json::json!({"group": crew, "look": "captain"}),
            )
            .unwrap();
        let info = server
            .runtime
            .execute_rpc(&host, "AwsN_PollCrewInfo", serde_json::json!({"group": crew}))
            .unwrap();
        assert_eq!(info["looks"]["steam-b"], "captain");

        // leaving the party reports honestly
        let left = server
            .runtime
            .execute_rpc(&buddy, "AwsN_LeaveParty", serde_json::json!({}))
            .unwrap();
        assert_eq!(left["left"], true);
    }

    #[test]
    fn mm_entry_points_unified_and_hosts_allocated_from_pool() {
        let mut cfg = Config::test();
        cfg.raid_hosts = "10.0.0.1:7777:2,10.0.0.2:7777:2,10.0.0.3:7777:1".to_string();
        let server = Arc::new(Server::boot(cfg));
        register_all(&server);

        // party of two -> NakStartMM takes the first idle host that fits
        let host = CallContext::for_user("steam-h", "Host");
        let created = server
            .runtime
            .execute_rpc(&host, "AwsN_CreateParty", serde_json::json!({"name": "squad"}))
            .unwrap();
        let party_id = created["party_id"].as_str().unwrap().to_string();
        server.parties.join(&party_id, "steam-b");
        let mm1 = server
            .runtime
            .execute_rpc(&host, "AwsN_NakStartMM", serde_json::json!({"mode": "pve"}))
            .unwrap();
        assert_eq!(mm1["matchmaking_status"], "COMPLETED");
        assert_eq!(mm1["matched_players"].as_array().unwrap().len(), 2);
        assert_eq!(mm1["raid"]["host"], "10.0.0.1");
        assert_eq!(mm1["raid"]["port"], 7777);
        assert!(mm1["region"].is_null());
        assert_eq!(mm1["battle_session_id"], mm1["match_id"]);

        // solo MM -> host 1 is in use, takes host 2
        let solo_user = CallContext::for_user("steam-s", "Solo");
        let mm2 = server
            .runtime
            .execute_rpc(&solo_user, "AwsN_NakStartSoloMM", serde_json::json!({"mode": "pve"}))
            .unwrap();
        assert_eq!(mm2["raid"]["host"], "10.0.0.2");
        assert_eq!(mm2["matched_players"].as_array().unwrap().len(), 1);

        // raider MM by a third user -> the capacity-1 host
        let third = CallContext::for_user("steam-t", "Third");
        let mm3 = server
            .runtime
            .execute_rpc(&third, "AwsN_RaiderMatchmade", serde_json::json!({}))
            .unwrap();
        assert_eq!(mm3["raid"]["host"], "10.0.0.3");

        // pool exhausted -> null host, never a fake address
        let fourth = CallContext::for_user("steam-f", "Fourth");
        let mm4 = server
            .runtime
            .execute_rpc(&fourth, "AwsN_NakStartMM", serde_json::json!({}))
            .unwrap();
        assert!(mm4["raid"]["host"].is_null());
        assert_eq!(mm4["matchmaking_status"], "COMPLETED");

        // in-use bookkeeping is honest
        let in_use = server.raid_hosts.list().iter().filter(|h| h.in_use).count();
        assert_eq!(in_use, 3);
    }

    #[test]
    fn pvp_parties_pair_into_one_versus_match() {
        let mut cfg = Config::test();
        cfg.raid_hosts = "10.0.0.1:7777:8".to_string();
        let server = Arc::new(Server::boot(cfg));
        register_all(&server);

        let host = CallContext::for_user("steam-h", "Host");
        let created = server
            .runtime
            .execute_rpc(&host, "AwsN_CreateParty", serde_json::json!({"name": "alpha"}))
            .unwrap();
        let alpha = created["party_id"].as_str().unwrap().to_string();
        server.parties.join(&alpha, "steam-b");

        let foe = CallContext::for_user("steam-x", "Foe");
        let c2 = server
            .runtime
            .execute_rpc(&foe, "AwsN_CreateParty", serde_json::json!({"name": "beta"}))
            .unwrap();
        let beta = c2["party_id"].as_str().unwrap().to_string();
        server.parties.join(&beta, "steam-y");

        // beta searches first: nobody to face yet -> the ticket keeps searching
        let s1 = server
            .runtime
            .execute_rpc(&foe, "AwsN_NakStartMM", serde_json::json!({"mode": "pvp"}))
            .unwrap();
        assert_eq!(s1["matchmaking_status"], "SEARCHING");
        assert!(s1["match_id"].is_null());

        // alpha's MM call faces beta: one versus match, both rosters placed
        let s2 = server
            .runtime
            .execute_rpc(&host, "AwsN_NakStartMM", serde_json::json!({"mode": "pvp"}))
            .unwrap();
        assert_eq!(s2["matchmaking_status"], "COMPLETED");
        assert_eq!(s2["versus"], true);
        assert_eq!(s2["battle_session_id"], s2["match_id"]);
        let matched = s2["matched_players"].as_array().unwrap();
        assert_eq!(matched.len(), 4);
        assert_eq!(s2["teams"]["0"], serde_json::json!(["steam-h", "steam-b"]));
        assert_eq!(s2["teams"]["1"], serde_json::json!(["steam-x", "steam-y"]));
        let sessions = s2["sessions"].as_array().unwrap();
        assert_eq!(sessions[0]["team"], 0);
        assert_eq!(sessions[2]["team"], 1);
        // one host for the combined roster
        assert_eq!(s2["raid"]["host"], "10.0.0.1");
        assert_eq!(s2["punch"]["peers"].as_array().unwrap().len(), 4);

        // PvE keeps the as-is semantics: immediate, no versus, no teams
        let pve = server
            .runtime
            .execute_rpc(&host, "AwsN_NakStartMM", serde_json::json!({"mode": "pve"}))
            .unwrap();
        assert_eq!(pve["matchmaking_status"], "COMPLETED");
        assert_eq!(pve["versus"], false);
        assert!(pve["teams"].is_null());
        assert_eq!(pve["matched_players"].as_array().unwrap().len(), 2);
    }
}