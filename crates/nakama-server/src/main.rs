//! nakama-server — the server binary for the Nakama Rust port.
//!
//! Wiring (config/logger/metrics/shutdown) lands here phase by phase; the HTTP +
//! websocket surface is added as the auth/storage/core/realtime crates fill in.
//! See docs/PORT-PLAN.md.

fn main() {
    // Prove the workspace links: build a protocol type and echo it.
    let session = nakama_protocol::Session {
        token: "dev".into(),
        refresh_token: "dev".into(),
        created: true,
        user_id: "0".into(),
        username: "nakama-rs".into(),
        email: None,
    };
    println!(
        "nakama-server skeleton — protocol type ok: {}",
        session.username
    );
    println!("See docs/PORT-PLAN.md for the full port plan.");
}