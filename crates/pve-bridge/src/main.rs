//! pve-bridge CLI — the host-side daemon entry point.
//!
//! ```text
//! pve-bridge open                 open the backend raid session (configured roster)
//! pve-bridge run                  tick loop: pull snapshots, queue fresh starts into steps.txt
//! pve-bridge snapshot             pull the session snapshot without stepping
//! pve-bridge feed SLOT ATOM ON [CURRENT]   proxy a perception atom feed
//! pve-bridge event SLOT NAME      proxy an ERaidGOAPEvent feed
//! pve-bridge close                close the backend session
//! ```
//!
//! Config comes from the environment (every value selectable):
//! `PVE_BRIDGE_BACKEND` (default http://127.0.0.1:7350),
//! `MARAUDERS_HOST_API_KEY` (the key the server reads),
//! `PVE_BRIDGE_DIR` (the mod's bridge folder; default `bridge/`),
//! `PVE_BRIDGE_MATCH` (default raid-1), `PVE_BRIDGE_LOADOUTS` (comma list),
//! `PVE_BRIDGE_TICK_MS` (default 1000).

use std::process::ExitCode;

use pve_bridge::{BridgeConfig, RaidAiBridge, unix_now};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        eprintln!("usage: pve-bridge <open|run|snapshot|feed|event|close> [...args]");
        return ExitCode::FAILURE;
    };
    let config = BridgeConfig::from_env();
    let mut bridge = RaidAiBridge::new(config);
    let result = match cmd.as_str() {
        "open" => bridge.open().map(|n| println!("opened {n} bot(s) in {}", bridge.config().match_id)),
        "run" => run_loop(&mut bridge),
        "snapshot" => bridge.snapshot().map(|snap| println!("{}", snap)),
        "feed" => {
            match (
                args.next(),
                args.next(),
                args.next(),
                args.next(),
            ) {
                (Some(slot), Some(atom), Some(on), current) => {
                    let slot: u32 = slot.parse().unwrap_or(0);
                    let current = current.map(|v| v == "true" || v == "1").unwrap_or(false);
                    bridge.feed(slot, &atom, on == "true" || on == "1", current)
                }
                _ => {
                    eprintln!("usage: pve-bridge feed SLOT ATOM ON [CURRENT]");
                    Err("bad feed args".to_string())
                }
            }
        }
        "event" => match (args.next(), args.next()) {
            (Some(slot), Some(event)) => {
                bridge.event(slot.parse().unwrap_or(0), &event)
            }
            _ => {
                eprintln!("usage: pve-bridge event SLOT NAME");
                Err("bad event args".to_string())
            }
        },
        "close" => bridge.close().map(|closed| println!("closed: {closed}")),
        other => {
            eprintln!("unknown command {other}");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[pve-bridge] {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_loop(bridge: &mut RaidAiBridge) -> Result<(), String> {
    let tick_ms = bridge.config().tick_ms;
    loop {
        let snap = bridge.tick(unix_now())?;
        let proxied = bridge.drain_feeds()?;
        if proxied > 0 {
            println!("[pve-bridge] proxied {proxied} feed line(s)");
        }
        let steps: Vec<String> = snap
            .get("bots")
            .and_then(|v| v.as_array())
            .map(|bots| {
                bots.iter()
                    .filter_map(|b| {
                        let step = b.get("last_step").and_then(|v| v.as_str())?;
                        let slot = b.get("slot").and_then(|v| v.as_u64())?;
                        Some(format!("slot{slot}:{step}"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        println!("[pve-bridge] tick {} — {}", unix_now(), steps.join(" "));
        std::thread::sleep(std::time::Duration::from_millis(tick_ms));
    }
}