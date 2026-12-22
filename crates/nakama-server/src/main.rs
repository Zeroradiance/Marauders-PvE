//! nakama-server — the server binary for the Nakama Rust port.
//!
//! Boots every ported subsystem (auth, storage, core, realtime, match, runtime,
//! console) into one `Server`, seeds the console admin from config, registers
//! the builtin + game RPCs the client calls, serves them over the HTTP/websocket
//! client port, and runs until shutdown fires. See docs/PORT-PLAN.md.

mod account_http;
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
mod raid_ai_http;
mod session_http;
mod shutdown;
mod storage_http;
mod tournament_http;
mod user_http;
mod ws;

use std::sync::Arc;

use config::{Config, Edition};
use logger::{Level, Logger};
use metrics::Metrics;
use nakama_auth::{AuthService, SteamConfig};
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
        let core = Arc::new(CoreService::new());
        let iap_registry = Arc::new(IapRegistryHandle::new());
        let purchases = Arc::new(PurchaseStore::with_registry(iap_registry.clone()));
        let subscriptions = Arc::new(SubscriptionStore::with_registry(iap_registry.clone()));
        let leaderboards = Arc::new(LeaderboardStore::new());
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

        let server = Server {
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

    /// The two literal RPCs the client calls verbatim (names from the exe's
    /// dispatch table); see game_rpc::LITERAL_RPCS.
    fn register_builtin_rpcs(&self) {
        for name in game_rpc::LITERAL_RPCS {
            let resp = match name {
                "healthcheck_rpc" => serde_json::json!({"status": "ok"}),
                _ => serde_json::json!({"started": true}),
            };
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
    fn shutdown_fires_metrics_once() {
        let server = Server::boot(Config::test());
        assert!(server.shutdown.trigger());
        assert!(!server.shutdown.trigger());
        assert_eq!(server.metrics.get("server_stopped"), 1);
    }
}