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

use nakama_protocol::Session;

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
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::UnsupportedProvider(p) => write!(f, "provider {} not supported yet", p.as_str()),
            AuthError::SessionNotFound => write!(f, "session not found"),
        }
    }
}
impl std::error::Error for AuthError {}

/// In-memory session registry (mirrors session_registry.go). Persistent backing
/// (storage crate) lands in a later phase; this is the working spine for now.
#[derive(Default)]
pub struct AuthService {
    sessions: Mutex<HashMap<String, Session>>,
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
        let user_id = format!("{}-{}", provider.as_str(), id);
        let username = username
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("user-{}", &user_id));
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
}