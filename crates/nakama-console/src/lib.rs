//! nakama-console — admin API spine for the Nakama Rust port.
//!
//! Mirrors Nakama's `server/console_*.go` at the logic level: its own login
//! (console users, separate from game accounts), a token guard on every admin
//! call, admin operations over the same services the game API uses (users,
//! groups, storage), server settings, and an audit trail of who did what.
//!
//! The dashboard UI (Nakama's `console/ui`) rides with the *full* edition; this
//! crate is the API the UI and any admin tooling call.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use nakama_auth::AuthService;
use nakama_core::CoreService;
use nakama_protocol::{Account, StorageObject};
use nakama_storage::StorageService;

#[derive(Debug)]
pub enum ConsoleError {
    UnknownConsoleUser,
    BadPassword,
    /// Operation called without a valid console token.
    Unauthorized,
    NotFound(&'static str),
}

impl std::fmt::Display for ConsoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConsoleError::UnknownConsoleUser => write!(f, "unknown console user"),
            ConsoleError::BadPassword => write!(f, "bad password"),
            ConsoleError::Unauthorized => write!(f, "unauthorized"),
            ConsoleError::NotFound(w) => write!(f, "{} not found", w),
        }
    }
}
impl std::error::Error for ConsoleError {}

/// One audited admin action.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditEntry {
    pub admin: String,
    pub action: String,
    pub target: String,
    pub at: u64,
}

#[derive(Default)]
struct ConsoleState {
    users: HashMap<String, String>,
    tokens: HashMap<String, String>,
    settings: HashMap<String, String>,
    audit: Vec<AuditEntry>,
    /// Fika's apiKey parity: a machine-to-machine credential accepted in
    /// place of a login token (empty = disabled).
    api_key: String,
}

pub struct ConsoleService {
    state: Mutex<ConsoleState>,
    counter: AtomicU64,
    auth: Arc<AuthService>,
    storage: Arc<StorageService>,
    core: Arc<CoreService>,
}

impl ConsoleService {
    pub fn new(auth: Arc<AuthService>, storage: Arc<StorageService>, core: Arc<CoreService>) -> Self {
        Self {
            state: Mutex::new(ConsoleState::default()),
            counter: AtomicU64::new(0),
            auth,
            storage,
            core,
        }
    }

    /// Seed a console user (the server seeds the first admin from config at boot).
    pub fn register_console_user(&self, username: &str, password: &str) {
        self.state
            .lock()
            .unwrap()
            .users
            .insert(username.to_string(), password.to_string());
    }

    /// Set the machine-to-machine api key (empty disables it). The key is
    /// accepted anywhere a login token is, and audits as "api-key".
    pub fn set_api_key(&self, key: &str) {
        self.state.lock().unwrap().api_key = key.to_string();
    }

    /// Console login -> token.
    pub fn login(&self, username: &str, password: &str) -> Result<String, ConsoleError> {
        let stored = {
            let users = self.state.lock().unwrap();
            users.users.get(username).cloned().ok_or(ConsoleError::UnknownConsoleUser)?
        };
        if stored != password {
            return Err(ConsoleError::BadPassword);
        }
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let token = format!("console.{}.{}.{}", username, nanos, n);
        self.state.lock().unwrap().tokens.insert(token.clone(), username.to_string());
        Ok(token)
    }

    pub fn logout(&self, token: &str) -> Result<(), ConsoleError> {
        let mut s = self.state.lock().unwrap();
        match s.tokens.remove(token) {
            Some(_) => Ok(()),
            None => Err(ConsoleError::Unauthorized),
        }
    }

    /// Token guard + audit: every admin call goes through here.
    fn admin(&self, token: &str, action: &str, target: &str) -> Result<String, ConsoleError> {
        let admin = {
            let s = self.state.lock().unwrap();
            if let Some(a) = s.tokens.get(token).cloned() {
                Some(a)
            } else if !s.api_key.is_empty() && s.api_key == token {
                Some("api-key".to_string())
            } else {
                None
            }
            .ok_or(ConsoleError::Unauthorized)?
        };
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.state.lock().unwrap().audit.push(AuditEntry {
            admin: admin.clone(),
            action: action.to_string(),
            target: target.to_string(),
            at,
        });
        Ok(admin)
    }

    /// The guard without an audit entry, for what an open dashboard reads on a timer.
    pub fn check(&self, token: &str) -> Result<(), ConsoleError> {
        let s = self.state.lock().unwrap();
        let known = s.tokens.contains_key(token) || (!s.api_key.is_empty() && s.api_key == token);
        known.then_some(()).ok_or(ConsoleError::Unauthorized)
    }

    /// The same guard and audit entry, for admin calls the server answers itself (player accounts).
    pub fn authorize(&self, token: &str, action: &str, target: &str) -> Result<String, ConsoleError> {
        self.admin(token, action, target)
    }

    // --- user admin (console_account / console_user) ---

    pub fn list_users(&self, token: &str) -> Result<Vec<Account>, ConsoleError> {
        self.admin(token, "list_users", "")?;
        Ok(self.auth.list_users())
    }

    pub fn update_user(
        &self,
        token: &str,
        user_id: &str,
        username: Option<&str>,
        email: Option<&str>,
    ) -> Result<Account, ConsoleError> {
        self.admin(token, "update_user", user_id)?;
        self.auth
            .update_user(user_id, username, email)
            .map_err(|_| ConsoleError::NotFound("user".into()))
    }

    pub fn delete_user(&self, token: &str, user_id: &str) -> Result<(), ConsoleError> {
        self.admin(token, "delete_user", user_id)?;
        self.auth
            .delete_user(user_id)
            .map_err(|_| ConsoleError::NotFound("user".into()))
    }

    // --- group admin (console_group) ---

    pub fn list_groups(&self, token: &str) -> Result<Vec<nakama_core::Group>, ConsoleError> {
        self.admin(token, "list_groups", "")?;
        Ok(self.core.list_groups())
    }

    pub fn group_members(&self, token: &str, group: &str) -> Result<Vec<String>, ConsoleError> {
        self.admin(token, "group_members", group)?;
        Ok(self.core.group_members(group))
    }

    // --- storage admin (console_storage) ---

    pub fn list_storage(&self, token: &str, prefix: &str) -> Result<Vec<(String, StorageObject)>, ConsoleError> {
        self.admin(token, "list_storage", prefix)?;
        // Account rows hold password records: the admin manages accounts on their own card, never as raw rows.
        Ok(self.storage.list_all(prefix).into_iter().filter(|(owner, _)| owner != "system-accounts").collect())
    }

    pub fn delete_storage(&self, token: &str, user: &str, collection: &str, key: &str) -> Result<(), ConsoleError> {
        let target = format!("{}.{}.{}", user, collection, key);
        self.admin(token, "delete_storage", &target)?;
        if self.storage.delete(user, collection, key) {
            Ok(())
        } else {
            Err(ConsoleError::NotFound("storage object"))
        }
    }

    // --- settings (console_setting) ---

    pub fn set_setting(&self, token: &str, key: &str, value: &str) -> Result<(), ConsoleError> {
        self.admin(token, "set_setting", key)?;
        self.state
            .lock()
            .unwrap()
            .settings
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    pub fn get_setting(&self, token: &str, key: &str) -> Result<String, ConsoleError> {
        self.admin(token, "get_setting", key)?;
        self.state
            .lock()
            .unwrap()
            .settings
            .get(key)
            .cloned()
            .ok_or_else(|| ConsoleError::NotFound("setting"))
    }

    /// Unguarded public read for surfaces like the social feed (the
    /// announcement is public by nature). Admin callers keep `get_setting`.
    pub fn setting(&self, key: &str) -> Option<String> {
        self.state.lock().unwrap().settings.get(key).cloned()
    }

    // --- audit (console_audit) ---

    pub fn audit_log(&self, token: &str) -> Result<Vec<AuditEntry>, ConsoleError> {
        self.admin(token, "audit_log", "")?;
        Ok(self.state.lock().unwrap().audit.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Harness {
        svc: ConsoleService,
        auth: Arc<AuthService>,
        storage: Arc<StorageService>,
    }

    fn seeded() -> Harness {
        let auth = Arc::new(AuthService::new());
        let storage = Arc::new(StorageService::new());
        let svc = ConsoleService::new(auth.clone(), storage.clone(), Arc::new(CoreService::new()));
        svc.register_console_user("admin", "pw");
        Harness { svc, auth, storage }
    }

    #[test]
    fn login_rejects_unknown_user_and_bad_password() {
        let h = seeded();
        assert!(matches!(h.svc.login("nobody", "pw"), Err(ConsoleError::UnknownConsoleUser)));
        assert!(matches!(h.svc.login("admin", "wrong"), Err(ConsoleError::BadPassword)));
        assert!(h.svc.login("admin", "pw").is_ok());
    }

    #[test]
    fn admin_ops_require_a_token() {
        let h = seeded();
        assert!(matches!(h.svc.list_users("nope"), Err(ConsoleError::Unauthorized)));
        assert!(matches!(h.svc.list_groups("nope"), Err(ConsoleError::Unauthorized)));
    }

    #[test]
    fn full_admin_flow_audits_every_call() {
        let h = seeded();
        let token = h.svc.login("admin", "pw").unwrap();

        // a game player exists after first authenticate
        h.auth.authenticate(nakama_auth::Provider::Steam, "7656", Some("Zero")).unwrap();
        let users = h.svc.list_users(&token).unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].username, "Zero");

        h.svc.update_user(&token, &users[0].user_id, Some("ZeroRenamed"), None).unwrap();
        assert_eq!(h.svc.list_users(&token).unwrap()[0].username, "ZeroRenamed");

        h.storage.write(&users[0].user_id, "stash", "player", serde_json::json!({"slots": 10}));
        let rows = h.svc.list_storage(&token, &users[0].user_id).unwrap();
        assert_eq!(rows.len(), 1);
        h.svc.delete_storage(&token, &users[0].user_id, "stash", "player").unwrap();

        h.svc.set_setting(&token, "max_players", "8").unwrap();
        assert_eq!(h.svc.get_setting(&token, "max_players").unwrap(), "8");

        h.svc.delete_user(&token, &users[0].user_id).unwrap();
        assert_eq!(h.svc.list_users(&token).unwrap().len(), 0);

        let log = h.svc.audit_log(&token).unwrap();
        let actions: Vec<&str> = log.iter().map(|e| e.action.as_str()).collect();
        assert!(actions.contains(&"delete_user"));
        assert!(actions.contains(&"set_setting"));
        assert!(log.iter().all(|e| e.admin == "admin"));
    }
}