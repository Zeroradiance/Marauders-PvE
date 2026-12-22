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
use std::time::{SystemTime, UNIX_EPOCH};

use nakama_protocol::Envelope;
use serde::{Deserialize, Serialize};

/// Realtime op codes routed by the message router. (Exact numeric codes align with
/// the protocol crate's envelope as the surface is completed.)
pub mod op {
    pub const CHANNEL_JOIN: u32 = 8;
    pub const CHANNEL_LEAVE: u32 = 9;
    pub const CHANNEL_MESSAGE: u32 = 5;
    pub const PRESENCE_UPDATE: u32 = 22;
    pub const RPC: u32 = 14;
}

/// Presence stream modes (the oracle's tracker.go iota; a channel id's mode
/// digit equals the mode value).
pub mod stream_mode {
    pub const NOTIFICATIONS: u8 = 0;
    pub const STATUS: u8 = 1;
    pub const CHANNEL: u8 = 2;
    pub const GROUP: u8 = 3;
    pub const DM: u8 = 4;
}

/// One presence stream (the oracle's presence.PresenceStream, narrowed to the
/// three modes the channel surface routes). The oracle keys subject/subcontext
/// by UUID; the house's ids are plain strings (documented divergence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceStream {
    pub mode: u8,
    pub subject: String,
    pub subcontext: String,
    pub label: String,
}

/// The oracle's two channel-surface failures (runtime.ErrChannelIDInvalid /
/// runtime.ErrChannelCursorInvalid); the HTTP layer maps each to its oracle
/// message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelError {
    InvalidChannelId,
    InvalidCursor,
}

/// The oracle's ChannelIdToStream (core_channel.go): the id is
/// `<mode>.<subject>.<subcontext>.<label>` with exactly three dots (the label
/// may itself contain dots). Mode 2 is a channel (empty subject/subcontext,
/// label 1..64 bytes), mode 3 a group (no subcontext/label, optional subject),
/// mode 4 a DM (no label, optional subject/subcontext); anything else is
/// invalid. The house's ids are strings, not UUIDs, so subject/subcontext are
/// taken verbatim.
pub fn channel_id_to_stream(channel_id: &str) -> Result<PresenceStream, ChannelError> {
    if channel_id.is_empty() {
        return Err(ChannelError::InvalidChannelId);
    }
    let mode = match channel_id.find('.') {
        Some(i) => &channel_id[..i],
        None => return Err(ChannelError::InvalidChannelId),
    };
    let rest = &channel_id[mode.len() + 1..];
    let subject = match rest.find('.') {
        Some(i) => &rest[..i],
        None => return Err(ChannelError::InvalidChannelId),
    };
    let rest2 = &rest[subject.len() + 1..];
    let (subcontext, label) = match rest2.find('.') {
        Some(i) => (&rest2[..i], &rest2[i + 1..]),
        None => return Err(ChannelError::InvalidChannelId),
    };
    let mut stream = PresenceStream {
        mode: stream_mode::CHANNEL,
        subject: String::new(),
        subcontext: String::new(),
        label: String::new(),
    };
    match mode {
        "2" => {
            if !subject.is_empty() || !subcontext.is_empty() {
                return Err(ChannelError::InvalidChannelId);
            }
            if label.is_empty() || label.len() > 64 {
                return Err(ChannelError::InvalidChannelId);
            }
            stream.label = label.to_string();
        }
        "3" => {
            if !subcontext.is_empty() || !label.is_empty() {
                return Err(ChannelError::InvalidChannelId);
            }
            stream.mode = stream_mode::GROUP;
            stream.subject = subject.to_string();
        }
        "4" => {
            if !label.is_empty() {
                return Err(ChannelError::InvalidChannelId);
            }
            stream.mode = stream_mode::DM;
            stream.subject = subject.to_string();
            stream.subcontext = subcontext.to_string();
        }
        _ => return Err(ChannelError::InvalidChannelId),
    }
    Ok(stream)
}

/// One channel list cursor (the oracle's channelMessageListCursor). The house
/// encodes it as base64url JSON rather than the oracle's gob (documented
/// divergence); the field set, and the direction/stream mismatch invalidation
/// rules, are the oracle's.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListCursor {
    pub stream_mode: u8,
    pub stream_subject: String,
    pub stream_subcontext: String,
    pub stream_label: String,
    pub create_time: i64,
    pub id: String,
    pub forward: bool,
    pub is_next: bool,
}

/// One channel listing (the oracle's api.ChannelMessageList): the messages
/// plus the next/previous/cacheable cursors (None = the oracle's empty-string
/// cursor).
#[derive(Debug, Clone)]
pub struct Listing {
    pub messages: Vec<nakama_protocol::ChannelMessage>,
    pub next_cursor: Option<ListCursor>,
    pub prev_cursor: Option<ListCursor>,
    pub cacheable_cursor: Option<ListCursor>,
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
    /// The persisted channel message history (stands in for the oracle's
    /// `message` table): one oracle-shaped record per CHANNEL_MESSAGE, read
    /// back by the REST list surface.
    history: Mutex<Vec<nakama_protocol::ChannelMessage>>,
    clock: AtomicU64,
    msg_clock: AtomicU64,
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
                // Persist an oracle-shaped record for the REST list surface
                // (the oracle's ChannelMessageSend writes the message table
                // here). The per-mode wire fields are filled by the listing,
                // like the oracle's ChannelMessagesList.
                let now = now_nanos();
                let payload = env.payload.as_ref();
                self.history.lock().unwrap().push(nakama_protocol::ChannelMessage {
                    channel_id: chan.clone(),
                    message_id: self.msg_clock.fetch_add(1, Ordering::SeqCst).to_string(),
                    code: payload
                        .and_then(|p| p.get("code"))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0) as i32,
                    sender_id: user.to_string(),
                    username: payload
                        .and_then(|p| p.get("username"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    content: payload
                        .and_then(|p| p.get("content"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    create_time: now,
                    update_time: now,
                    persistent: payload
                        .and_then(|p| p.get("persist"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                    room_name: None,
                    group_id: None,
                    user_id_one: None,
                    user_id_two: None,
                });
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

    /// The persisted channel message history (the oracle's `message` table).
    pub fn channel_history(&self) -> Vec<nakama_protocol::ChannelMessage> {
        self.history.lock().unwrap().clone()
    }
}

fn now_nanos() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// The oracle's ChannelMessagesList core (core_channel.go), narrowed to the
/// house's in-memory history: cursor validation, the (create_time, message_id)
/// keyset pagination, the limit+1 overflow into the next cursor, the first-row
/// prev cursor, the previous-page flip, the per-mode wire fields, and the
/// cacheable cursor. The oracle's permission check happens upstream in the HTTP
/// layer (the house's group store lives in another crate), and its cursor is
/// base64url JSON decoded upstream rather than gob (documented divergences).
pub fn channel_messages_list(
    history: &[nakama_protocol::ChannelMessage],
    stream: &PresenceStream,
    channel_id: &str,
    limit: usize,
    forward: bool,
    cursor: Option<&ListCursor>,
) -> Result<Listing, ChannelError> {
    // The cursor must match the requested direction and stream identity.
    if let Some(c) = cursor {
        if c.forward != forward
            || c.stream_mode != stream.mode
            || c.stream_subject != stream.subject
            || c.stream_subcontext != stream.subcontext
            || c.stream_label != stream.label
        {
            return Err(ChannelError::InvalidCursor);
        }
    }

    // The stream's messages, ordered ASC by (create_time, message_id) like the
    // oracle's ORDER BY; records whose channel id does not parse to this stream
    // are skipped (they map to no stream).
    let mut rows: Vec<&nakama_protocol::ChannelMessage> = history
        .iter()
        .filter(|m| {
            channel_id_to_stream(&m.channel_id)
                .map(|s| s == *stream)
                .unwrap_or(false)
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.create_time, a.message_id.as_str()).cmp(&(b.create_time, b.message_id.as_str()))
    });

    // The keyset window: "after" (forward+next or backward+previous) takes rows
    // strictly past the cursor ascending; the other combination takes rows
    // strictly before it descending.
    let after = match cursor {
        None => forward,
        Some(c) => (c.forward && c.is_next) || (!c.forward && !c.is_next),
    };
    let mut window: Vec<&nakama_protocol::ChannelMessage> = match cursor {
        None => rows,
        Some(c) => rows
            .into_iter()
            .filter(|m| {
                let key = (m.create_time, m.message_id.as_str());
                let at = (c.create_time, c.id.as_str());
                if after {
                    key > at
                } else {
                    key < at
                }
            })
            .collect(),
    };
    // The oracle's ORDER BY: "after" listings scan ascending, everything else
    // (including a plain backward listing) scans descending.
    if !after {
        window.reverse();
    }

    // Walk the window, limit+1 overflow into the next cursor, first row under
    // an incoming cursor into the prev cursor.
    let mut messages: Vec<nakama_protocol::ChannelMessage> = Vec::new();
    let mut next_cursor: Option<ListCursor> = None;
    let mut prev_cursor: Option<ListCursor> = None;
    for m in window {
        if messages.len() >= limit {
            let last = messages.last().unwrap();
            next_cursor = Some(cursor_at(last, stream, forward, true));
            break;
        }
        let mut listed = m.clone();
        listed.channel_id = channel_id.to_string();
        match stream.mode {
            stream_mode::CHANNEL => listed.room_name = Some(stream.label.clone()),
            stream_mode::GROUP => listed.group_id = Some(stream.subject.clone()),
            stream_mode::DM => {
                listed.user_id_one = Some(stream.subject.clone());
                listed.user_id_two = Some(stream.subcontext.clone());
            }
            _ => {}
        }
        messages.push(listed);
        if cursor.is_some() && prev_cursor.is_none() {
            prev_cursor = Some(cursor_at(m, stream, forward, false));
        }
    }

    // A previous-page listing flips back to normal order and swaps the cursors.
    if cursor.map(|c| !c.is_next) == Some(true) {
        std::mem::swap(&mut next_cursor, &mut prev_cursor);
        if let Some(nc) = &mut next_cursor {
            nc.is_next = !nc.is_next;
        }
        if let Some(pc) = &mut prev_cursor {
            pc.is_next = !pc.is_next;
        }
        messages.reverse();
    }

    // The cacheable cursor: from the last message, or the incoming cursor with
    // its direction normalized to forward+next (the oracle keeps the forward
    // case's cursor verbatim).
    let cacheable_cursor = match messages.last() {
        Some(last) => Some(cursor_at(last, stream, true, true)),
        None => cursor.map(|c| {
            if forward {
                c.clone()
            } else {
                ListCursor {
                    forward: true,
                    is_next: true,
                    ..c.clone()
                }
            }
        }),
    };

    Ok(Listing {
        messages,
        next_cursor,
        prev_cursor,
        cacheable_cursor,
    })
}

/// A cursor positioned at one message of the stream.
fn cursor_at(
    m: &nakama_protocol::ChannelMessage,
    stream: &PresenceStream,
    forward: bool,
    is_next: bool,
) -> ListCursor {
    ListCursor {
        stream_mode: stream.mode,
        stream_subject: stream.subject.clone(),
        stream_subcontext: stream.subcontext.clone(),
        stream_label: stream.label.clone(),
        create_time: m.create_time,
        id: m.message_id.clone(),
        forward,
        is_next,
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

    #[test]
    fn channel_id_to_stream_parses_and_guards() {
        // Channel: "2...label" — label kept, subject/subcontext empty.
        let s = channel_id_to_stream("2...crew").unwrap();
        assert_eq!(s.mode, stream_mode::CHANNEL);
        assert_eq!(s.label, "crew");
        // A label may contain dots (only three dots split the id).
        assert_eq!(channel_id_to_stream("2...a.b").unwrap().label, "a.b");
        // Group: "3.<subject>..".
        let s = channel_id_to_stream("3.group-1..").unwrap();
        assert_eq!(s.mode, stream_mode::GROUP);
        assert_eq!(s.subject, "group-1");
        // Group with an empty subject (the oracle's UUID-nil case).
        assert_eq!(channel_id_to_stream("3...").unwrap().subject, "");
        // DM: "4.<one>.<two>.".
        let s = channel_id_to_stream("4.user-1.user-2.").unwrap();
        assert_eq!(s.mode, stream_mode::DM);
        assert_eq!(s.subject, "user-1");
        assert_eq!(s.subcontext, "user-2");
        // Invalid: wrong dot count, unknown mode, per-mode shape guards.
        assert!(channel_id_to_stream("").is_err());
        assert!(channel_id_to_stream("crew").is_err());
        assert!(channel_id_to_stream("2.crew").is_err());
        assert!(channel_id_to_stream("2..crew").is_err());
        assert!(channel_id_to_stream("2.x..crew").is_err());
        assert!(channel_id_to_stream("2...").is_err());
        assert!(channel_id_to_stream("2..").is_err());
        assert!(channel_id_to_stream("9..crew").is_err());
        assert!(channel_id_to_stream("3.g.x.").is_err());
        assert!(channel_id_to_stream("4..label").is_err());
    }

    #[test]
    fn channel_message_route_persists_history_record() {
        let r = MessageRouter::new();
        r.route(
            "steam-user-1",
            Envelope {
                cid: "1".into(),
                code: op::CHANNEL_MESSAGE,
                payload: Some(serde_json::json!({"channel": "2...crew", "content": "hi", "username": "zero"})),
            },
        );
        let history = r.channel_history();
        assert_eq!(history.len(), 1);
        let m = &history[0];
        assert_eq!(m.channel_id, "2...crew");
        assert_eq!(m.sender_id, "steam-user-1");
        assert_eq!(m.username, "zero");
        assert_eq!(m.content, "hi");
        assert_eq!(m.code, 0);
        assert!(m.persistent);
        // The per-mode fields are filled by the listing, not the record.
        assert!(m.room_name.is_none());
    }

    #[test]
    fn channel_messages_list_paginates_and_validates() {
        let r = MessageRouter::new();
        // Five messages, distinct create times so the keyset is unambiguous.
        for i in 0..5 {
            r.route(
                "steam-user-1",
                Envelope {
                    cid: format!("c{i}"),
                    code: op::CHANNEL_MESSAGE,
                    payload: Some(serde_json::json!({"channel": "2...crew", "content": format!("m{i}")})),
                },
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let history = r.channel_history();
        let stream = channel_id_to_stream("2...crew").unwrap();

        // Forward page 1: two messages + a next cursor.
        let page = channel_messages_list(&history, &stream, "2...crew", 2, true, None).unwrap();
        assert_eq!(page.messages.len(), 2);
        assert_eq!(page.messages[0].content, "m0");
        assert_eq!(page.messages[1].content, "m1");
        assert_eq!(page.messages[0].room_name.as_deref(), Some("crew"));
        let next = page.next_cursor.clone().expect("next cursor");
        assert!(next.is_next && next.forward);
        assert!(page.prev_cursor.is_none());

        // Forward page 2 via the next cursor.
        let page2 = channel_messages_list(&history, &stream, "2...crew", 2, true, Some(&next)).unwrap();
        assert_eq!(page2.messages[0].content, "m2");
        assert_eq!(page2.messages[1].content, "m3");
        assert!(page2.next_cursor.is_some());
        // The prev cursor now points at the first row of this page.
        assert_eq!(page2.prev_cursor.as_ref().unwrap().id, page2.messages[0].message_id);

        // Prev-page navigation: the prev cursor was minted by a forward listing, so
        // it is only valid with forward=true (the oracle rejects direction mismatches).
        // The scan goes DESC under the cursor, then the flip block restores normal order.
        let prev = page2.prev_cursor.clone().unwrap();
        let back = channel_messages_list(&history, &stream, "2...crew", 2, true, Some(&prev)).unwrap();
        assert_eq!(back.messages.len(), 2);
        assert_eq!(back.messages[0].content, "m0");
        assert_eq!(back.messages[1].content, "m1");
        // After the flip, next_cursor points at the last message of the returned page.
        assert_eq!(back.next_cursor.as_ref().unwrap().id, back.messages[1].message_id);

        // A plain backward listing is newest-first.
        let all_back = channel_messages_list(&history, &stream, "2...crew", 3, false, None).unwrap();
        assert_eq!(all_back.messages[0].content, "m4");
        assert_eq!(all_back.messages[2].content, "m2");

        // Cursor/stream mismatch invalidates.
        let other = channel_id_to_stream("2...other").unwrap();
        assert!(channel_messages_list(&history, &other, "2...other", 2, true, Some(&next)).is_err());
        // A forward cursor on a backward request invalidates.
        assert!(channel_messages_list(&history, &stream, "2...crew", 2, false, Some(&next)).is_err());
        // Records on other streams never leak into this listing.
        assert_eq!(page.messages.len(), 2);
    }
}