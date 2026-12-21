//! nakama-realtime — the realtime gateway for the Nakama Rust port.
//!
//! Mirrors Nakama's `socket_ws.go` / `message_router.go` / `stream_manager.go` /
//! `session_ws.go` at the logic level: a router dispatches Envelope messages, a
//! stream manager tracks channel subscribers, and a presence registry tracks who
//! is online. This is the plumbing the dedicated-raid + PvP flows ride on.
//!
//! The live websocket transport (tokio-tungstenite / axum) lands with the server
//! wiring phase; here the router is transport-agnostic and fully testable.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use nakama_protocol::Envelope;

/// Realtime op codes routed by the message router. (Exact numeric codes align with
/// the protocol crate's envelope as the surface is completed.)
pub mod op {
    pub const CHANNEL_JOIN: u32 = 8;
    pub const CHANNEL_LEAVE: u32 = 9;
    pub const CHANNEL_MESSAGE: u32 = 5;
    pub const PRESENCE_UPDATE: u32 = 22;
    pub const RPC: u32 = 14;
}

/// Presence registry (mirrors presence tracking): who is online, with a status string.
#[derive(Default)]
pub struct Presence {
    online: HashSet<String>,
    status: HashMap<String, String>,
}

impl Presence {
    pub fn set_online(&mut self, user: &str, online: bool) {
        if online {
            self.online.insert(user.to_string());
        } else {
            self.online.remove(user);
        }
    }
    pub fn set_status(&mut self, user: &str, status: &str) {
        self.status.insert(user.to_string(), status.to_string());
    }
    pub fn is_online(&self, user: &str) -> bool {
        self.online.contains(user)
    }
    pub fn list_online(&self) -> Vec<String> {
        self.online.iter().cloned().collect()
    }
}

/// Stream manager: channel -> subscribed users (mirrors stream_manager.go).
#[derive(Default)]
pub struct StreamManager {
    subs: HashMap<String, HashSet<String>>,
}

impl StreamManager {
    pub fn join(&mut self, channel: &str, user: &str) {
        self.subs.entry(channel.to_string()).or_default().insert(user.to_string());
    }
    pub fn leave(&mut self, channel: &str, user: &str) {
        if let Some(set) = self.subs.get_mut(channel) {
            set.remove(user);
        }
    }
    pub fn subscribers(&self, channel: &str) -> Vec<String> {
        self.subs.get(channel).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }
}

/// Message router: dispatches Envelopes, returns the envelopes to broadcast/ack.
#[derive(Default)]
pub struct MessageRouter {
    pub presence: Mutex<Presence>,
    pub streams: Mutex<StreamManager>,
    log: Mutex<Vec<Envelope>>,
    clock: AtomicU64,
}

impl MessageRouter {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_cid(&self) -> String {
        self.clock.fetch_add(1, Ordering::SeqCst).to_string()
    }

    /// Route one inbound envelope; returns envelopes the gateway should send out.
    pub fn route(&self, user: &str, env: Envelope) -> Vec<Envelope> {
        let mut out = Vec::new();
        match env.code {
            op::CHANNEL_JOIN => {
                let chan = env.payload.as_ref().and_then(|p| p.get("channel")).and_then(|c| c.as_str()).unwrap_or("").to_string();
                self.streams.lock().unwrap().join(&chan, user);
                out.push(Envelope { cid: env.cid.clone(), code: 1, payload: Some(serde_json::json!({"joined": chan})) });
            }
            op::CHANNEL_LEAVE => {
                let chan = env.payload.as_ref().and_then(|p| p.get("channel")).and_then(|c| c.as_str()).unwrap_or("").to_string();
                self.streams.lock().unwrap().leave(&chan, user);
            }
            op::CHANNEL_MESSAGE => {
                let chan = env.payload.as_ref().and_then(|p| p.get("channel")).and_then(|c| c.as_str()).unwrap_or("").to_string();
                // record in log, then broadcast to subscribers
                self.log.lock().unwrap().push(env.clone());
                let subs = self.streams.lock().unwrap().subscribers(&chan);
                for sub in subs {
                    let _ = sub;
                    out.push(Envelope {
                        cid: self.next_cid(),
                        code: op::CHANNEL_MESSAGE,
                        payload: Some(serde_json::json!({
                            "channel": chan, "sender": user,
                            "content": env.payload.as_ref().and_then(|p| p.get("content")),
                        })),
                    });
                }
            }
            op::PRESENCE_UPDATE => {
                let status = env.payload.as_ref().and_then(|p| p.get("status")).and_then(|c| c.as_str()).unwrap_or("").to_string();
                let mut p = self.presence.lock().unwrap();
                p.set_online(user, true);
                p.set_status(user, &status);
            }
            _ => {
                // unhandled codes are logged and acked
                out.push(Envelope { cid: env.cid.clone(), code: 2, payload: None });
            }
        }
        out
    }

    /// Set a user's presence status (game's SetStatus RPC rides on this).
    pub fn set_status(&self, user: &str, status: &str) {
        let mut p = self.presence.lock().unwrap();
        p.set_online(user, true);
        p.set_status(user, status);
    }

    pub fn channel_log(&self, channel: &str) -> Vec<Envelope> {
        self.log.lock().unwrap().iter().filter(|e| {
            e.payload.as_ref().and_then(|p| p.get("channel")).and_then(|c| c.as_str()) == Some(channel)
        }).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_join_then_message_broadcasts_to_subscribers() {
        let r = MessageRouter::new();
        // two users join a channel
        r.route("alice", Envelope { cid: "1".into(), code: op::CHANNEL_JOIN, payload: Some(serde_json::json!({"channel": "crew"})) });
        r.route("bob", Envelope { cid: "2".into(), code: op::CHANNEL_JOIN, payload: Some(serde_json::json!({"channel": "crew"})) });
        let out = r.route("alice", Envelope { cid: "3".into(), code: op::CHANNEL_MESSAGE, payload: Some(serde_json::json!({"channel": "crew", "content": "hi"})) });
        assert!(!out.is_empty());
        assert_eq!(r.channel_log("crew").len(), 1);
    }

    #[test]
    fn presence_updates() {
        let r = MessageRouter::new();
        r.route("alice", Envelope { cid: "1".into(), code: op::PRESENCE_UPDATE, payload: Some(serde_json::json!({"status": "online"})) });
        assert!(r.presence.lock().unwrap().is_online("alice"));
    }

    #[test]
    fn unknown_code_acked() {
        let r = MessageRouter::new();
        let out = r.route("alice", Envelope { cid: "1".into(), code: 999, payload: None });
        assert_eq!(out[0].code, 2);
    }
}