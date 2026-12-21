//! nakama-runtime — RPC dispatch + module lifecycle hooks for the Nakama Rust port.
//!
//! Mirrors Nakama's `server/runtime.go` at the logic level: a registry of RPC
//! functions keyed by id (dispatched exactly like `Runtime.Rpc(id)` there, with
//! the same "RPC function not found" / code 5 miss), a registry of module paths
//! (go / lua / javascript), and the Before/After hook points around every core
//! operation. The hook list is ported 1:1 from the `Runtime*Function` fields in
//! `server/runtime.go` (38 operations x before/after = 76 hooks).
//!
//! The scripting VMs (gopher-lua / javascript / go modules) are *backends* that
//! register handlers into this spine later; the game's 78 `AwsN_*` RPCs also
//! register native handlers here.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub type Json = serde_json::Value;

/// Identifying context of a call, mirroring the args Nakama passes to
/// `RuntimeRpcFunction` (trace id, user, session, language).
#[derive(Debug, Clone, Default)]
pub struct CallContext {
    pub trace_id: String,
    pub user_id: String,
    pub username: String,
    pub session_id: String,
    pub lang: String,
}

impl CallContext {
    pub fn anonymous() -> Self {
        Self::default()
    }

    pub fn for_user(user_id: &str, username: &str) -> Self {
        Self { user_id: user_id.to_string(), username: username.to_string(), ..Default::default() }
    }
}

/// An RPC failure. `code` matches Nakama's gRPC codes (5 = not found).
#[derive(Debug, Clone)]
pub struct RpcError {
    pub message: String,
    pub code: i32,
}

impl RpcError {
    pub fn not_found(what: &str) -> Self {
        Self { message: format!("{} not found", what), code: 5 }
    }
}

pub type RpcHandler = Arc<dyn Fn(&CallContext, Json) -> Result<Json, RpcError> + Send + Sync>;
pub type HookFn = Arc<dyn Fn(&CallContext, Json) -> Result<Json, RpcError> + Send + Sync>;

/// Hook points, ported 1:1 from `server/runtime.go`. Before hooks may
/// reject a call (return Err); after hooks observe it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hook {
    BeforeAuthenticate,
    BeforeAuthenticateApple,
    BeforeAuthenticateCustom,
    BeforeAuthenticateDevice,
    BeforeAuthenticateEmail,
    BeforeAuthenticateFacebook,
    BeforeAuthenticateFacebookInstantGame,
    BeforeAuthenticateGameCenter,
    BeforeAuthenticateGoogle,
    BeforeAuthenticateSteam,
    BeforeSessionLogout,
    BeforeSessionRefresh,
    BeforeGetAccount,
    BeforeUpdateAccount,
    BeforeDeleteAccount,
    BeforeAddFriends,
    BeforeDeleteFriends,
    BeforeBlockFriends,
    BeforeListFriends,
    BeforeListFriendsOfFriends,
    BeforeImportFacebookFriends,
    BeforeImportSteamFriends,
    BeforeCreateGroup,
    BeforeDeleteGroup,
    BeforeUpdateGroup,
    BeforeJoinGroup,
    BeforeLeaveGroup,
    BeforeListGroups,
    BeforeListGroupUsers,
    BeforeListUserGroups,
    BeforeAddGroupUsers,
    BeforeBanGroupUsers,
    BeforeDemoteGroupUsers,
    BeforeKickGroupUsers,
    BeforePromoteGroupUsers,
    BeforeListChannelMessages,
    BeforeDeleteLeaderboardRecord,
    BeforeRt,
    AfterAuthenticate,
    AfterAuthenticateApple,
    AfterAuthenticateCustom,
    AfterAuthenticateDevice,
    AfterAuthenticateEmail,
    AfterAuthenticateFacebook,
    AfterAuthenticateFacebookInstantGame,
    AfterAuthenticateGameCenter,
    AfterAuthenticateGoogle,
    AfterAuthenticateSteam,
    AfterSessionLogout,
    AfterSessionRefresh,
    AfterGetAccount,
    AfterUpdateAccount,
    AfterDeleteAccount,
    AfterAddFriends,
    AfterDeleteFriends,
    AfterBlockFriends,
    AfterListFriends,
    AfterListFriendsOfFriends,
    AfterImportFacebookFriends,
    AfterImportSteamFriends,
    AfterCreateGroup,
    AfterDeleteGroup,
    AfterUpdateGroup,
    AfterJoinGroup,
    AfterLeaveGroup,
    AfterListGroups,
    AfterListGroupUsers,
    AfterListUserGroups,
    AfterAddGroupUsers,
    AfterBanGroupUsers,
    AfterDemoteGroupUsers,
    AfterKickGroupUsers,
    AfterPromoteGroupUsers,
    AfterListChannelMessages,
    AfterDeleteLeaderboardRecord,
    AfterRt,
}

#[derive(Default)]
struct RuntimeState {
    rpcs: HashMap<String, RpcHandler>,
    hooks: HashMap<Hook, Vec<HookFn>>,
    modules: Vec<String>,
}

/// The runtime: RPC registry + module registry + hook bus.
#[derive(Default)]
pub struct Runtime {
    state: Mutex<RuntimeState>,
}

impl Runtime {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a module path (go / lua / javascript), like Nakama's
    /// GoModules / LuaModules / JavaScriptModules lists.
    pub fn register_module(&self, path: &str) {
        let mut s = self.state.lock().unwrap();
        if !s.modules.iter().any(|p| p == path) {
            s.modules.push(path.to_string());
        }
    }

    pub fn modules(&self) -> Vec<String> {
        self.state.lock().unwrap().modules.clone()
    }

    /// Register an RPC function by id, exactly as the client sends it (the 78
    /// `AwsN_*` names, typos preserved).
    pub fn register_rpc(&self, id: &str, handler: RpcHandler) {
        self.state.lock().unwrap().rpcs.insert(id.to_string(), handler);
    }

    /// Mirror of Nakama's `Runtime.Rpc(id)`.
    pub fn rpc(&self, id: &str) -> Option<RpcHandler> {
        self.state.lock().unwrap().rpcs.get(id).cloned()
    }

    /// Dispatch an RPC by id. Misses get Nakama's code-5 "RPC function not found".
    pub fn execute_rpc(&self, ctx: &CallContext, id: &str, payload: Json) -> Result<Json, RpcError> {
        match self.rpc(id) {
            Some(h) => h(ctx, payload),
            None => Err(RpcError::not_found("RPC function")),
        }
    }

    /// Subscribe a hook. Before hooks run first when the core operation runs;
    /// after hooks observe the result.
    pub fn register_hook(&self, hook: Hook, f: HookFn) {
        self.state.lock().unwrap().hooks.entry(hook).or_default().push(f);
    }

    /// Run every subscriber of a hook in registration order, returning each
    /// result. For Before hooks the caller rejects the operation on the first
    /// Err; for After hooks the results are observations.
    pub fn emit_hook(&self, hook: Hook, ctx: &CallContext, payload: Json) -> Vec<Result<Json, RpcError>> {
        let subs = self.state.lock().unwrap().hooks.get(&hook).cloned().unwrap_or_default();
        subs.iter().map(|f| f(ctx, payload.clone())).collect()
    }

    pub fn hook_count(&self, hook: Hook) -> usize {
        self.state.lock().unwrap().hooks.get(&hook).map(|v| v.len()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_dispatches_by_id_and_misses_with_code_5() {
        let rt = Runtime::new();
        rt.register_rpc(
            "CreateCrewRpcReceaved",
            Arc::new(|_ctx, payload| Ok(payload.clone())),
        );
        let ctx = CallContext::for_user("u1", "alice");
        let out = rt.execute_rpc(&ctx, "CreateCrewRpcReceaved", serde_json::json!({"crew": "raven"})).unwrap();
        assert_eq!(out, serde_json::json!({"crew": "raven"}));

        let err = rt.execute_rpc(&ctx, "DoesNotExist", serde_json::json!(null)).unwrap_err();
        assert_eq!(err.code, 5);
        assert_eq!(err.message, "RPC function not found");
    }

    #[test]
    fn hooks_run_in_registration_order_and_before_can_reject() {
        let rt = Runtime::new();
        rt.register_hook(
            Hook::AfterAuthenticate,
            Arc::new(|_ctx, p| Ok(serde_json::json!({"observed": p.clone()}))),
        );
        rt.register_hook(
            Hook::BeforeAuthenticate,
            Arc::new(|_ctx, _p| Err(RpcError { message: "banned".into(), code: 7 })),
        );
        rt.register_hook(
            Hook::BeforeAuthenticate,
            Arc::new(|_ctx, _p| Ok(serde_json::json!(null))),
        );

        let ctx = CallContext::for_user("u1", "alice");
        let after = rt.emit_hook(Hook::AfterAuthenticate, &ctx, serde_json::json!({"provider": "steam"}));
        assert_eq!(after.len(), 1);
        assert!(after[0].is_ok());

        let before = rt.emit_hook(Hook::BeforeAuthenticate, &ctx, serde_json::json!(null));
        assert_eq!(before.len(), 2);
        assert_eq!(before[0].as_ref().unwrap_err().message, "banned");
        assert!(before[1].is_ok());
    }

    #[test]
    fn module_paths_registered_once() {
        let rt = Runtime::new();
        rt.register_module("go/modules/game");
        rt.register_module("go/modules/game");
        rt.register_module("lua/modules/voice");
        assert_eq!(rt.modules(), vec!["go/modules/game", "lua/modules/voice"]);
    }
}