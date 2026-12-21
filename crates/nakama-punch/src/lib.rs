//! nakama-punch — UDP hole-punch rendezvous for the full edition.
//!
//! Friends behind NAT need a way to open a direct path between each other when
//! the raid host is also behind NAT. This is the standard rendezvous pattern
//! (same idea as Steam Networking / Ephesoft):
//!
//! 1. each peer sends `register` over UDP; the server records the address it
//!    *observes* for that peer (which, behind NAT, is the public mapping);
//! 2. a peer asks `who` about another peer to learn its observed address;
//! 3. `punch` asks the server to signal BOTH peers to start sending UDP to the
//!    other's observed address at the same moment, which opens the NAT pinhole;
//! 4. after that, peers talk directly — the server is out of the data path.
//!
//! The port is user-selectable (server config) like every other port.

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};

/// Wire messages (line-JSON over UDP). Tagged by `op`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "op")]
pub enum Msg {
    // client -> server
    #[serde(rename = "register")]
    Register { peer: String },
    #[serde(rename = "who")]
    Who { peer: String },
    #[serde(rename = "punch")]
    Punch { from: String, peer: String },
    // server -> client
    #[serde(rename = "registered")]
    Registered { peer: String },
    #[serde(rename = "addr")]
    Addr { peer: String, addr: String },
    #[serde(rename = "punching")]
    Punching { from: String },
    #[serde(rename = "unknown-peer")]
    UnknownPeer { peer: String },
}

pub struct PunchService {
    addrs: Arc<Mutex<HashMap<String, SocketAddr>>>,
    socket: Arc<UdpSocket>,
}

impl PunchService {
    /// Bind the rendezvous port and serve until process exit.
    pub fn new(port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        let svc = Self {
            addrs: Arc::new(Mutex::new(HashMap::new())),
            socket: Arc::new(socket.try_clone()?),
        };
        let addrs = svc.addrs.clone();
        let socket = svc.socket.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            loop {
                let (n, src) = match socket.recv_from(&mut buf) {
                    Ok(x) => x,
                    Err(_) => break,
                };
                let msg: Msg = match serde_json::from_slice(&buf[..n]) {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                match msg {
                    Msg::Register { peer } => {
                        addrs.lock().unwrap().insert(peer.clone(), src);
                        let _ = socket.send_to(
                            serde_json::to_string(&Msg::Registered { peer }).unwrap().as_bytes(),
                            src,
                        );
                    }
                    Msg::Who { peer } => {
                        let reply = match addrs.lock().unwrap().get(&peer) {
                            Some(addr) => Msg::Addr { peer, addr: addr.to_string() },
                            None => Msg::UnknownPeer { peer },
                        };
                        let _ = socket.send_to(
                            serde_json::to_string(&reply).unwrap().as_bytes(),
                            src,
                        );
                    }
                    Msg::Punch { from, peer } => {
                        // signal both sides to start sending to each other now
                        let target = addrs.lock().unwrap().get(&peer).copied();
                        let initiator = addrs.lock().unwrap().get(&from).copied();
                        if let Some(addr) = target {
                            let _ = socket.send_to(
                                serde_json::to_string(&Msg::Punching { from: from.clone() })
                                    .unwrap()
                                    .as_bytes(),
                                addr,
                            );
                        }
                        if let Some(addr) = initiator {
                            let _ = socket.send_to(
                                serde_json::to_string(&Msg::Punching { from: peer }).unwrap().as_bytes(),
                                addr,
                            );
                        }
                    }
                    _ => {}
                }
            }
        });
        Ok(svc)
    }

    /// The bound rendezvous port (0-assigned ports resolve here).
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Observed address recorded for a peer (tests / diagnostics).
    pub fn observed(&self, peer: &str) -> Option<SocketAddr> {
        self.addrs.lock().unwrap().get(peer).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn client() -> UdpSocket {
        let s = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(1500))).unwrap();
        s
    }

    fn send(s: &UdpSocket, port: u16, msg: &Msg) {
        s.send_to(serde_json::to_string(msg).unwrap().as_bytes(), ("127.0.0.1", port))
            .unwrap();
    }

    fn recv(s: &UdpSocket) -> Msg {
        let mut buf = [0u8; 2048];
        let n = s.recv(&mut buf).expect("no reply");
        serde_json::from_slice(&buf[..n]).unwrap()
    }

    #[test]
    fn rendezvous_exchanges_addrs_and_punches() {
        let svc = PunchService::new(0).unwrap();
        let port = svc.local_addr().unwrap().port();

        let a = client();
        let b = client();

        send(&a, port, &Msg::Register { peer: "alice".into() });
        assert!(matches!(recv(&a), Msg::Registered { peer } if peer == "alice"));
        send(&b, port, &Msg::Register { peer: "bob".into() });
        assert!(matches!(recv(&b), Msg::Registered { peer } if peer == "bob"));

        // observed addresses match what the clients actually bind
        assert_eq!(svc.observed("alice"), Some(a.local_addr().unwrap()));
        assert_eq!(svc.observed("bob"), Some(b.local_addr().unwrap()));

        // who -> addr
        send(&a, port, &Msg::Who { peer: "bob".into() });
        match recv(&a) {
            Msg::Addr { addr, .. } => assert_eq!(addr, b.local_addr().unwrap().to_string()),
            other => panic!("unexpected: {:?}", other),
        }
        send(&a, port, &Msg::Who { peer: "nobody".into() });
        assert!(matches!(recv(&a), Msg::UnknownPeer { peer } if peer == "nobody"));

        // punch -> both sides get the signal
        send(&a, port, &Msg::Punch { from: "alice".into(), peer: "bob".into() });
        match recv(&a) {
            Msg::Punching { from } => assert_eq!(from, "bob"),
            other => panic!("unexpected: {:?}", other),
        }
        match recv(&b) {
            Msg::Punching { from } => assert_eq!(from, "alice"),
            other => panic!("unexpected: {:?}", other),
        }

        // after the punch, direct UDP flows both ways (server out of the path)
        a.send_to(b"hello-b", b.local_addr().unwrap()).unwrap();
        b.send_to(b"hello-a", a.local_addr().unwrap()).unwrap();
        let mut buf = [0u8; 64];
        let n = b.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"hello-b");
        let n = a.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"hello-a");
    }
}