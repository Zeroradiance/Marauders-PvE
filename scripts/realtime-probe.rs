// realtime-probe: timestamped raw witness + forwarder for the realtime lane.
// Sits in front of the TLS relay (listen 7443 -> relay 7444 -> gateway 7350) and
// logs every accepted dial with per-direction first-bytes + totals, so the game's
// instant no-bytes probe sockets are separable from real TLS dials.
// usage: realtime-probe [listen_port] [to_port] [log_path]
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn hex(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b {
        s.push_str(&format!("{:02x}", x));
    }
    s
}

#[derive(Clone)]
struct Logger(Arc<Mutex<std::fs::File>>);
impl Logger {
    fn new(path: &str) -> Self {
        let f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap_or_else(|_| panic!("cannot open log {}", path));
        Logger(Arc::new(Mutex::new(f)))
    }
    fn put(&self, msg: String) {
        let line = format!("[{}] {}\n", now_ms(), msg);
        if let Ok(mut f) = self.0.lock() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }
}

fn pump(from: TcpStream, to: TcpStream, log: Logger, tag: &str) {
    let mut from = from;
    let mut to = to;
    let mut total = 0u64;
    let mut chunk = 0u64;
    let mut buf = [0u8; 4096];
    loop {
        match from.read(&mut buf) {
            Ok(0) => {
                log.put(format!("{} eof total={} chunks={}", tag, total, chunk));
                break;
            }
            Ok(n) => {
                total += n as u64;
                if chunk < 3 {
                    let preview = &buf[..n.min(1024)];
                    log.put(format!("{} chunk{} {} bytes: {}", tag, chunk, n, hex(preview)));
                }
                chunk += 1;
                if to.write_all(&buf[..n]).is_err() {
                    log.put(format!("{} write-fail total={}", tag, total));
                    break;
                }
            }
            Err(_) => {
                log.put(format!("{} read-err total={}", tag, total));
                break;
            }
        }
    }
    // one side is done: pass it on, or the relay keeps the connection (and a child process) for ever
    let _ = to.shutdown(std::net::Shutdown::Write);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let listen: u16 = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(7443);
    let to_port: u16 = args
        .get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(7444);
    let log_path = args
        .get(3)
        .cloned()
        .unwrap_or_else(|| "capture/realtime-probe.log".into());
    let log = Logger::new(&log_path);
    let listener = TcpListener::bind(("0.0.0.0", listen))
        .unwrap_or_else(|e| panic!("bind {}:{}: {}", listen, "0.0.0.0", e));
    log.put(format!(
        "realtime-probe listening {} -> 127.0.0.1:{}",
        listen, to_port
    ));
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let peer = s
                    .peer_addr()
                    .map(|a| a.to_string())
                    .unwrap_or_else(|_| "?".into());
                log.put(format!("conn open {}", peer));
                let up = match TcpStream::connect(("127.0.0.1", to_port)) {
                    Ok(u) => u,
                    Err(e) => {
                        log.put(format!("conn {} upstream-fail {}", peer, e));
                        continue;
                    }
                };
                let client_a = match s.try_clone() {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                let up_a = match up.try_clone() {
                    Ok(u) => u,
                    Err(_) => continue,
                };
                let l1 = log.clone();
                let l2 = log.clone();
                let t1 = format!("{} c2s", peer);
                let t2 = format!("{} s2c", peer);
                thread::spawn(move || pump(client_a, up_a, l1, &t1));
                thread::spawn(move || pump(up, s, l2, &t2));
            }
            Err(_) => {}
        }
    }
}