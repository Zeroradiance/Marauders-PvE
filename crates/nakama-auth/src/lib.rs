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

use nakama_protocol::{Account, AccountUpdateOp, Session};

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
    /// Steam ticket verification was requested but no partner key/app id configured.
    SteamNotConfigured,
    /// Steam rejected the ticket (or the request failed).
    SteamVerification(String),
    /// Username contains a control character (the oracle's
    /// `invalidUsernameRegex`: `[[:cntrl:]]` and the C0/VT/FF/CR set).
    InvalidUsername,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::UnsupportedProvider(p) => write!(f, "provider {} not supported yet", p.as_str()),
            AuthError::SessionNotFound => write!(f, "session not found"),
            AuthError::AccountNotFound => write!(f, "account not found"),
            AuthError::SteamNotConfigured => {
                write!(f, "steam authentication is not configured")
            }
            AuthError::SteamVerification(m) => write!(f, "steam verification failed: {}", m),
            AuthError::InvalidUsername => {
                write!(f, "username invalid, no control characters allowed")
            }
        }
    }
}
impl std::error::Error for AuthError {}

/// Steam partner credentials for real ticket verification (mirrors Nakama's
/// `SocialConfig.Steam`: AppID + PublisherKey). Empty = offline mode, where
/// steam auth trusts the id the client presents.
#[derive(Debug, Clone, Default)]
pub struct SteamConfig {
    pub app_id: u32,
    pub publisher_key: String,
}

impl SteamConfig {
    pub fn configured(&self) -> bool {
        self.app_id != 0 && !self.publisher_key.is_empty()
    }
}

/// In-memory session registry (mirrors session_registry.go). Persistent backing
/// (storage crate) lands in a later phase; this is the working spine for now.
#[derive(Default)]
pub struct AuthService {
    sessions: Mutex<HashMap<String, Session>>,
    accounts: Mutex<HashMap<String, Account>>,
    counter: AtomicU64,
    steam: SteamConfig,
}

impl AuthService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_steam(steam: SteamConfig) -> Self {
        Self { steam, ..Self::default() }
    }

    pub fn steam_configured(&self) -> bool {
        self.steam.configured()
    }

    /// Mirrors the oracle's `AuthenticateSteam` (server/core_authenticate.go):
    /// verify the Steam auth ticket against partner.steam-api.com, then key the
    /// account by steam id. The provider-prefixed id convention used across the
    /// port is exactly `steam-<steamid>`, so the verified id flows through the
    /// standard account path.
    pub fn authenticate_steam(
        &self,
        ticket: &str,
        username: Option<&str>,
    ) -> Result<Session, AuthError> {
        if !self.steam.configured() {
            return Err(AuthError::SteamNotConfigured);
        }
        let steamid = verify_steam_ticket(&self.steam, ticket)?;
        self.authenticate(Provider::Steam, &steamid, username)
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
                .unwrap_or_else(|| format!("user-{user_id}")),
            ..Default::default()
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

    /// The oracle's `updateAccounts` row update (core_account.go): username
    /// validated against the control-character rule, the nullable columns
    /// tri-state (leave / NULL / set). Empty-string username is a no-op, as
    /// the oracle's `if update.username != ""`.
    pub fn update_account(&self, op: &AccountUpdateOp) -> Result<Account, AuthError> {
        if !op.username.is_empty()
            && op.username.chars().any(|c| {
                let n = c as u32;
                n <= 0x1F || n == 0x7F
            })
        {
            return Err(AuthError::InvalidUsername);
        }
        let mut accounts = self.accounts.lock().unwrap();
        let acc = accounts
            .get_mut(&op.user_id)
            .ok_or(AuthError::AccountNotFound)?;
        if !op.username.is_empty() {
            acc.username = op.username.clone();
        }
        if let Some(v) = &op.display_name {
            acc.display_name = v.clone();
        }
        if let Some(v) = &op.timezone {
            acc.timezone = v.clone();
        }
        if let Some(v) = &op.location {
            acc.location = v.clone();
        }
        if let Some(v) = &op.lang_tag {
            acc.lang_tag = v.clone();
        }
        if let Some(v) = &op.avatar_url {
            acc.avatar_url = v.clone();
        }
        Ok(acc.clone())
    }

    /// Restore an account row verbatim (the multi-update batch's rollback
    /// path): insert-or-replace, no validation.
    pub fn restore_account(&self, acc: &Account) {
        self.accounts
            .lock()
            .unwrap()
            .insert(acc.user_id.clone(), acc.clone());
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

/// Verifies a Steam auth ticket exactly like the oracle's social client:
/// GET partner.steam-api.com/ISteamUserAuth/AuthenticateUserTicket/v1.
fn verify_steam_ticket(steam: &SteamConfig, ticket: &str) -> Result<String, AuthError> {
    let url = format!(
        "https://partner.steam-api.com/ISteamUserAuth/AuthenticateUserTicket/v1/?format=json&key={}&appid={}&ticket={}",
        q(&steam.publisher_key),
        steam.app_id,
        q(ticket),
    );
    let body = ureq::get(&url)
        .call()
        // Never surface the URL: it carries the publisher key.
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => {
                AuthError::SteamVerification(format!("steam API responded {}", code))
            }
            ureq::Error::Transport(_) => {
                AuthError::SteamVerification("steam request failed".to_string())
            }
        })?
        .into_string()
        .map_err(|e| AuthError::SteamVerification(format!("steam response unreadable: {}", e)))?;
    parse_steam_ticket_response(&body)
}

/// Percent-encodes everything outside [A-Za-z0-9-_.] — url.QueryEscape for the
/// purposes of partner keys and ticket blobs.
fn q(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Parses the AuthenticateUserTicket response shape from the oracle's social.go:
/// `response.params.steamid` on success, `response.error.{errorCode,errorDesc}`
/// on rejection.
fn parse_steam_ticket_response(body: &str) -> Result<String, AuthError> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| AuthError::SteamVerification(format!("bad response: {}", e)))?;
    if let Some(err) = value.pointer("/response/error") {
        let desc = err.get("errorDesc").and_then(|d| d.as_str()).unwrap_or("steam error");
        let code = err.get("errorCode").and_then(|c| c.as_i64()).unwrap_or(0);
        return Err(AuthError::SteamVerification(format!("{} (code {})", desc, code)));
    }
    value
        .pointer("/response/params/steamid")
        .and_then(|id| {
            id.as_str()
                .map(str::to_string)
                .or_else(|| id.as_u64().map(|n| n.to_string()))
        })
        .ok_or_else(|| AuthError::SteamVerification("no steam profile".to_string()))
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
    fn steam_not_configured_errors() {
        let auth = AuthService::new();
        assert!(matches!(
            auth.authenticate_steam("ticket", None),
            Err(AuthError::SteamNotConfigured)
        ));
    }

    #[test]
    fn steam_ticket_response_parses() {
        let ok = r#"{"response":{"params":{"steamid":"76561198000000000","success":true}}}"#;
        assert_eq!(parse_steam_ticket_response(ok).unwrap(), "76561198000000000");
        let bad = r#"{"response":{"error":{"errorCode":7,"errorDesc":"Ticket not valid"}}}"#;
        match parse_steam_ticket_response(bad) {
            Err(AuthError::SteamVerification(m)) => assert!(m.contains("Ticket not valid")),
            other => panic!("unexpected: {:?}", other),
        }
        assert!(parse_steam_ticket_response(r#"{"response":{}}"#).is_err());
    }

    #[test]
    fn q_percent_encodes() {
        assert_eq!(q("a b/c&d"), "a%20b%2Fc%26d");
        assert_eq!(q("abc-123_XY.z"), "abc-123_XY.z");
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