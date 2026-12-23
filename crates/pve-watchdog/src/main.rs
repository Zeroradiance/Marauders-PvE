// Auto-retry the game's intermittent boot hang (docs/PLAYTEST-2026-12-22.md run71/75/76): GameThread
// freezes ~10 s in -- music plays, UI dead, bridge/heartbeat.txt stops updating while the process
// stays alive. It survives empty saves and a fresh backend, so it is an engine-level race, not our
// state. Behaviour: launch via pvemode, watch the heartbeat; stale >30 s after 25 s of boot age =>
// hang, kill the raid process, relaunch (max N tries). Healthy boot (>150 s with a ticking
// heartbeat) or the user closing the game => stand down. Rust per the all-tooling-in-Rust rule;
// this replaces the bash stopgap scripts/boot_watchdog.sh.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, UNIX_EPOCH};

const HB: &str = "bridge/heartbeat.txt";

fn secs() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_secs()
}

fn repo_root() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    let mut dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    loop {
        if dir.join("Cargo.toml").is_file() && dir.join("scripts").is_dir() {
            return dir;
        }
        if !dir.pop() {
            panic!("repo root not found above {}", exe.display());
        }
    }
}

// Seconds since the heartbeat file last changed; missing file reads as ancient (stale).
fn hb_age(root: &Path, now: u64) -> u64 {
    let mt = fs::metadata(root.join(HB))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    match mt {
        Some(t) => now.saturating_sub(t),
        None => u64::MAX / 2,
    }
}

fn kill_raidgame() {
    let Ok(entries) = fs::read_dir("/proc") else { return };
    for e in entries.flatten() {
        let pid = e.file_name().to_string_lossy().into_owned();
        if !pid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(cmd) = fs::read_to_string(e.path().join("cmdline")) else { continue };
        if cmd.contains("RaidGame") {
            eprintln!("[watchdog] hang -- killing raid game pid {pid}");
            let _ = Command::new("kill").arg(&pid).status();
        }
    }
}

fn main() {
    let tries: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(3);
    let root = repo_root();
    eprintln!("[watchdog] repo {root:?} -- max {tries} attempts");
    for t in 1..=tries {
        eprintln!("[watchdog] start attempt {t}");
        let mut child: std::process::Child = Command::new("python3")
            .arg("scripts/pvemode.py")
            .args(["direct-run", "--sid", "save-1"])
            .current_dir(&root)
            .spawn()
            .expect("spawn pvemode.py");
        let start = secs();
        let hung = loop {
            sleep(Duration::from_secs(3));
            let now = secs();
            if child.try_wait().ok().flatten().is_some() {
                eprintln!("[watchdog] launcher gone (game closed normally) -- standing down");
                return;
            }
            let el = now - start;
            let age = hb_age(&root, now);
            if el > 25 && age > 30 {
                eprintln!("[watchdog] HANG detected (heartbeat stale {age}s, boot age {el}s) -- retry {t}");
                kill_raidgame();
                let _ = child.wait();
                break true;
            }
            if el > 150 {
                eprintln!("[watchdog] boot healthy after {el}s -- standing down");
                return;
            }
        };
        let _ = hung;
    }
    eprintln!("[watchdog] attempts exhausted");
}