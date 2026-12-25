//! nakama-auth — auth + session for the Nakama Rust port.
//!
//! Mirrors Nakama's `core_authenticate.go` / `api_session.go` / `session_registry.go`
//! and the link/unlink cluster (`core_link.go` / `core_unlink.go`): authenticate
//! via a provider -> issue a session token -> look up / logout sessions, and
//! attach/detach the account's identifier columns (custom/steam/email plus the
//! device registry that stands in for the oracle's `user_device` table).
//! The game's first touch is auth, so this crate is the spine's entry point.
//!
//! Note: the Marauders client does NOT verify JWT signatures (proven via the stand-in) but DOES
//! read uid/usn/exp out of the claims, so tokens are unsigned Nakama-shaped JWTs
//! (`AuthService::new_token`); a signing key is never needed.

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
    /// Logout presented a session token that is unknown or belongs to another
    /// user (the oracle's `ErrSessionTokenInvalid`).
    SessionTokenInvalid,
    /// Logout presented a refresh token that is unknown or belongs to another
    /// user (the oracle's `ErrRefreshTokenInvalid`).
    RefreshTokenInvalid,
    /// A link/unlink guard fired, carrying the oracle's gRPC error code and
    /// message verbatim. The oracle's core-layer link functions return gRPC
    /// statuses directly (`status.Error(codes.X, "...")`), so the code+message
    /// pair is the faithful unit to hand the HTTP layer, which maps the code to
    /// a status and emits the message unchanged.
    LinkRejected(u16, String),
    /// An authentication core rejected the request (NotFound "User account not
    /// found.", Unauthenticated "Invalid credentials.", AlreadyExists "Username
    /// is already in use.", ...). Same rationale as `LinkRejected`: the oracle's
    /// auth cores (`core_authenticate.go`) return gRPC statuses directly, so the
    /// code+message pair is the faithful unit for the HTTP layer.
    AuthRejected(u16, String),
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
            AuthError::SessionTokenInvalid => write!(f, "session token invalid"),
            AuthError::RefreshTokenInvalid => write!(f, "refresh token invalid"),
            AuthError::LinkRejected(_, m) => write!(f, "{}", m),
            AuthError::AuthRejected(_, m) => write!(f, "{}", m),
        }
    }
}
impl std::error::Error for AuthError {}

/// The oracle's last-identifier rejection, shared by every unlink core
/// (PermissionDenied): an account must keep at least one identifier after an
/// unlink. The house holds custom_id/steam_id/email plus device rows; the
/// oracle's social id columns can never be set here (those surfaces answer the
/// not-configured precondition), so they never satisfy the rule. Public because
/// the server's link/unlink surface asserts on the exact wire message.
pub const LAST_IDENTIFIER: &str =
    "Cannot unlink last account identifier. Check profile exists and is not last link.";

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

/// One `user_device` row (the oracle's device registry, keyed by device id).
/// The oracle's table also carries a `provider` column for its generic `Link`
/// (provider-tagged identities); the house's rows are all provider-less,
/// because only LinkDevice and device auth create them and the generic Link
/// answers not-found without a provider registry — so the column is absent
/// here rather than carried as dead state.
#[derive(Debug, Clone)]
struct DeviceLink {
    id: String,
    user_id: String,
}

/// In-memory session registry (mirrors session_registry.go). Persistent backing
/// (storage crate) lands in a later phase; this is the working spine for now.
#[derive(Default)]
pub struct AuthService {
    sessions: Mutex<HashMap<String, Session>>,
    accounts: Mutex<HashMap<String, Account>>,
    devices: Mutex<Vec<DeviceLink>>,
    counter: AtomicU64,
    steam: SteamConfig,
    /// token -> provider. The old opaque tokens carried the provider in their
    /// first segment; Nakama-shaped JWTs do not, and refresh() needs the
    /// provider to reissue one.
    token_provider: Mutex<HashMap<String, Provider>>,
    /// The account whose stats live in a save file, and that file.
    profile: Mutex<Option<(String, std::path::PathBuf)>>,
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
        self.authenticate_steam_with_create(ticket, username, true)
    }

    /// The oracle's `AuthenticateSteam` with the `create` flag (the canonical
    /// route's `?create=` param, default true): a verified ticket against an
    /// unknown steam id with `create=false` answers the oracle's NotFound
    /// "User account not found." instead of minting a fresh account.
    pub fn authenticate_steam_with_create(
        &self,
        ticket: &str,
        username: Option<&str>,
        create: bool,
    ) -> Result<Session, AuthError> {
        if !self.steam.configured() {
            return Err(AuthError::SteamNotConfigured);
        }
        let steamid = verify_steam_ticket(&self.steam, ticket)?;
        self.authenticate_with_create(Provider::Steam, &steamid, username, create)
    }

    /// Authenticate an id under a provider and issue a session, creating the
    /// account on first authenticate (the oracle's default `create=true`).
    pub fn authenticate(
        &self,
        provider: Provider,
        id: &str,
        username: Option<&str>,
    ) -> Result<Session, AuthError> {
        self.authenticate_with_create(provider, id, username, true)
    }

    /// The oracle's provider-keyed authenticate cores with the `create` flag.
    /// `created` reports whether this call inserted the account — the oracle's
    /// cores return `created=false` for a pre-existing account (the house's
    /// earlier always-`true` was a divergence, now corrected); with `create=false`
    /// an unknown id answers NotFound "User account not found.".
    pub fn authenticate_with_create(
        &self,
        provider: Provider,
        id: &str,
        username: Option<&str>,
        create: bool,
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
        let created = !accounts.contains_key(&user_id);
        if created && !create {
            return Err(AuthError::AuthRejected(
                5,
                "User account not found.".into(),
            ));
        }
        let account = accounts.entry(user_id.clone()).or_insert_with(|| Account {
            user_id: user_id.clone(),
            username: username
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("user-{user_id}")),
            ..Default::default()
        });
        // The oracle's AuthenticateSteam stores the verified steam id on the
        // row (users.steam_id); mirror it so GetAccount's user.steam_id and
        // providers carry the identity. The id is stored as presented — the raw
        // steamid on the normal path (the oracle's prefix idempotence only
        // matters for already-prefixed spellings).
        if provider == Provider::Steam {
            account.steam_id = Some(id.to_string());
        }
        let username = account.username.clone();
        drop(accounts);
        // The oracle's AuthenticateDevice registers the device id in
        // user_device when it creates (or re-finds) the account; mirror that so
        // the device exists for the link/unlink semantics. The row keys the id
        // as presented — the house's provider-prefix idempotence can merge two
        // spellings of the same device into one account (a documented divergence
        // from the oracle, where each spelling is its own account).
        if provider == Provider::Device {
            let mut devices = self.devices.lock().unwrap();
            if !devices.iter().any(|d| d.id == id) {
                devices.push(DeviceLink {
                    id: id.to_string(),
                    user_id: user_id.clone(),
                });
            }
        }
        Ok(self.issue_session(provider, &user_id, username, created))
    }

    /// The oracle's `AuthenticateEmail` core (server/core_authenticate.go):
    /// look the account up by lowercased email, verify the salted password (the
    /// house's stand-in for bcrypt), and create only under `create`. A known
    /// email with a wrong password answers Unauthenticated "Invalid
    /// credentials."; an unknown email with `create=false` answers NotFound
    /// "User account not found."; the oracle's insert guards the username
    /// unique constraint with AlreadyExists "Username is already in use.". The
    /// oracle's disable check ("User account banned.") has no house counterpart
    /// — the house holds no disable column.
    pub fn authenticate_email(
        &self,
        email: &str,
        password: &str,
        username: Option<&str>,
        create: bool,
    ) -> Result<Session, AuthError> {
        let clean = email.to_lowercase();
        let found = {
            let accounts = self.accounts.lock().unwrap();
            accounts
                .values()
                .find(|a| a.email.as_deref() == Some(clean.as_str()))
                .cloned()
        };
        match found {
            Some(account) => {
                let ok = account
                    .password
                    .as_deref()
                    .map(|rec| verify_password(password, rec))
                    .unwrap_or(false);
                if !ok {
                    return Err(AuthError::AuthRejected(
                        16,
                        "Invalid credentials.".into(),
                    ));
                }
                Ok(self.issue_session(
                    Provider::Email,
                    &account.user_id,
                    account.username,
                    false,
                ))
            }
            None => {
                if !create {
                    return Err(AuthError::AuthRejected(
                        5,
                        "User account not found.".into(),
                    ));
                }
                // The oracle's insert hits users_username_key on a clash;
                // mirror the guard before creating.
                let taken = username.is_some_and(|u| {
                    let accounts = self.accounts.lock().unwrap();
                    accounts.values().any(|a| a.username == u)
                });
                if taken {
                    return Err(AuthError::AuthRejected(
                        6,
                        "Username is already in use.".into(),
                    ));
                }
                let session = self.authenticate_with_create(Provider::Email, &clean, username, true)?;
                // Stamp the email + password onto the fresh row (the generic
                // core only knows the id/username).
                let hashed = hash_password(password);
                let mut accounts = self.accounts.lock().unwrap();
                if let Some(acc) = accounts.get_mut(&session.user_id) {
                    acc.email = Some(clean);
                    acc.password = Some(hashed);
                }
                Ok(session)
            }
        }
    }

    /// The oracle's `AuthenticateUsername` core (server/core_authenticate.go):
    /// look the account up by username and verify the password; never creates.
    /// An unknown username answers NotFound "User account not found."; an
    /// account without a password and a wrong password both answer
    /// Unauthenticated "Invalid credentials." (the oracle deliberately does not
    /// disambiguate those two). The session is tagged `email` — the house's
    /// only password-family provider (the oracle's JWT carries no provider).
    /// The oracle's username lookup is unique (users_username_key); the house's
    /// in-memory store has no such constraint, so this takes the first match —
    /// a documented divergence.
    pub fn authenticate_username(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Session, AuthError> {
        let found = {
            let accounts = self.accounts.lock().unwrap();
            accounts
                .values()
                .find(|a| a.username == username)
                .cloned()
        };
        let account = match found {
            Some(a) => a,
            None => {
                return Err(AuthError::AuthRejected(
                    5,
                    "User account not found.".into(),
                ))
            }
        };
        let ok = account
            .password
            .as_deref()
            .map(|rec| verify_password(password, rec))
            .unwrap_or(false);
        if !ok {
            return Err(AuthError::AuthRejected(
                16,
                "Invalid credentials.".into(),
            ));
        }
        Ok(self.issue_session(
            Provider::Email,
            &account.user_id,
            account.username,
            false,
        ))
    }

    /// The device ids registered for a user (the oracle's user_device rows,
    /// presented by GetAccount's `devices` field).
    pub fn user_devices(&self, user_id: &str) -> Vec<String> {
        self.devices
            .lock()
            .unwrap()
            .iter()
            .filter(|d| d.user_id == user_id)
            .map(|d| d.id.clone())
            .collect()
    }

    /// Mint and register a session for an existing account row.
    fn issue_session(
        &self,
        provider: Provider,
        user_id: &str,
        username: String,
        created: bool,
    ) -> Session {
        let token = self.new_token(provider, user_id, &username);
        let session = Session {
            token: token.clone(),
            refresh_token: format!("{}.refresh", token),
            created,
            user_id: user_id.to_string(),
            username,
            email: None,
        };
        self.sessions.lock().unwrap().insert(token.clone(), session.clone());
        self.token_provider.lock().unwrap().insert(token, provider);
        session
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

    /// Look up a live session by its refresh token (the oracle keys its session
    /// cache by refresh token too).
    pub fn session_by_refresh(&self, refresh_token: &str) -> Result<Session, AuthError> {
        self.sessions
            .lock()
            .unwrap()
            .values()
            .find(|s| s.refresh_token == refresh_token)
            .cloned()
            .ok_or(AuthError::SessionNotFound)
    }

    /// The oracle's `SessionRefresh` core (core_session.go), adapted to the
    /// house's opaque-token model: resolve the session a refresh token belongs
    /// to, confirm the account still exists, then reissue a fresh token +
    /// refresh token for the same user (`created = false`). The oracle keeps the
    /// same token id and re-signs a JWT; the house's opaque tokens are
    /// self-contained, so a reissue simply mints a new one and drops the old.
    /// The oracle's disabled-account branch (`users.disable_time`) is inert here
    /// — the house's auth store tracks no disable column.
    pub fn refresh(&self, refresh_token: &str) -> Result<Session, AuthError> {
        let old = self.session_by_refresh(refresh_token)?;
        // The account must still exist (the oracle's users-table lookup; a
        // missing row is NotFound "User account not found.").
        let account = self.get_user(&old.user_id)?;
        let provider = self
            .token_provider
            .lock()
            .unwrap()
            .get(&old.token)
            .copied()
            .unwrap_or_else(|| provider_from_token(&old.token));
        let token = self.new_token(provider, &old.user_id, &account.username);
        let session = Session {
            token: token.clone(),
            refresh_token: format!("{}.refresh", token),
            created: false,
            user_id: old.user_id.clone(),
            username: account.username,
            email: account.email,
        };
        let mut sessions = self.sessions.lock().unwrap();
        sessions.remove(&old.token);
        sessions.insert(token.clone(), session.clone());
        self.token_provider.lock().unwrap().insert(token, provider);
        Ok(session)
    }

    /// The oracle's `SessionLogout` core (core_session.go), adapted to the
    /// house's opaque-token model. `token`/`refresh_token` validate against the
    /// caller's own sessions: a session token that is unknown or belongs to
    /// another user is `SessionTokenInvalid`, likewise a refresh token is
    /// `RefreshTokenInvalid`. When both are empty every session the user holds
    /// is dropped (the oracle's `RemoveAll`); otherwise just the presented ones.
    pub fn logout_session(
        &self,
        user_id: &str,
        token: &str,
        refresh_token: &str,
    ) -> Result<(), AuthError> {
        let mut sessions = self.sessions.lock().unwrap();
        let mut token_key: Option<String> = None;
        let mut refresh_key: Option<String> = None;
        if !token.is_empty() {
            match sessions.get(token) {
                Some(s) if s.user_id == user_id => token_key = Some(token.to_string()),
                _ => return Err(AuthError::SessionTokenInvalid),
            }
        }
        if !refresh_token.is_empty() {
            match sessions
                .iter()
                .find(|(_, s)| s.refresh_token == refresh_token && s.user_id == user_id)
            {
                Some((k, _)) => refresh_key = Some(k.clone()),
                None => return Err(AuthError::RefreshTokenInvalid),
            }
        }
        if token_key.is_none() && refresh_key.is_none() {
            sessions.retain(|_, s| s.user_id != user_id);
            return Ok(());
        }
        if let Some(k) = token_key {
            sessions.remove(&k);
        }
        if let Some(k) = refresh_key {
            sessions.remove(&k);
        }
        Ok(())
    }

    // --- accounts (core_account parity; the console admin rides on these) ---

    /// `user_id`'s stats are `user.metadata` in the save file at `path`: read for every look, so another
    /// save copied over it shows at once, and written back after a change.
    pub fn bind_profile(&self, user_id: &str, path: &std::path::Path) {
        *self.profile.lock().unwrap() = Some((user_id.to_string(), path.to_path_buf()));
    }

    fn profile_path(&self, user_id: &str) -> Option<std::path::PathBuf> {
        let profile = self.profile.lock().unwrap();
        profile.as_ref().filter(|p| p.0 == user_id).map(|p| p.1.clone())
    }

    /// Take the bound save's stats into the account; a missing or unreadable file changes nothing.
    fn load_profile(&self, user_id: &str, account: &mut Account) {
        let Some(path) = self.profile_path(user_id) else { return };
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        if doc["user"]["metadata"].is_object() {
            account.metadata = doc["user"]["metadata"].clone();
        }
    }

    fn store_profile(&self, user_id: &str, metadata: &serde_json::Value) {
        let Some(path) = self.profile_path(user_id) else { return };
        let _lock = nakama_protocol::SAVE_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        if !doc["user"].is_object() {
            return;
        }
        doc["user"]["metadata"] = metadata.clone();
        // whole file or nothing, so a crash cannot leave half a save
        let tmp = path.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, doc.to_string()).and_then(|()| std::fs::rename(&tmp, &path)) {
            eprintln!("nakama-auth: cannot write {}: {e}", path.display());
        }
    }

    pub fn get_user(&self, user_id: &str) -> Result<Account, AuthError> {
        let mut account = self.accounts
            .lock()
            .unwrap()
            .get(user_id)
            .cloned()
            .ok_or(AuthError::AccountNotFound)?;
        self.load_profile(user_id, &mut account);
        Ok(account)
    }

    /// Merge `arrayIn`-style stat deltas into the account metadata (the mod's
    /// statChangeArray sync — stand-in parity): each delta adds to the running
    /// total for its stat, missing/non-numeric starts at zero. Returns the
    /// updated account so the RPC can echo the merged record.
    pub fn apply_stat_deltas(
        &self,
        user_id: &str,
        deltas: &[(String, i64)],
    ) -> Result<Account, AuthError> {
        let mut accounts = self.accounts.lock().unwrap();
        let acc = accounts
            .get_mut(user_id)
            .ok_or(AuthError::AccountNotFound)?;
        self.load_profile(user_id, acc);
        if !acc.metadata.is_object() {
            acc.metadata = serde_json::json!({});
        }
        if let Some(map) = acc.metadata.as_object_mut() {
            for (stat, amount) in deltas {
                let current = map.get(stat).and_then(|v| v.as_i64()).unwrap_or(0);
                map.insert(stat.clone(), serde_json::json!(current + amount));
            }
        }
        self.store_profile(user_id, &acc.metadata);
        Ok(acc.clone())
    }

    pub fn list_users(&self) -> Vec<Account> {
        self.accounts.lock().unwrap().values().cloned().collect()
    }

    /// User ids that currently hold a live session — the presence source the
    /// social-feed writer (nakama-server `social_feed`) reads to mark friends
    /// ONLINE/OFFLINE in bridge/social.txt.
    pub fn online_user_ids(&self) -> Vec<String> {
        self.sessions
            .lock()
            .unwrap()
            .values()
            .map(|s| s.user_id.clone())
            .collect()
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

    /// Delete the account and every session it holds. The device rows go too
    /// (the oracle's `user_device.user_id` foreign key is `ON DELETE CASCADE`).
    pub fn delete_user(&self, user_id: &str) -> Result<(), AuthError> {
        let mut accounts = self.accounts.lock().unwrap();
        if accounts.remove(user_id).is_none() {
            return Err(AuthError::AccountNotFound);
        }
        drop(accounts);
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|_, s| s.user_id != user_id);
        let mut devices = self.devices.lock().unwrap();
        devices.retain(|d| d.user_id != user_id);
        Ok(())
    }

    // --- link/unlink (core_link.go / core_unlink.go parity) ---

    /// The oracle's `LinkCustom` core: validate, then set `custom_id` unless
    /// another account already holds it. The oracle's UPDATE-based row count
    /// means a missing account and a taken id look the same (AlreadyExists);
    /// the session gate makes the former unreachable in practice.
    pub fn link_custom(&self, user_id: &str, custom_id: &str) -> Result<(), AuthError> {
        if custom_id.is_empty() {
            return Err(AuthError::LinkRejected(3, "Custom ID is required.".into()));
        }
        if has_invalid_chars(custom_id) {
            return Err(AuthError::LinkRejected(
                3,
                "Invalid custom ID, no spaces or control characters allowed.".into(),
            ));
        }
        if custom_id.len() < 6 || custom_id.len() > 128 {
            return Err(AuthError::LinkRejected(3, "Invalid custom ID, must be 6-128 bytes.".into()));
        }
        let mut accounts = self.accounts.lock().unwrap();
        let taken = accounts
            .values()
            .any(|a| a.user_id != user_id && a.custom_id.as_deref() == Some(custom_id));
        if taken || !accounts.contains_key(user_id) {
            return Err(AuthError::LinkRejected(6, "Custom ID is already in use.".into()));
        }
        accounts.get_mut(user_id).unwrap().custom_id = Some(custom_id.to_string());
        Ok(())
    }

    /// The oracle's `UnlinkCustom` core: clear `custom_id`, but only while some
    /// other identifier (or a device row) remains — the last-identifier rule.
    /// A presented custom id must match the account's.
    pub fn unlink_custom(&self, user_id: &str, custom_id: &str) -> Result<(), AuthError> {
        let mut accounts = self.accounts.lock().unwrap();
        let devices = self.devices.lock().unwrap();
        let clearable = match accounts.get(user_id) {
            None => false,
            Some(a) => {
                let id_matches = custom_id.is_empty() || a.custom_id.as_deref() == Some(custom_id);
                id_matches
                    && (a.steam_id.is_some()
                        || a.email.is_some()
                        || devices.iter().any(|d| d.user_id == user_id))
            }
        };
        if !clearable {
            return Err(AuthError::LinkRejected(7, LAST_IDENTIFIER.into()));
        }
        accounts.get_mut(user_id).unwrap().custom_id = None;
        Ok(())
    }

    /// The oracle's `LinkDevice` core: validate, then insert the device row
    /// unless this user already holds it (idempotent re-link). An id held by
    /// another account is the oracle's unique-violation AlreadyExists.
    pub fn link_device(&self, user_id: &str, device_id: &str) -> Result<(), AuthError> {
        if device_id.is_empty() {
            return Err(AuthError::LinkRejected(3, "Device ID is required.".into()));
        }
        if has_invalid_chars(device_id) {
            return Err(AuthError::LinkRejected(
                3,
                "Device ID invalid, no spaces or control characters allowed.".into(),
            ));
        }
        if device_id.len() < 10 || device_id.len() > 128 {
            return Err(AuthError::LinkRejected(
                3,
                "Device ID invalid, must be 10-128 bytes.".into(),
            ));
        }
        {
            let accounts = self.accounts.lock().unwrap();
            // The oracle's INSERT hits the user_id foreign key; a missing
            // account is its Internal error (unreachable behind the session
            // gate).
            if !accounts.contains_key(user_id) {
                return Err(AuthError::LinkRejected(13, "Error linking Device ID.".into()));
            }
        }
        let mut devices = self.devices.lock().unwrap();
        if devices.iter().any(|d| d.id == device_id && d.user_id == user_id) {
            return Ok(());
        }
        if devices.iter().any(|d| d.id == device_id) {
            return Err(AuthError::LinkRejected(6, "Device ID already in use.".into()));
        }
        devices.push(DeviceLink {
            id: device_id.to_string(),
            user_id: user_id.to_string(),
        });
        Ok(())
    }

    /// The oracle's `UnlinkDevice` core: delete the device row, but only while
    /// some identifier column or another device row remains.
    pub fn unlink_device(&self, user_id: &str, device_id: &str) -> Result<(), AuthError> {
        if device_id.is_empty() {
            return Err(AuthError::LinkRejected(3, "A device ID must be supplied.".into()));
        }
        let accounts = self.accounts.lock().unwrap();
        let mut devices = self.devices.lock().unwrap();
        let holds = devices
            .iter()
            .any(|d| d.id == device_id && d.user_id == user_id);
        let clearable = holds
            && (accounts
                .get(user_id)
                .map(|a| a.custom_id.is_some() || a.steam_id.is_some() || a.email.is_some())
                .unwrap_or(false)
                || devices
                    .iter()
                    .any(|d| d.user_id == user_id && d.id != device_id));
        if !clearable {
            return Err(AuthError::LinkRejected(7, LAST_IDENTIFIER.into()));
        }
        devices.retain(|d| !(d.id == device_id && d.user_id == user_id));
        Ok(())
    }

    /// The oracle's `LinkEmail` core: validate in the oracle's order, lowercase
    /// the address, store a salted hash, and reject an address another account
    /// already holds.
    pub fn link_email(&self, user_id: &str, email: &str, password: &str) -> Result<(), AuthError> {
        if email.is_empty() || password.is_empty() {
            return Err(AuthError::LinkRejected(
                3,
                "Email address and password is required.".into(),
            ));
        }
        if has_invalid_chars(email) {
            return Err(AuthError::LinkRejected(
                3,
                "Invalid email address, no spaces or control characters allowed.".into(),
            ));
        }
        if password.len() < 8 {
            return Err(AuthError::LinkRejected(
                3,
                "Password must be at least 8 characters long.".into(),
            ));
        }
        if !valid_email_format(email) {
            return Err(AuthError::LinkRejected(3, "Invalid email address format.".into()));
        }
        if email.len() < 10 || email.len() > 255 {
            return Err(AuthError::LinkRejected(
                3,
                "Invalid email address, must be 10-255 bytes.".into(),
            ));
        }
        let clean = email.to_lowercase();
        let hashed = hash_password(password);
        let mut accounts = self.accounts.lock().unwrap();
        let taken = accounts
            .values()
            .any(|a| a.user_id != user_id && a.email.as_deref() == Some(clean.as_str()));
        if taken || !accounts.contains_key(user_id) {
            return Err(AuthError::LinkRejected(6, "Email is already in use.".into()));
        }
        let acc = accounts.get_mut(user_id).unwrap();
        acc.email = Some(clean);
        acc.password = Some(hashed);
        Ok(())
    }

    /// The oracle's `UnlinkEmail` core: clear `email` and `password` together,
    /// guarded by the last-identifier rule. A presented email must match (the
    /// oracle lowercases before comparing).
    pub fn unlink_email(&self, user_id: &str, email: &str) -> Result<(), AuthError> {
        let mut accounts = self.accounts.lock().unwrap();
        let devices = self.devices.lock().unwrap();
        let clearable = match accounts.get(user_id) {
            None => false,
            Some(a) => {
                let id_matches = email.is_empty() || {
                    let clean = email.to_lowercase();
                    a.email.as_deref() == Some(clean.as_str())
                };
                id_matches
                    && (a.custom_id.is_some()
                        || a.steam_id.is_some()
                        || devices.iter().any(|d| d.user_id == user_id))
            }
        };
        if !clearable {
            return Err(AuthError::LinkRejected(7, LAST_IDENTIFIER.into()));
        }
        let acc = accounts.get_mut(user_id).unwrap();
        acc.email = None;
        acc.password = None;
        Ok(())
    }

    /// The oracle's `LinkSteam` core: require partner configuration, verify the
    /// auth ticket against partner.steam-api.com, then set `steam_id` unless
    /// another account already holds it.
    pub fn link_steam(&self, user_id: &str, token: &str) -> Result<(), AuthError> {
        if !self.steam.configured() {
            return Err(AuthError::LinkRejected(
                9,
                "Steam authentication is not configured.".into(),
            ));
        }
        if token.is_empty() {
            return Err(AuthError::LinkRejected(
                3,
                "Steam access token is required.".into(),
            ));
        }
        let steamid = verify_steam_ticket(&self.steam, token)
            .map_err(|_| AuthError::LinkRejected(16, "Could not authenticate Steam profile.".into()))?;
        let mut accounts = self.accounts.lock().unwrap();
        let taken = accounts
            .values()
            .any(|a| a.user_id != user_id && a.steam_id.as_deref() == Some(steamid.as_str()));
        if taken || !accounts.contains_key(user_id) {
            return Err(AuthError::LinkRejected(6, "Steam ID is already in use.".into()));
        }
        accounts.get_mut(user_id).unwrap().steam_id = Some(steamid);
        Ok(())
    }

    /// The oracle's `UnlinkSteam` core: clear `steam_id`, guarded by the
    /// last-identifier rule. A presented token is verified and must match the
    /// account's steam id; the config requirement applies only when a token is
    /// presented (the oracle verifies only then).
    pub fn unlink_steam(&self, user_id: &str, token: &str) -> Result<(), AuthError> {
        let mut verified: Option<String> = None;
        if !token.is_empty() {
            if !self.steam.configured() {
                return Err(AuthError::LinkRejected(
                    9,
                    "Steam authentication is not configured.".into(),
                ));
            }
            let steamid = verify_steam_ticket(&self.steam, token).map_err(|_| {
                AuthError::LinkRejected(16, "Could not authenticate Steam profile.".into())
            })?;
            verified = Some(steamid);
        }
        let mut accounts = self.accounts.lock().unwrap();
        let devices = self.devices.lock().unwrap();
        let clearable = match accounts.get(user_id) {
            None => false,
            Some(a) => {
                let id_matches = match &verified {
                    None => true,
                    Some(v) => a.steam_id.as_deref() == Some(v.as_str()),
                };
                id_matches
                    && (a.custom_id.is_some()
                        || a.email.is_some()
                        || devices.iter().any(|d| d.user_id == user_id))
            }
        };
        if !clearable {
            return Err(AuthError::LinkRejected(7, LAST_IDENTIFIER.into()));
        }
        accounts.get_mut(user_id).unwrap().steam_id = None;
        Ok(())
    }

    /// The oracle's no-credential unlink for the providers the house holds no
    /// id column for (apple/facebook/facebook-instant-game/gamecenter/google):
    /// the oracle clears a column that is always NULL here, guarded by the
    /// last-identifier rule — a no-op that succeeds while any other identifier
    /// remains, and fails with the last-identifier message when none does.
    pub fn unlink_external(&self, user_id: &str) -> Result<(), AuthError> {
        let accounts = self.accounts.lock().unwrap();
        let devices = self.devices.lock().unwrap();
        let ok = accounts
            .get(user_id)
            .map(|a| {
                a.custom_id.is_some()
                    || a.steam_id.is_some()
                    || a.email.is_some()
                    || devices.iter().any(|d| d.user_id == user_id)
            })
            .unwrap_or(false);
        if !ok {
            return Err(AuthError::LinkRejected(7, LAST_IDENTIFIER.into()));
        }
        Ok(())
    }

    /// Mint a fresh session token as a Nakama-shaped JWT. The client never
    /// verifies the signature but DOES read uid/usn/exp out of the claims (that
    /// is how the upstream stand-in's tokens get accepted, and how Nakama
    /// shapes sessions), so the token is unsigned: base64url header, base64url
    /// claims, placeholder signature segment. House-side validation is the
    /// session map, not the signature.
    fn new_token(&self, _provider: Provider, user_id: &str, username: &str) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        let header = serde_json::json!({"alg": "HS256", "typ": "JWT"});
        let claims = serde_json::json!({
            "uid": user_id,
            "usn": username,
            "vrs": {},
            "exp": now + 30 * 86400,
            "iat": now,
            "tid": format!("{:016x}{:016x}", nanos as u64, n),
        });
        format!(
            "{}.{}.offline",
            b64url(&header.to_string()),
            b64url(&claims.to_string())
        )
    }
}

/// base64url without padding — the encoding Nakama's JWT segments use.
fn b64url(s: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let b = s.as_bytes();
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for chunk in b.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[(n >> 18) as usize & 0x3F] as char);
        out.push(T[(n >> 12) as usize & 0x3F] as char);
        if chunk.len() > 1 {
            out.push(T[(n >> 6) as usize & 0x3F] as char);
        }
        if chunk.len() > 2 {
            out.push(T[(n & 0x3F) as usize] as char);
        }
    }
    out
}

/// The house's answer for the providers that need a remote social client
/// (apple/facebook/facebook-instant-game/gamecenter/google): the house has no
/// social configuration at all, so a link answers the oracle's own
/// FailedPrecondition shape for an unconfigured provider. The oracle's Apple
/// guard uses this exact message; facebook/google/gamecenter/facebook-instant-
/// game would instead attempt remote verification (a documented divergence —
/// an offline server cannot, so it short-circuits to the same honest shape).
pub fn not_configured(provider: &str) -> AuthError {
    AuthError::LinkRejected(9, format!("{} authentication is not configured.", provider))
}

/// The oracle's generic `Link` core (core_link.go): resolve the provider in the
/// runtime auth-provider registry, then store the identity it returns in
/// `user_device`. The house registers no auth providers, so every lookup
/// misses — the oracle's own NotFound for an unregistered provider.
pub fn link_provider(provider_id: &str) -> Result<(), AuthError> {
    Err(AuthError::LinkRejected(
        5,
        format!("Authentication provider not found: {}", provider_id.to_lowercase()),
    ))
}

/// The oracle's generic `Unlink` core (core_unlink.go): delete the user's
/// `user_device` rows for the provider. The house's device rows are all
/// provider-less (only LinkDevice and device auth create them), so no row can
/// ever match and the last-identifier guard always fires — the oracle's own
/// zero-rows-affected outcome.
pub fn unlink_provider(provider_id: &str) -> Result<(), AuthError> {
    if provider_id.is_empty() {
        return Err(AuthError::LinkRejected(3, "A provider name must be supplied.".into()));
    }
    Err(AuthError::LinkRejected(7, LAST_IDENTIFIER.into()))
}

/// The oracle's `invalidCharsRegex` (`([[:cntrl:]]|[[:space:]])+`): C0/DEL
/// controls plus the ASCII whitespace set (space and tab are the only members
/// above 0x1F).
fn has_invalid_chars(s: &str) -> bool {
    s.chars().any(|c| {
        let n = c as u32;
        n <= 0x1F || n == 0x7F || c == ' ' || c == '\t'
    })
}

/// The oracle's `emailRegex` (`^.+@.+\..+$`): a non-empty local part, then a
/// domain containing a dot with at least one character on either side of it.
fn valid_email_format(email: &str) -> bool {
    match email.find('@') {
        Some(at) if at > 0 => match email[at + 1..].find('.') {
            Some(dot) => dot > 0 && dot + 1 < email.len() - at - 1,
            None => false,
        },
        _ => false,
    }
}

/// Salted SHA-256 (`salt$hash`, hex) — the house's stand-in for the oracle's
/// bcrypt. The in-memory account store needs a one-way record; a real KDF
/// (bcrypt/argon2) lands with the persistent account store.
fn hash_password(password: &str) -> String {
    use rand::Rng;
    use sha2::{Digest, Sha256};
    let mut salt = [0u8; 16];
    rand::rng().fill_bytes(&mut salt);
    let mut input = salt.to_vec();
    input.extend_from_slice(password.as_bytes());
    let digest = Sha256::digest(input);
    format!("{}${}", hex(&salt), hex(&digest))
}

/// Verify a password against a `salt$hash` record produced by
/// [`hash_password`] — the house's stand-in for the oracle's
/// `bcrypt.CompareHashAndPassword`. A malformed record (or one with no stored
/// password) never verifies.
fn verify_password(password: &str, record: &str) -> bool {
    use sha2::{Digest, Sha256};
    let Some((salt_hex, hash_hex)) = record.split_once('$') else {
        return false;
    };
    let Some(mut salt) = unhex(salt_hex) else {
        return false;
    };
    salt.extend_from_slice(password.as_bytes());
    let digest = Sha256::digest(salt);
    hex(&digest) == hash_hex
}

/// Parse a hex string (the inverse of [`hex`]); odd length or non-hex → None.
fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for pair in s.as_bytes().chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
    }
    Some(out)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

/// Recovers the provider from an opaque token's first segment
/// (`<provider>.<user_id>.<nanos>.<counter>`), so a refresh reissue mints a
/// token that looks like the original. Unknown/absent providers fall back to
/// custom.
fn provider_from_token(token: &str) -> Provider {
    match token.split('.').next() {
        Some("steam") => Provider::Steam,
        Some("device") => Provider::Device,
        Some("email") => Provider::Email,
        _ => Provider::Custom,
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
    fn refresh_reissues_session_and_drops_old() {
        let auth = AuthService::new();
        let s = auth.authenticate(Provider::Steam, "7656", Some("Zero")).unwrap();
        let refreshed = auth.refresh(&s.refresh_token).unwrap();
        assert!(!refreshed.created);
        assert_eq!(refreshed.user_id, s.user_id);
        assert_eq!(refreshed.username, "Zero");
        // The new token works; the old one is gone.
        assert_eq!(auth.session(&refreshed.token).unwrap().user_id, s.user_id);
        assert!(auth.session(&s.token).is_err());
        // The new refresh token resolves too.
        assert!(auth.session_by_refresh(&refreshed.refresh_token).is_ok());
    }

    #[test]
    fn refresh_unknown_token_errors() {
        let auth = AuthService::new();
        assert!(matches!(auth.refresh("nope.refresh"), Err(AuthError::SessionNotFound)));
    }

    #[test]
    fn logout_session_by_token_refresh_and_all() {
        let auth = AuthService::new();
        let s = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        // Logout by the session token.
        auth.logout_session(&s.user_id, &s.token, "").unwrap();
        assert!(auth.session(&s.token).is_err());
        // A second session, logged out by its refresh token.
        let s2 = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        auth.logout_session(&s2.user_id, "", &s2.refresh_token).unwrap();
        assert!(auth.session(&s2.token).is_err());
        // A third session; empty token+refresh drops ALL of the user's sessions.
        let s3 = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        auth.logout_session(&s3.user_id, "", "").unwrap();
        assert!(auth.session(&s3.token).is_err());
    }

    #[test]
    fn logout_session_rejects_foreign_or_unknown_tokens() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "aaa", None).unwrap();
        let b = auth.authenticate(Provider::Custom, "bbb", None).unwrap();
        // A token belonging to another user is rejected.
        assert!(matches!(
            auth.logout_session(&a.user_id, &b.token, ""),
            Err(AuthError::SessionTokenInvalid)
        ));
        // An unknown session token is rejected.
        assert!(matches!(
            auth.logout_session(&a.user_id, "nope", ""),
            Err(AuthError::SessionTokenInvalid)
        ));
        // An unknown refresh token is rejected.
        assert!(matches!(
            auth.logout_session(&a.user_id, "", "nope.refresh"),
            Err(AuthError::RefreshTokenInvalid)
        ));
        // The valid session survives the rejected attempts.
        assert!(auth.session(&a.token).is_ok());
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

    fn rejected(auth_err: Result<(), AuthError>, code: u16, msg: &str) {
        match auth_err {
            Err(AuthError::LinkRejected(c, m)) => {
                assert_eq!(c, code, "wrong code for {:?}", m);
                assert_eq!(m, msg);
            }
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn link_custom_validates_and_enforces_uniqueness() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        let b = auth.authenticate(Provider::Custom, "user-b", None).unwrap();
        rejected(
            auth.link_custom(&a.user_id, ""),
            3,
            "Custom ID is required.",
        );
        rejected(
            auth.link_custom(&a.user_id, "has space"),
            3,
            "Invalid custom ID, no spaces or control characters allowed.",
        );
        rejected(
            auth.link_custom(&a.user_id, "short"),
            3,
            "Invalid custom ID, must be 6-128 bytes.",
        );
        auth.link_custom(&a.user_id, "zero-alpha").unwrap();
        assert_eq!(
            auth.get_user(&a.user_id).unwrap().custom_id.as_deref(),
            Some("zero-alpha")
        );
        // Another account cannot take the same id; re-link by the owner is fine.
        rejected(
            auth.link_custom(&b.user_id, "zero-alpha"),
            6,
            "Custom ID is already in use.",
        );
        auth.link_custom(&a.user_id, "zero-alpha").unwrap();
    }

    #[test]
    fn unlink_custom_last_identifier_and_match() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        auth.link_custom(&a.user_id, "zero-alpha").unwrap();
        // Only identifier -> last-identifier rejection.
        rejected(
            auth.unlink_custom(&a.user_id, ""),
            7,
            LAST_IDENTIFIER,
        );
        // A presented id that does not match is rejected the same way.
        rejected(
            auth.unlink_custom(&a.user_id, "other-id"),
            7,
            LAST_IDENTIFIER,
        );
        // With a second identifier the unlink succeeds.
        auth.link_email(&a.user_id, "user-a@example.com", "password1").unwrap();
        auth.unlink_custom(&a.user_id, "zero-alpha").unwrap();
        assert_eq!(auth.get_user(&a.user_id).unwrap().custom_id, None);
        // The email remains, so unlinking it now hits the last-identifier rule.
        rejected(
            auth.unlink_email(&a.user_id, ""),
            7,
            LAST_IDENTIFIER,
        );
    }

    #[test]
    fn link_device_idempotent_and_foreign_conflict() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        let b = auth.authenticate(Provider::Custom, "user-b", None).unwrap();
        rejected(auth.link_device(&a.user_id, ""), 3, "Device ID is required.");
        rejected(
            auth.link_device(&a.user_id, "short"),
            3,
            "Device ID invalid, must be 10-128 bytes.",
        );
        auth.link_device(&a.user_id, "device-one").unwrap();
        // Idempotent re-link by the same user.
        auth.link_device(&a.user_id, "device-one").unwrap();
        // The same id under another account is a conflict.
        rejected(
            auth.link_device(&b.user_id, "device-one"),
            6,
            "Device ID already in use.",
        );
    }

    #[test]
    fn unlink_device_last_identifier_and_after_other() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        auth.link_device(&a.user_id, "device-one").unwrap();
        rejected(
            auth.unlink_device(&a.user_id, "device-one"),
            7,
            LAST_IDENTIFIER,
        );
        rejected(
            auth.unlink_device(&a.user_id, ""),
            3,
            "A device ID must be supplied.",
        );
        // A second device row lets the first go.
        auth.link_device(&a.user_id, "device-two").unwrap();
        auth.unlink_device(&a.user_id, "device-one").unwrap();
        // An identifier column lets a device go too.
        auth.link_email(&a.user_id, "user-a@example.com", "password1").unwrap();
        auth.unlink_device(&a.user_id, "device-two").unwrap();
    }

    #[test]
    fn device_auth_registers_device_row_and_delete_cascades() {
        let auth = AuthService::new();
        let d = auth.authenticate(Provider::Device, "device-xyz-1234", None).unwrap();
        // Idempotent prefixing: the id already carries the provider prefix.
        assert_eq!(d.user_id, "device-xyz-1234");
        // The device row exists: unlinking it as the last identifier is refused.
        rejected(
            auth.unlink_device(&d.user_id, "device-xyz-1234"),
            7,
            LAST_IDENTIFIER,
        );
        // Deleting the account cascades the device row (FK ON DELETE CASCADE).
        auth.delete_user(&d.user_id).unwrap();
        let other = auth.authenticate(Provider::Custom, "user-x", None).unwrap();
        // The id is free again (row gone), so this links cleanly.
        auth.link_device(&other.user_id, "device-xyz-1234").unwrap();
    }

    #[test]
    fn link_email_validates_stores_hash_and_enforces_uniqueness() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        let b = auth.authenticate(Provider::Custom, "user-b", None).unwrap();
        rejected(
            auth.link_email(&a.user_id, "", "password1"),
            3,
            "Email address and password is required.",
        );
        rejected(
            auth.link_email(&a.user_id, "user a@example.com", "password1"),
            3,
            "Invalid email address, no spaces or control characters allowed.",
        );
        rejected(
            auth.link_email(&a.user_id, "user-a@example.com", "short"),
            3,
            "Password must be at least 8 characters long.",
        );
        rejected(
            auth.link_email(&a.user_id, "user-a.example.com", "password1"),
            3,
            "Invalid email address format.",
        );
        rejected(
            auth.link_email(&a.user_id, "a@b.c", "password1"),
            3,
            "Invalid email address, must be 10-255 bytes.",
        );
        auth.link_email(&a.user_id, "User-A@Example.com", "password1")
            .unwrap();
        let acc = auth.get_user(&a.user_id).unwrap();
        // Lowercased, with a salted hash record (never the plaintext).
        assert_eq!(acc.email.as_deref(), Some("user-a@example.com"));
        let pw = acc.password.as_deref().unwrap();
        assert!(!pw.contains("password1"));
        // salt (16 bytes = 32 hex) + '$' + SHA-256 (32 bytes = 64 hex).
        assert!(pw.matches('$').count() == 1 && pw.len() == 97);
        // Uniqueness across accounts.
        rejected(
            auth.link_email(&b.user_id, "user-a@example.com", "password2"),
            6,
            "Email is already in use.",
        );
    }

    #[test]
    fn unlink_email_clears_password_with_identifier() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        auth.link_email(&a.user_id, "user-a@example.com", "password1")
            .unwrap();
        // A wrong presented email is rejected; the right one (any case) clears.
        rejected(
            auth.unlink_email(&a.user_id, "wrong@example.com"),
            7,
            LAST_IDENTIFIER,
        );
        auth.link_custom(&a.user_id, "zero-alpha").unwrap();
        auth.unlink_email(&a.user_id, "USER-A@EXAMPLE.COM").unwrap();
        let acc = auth.get_user(&a.user_id).unwrap();
        assert_eq!(acc.email, None);
        assert_eq!(acc.password, None);
    }

    #[test]
    fn link_steam_requires_config_and_unlink_guards() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        // Unconfigured partner -> the oracle's FailedPrecondition.
        rejected(
            auth.link_steam(&a.user_id, "ticket"),
            9,
            "Steam authentication is not configured.",
        );
        // Unlink without a token skips verification: last-identifier guard.
        rejected(
            auth.unlink_steam(&a.user_id, ""),
            7,
            LAST_IDENTIFIER,
        );
        // With a second identifier the no-token unlink succeeds (no steam id
        // to clear, but the guard passes — the oracle's no-op UPDATE).
        auth.link_custom(&a.user_id, "zero-alpha").unwrap();
        auth.unlink_steam(&a.user_id, "").unwrap();
        // A token against an unconfigured server is still the config error.
        rejected(
            auth.unlink_steam(&a.user_id, "ticket"),
            9,
            "Steam authentication is not configured.",
        );
    }

    #[test]
    fn generic_provider_ops_mirror_oracle_misses() {
        // The house registers no auth providers: every generic link misses.
        match link_provider("SteamId") {
            Err(AuthError::LinkRejected(5, m)) => {
                assert_eq!(m, "Authentication provider not found: steamid");
            }
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
        // The generic unlink needs a provider name, and always hits the
        // last-identifier guard (no provider-tagged device rows exist).
        match unlink_provider("") {
            Err(AuthError::LinkRejected(3, m)) => {
                assert_eq!(m, "A provider name must be supplied.");
            }
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
        match unlink_provider("steam") {
            Err(AuthError::LinkRejected(7, m)) => assert_eq!(m, LAST_IDENTIFIER),
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn unlink_external_guard() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "user-a", None).unwrap();
        // No identifiers at all -> last-identifier rejection.
        rejected(auth.unlink_external(&a.user_id), 7, LAST_IDENTIFIER);
        // Any identifier makes the no-op external unlink succeed.
        auth.link_custom(&a.user_id, "zero-alpha").unwrap();
        auth.unlink_external(&a.user_id).unwrap();
    }

    #[test]
    fn email_format_and_invalid_chars_helpers() {
        assert!(valid_email_format("user-a@example.com"));
        assert!(valid_email_format("a@@b.co"));
        assert!(!valid_email_format("@a.example.com"));
        assert!(!valid_email_format("a@.example.com"));
        // The oracle's regex accepts a trailing dot (the tail `.+` may include
        // it, e.g. "com."), so this is valid, not malformed.
        assert!(valid_email_format("a@example.com."));
        assert!(!valid_email_format("aexample.com"));
        assert!(has_invalid_chars("a b"));
        assert!(has_invalid_chars("a\tb"));
        assert!(has_invalid_chars("a\u{7f}b"));
        assert!(!has_invalid_chars("clean-id_1"));
    }

    /// Assert an `AuthRejected(code, msg)` rejection (the auth cores' gRPC
    /// status pairs), mirroring `rejected` for the link family.
    fn auth_rejected(result: Result<Session, AuthError>, code: u16, msg: &str) {
        match result {
            Err(AuthError::AuthRejected(c, m)) => {
                assert_eq!(c, code, "wrong code for {:?}", m);
                assert_eq!(m, msg);
            }
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn authenticate_with_create_tracks_inserted_flag() {
        let auth = AuthService::new();
        let first = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        assert!(first.created);
        let second = auth.authenticate(Provider::Custom, "abc", None).unwrap();
        assert!(!second.created);
        assert_eq!(second.user_id, first.user_id);
    }

    #[test]
    fn authenticate_with_create_false_unknown_is_not_found() {
        let auth = AuthService::new();
        auth_rejected(
            auth.authenticate_with_create(Provider::Custom, "abc", None, false),
            5,
            "User account not found.",
        );
        // An existing account still authenticates with create=false.
        auth.authenticate(Provider::Custom, "abc", None).unwrap();
        assert!(!auth
            .authenticate_with_create(Provider::Custom, "abc", None, false)
            .unwrap()
            .created);
    }

    #[test]
    fn authenticate_email_creates_verifies_and_guards() {
        let auth = AuthService::new();
        // create + a fresh email mints an account with the password stamped.
        let s = auth
            .authenticate_email("User@Example.com", "password123", None, true)
            .unwrap();
        assert!(s.created);
        // The address is lowercased for lookup; the correct password verifies.
        let again = auth
            .authenticate_email("user@example.com", "password123", None, true)
            .unwrap();
        assert!(!again.created);
        assert_eq!(again.user_id, s.user_id);
        // A wrong password is the oracle's Unauthenticated.
        auth_rejected(
            auth.authenticate_email("user@example.com", "wrongpass1", None, true),
            16,
            "Invalid credentials.",
        );
        // create=false against an unknown email is NotFound.
        auth_rejected(
            auth.authenticate_email("nobody@example.com", "password123", None, false),
            5,
            "User account not found.",
        );
    }

    #[test]
    fn authenticate_email_username_clash_is_already_exists() {
        let auth = AuthService::new();
        // An account holding the username blocks email creation with that name.
        auth.authenticate(Provider::Custom, "holder", Some("taken-name")).unwrap();
        auth_rejected(
            auth.authenticate_email("fresh@example.com", "password123", Some("taken-name"), true),
            6,
            "Username is already in use.",
        );
    }

    #[test]
    fn authenticate_username_verifies_and_never_creates() {
        let auth = AuthService::new();
        // An account with a password (via email link) can log in by username.
        let a = auth.authenticate(Provider::Custom, "user-a", Some("zero")).unwrap();
        auth.link_email(&a.user_id, "zero@example.com", "password123").unwrap();
        let s = auth.authenticate_username("zero", "password123").unwrap();
        assert_eq!(s.user_id, a.user_id);
        // A wrong password is Unauthenticated; an unknown username is NotFound.
        auth_rejected(
            auth.authenticate_username("zero", "wrongpass1"),
            16,
            "Invalid credentials.",
        );
        auth_rejected(
            auth.authenticate_username("nobody", "password123"),
            5,
            "User account not found.",
        );
    }

    #[test]
    fn verify_password_roundtrip_and_malformed() {
        let rec = hash_password("password123");
        assert!(verify_password("password123", &rec));
        assert!(!verify_password("wrongpass1", &rec));
        // Malformed records never verify.
        assert!(!verify_password("password123", "no-dollar-sign"));
        assert!(!verify_password("password123", "zz$not-hex"));
        assert!(!verify_password("password123", "abc$def"));
    }

    #[test]
    fn user_devices_lists_registered_ids() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Device, "device-id-123456", None).unwrap();
        assert_eq!(
            auth.user_devices(&a.user_id),
            vec!["device-id-123456".to_string()]
        );
        assert!(auth.user_devices("steam-user-none").is_empty());
    }

    /// Offline, the save file holds the player's stats: the game reads them from the account and adds to
    /// them with `statChangeArray`, and both have to reach the file.
    #[test]
    fn a_bound_save_file_holds_the_accounts_stats() {
        let file = std::env::temp_dir().join(format!("profile-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"user":{"username":"offline","metadata":{"Matches":16}},"storage":{"a":1}}"#).unwrap();
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "profile-host", None).unwrap();
        auth.bind_profile(&a.user_id, &file);
        assert_eq!(auth.get_user(&a.user_id).unwrap().metadata["Matches"], 16);

        auth.apply_stat_deltas(&a.user_id, &[("Matches".to_string(), 1)]).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["user"]["metadata"]["Matches"], 17);
        // the rest of the save is left alone
        assert_eq!(doc["user"]["username"], "offline");
        assert_eq!(doc["storage"]["a"], 1);

        // the launcher swaps the file when another save is picked
        std::fs::write(&file, r#"{"user":{"metadata":{"Matches":3}}}"#).unwrap();
        assert_eq!(auth.get_user(&a.user_id).unwrap().metadata["Matches"], 3);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn apply_stat_deltas_accumulates_per_stat() {
        let auth = AuthService::new();
        let a = auth.authenticate(Provider::Custom, "stat-sync", None).unwrap();
        let deltas = |pairs: &[(&str, i64)]| -> Vec<(String, i64)> {
            pairs.iter().map(|(s, n)| (s.to_string(), *n)).collect()
        };
        let first = auth.apply_stat_deltas(&a.user_id, &deltas(&[("cash", 500), ("xp", 10)])).unwrap();
        assert_eq!(first.metadata["cash"], 500);
        assert_eq!(first.metadata["xp"], 10);
        // Second pass accumulates on top of the running totals.
        let second = auth.apply_stat_deltas(&a.user_id, &deltas(&[("cash", -200), ("xp", 5)])).unwrap();
        assert_eq!(second.metadata["cash"], 300);
        assert_eq!(second.metadata["xp"], 15);
        let third = auth.apply_stat_deltas(&a.user_id, &deltas(&[("cash", 1)])).unwrap();
        assert_eq!(third.metadata["cash"], 301);
        // Unknown users are not found.
        assert!(matches!(
            auth.apply_stat_deltas("no-such-user", &deltas(&[("cash", 1)])),
            Err(AuthError::AccountNotFound)
        ));
    }
}