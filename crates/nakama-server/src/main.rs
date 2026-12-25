//! nakama-server — the server binary for the Nakama Rust port.
//!
//! Boots every ported subsystem (auth, storage, core, realtime, match, runtime,
//! console) into one `Server`, seeds the console admin from config, registers
//! the builtin + game RPCs the client calls, serves them over the HTTP/websocket
//! client port, and runs until shutdown fires. See docs/PORT-PLAN.md.

mod account_http;
mod accounts;
mod channel_http;
mod config;
mod console_http;
mod event_http;
mod friend_http;
mod game_rpc;
mod group_http;
mod http;
mod iap_http;
mod leaderboard_http;
mod link_http;
mod logger;
mod match_http;
mod matchmaker_http;
mod metrics;
mod notification_http;
mod party_http;
mod pgos_http;
mod pve_account_http;
mod raid_ai_http;
mod saves_http;
mod session_http;
mod shutdown;
mod social_feed;
mod storage_http;
mod tournament_http;
mod user_http;
mod ws;

use std::sync::Arc;

use config::{Config, Edition};
use logger::{Level, Logger};
use metrics::Metrics;
use nakama_auth::{AuthService, Provider, SteamConfig};
use nakama_console::ConsoleService;
use nakama_core::{
    CoreService, FriendStore, GroupStore, IapRegistryHandle, LeaderboardStore, NotificationStore,
    PurchaseStore, SubscriptionStore,
};
use nakama_match::{Matchmaker, MatchRegistry, PartyRegistry, RaidHostRegistry};
use nakama_realtime::MessageRouter;
use nakama_runtime::Runtime;
use nakama_storage::StorageService;
use shutdown::Shutdown;

/// Everything the server runs with, built once and shared by every surface.
pub struct Server {
    /// Player accounts (name + password), saved in `storage`.
    pub accounts: Arc<accounts::Accounts>,
    pub config: Config,
    pub log: Logger,
    pub metrics: Arc<Metrics>,
    pub shutdown: Arc<Shutdown>,
    pub auth: Arc<AuthService>,
    pub storage: Arc<StorageService>,
    pub core: Arc<CoreService>,
    /// Purchase + subscription stores sharing one provider registry (the
    /// oracle's registry is one module-level global).
    pub purchases: Arc<PurchaseStore>,
    pub subscriptions: Arc<SubscriptionStore>,
    /// Oracle-faithful leaderboard store behind the native api_leaderboard.go
    /// surface (the older simple CoreService leaderboards stay for the
    /// game-RPC handlers).
    pub leaderboards: Arc<LeaderboardStore>,
    /// Oracle-faithful notification store behind the native
    /// api_notification.go surface (the older simple CoreService mailbox stays
    /// for the game-RPC handlers).
    pub notifications: Arc<NotificationStore>,
    /// Oracle-faithful friend store behind the native api_friend.go surface
    /// (the older simple CoreService friendship sets stay for the game-RPC
    /// handlers).
    pub friends: Arc<FriendStore>,
    /// Oracle-faithful group store behind the native api_group.go surface (the
    /// older simple CoreService groups stay for the game-RPC handlers).
    pub groups: Arc<GroupStore>,
    pub router: Arc<MessageRouter>,
    pub matches: Arc<MatchRegistry>,
    pub matchmaker: Arc<Matchmaker>,
    pub parties: Arc<PartyRegistry>,
    /// Raid-host pool MM allocates matches onto (GameLift-shim allocator).
    pub raid_hosts: Arc<RaidHostRegistry>,
    /// Server-side AI: the raid-AI session manager over the pak AI catalog
    /// (`MARAUDERS_AI_DATA_DIR`, plus the action-rule CDO dump
    /// `MARAUDERS_ACTION_RULES_DIR` when set); None when the data dir is
    /// unset. A raid host / PvEBridge opens sessions on this to run bots
    /// server-side.
    pub raid_ai: Option<Arc<nakama_ai::session::RaidAiManager>>,
    pub runtime: Arc<Runtime>,
    pub console: Arc<ConsoleService>,
    /// When it booted, for the dashboard's "up for".
    pub started: std::time::Instant,
}

impl Server {
    /// Boot the whole server from a config (env-loaded in `main`).
    pub fn boot(config: Config) -> Self {
        let log = Logger::new(Level::parse(&config.log_level).unwrap_or(Level::Info));
        let metrics = Arc::new(Metrics::default());
        let shutdown = Arc::new(Shutdown::default());

        let steam = SteamConfig {
            app_id: config.steam_app_id,
            publisher_key: config.steam_publisher_key.clone(),
        };
        let auth = if steam.configured() {
            log.info(&format!(
                "steam auth: real ticket verification enabled (app id {})",
                steam.app_id
            ));
            Arc::new(AuthService::with_steam(steam))
        } else {
            log.warn(
                "steam auth in offline mode (client-presented ids trusted); set MARAUDERS_STEAM_APP_ID + MARAUDERS_STEAM_PUBLISHER_KEY for real ticket verification",
            );
            Arc::new(AuthService::new())
        };
        // Offline registration: the game only authenticates against the PGOS
        // surface, so without a seed the account store stays empty and the
        // social feed has no local player. Idempotent ensure of the host's
        // steam account through the same generic Provider::Steam core the
        // canonical steam route uses when unconfigured.
        let mut host_user: Option<String> = None;
        if !config.host_steam_id.is_empty() {
            match auth.authenticate_with_create(Provider::Steam, &config.host_steam_id, None, true)
            {
                Ok(session) => {
                    host_user = Some(session.user_id.clone());
                    log.info(&format!(
                        "host account seeded: steam id {} (social feed anchor)",
                        config.host_steam_id
                    ));
                }
                Err(e) => log.error(&format!(
                    "host account seed failed ({}): {}",
                    config.host_steam_id, e
                )),
            }
        }
        // Storage backend selection: a non-empty DSN is the full edition's
        // real database; otherwise the lite edition's embedded file (memory as
        // last-resort fallback). A full edition that can't reach its database
        // refuses to start — falling back to volatile storage would silently
        // lose friends' data on restart.
        let storage = if !config.database.dsn.is_empty() {
            match nakama_storage::SqlBackend::connect(&config.database.dsn) {
                Ok(backend) => {
                    log.info("database backend: postgres (storage_kv)");
                    Arc::new(StorageService::with_backend(Box::new(backend)))
                }
                Err(e) => {
                    log.error(&format!(
                        "database connect failed ({e}) — refusing to start: full edition storage must be persistent; fix MARAUDERS_DB_DSN"
                    ));
                    std::process::exit(1);
                }
            }
        } else {
            let storage_path = std::path::Path::new(&config.data_dir).join("storage.json");
            match StorageService::open(&storage_path) {
                Ok(svc) => {
                    log.info(&format!("embedded storage: {}", storage_path.display()));
                    Arc::new(svc)
                }
                Err(e) => {
                    log.warn(&format!(
                        "cannot open embedded storage at {} ({}); running with in-memory storage",
                        storage_path.display(),
                        e
                    ));
                    Arc::new(StorageService::new())
                }
            }
        };
        // The player's stats are the save's too: without this the game reads an
        // empty account and shows zeros everywhere.
        if let (Some(user), false) = (host_user.as_deref(), config.save_state_path.is_empty()) {
            auth.bind_profile(user, std::path::Path::new(&config.save_state_path));
        }
        // Offline save authority: the launcher's save state carries the player's
        // profile (playerstats/gifts/cosequipped/inventory). The lite edition
        // starts with empty storage, so without this the client logs in at level
        // 0 despite the save (user report 2026-12-23). Missing keys only — live
        // storage stays authoritative for anything a session writes.
        if let (Some(user), true) = (host_user.as_deref(), !config.save_state_path.is_empty()) {
            if let Ok(text) = std::fs::read_to_string(&config.save_state_path) {
                if let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(collections) = doc.get("storage").and_then(|v| v.as_object()) {
                        let mut imported = 0usize;
                        for (collection, entries) in collections {
                            if collection == "public" {
                                continue; // server-wide, not per-user
                            }
                            if let Some(entries) = entries.as_object() {
                                for (key, entry) in entries {
                                    if storage.read(&user, collection, key).is_some() {
                                        continue;
                                    }
                                    // The save stores the game's {"value": "..."}
                                    // wrapper as a JSON string; the client wants
                                    // the parsed object (collection_kv shape).
                                    let value = match entry.get("value") {
                                        Some(serde_json::Value::String(s)) => {
                                            serde_json::from_str::<serde_json::Value>(s)
                                                .unwrap_or(serde_json::Value::String(s.clone()))
                                        }
                                        Some(v) => v.clone(),
                                        None => serde_json::Value::Null,
                                    };
                                    storage.write(&user, collection, key, value);
                                    imported += 1;
                                }
                            }
                        }
                        if imported > 0 {
                            log.info(&format!(
                                "save-state import: {imported} object(s) from {} for {}",
                                config.save_state_path, user
                            ));
                        }
                    }
                }
            }
        }
        let core = Arc::new(CoreService::new());
        let iap_registry = Arc::new(IapRegistryHandle::new());
        let purchases = Arc::new(PurchaseStore::with_registry(iap_registry.clone()));
        let subscriptions = Arc::new(SubscriptionStore::with_registry(iap_registry.clone()));
        let leaderboards = Arc::new(LeaderboardStore::new());
        // Divergence from the oracle: it answers writes to undefined boards
        // with NotFound (boards are created via console/migrate), but the game
        // writes these six boards verbatim and a fresh self-hosted server has
        // no console history — so boot seeds them. Not authoritative: the
        // native surface only writes non-authoritative boards; highest-score-
        // wins with the set operator since the client submits computed totals
        // with no override.
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|s| s.as_secs() as i64)
            .unwrap_or(0);
        for board in game_rpc::GAME_LEADERBOARDS {
            let _ = leaderboards.leaderboard_create(
                nakama_core::Leaderboard {
                    id: (*board).to_string(),
                    sort_order: nakama_core::SORT_DESC,
                    operator: nakama_core::OP_SET,
                    metadata: "{}".to_string(),
                    authoritative: false,
                    reset_schedule: None,
                    create_time: 0,
                },
                now_secs,
            );
        }
        let notifications = Arc::new(NotificationStore::new());
        let friends = Arc::new(FriendStore::new());
        let groups = Arc::new(GroupStore::new());
        let router = Arc::new(MessageRouter::new());
        let matches = Arc::new(MatchRegistry::new());
        let matchmaker = Arc::new(Matchmaker::new(matches.clone()));
        let parties = Arc::new(PartyRegistry::new());
        let raid_hosts = Arc::new(RaidHostRegistry::new());
        let seeded = raid_hosts.register_spec(&config.raid_hosts);
        if seeded > 0 {
            log.info(&format!("raid host pool: {} host(s) seeded from MARAUDERS_RAID_HOSTS", seeded));
        }
        let raid_ai = if config.ai_data_dir.is_empty() {
            None
        } else {
            match nakama_ai::catalog::load(std::path::Path::new(&config.ai_data_dir)) {
                Ok(mut catalog) => {
                    if !config.action_rules_dir.is_empty() {
                        match nakama_ai::catalog::load_action_rules(std::path::Path::new(
                            &config.action_rules_dir,
                        )) {
                            Ok(rules) => {
                                log.info(&format!(
                                    "action rules: {} blueprint classes from {}",
                                    rules.len(),
                                    config.action_rules_dir
                                ));
                                catalog.action_rules = rules;
                            }
                            Err(e) => {
                                log.warn(&format!(
                                    "action rules not loaded from {} ({e}) — brains select goals only",
                                    config.action_rules_dir
                                ));
                            }
                        }
                    }
                    log.info(&format!(
                        "AI catalog: {} goals / {} archetypes / {} loadouts / {} action rules from {}",
                        catalog.goals.len(),
                        catalog.archetypes.len(),
                        catalog.loadouts.len(),
                        catalog.action_rules.len(),
                        config.ai_data_dir
                    ));
                    Some(Arc::new(nakama_ai::session::RaidAiManager::new(catalog)))
                }
                Err(e) => {
                    log.warn(&format!("AI catalog not loaded from {} ({e})", config.ai_data_dir));
                    None
                }
            }
        };
        let runtime = Arc::new(Runtime::new());
        let console = Arc::new(ConsoleService::new(auth.clone(), storage.clone(), core.clone()));
        console.set_api_key(&config.console_api_key);
        if !config.console_api_key.is_empty() {
            log.info("console api key enabled (machine-to-machine credential)");
        }

        // console admin seeding (Nakama seeds console creds from config too)
        if config.console_password.is_empty() {
            log.warn(
                "MARAUDERS_CONSOLE_PASSWORD not set — admin login disabled; set it to enable the console",
            );
        } else {
            console.register_console_user(&config.console_user, &config.console_password);
            log.info(&format!("console user '{}' seeded", config.console_user));
        }

        if matches!(config.edition, Edition::Full) && config.database.dsn.is_empty() {
            log.warn("full edition selected but MARAUDERS_DB_DSN empty — set a database DSN");
        }

        // A store of their own: game requests choose storage keys, so sharing theirs would let one forge an account.
        let account_storage = if !config.database.dsn.is_empty() {
            match nakama_storage::SqlBackend::connect_table(&config.database.dsn, "accounts_kv") {
                Ok(backend) => Arc::new(StorageService::with_backend(Box::new(backend))),
                Err(e) => panic!("database connect failed ({e}) — refusing to start: accounts must be saved"),
            }
        } else {
            let path = std::path::Path::new(&config.data_dir).join("accounts.json");
            StorageService::open(&path).map(Arc::new).unwrap_or_else(|e| {
                log.warn(&format!("cannot open {} ({e}); accounts will not survive a restart", path.display()));
                Arc::new(StorageService::new())
            })
        };
        let accounts = Arc::new(accounts::Accounts::new(account_storage));

        let server = Server {
            accounts,
            config,
            log,
            metrics: metrics.clone(),
            shutdown: shutdown.clone(),
            auth,
            storage,
            core,
            purchases,
            subscriptions,
            leaderboards,
            notifications,
            friends,
            groups,
            router,
            matches,
            matchmaker,
            parties,
            raid_hosts,
            raid_ai,
            runtime,
            console,
            started: std::time::Instant::now(),
        };
        server.register_builtin_rpcs();
        game_rpc::register_all(&server);
        server.log.info(&format!(
            "game RPC registry: {} known ops, {} registered, {} blocked pending workstreams",
            game_rpc::GAME_RPCS.len(),
            game_rpc::GAME_RPCS.len() - game_rpc::UNREGISTERED_BLOCKED.len(),
            game_rpc::UNREGISTERED_BLOCKED.len(),
        ));
        metrics.inc("server_started");
        let m = metrics.clone();
        shutdown.on_shutdown(Arc::new(move || {
            m.inc("server_stopped");
        }));
        server
    }

    /// The literal RPCs the client calls verbatim; see game_rpc::LITERAL_RPCS.
    /// (`masterstartfunction` is a real handler registered by
    /// game_rpc::register_all — the lobby loads its profile from that reply.)
    fn register_builtin_rpcs(&self) {
        for name in game_rpc::LITERAL_RPCS {
            let resp = serde_json::json!({"status": "ok"});
            self.runtime
                .register_rpc(name, Arc::new(move |_ctx, _payload| Ok(resp.clone())));
        }
    }
}

fn main() {
    let config = Config::from_env();
    let server = Arc::new(Server::boot(config));
    server.log.info(&format!(
        "{} booted ({} edition): client port {} / console port {} — selectable via MARAUDERS_SOCKET_PORT / MARAUDERS_CONSOLE_PORT",
        server.config.name,
        match server.config.edition {
            Edition::Lite => "lite",
            Edition::Full => "full",
        },
        server.config.socket_port,
        server.config.console_port,
    ));

    match http::spawn(server.clone(), server.config.socket_port) {
        Ok(_) => {}
        Err(e) => {
            server.log.error(&format!("cannot bind client port: {} (set MARAUDERS_SOCKET_PORT)", e));
            return;
        }
    }
    // Console bind failure is logged but not fatal — the game port is the
    // critical listener.
    if let Err(e) = console_http::spawn(server.clone(), server.config.console_port) {
        server.log.error(&format!(
            "cannot bind console port: {} (set MARAUDERS_CONSOLE_PORT)",
            e
        ));
    }
    // Lobby social feed: bridge/social.txt for the mod's left bar (pvesocial.lua).
    social_feed::spawn(server.clone());
    // NAT-punch rendezvous (full edition play between NATted friends).
    match nakama_punch::PunchService::new(server.config.punch_port) {
        Ok(_) => server.log.info(&format!(
            "NAT-punch rendezvous on port {}",
            server.config.punch_port
        )),
        Err(e) => server.log.error(&format!(
            "cannot bind NAT-punch port: {} (set MARAUDERS_PUNCH_PORT)",
            e
        )),
    }

    // Run until shutdown fires. The socket listeners (next step) will also
    // register handlers here so a listener thread unblocks on shutdown.
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    server.shutdown.on_shutdown(Arc::new(move || {
        let _ = tx.send(());
    }));
    let _ = rx.recv();
    server.log.info("shutdown complete");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_wires_services_and_seeds_console() {
        let mut cfg = Config::test();
        cfg.console_password = "pw".to_string();
        let server = Server::boot(cfg);
        assert!(server.console.login("admin", "pw").is_ok());
        assert_eq!(server.metrics.get("server_started"), 1);
    }

    #[test]
    fn console_api_key_is_a_second_credential() {
        let mut cfg = Config::test();
        cfg.console_api_key = "machine-key".to_string();
        let server = Server::boot(cfg);
        // the key is accepted in place of a login token on a guarded op
        assert!(server.console.list_users("machine-key").is_ok());
        assert!(server.console.list_users("wrong").is_err());
        // with no key configured, nothing but a login token opens the door
        let server = Server::boot(Config::test());
        assert!(server.console.list_users("").is_err());
    }

    #[test]
    fn builtin_rpcs_dispatch() {
        let server = Server::boot(Config::test());
        let out = server
            .runtime
            .execute_rpc(
                &nakama_runtime::CallContext::anonymous(),
                "healthcheck_rpc",
                serde_json::json!(null),
            )
            .unwrap();
        assert_eq!(out, serde_json::json!({"status": "ok"}));
    }

    #[test]
    fn game_stat_leaderboards_seeded_at_boot() {
        let server = Server::boot(Config::test());
        let ids: Vec<String> = game_rpc::GAME_LEADERBOARDS.iter().map(|s| s.to_string()).collect();
        let views = server.leaderboards.leaderboard_get(&ids, 0);
        assert_eq!(views.len(), game_rpc::GAME_LEADERBOARDS.len());
        // The native surface only writes non-authoritative boards.
        assert!(views.iter().all(|v| !v.authoritative));
    }

    #[test]
    fn shutdown_fires_metrics_once() {
        let server = Server::boot(Config::test());
        assert!(server.shutdown.trigger());
        assert!(!server.shutdown.trigger());
        assert_eq!(server.metrics.get("server_stopped"), 1);
    }

    #[test]
    fn host_steam_id_seeds_the_account_at_boot() {
        let mut cfg = Config::test();
        cfg.host_steam_id = "76561190000000000".to_string();
        let server = Server::boot(cfg);
        assert_eq!(server.auth.list_users().len(), 1);
        assert!(server.auth.get_user("steam-76561190000000000").is_ok());
    }

    #[test]
    fn seeded_host_gives_the_social_feed_a_local_player() {
        let mut cfg = Config::test();
        cfg.host_steam_id = "76561190000000000".to_string();
        let server = Arc::new(Server::boot(cfg));
        let body = social_feed::build(&server);
        assert!(body.contains("you="), "feed should follow the seeded host: {body}");
        assert!(!body.contains("no accounts yet"));
        let you = body.lines().find(|l| l.starts_with("you=")).unwrap();
        assert_eq!(you.matches('|').count(), 2, "you= carries name|status|avatar: {you}");
    }

    #[test]
    fn accepted_friend_edge_shows_up_in_the_feed() {
        let mut cfg = Config::test();
        cfg.host_steam_id = "76561190000000000".to_string();
        let server = Arc::new(Server::boot(cfg));
        let host = "steam-76561190000000000".to_string();
        let buddy = server
            .auth
            .authenticate(Provider::Custom, "buddy-1", Some("Buddy"))
            .unwrap()
            .user_id;
        let exists = |id: &str| server.auth.get_user(id).is_ok();
        // the oracle's two-step: request inserts a pending pair, the target's
        // own add flips both edges to FRIEND (the feed's only visible state)
        server.friends.add(&host, &[buddy.clone()], "{}", "host", 1, &exists);
        server.friends.add(&buddy, &[host.clone()], "{}", "Buddy", 2, &exists);
        let body = social_feed::build(&server);
        assert!(
            body.contains("friend=Buddy|"),
            "accepted edge should appear in the feed: {body}"
        );
    }

    #[test]
    fn notifications_surface_as_mail_lines() {
        let mut cfg = Config::test();
        cfg.host_steam_id = "76561190000000000".to_string();
        let server = Arc::new(Server::boot(cfg));
        let host = "steam-76561190000000000".to_string();
        server.notifications.send(&[host.clone()], "welcome aboard|test", "{}", 1, "", 1);
        let body = social_feed::build(&server);
        assert!(
            body.contains("mail=welcome aboard/test"),
            "notifications should surface as mail lines: {body}"
        );
    }

    #[test]
    fn announcement_setting_surfaces_as_news_lines() {
        let mut cfg = Config::test();
        cfg.host_steam_id = "76561190000000000".to_string();
        cfg.console_password = "pw".to_string();
        let server = Server::boot(cfg);
        let token = server.console.login("admin", "pw").unwrap();
        server.console
            .set_setting(&token, "announcement", "welcome|aboard\npatch 2 today")
            .unwrap();
        let body = social_feed::build(&server);
        assert!(body.contains("news=welcome/aboard"), "pipes escaped: {body}");
        assert!(body.contains("news=patch 2 today"), "{body}");
    }
}