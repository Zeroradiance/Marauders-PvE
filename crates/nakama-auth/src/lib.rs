//! nakama-auth — auth + session for the Nakama Rust port.
//!
//! Mirrors Nakama's `core_authenticate.go` / `api_session.go` / `session_registry.go`:
//! authenticate via a provider -> issue a session token -> look up / logout sessions.
//! The game's first touch is auth, so this crate is the spine's entry point.
//!
//! Note: the Marauders client does NOT verify JWT signatures (proven via the stand-in),
//! so tokens are simple opaque strings here; real JWT signing lands with integration.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use nakama_protocol::{Account, Session};

/// Authentication provider (mirrors Nakama's provider registry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Custom,
    Device,
    Email,
    Steam,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Custom => "custom",
            Provider::Device => "device",
            Provider::Email => "email",
            Provider::Steam => "steam",
        }
    }
}

#[derive(Debug)]
pub enum AuthError {
    /// Provider not yet implemented (lands with integration).
    UnsupportedProvider(Provider),
    /// Token not found / logged out.
    SessionNotFound,
    /// No account with that id.
    AccountNotFound,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::UnsupportedProvider(p) => write!(f, "provider {} not supported yet", p.as_str()),
            AuthError::SessionNotFound => write!(f, "session not found"),
            AuthError::AccountNotFound => write!(f, "account not found"),
        }
    }
}
impl std::error::Error for AuthError {}

/// In-memory session registry (mirrors session_registry.go). Persistent backing
/// (storage crate) lands in a later phase; this is the working spine for now.
#[derive(Default)]
pub struct AuthService {
    sessions: Mutex<HashMap<String, Session>>,
    accounts: Mutex<HashMap<String, Account>>,
    counter: AtomicU64,
}

impl AuthService {
    pub fn new() -> Self {
        Self::default()
    }

    /// Authenticate an id under a provider and issue a session.
    pub fn authenticate(
        &self,
        provider: Provider,
        id: &str,
        username: Option<&str>,
    ) -> Result<Session, AuthError> {
        match provider {
            Provider::Custom | Provider::Device | Provider::Steam | Provider::Email => {}
        }
        // Idempotent prefixing: ids may arrive already provider-prefixed
        // (crew lookups expect the "steam-<steamid>" convention), and must not
        // double up.
        let prefix = format!("{}-", provider.as_str());
        let user_id = if id.starts_with(&prefix) {
            id.to_string()
        } else {
            format!("{}{}", prefix, id)
        };
        // Nakama creates the account on first authenticate and keeps it after.
        let mut accounts = self.accounts.lock().unwrap();
        let account = accounts.entry(user_id.clone()).or_insert_with(|| Account {
            user_id: user_id.clone(),
            username: username
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("user-{}", &user_id)),
            email: None,
            wallet: vec![],
        });
        let username = account.username.clone();
        drop(accounts);
        let token = self.new_token(provider, &user_id);
        let session = Session {
            token: token.clone(),
            refresh_token: format!("{}.refresh", token),
            created: true,
            user_id,
            username,
            email: None,
        };
        self.sessions.lock().unwrap().insert(token, session.clone());
        Ok(session)
    }

    /// Look up a live session by token.
    pub fn session(&self, token: &str) -> Result<Session, AuthError> {
        self.sessions
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .ok_or(AuthError::SessionNotFound)
    }

    /// Logout: drop the session.
    pub fn logout(&self, token: &str) -> Result<(), AuthError> {
        self.sessions.lock().unwrap().remove(token).map(|_| ()).ok_or(AuthError::SessionNotFound)
    }

    // --- accounts (core_account parity; the console admin rides on these) ---

    pub fn get_user(&self, user_id: &str) -> Result<Account, AuthError> {
        self.accounts
            .lock()
            .unwrap()
            .get(user_id)
            .cloned()
            .ok_or(AuthError::AccountNotFound)
    }

    pub fn list_users(&self) -> Vec<Account> {
        self.accounts.lock().unwrap().values().cloned().collect()
    }

    pub fn update_user(
        &self,
        user_id: &str,
        username: Option<&str>,
        email: Option<&str>,
    ) -> Result<Account, AuthError> {
        let mut accounts = self.accounts.lock().unwrap();
        match accounts.get_mut(user_id) {
            Some(acc) => {
                if let Some(u) = username {
                    acc.username = u.to_string();
                }
                if let Some(e) = email {
                    acc.email = Some(e.to_string());
                }
                Ok(acc.clone())
            }
            None => Err(AuthError::AccountNotFound),
        }
    }

    /// Delete the account and every session it holds.
    pub fn delete_user(&self, user_id: &str) -> Result<(), AuthError> {
        let mut accounts = self.accounts.lock().unwrap();
        if accounts.remove(user_id).is_none() {
            return Err(AuthError::AccountNotFound);
        }
        drop(accounts);
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|_, s| s.user_id != user_id);
        Ok(())
    }

    fn new_token(&self, provider: Provider, user_id: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        format!("{}.{}.{}.{}", provider.as_str(), user_id, nanos, n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authenticate_then_session_lookup() {
        let auth = AuthService::new();
        let s = auth.authenticate(Provider::Steam, "76561198000000000", Some("Zero")).unwrap();
        assert_eq!(s.username, "Zero");
        let back = auth.session(&s.token).unwrap();
        assert_eq!(back.user_id, s.user_id);
    }

    #[test]
    fn logout_removes_session() {
        let auth = AuthService::new();
        let s = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        auth.logout(&s.token).unwrap();
        assert!(auth.session(&s.token).is_err());
    }

    #[test]
    fn unknown_token_errors() {
        let auth = AuthService::new();
        assert!(matches!(auth.session("nope"), Err(AuthError::SessionNotFound)));
    }

    #[test]
    fn first_authenticate_creates_account_and_keeps_it() {
        let auth = AuthService::new();
        let s = auth.authenticate(Provider::Steam, "7656", Some("Zero")).unwrap();
        assert!(auth.get_user(&s.user_id).is_ok());
        let s2 = auth.authenticate(Provider::Steam, "7656", None).unwrap();
        assert_eq!(s2.username, "Zero");
        assert_eq!(auth.list_users().len(), 1);
    }

    #[test]
    fn provider_prefix_is_idempotent() {
        let auth = AuthService::new();
        let raw = auth.authenticate(Provider::Steam, "7656", Some("Zero")).unwrap();
        let prefixed = auth.authenticate(Provider::Steam, "steam-7656", None).unwrap();
        assert_eq!(raw.user_id, "steam-7656");
        assert_eq!(prefixed.user_id, raw.user_id);
        assert_eq!(prefixed.username, "Zero");
        assert_eq!(auth.list_users().len(), 1);
    }

    #[test]
    fn delete_user_removes_account_and_sessions() {
        let auth = AuthService::new();
        let s = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        auth.delete_user(&s.user_id).unwrap();
        assert!(matches!(auth.get_user(&s.user_id), Err(AuthError::AccountNotFound)));
        assert!(auth.session(&s.token).is_err());
        assert!(auth.delete_user(&s.user_id).is_err());
    }
}