//! Server config. Every port and credential is a user-selectable setting —
//! nothing is forced. Defaults match what the game's pvenet redirect expects
//! (socket 7350) so a zero-config PC play session works out of the box, but
//! every value can be overridden by config or `MARAUDERS_*` env vars.
//!
//! 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    /// Single binary, embedded storage, no Docker/DB — "runs on my PC".
    #[default]
    Lite,
    /// Same binary pointed at a real database + admin dashboard + NAT punching.
    Full,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    /// Connection string for the full edition (empty for lite/embedded).
    pub dsn: String,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self { dsn: String::new() }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub name: String,
    pub log_level: String,
    /// Client port: HTTP API + realtime websocket on one port (mirrors Nakama's
    /// SocketConfig.Port, default 7350 — the game's pvenet redirect target). Selectable.
    pub socket_port: u16,
    /// Embedded console (admin) port (mirrors Nakama's console port, default 7351). Selectable.
    pub console_port: u16,
    /// NAT-punch rendezvous port (full edition). Selectable.
    pub punch_port: u16,
    /// Raid host address returned in matchmaking session info (the machine
    /// friends join for raids). Empty = not configured; the MM result then
    /// carries a null host instead of a fake address. Selectable.
    pub raid_host: String,
    /// Raid join port (the game's `open <ip>:<port>` port, UE default 7777).
    /// Selectable.
    pub raid_port: u16,
    /// Comma-separated raid-host pool the MM allocator places matches at:
    /// `host:port[:capacity],…` (the GameLift-shim session allocator's pool,
    /// slice3 §6.3; default capacity 8). Empty = the allocator falls back to
    /// the single `raid_host` default. Selectable.
    pub raid_hosts: String,
    /// Console (admin) credentials — seeded at boot. Selectable.
    pub console_user: String,
    pub console_password: String,
    /// Machine-to-machine console credential (Fika's apiKey parity): accepted
    /// anywhere a console login token is. Empty = disabled. Selectable.
    pub console_api_key: String,
    /// Steam partner credentials for real ticket verification (mirrors Nakama's
    /// social.steam config). Empty = offline steam auth (ids trusted).
    pub steam_app_id: u32,
    pub steam_publisher_key: String,
    /// Host player's steam id, seeded at boot (idempotent). Offline the game
    /// only authenticates against the PGOS surface, so the account store would
    /// otherwise stay empty and the social feed would have no local player to
    /// follow; this is the self-hosted equivalent of that registration.
    /// Empty = no seed. Selectable.
    pub host_steam_id: String,
    /// Data directory for the lite edition's embedded storage (and future
    /// on-disk state). Selectable.
    pub data_dir: String,
    /// Extracted-pak datatables dir for the server-side AI brain catalog
    /// (AIGoals / AIActionsTable / MasterAILoadouts). Empty = AI catalog not
    /// loaded. Selectable.
    pub ai_data_dir: String,
    /// ue4parse `--cdos` dump dir over the action blueprints (AllActions):
    /// the per-class CDO override bags the catalog merges down the super
    /// chain into action rules (effects/priority/duration), so brains execute
    /// actions, not just select goals. Empty = brains select goals only.
    /// Selectable.
    pub action_rules_dir: String,
    /// Shared key the raid host / PvEBridge presents as `x-raid-ai-key` on
    /// the raid-AI host API (`/raid-ai/*`). Empty = the surface is disabled
    /// (fail-closed, never open by default). Selectable.
    pub host_api_key: String,
    /// Dedicated-mode save-authority dir (`<saves_dir>/<id>/state.json`, the
    /// launcher's `backend/saves/` layout) the saves API serves
    /// (`/saves/<id>/state`). Empty = the saves API is disabled. Selectable.
    pub saves_dir: String,
    /// Launcher save state (the offline save's `state.json`): imported at boot
    /// into the host account's storage so the offline client sees the saved
    /// profile. Empty = no import. Selectable.
    pub save_state_path: String,
    pub edition: Edition,
    pub database: DatabaseConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "marauders-nakama".to_string(),
            log_level: "info".to_string(),
            socket_port: 7350,
            console_port: 7351,
            punch_port: 7352,
            raid_host: String::new(),
            raid_port: 7777,
            raid_hosts: String::new(),
            console_user: "admin".to_string(),
            console_password: String::new(),
            console_api_key: String::new(),
            steam_app_id: 0,
            steam_publisher_key: String::new(),
            host_steam_id: String::new(),
            data_dir: "data".to_string(),
            ai_data_dir: String::new(),
            action_rules_dir: String::new(),
            host_api_key: String::new(),
            saves_dir: String::new(),
            save_state_path: String::new(),
            edition: Edition::Lite,
            database: DatabaseConfig::default(),
        }
    }
}

fn env_u16(key: &str, fallback: u16) -> u16 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}

fn env_u32(key: &str, fallback: u32) -> u32 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}

fn env_str(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_string())
}

impl Config {
    /// Test boot config with a unique temp data dir, so `cargo test` never
    /// writes embedded storage into the repo.
    #[cfg(test)]
    pub fn test() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let mut cfg = Self::default();
        cfg.data_dir = std::env::temp_dir()
            .join(format!("nakama-server-test-{}-{}", std::process::id(), n))
            .to_string_lossy()
            .to_string();
        cfg
    }

    /// Load defaults, then apply `MARAUDERS_*` env overrides.
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        cfg.name = env_str("MARAUDERS_NAME", &cfg.name);
        cfg.log_level = env_str("MARAUDERS_LOG_LEVEL", &cfg.log_level);
        cfg.socket_port = env_u16("MARAUDERS_SOCKET_PORT", cfg.socket_port);
        cfg.console_port = env_u16("MARAUDERS_CONSOLE_PORT", cfg.console_port);
        cfg.punch_port = env_u16("MARAUDERS_PUNCH_PORT", cfg.punch_port);
        cfg.raid_host = env_str("MARAUDERS_RAID_HOST", &cfg.raid_host);
        cfg.raid_port = env_u16("MARAUDERS_RAID_PORT", cfg.raid_port);
        cfg.raid_hosts = env_str("MARAUDERS_RAID_HOSTS", &cfg.raid_hosts);
        cfg.console_user = env_str("MARAUDERS_CONSOLE_USER", &cfg.console_user);
        cfg.console_password = env_str("MARAUDERS_CONSOLE_PASSWORD", &cfg.console_password);
        cfg.console_api_key = env_str("MARAUDERS_CONSOLE_API_KEY", &cfg.console_api_key);
        cfg.steam_app_id = env_u32("MARAUDERS_STEAM_APP_ID", cfg.steam_app_id);
        cfg.steam_publisher_key = env_str("MARAUDERS_STEAM_PUBLISHER_KEY", &cfg.steam_publisher_key);
        cfg.host_steam_id = env_str("MARAUDERS_HOST_STEAM_ID", &cfg.host_steam_id);
        cfg.data_dir = env_str("MARAUDERS_DATA_DIR", &cfg.data_dir);
        cfg.ai_data_dir = env_str("MARAUDERS_AI_DATA_DIR", &cfg.ai_data_dir);
        cfg.action_rules_dir = env_str("MARAUDERS_ACTION_RULES_DIR", &cfg.action_rules_dir);
        cfg.host_api_key = env_str("MARAUDERS_HOST_API_KEY", &cfg.host_api_key);
        cfg.saves_dir = env_str("MARAUDERS_SAVES_DIR", &cfg.saves_dir);
        cfg.save_state_path = env_str("MARAUDERS_SAVE_STATE", &cfg.save_state_path);
        cfg.edition = match env_str("MARAUDERS_EDITION", "lite").as_str() {
            "full" => Edition::Full,
            _ => Edition::Lite,
        };
        cfg.database.dsn = env_str("MARAUDERS_DB_DSN", &cfg.database.dsn);
        cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_selectable_not_forced() {
        let cfg = Config::default();
        assert_eq!(cfg.socket_port, 7350);
        assert_eq!(cfg.console_port, 7351);
        assert!(matches!(cfg.edition, Edition::Lite));
    }

    #[test]
    fn env_overrides_ports_and_edition() {
        // single test touches process env to avoid cross-test races
        std::env::set_var("MARAUDERS_SOCKET_PORT", "1234");
        std::env::set_var("MARAUDERS_CONSOLE_PORT", "4321");
        std::env::set_var("MARAUDERS_PUNCH_PORT", "5678");
        std::env::set_var("MARAUDERS_RAID_HOST", "10.0.0.5");
        std::env::set_var("MARAUDERS_RAID_PORT", "7780");
        std::env::set_var("MARAUDERS_RAID_HOSTS", "10.0.0.9:7777:4");
        std::env::set_var("MARAUDERS_EDITION", "full");
        std::env::set_var("MARAUDERS_STEAM_APP_ID", "730");
        std::env::set_var("MARAUDERS_STEAM_PUBLISHER_KEY", "KEY");
        std::env::set_var("MARAUDERS_DATA_DIR", "/tmp/marauders-data");
        std::env::set_var("MARAUDERS_AI_DATA_DIR", "/tmp/marauders-ai-data");
        std::env::set_var("MARAUDERS_ACTION_RULES_DIR", "/tmp/marauders-action-rules");
        std::env::set_var("MARAUDERS_HOST_API_KEY", "host-key");
        std::env::set_var("MARAUDERS_SAVES_DIR", "/tmp/marauders-saves");
        std::env::set_var("MARAUDERS_HOST_STEAM_ID", "76561190000000000");
        std::env::set_var("MARAUDERS_CONSOLE_API_KEY", "machine-key");
        let cfg = Config::from_env();
        assert_eq!(cfg.socket_port, 1234);
        assert_eq!(cfg.console_port, 4321);
        assert_eq!(cfg.punch_port, 5678);
        assert_eq!(cfg.raid_host, "10.0.0.5");
        assert_eq!(cfg.raid_port, 7780);
        assert_eq!(cfg.raid_hosts, "10.0.0.9:7777:4");
        assert!(matches!(cfg.edition, Edition::Full));
        assert_eq!(cfg.steam_app_id, 730);
        assert_eq!(cfg.steam_publisher_key, "KEY");
        assert_eq!(cfg.data_dir, "/tmp/marauders-data");
        assert_eq!(cfg.ai_data_dir, "/tmp/marauders-ai-data");
        assert_eq!(cfg.action_rules_dir, "/tmp/marauders-action-rules");
        assert_eq!(cfg.host_api_key, "host-key");
        assert_eq!(cfg.saves_dir, "/tmp/marauders-saves");
        assert_eq!(cfg.host_steam_id, "76561190000000000");
        assert_eq!(cfg.console_api_key, "machine-key");
        std::env::remove_var("MARAUDERS_SOCKET_PORT");
        std::env::remove_var("MARAUDERS_CONSOLE_PORT");
        std::env::remove_var("MARAUDERS_PUNCH_PORT");
        std::env::remove_var("MARAUDERS_RAID_HOST");
        std::env::remove_var("MARAUDERS_RAID_PORT");
        std::env::remove_var("MARAUDERS_RAID_HOSTS");
        std::env::remove_var("MARAUDERS_EDITION");
        std::env::remove_var("MARAUDERS_STEAM_APP_ID");
        std::env::remove_var("MARAUDERS_STEAM_PUBLISHER_KEY");
        std::env::remove_var("MARAUDERS_DATA_DIR");
        std::env::remove_var("MARAUDERS_AI_DATA_DIR");
        std::env::remove_var("MARAUDERS_ACTION_RULES_DIR");
        std::env::remove_var("MARAUDERS_HOST_API_KEY");
        std::env::remove_var("MARAUDERS_SAVES_DIR");
        std::env::remove_var("MARAUDERS_HOST_STEAM_ID");
        std::env::remove_var("MARAUDERS_CONSOLE_API_KEY");
    }
}