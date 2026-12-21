//! Server config. Every port and credential is a user-selectable setting —
//! nothing is forced. Defaults match what the game's pvenet redirect expects
//! (socket 7350) so a zero-config PC play session works out of the box, but
//! every value can be overridden by config or `MARAUDERS_*` env vars.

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
    /// Console (admin) credentials — seeded at boot. Selectable.
    pub console_user: String,
    pub console_password: String,
    /// Steam partner credentials for real ticket verification (mirrors Nakama's
    /// social.steam config). Empty = offline steam auth (ids trusted).
    pub steam_app_id: u32,
    pub steam_publisher_key: String,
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
            console_user: "admin".to_string(),
            console_password: String::new(),
            steam_app_id: 0,
            steam_publisher_key: String::new(),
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
    /// Load defaults, then apply `MARAUDERS_*` env overrides.
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        cfg.name = env_str("MARAUDERS_NAME", &cfg.name);
        cfg.log_level = env_str("MARAUDERS_LOG_LEVEL", &cfg.log_level);
        cfg.socket_port = env_u16("MARAUDERS_SOCKET_PORT", cfg.socket_port);
        cfg.console_port = env_u16("MARAUDERS_CONSOLE_PORT", cfg.console_port);
        cfg.console_user = env_str("MARAUDERS_CONSOLE_USER", &cfg.console_user);
        cfg.console_password = env_str("MARAUDERS_CONSOLE_PASSWORD", &cfg.console_password);
        cfg.steam_app_id = env_u32("MARAUDERS_STEAM_APP_ID", cfg.steam_app_id);
        cfg.steam_publisher_key = env_str("MARAUDERS_STEAM_PUBLISHER_KEY", &cfg.steam_publisher_key);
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
        std::env::set_var("MARAUDERS_EDITION", "full");
        std::env::set_var("MARAUDERS_STEAM_APP_ID", "730");
        std::env::set_var("MARAUDERS_STEAM_PUBLISHER_KEY", "KEY");
        let cfg = Config::from_env();
        assert_eq!(cfg.socket_port, 1234);
        assert_eq!(cfg.console_port, 4321);
        assert!(matches!(cfg.edition, Edition::Full));
        assert_eq!(cfg.steam_app_id, 730);
        assert_eq!(cfg.steam_publisher_key, "KEY");
        std::env::remove_var("MARAUDERS_SOCKET_PORT");
        std::env::remove_var("MARAUDERS_CONSOLE_PORT");
        std::env::remove_var("MARAUDERS_EDITION");
        std::env::remove_var("MARAUDERS_STEAM_APP_ID");
        std::env::remove_var("MARAUDERS_STEAM_PUBLISHER_KEY");
    }
}