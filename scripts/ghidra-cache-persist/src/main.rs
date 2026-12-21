use std::fs;
use std::io::Write;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// First 16 hex chars of the Marauders exe sha256
/// eae97d2fc03db25e72e4e61e009039d03346c0c2e5b869eda0612942cf281b28
/// Craft Anything names its per-target Ghidra project dirs with this prefix.
const EXE_HASH_PREFIX: &str = "eae97d2fc03db25e";
const RUNTIME_ROOT: &str = "/run/user/1000";
const DISK_DIR: &str = "/home/zeroradiance/Projects/marauders/.ghidra-cache";

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hour, minute, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil_from_days (Howard Hinnant algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02} {hour:02}:{minute:02}:{sec:02} UTC")
}

fn log(msg: impl AsRef<str>) {
    let msg = msg.as_ref();
    let line = format!("[{}] {}", timestamp(), msg);
    println!("{line}");
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{DISK_DIR}/watch.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

/// All `<runtime>/craft-anything-*/engines-*/ghidra-cache` dirs.
fn runtime_cache_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(RUNTIME_ROOT) {
        for e in entries.flatten() {
            if !e.file_name().to_string_lossy().starts_with("craft-anything-") {
                continue;
            }
            if let Ok(sub) = fs::read_dir(e.path()) {
                for s in sub.flatten() {
                    if !s.file_name().to_string_lossy().starts_with("engines-") {
                        continue;
                    }
                    let gc = s.path().join("ghidra-cache");
                    if gc.is_dir() {
                        out.push(gc);
                    }
                }
            }
        }
    }
    out
}

/// Among entries whose name starts with EXE_HASH_PREFIX: the real dir (if any)
/// and any symlinks. Sibling `.analysing`/`.log` files are excluded by type.
fn project_entries(dir: &Path) -> (Option<PathBuf>, Vec<PathBuf>) {
    let mut real = None;
    let mut links = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if !e.file_name().to_string_lossy().starts_with(EXE_HASH_PREFIX) {
                continue;
            }
            if let Ok(md) = e.path().symlink_metadata() {
                if md.file_type().is_symlink() {
                    links.push(e.path());
                } else if md.file_type().is_dir() {
                    real = Some(e.path());
                }
            }
        }
    }
    (real, links)
}

/// True if any Craft Anything/Ghidra analysis process is alive.
fn analysis_running() -> bool {
    match Command::new("pgrep").args(["-f", "AnalyzeHeadless"]).output() {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

fn dir_stats(p: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut stack = vec![p.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                match e.metadata() {
                    Ok(md) if md.is_dir() => stack.push(e.path()),
                    Ok(md) => {
                        bytes += md.len();
                        files += 1;
                    }
                    Err(_) => {}
                }
            }
        }
    }
    (bytes, files)
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let ft = e.file_type()?;
        let target = dst.join(e.file_name());
        if ft.is_dir() {
            copy_dir_all(&e.path(), &target)?;
        } else if ft.is_symlink() {
            let link_to = fs::read_link(e.path())?;
            unix_fs::symlink(&link_to, &target)?;
        } else {
            fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

fn disk_avail_bytes(p: &Path) -> Option<u64> {
    let out = Command::new("df")
        .args(["--output=avail", "-B1", &p.to_string_lossy()])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.lines().nth(1)?.trim().parse().ok()
}

/// Move the runtime project dir to disk and replace it with a symlink.
/// Refuses to run while an analysis is in flight.
fn persist() -> Result<i32, String> {
    if analysis_running() {
        return Err(
            "Ghidra analysis still running — refusing to touch the project dir. Re-run when finished."
                .into(),
        );
    }
    let caches = runtime_cache_dirs();
    if caches.is_empty() {
        return Err("no runtime ghidra-cache dir found under /run/user/1000".into());
    }
    let mut did_any = false;
    for cache in &caches {
        let (real, links) = project_entries(cache);
        if let Some(link) = links.first() {
            log(format!(
                "{}: symlink already in place ({link:?}) — nothing to do.",
                cache.display()
            ));
            did_any = true;
            continue;
        }
        let pd = match real {
            Some(p) => p,
            None => {
                log(format!(
                    "{}: no Marauders project dir present — nothing to do.",
                    cache.display()
                ));
                continue;
            }
        };
        let name = pd
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let dest = Path::new(DISK_DIR).join(&name);
        let (rsz, rfiles) = dir_stats(&pd);
        if let Some(avail) = disk_avail_bytes(Path::new(DISK_DIR)) {
            if avail < rsz.saturating_mul(2) {
                return Err(format!(
                    "not enough disk space: {avail} B free, project is {rsz} B (want 2x headroom)"
                ));
            }
        }
        if dest.exists() {
            let (dsz, dfiles) = dir_stats(&dest);
            if dsz == rsz && dfiles == rfiles {
                log(format!(
                    "{}: disk copy already identical ({rsz} B / {rfiles} files) — swapping runtime dir for symlink.",
                    cache.display()
                ));
            } else {
                return Err(format!(
                    "{}: {} exists but differs ({dsz} B/{dfiles} files vs runtime {rsz} B/{rfiles} files) — manual review needed.",
                    cache.display(),
                    dest.display()
                ));
            }
        } else {
            log(format!(
                "{}: copying project to disk ({rsz} B, {rfiles} files)…",
                pd.display()
            ));
            copy_dir_all(&pd, &dest)
                .map_err(|e| format!("copy failed: {e} (runtime copy untouched)"))?;
            let (dsz, dfiles) = dir_stats(&dest);
            if dsz != rsz || dfiles != rfiles {
                let _ = fs::remove_dir_all(&dest);
                return Err(format!(
                    "verification failed after copy (runtime {rfiles} files/{rsz} B vs dest {dfiles}/{dsz} B) — removed incomplete copy, runtime untouched."
                ));
            }
        }
        fs::remove_dir_all(&pd).map_err(|e| format!("removing runtime copy failed: {e}"))?;
        if let Err(e) = unix_fs::symlink(&dest, &pd) {
            return Err(format!(
                "data is safe on disk at {} but symlink creation failed ({e}) — fix the path and run 'restore'.",
                dest.display()
            ));
        }
        log(format!(
            "{}: PERSISTED — {rsz} B / {rfiles} files now at {}, symlinked back.",
            cache.display(),
            dest.display()
        ));
        did_any = true;
    }
    if !did_any {
        return Err("nothing persisted (no project dir found in any runtime cache)".into());
    }
    Ok(0)
}

/// After a reboot (tmpfs wiped): re-link the on-disk project into the runtime dir.
fn restore() -> Result<i32, String> {
    if analysis_running() {
        return Err("Ghidra analysis still running — refusing to touch runtime dirs.".into());
    }
    let disk_proj = fs::read_dir(DISK_DIR)
        .map_err(|e| format!("cannot read {DISK_DIR}: {e}"))?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().starts_with(EXE_HASH_PREFIX))
                .unwrap_or(false)
                && p.symlink_metadata()
                    .map(|m| m.file_type().is_dir())
                    .unwrap_or(false)
        });
    let dest = match disk_proj {
        Some(d) => d,
        None => {
            return Err(format!(
                "no Marauders project on disk in {DISK_DIR} — nothing to restore."
            ))
        }
    };
    let caches = runtime_cache_dirs();
    let cache = match caches.len() {
        0 => {
            return Err(
                "no runtime engines dir exists (yet) — Craft Anything recreates it on the next deep run; re-run restore after that."
                    .into(),
            )
        }
        1 => caches[0].clone(),
        n => {
            let mut msg = format!("{n} runtime cache dirs found — ambiguous:\n");
            for c in &caches {
                msg.push_str(&format!("  {}\n", c.display()));
            }
            return Err(msg);
        }
    };
    let name = dest.file_name().unwrap().to_string_lossy().to_string();
    let link_path = cache.join(&name);
    if link_path.symlink_metadata().is_ok() {
        return Err(format!(
            "runtime path {link_path:?} already exists — not touching it (inspect manually)."
        ));
    }
    unix_fs::symlink(&dest, &link_path).map_err(|e| format!("symlink failed: {e}"))?;
    log(format!(
        "RESTORED: {} -> {}",
        link_path.display(),
        dest.display()
    ));
    Ok(0)
}

/// Poll until the analysis process is gone (confirmed twice, 60 s apart),
/// then persist automatically.
fn watch() -> Result<i32, String> {
    log("watch: waiting for Ghidra analysis to finish, then will persist automatically.");
    let mut idle_checks = 0;
    let mut ticks = 0u32;
    loop {
        if analysis_running() {
            idle_checks = 0;
            ticks += 1;
            if ticks % 20 == 0 {
                log("watch: still running…");
            }
        } else {
            idle_checks += 1;
            if idle_checks >= 2 {
                log("watch: analysis process gone (confirmed twice) — persisting now.");
                return persist();
            }
        }
        sleep(Duration::from_secs(30));
    }
}

fn status() -> Result<i32, String> {
    println!("== ghidra-cache-persist :: status ==");
    println!("exe hash prefix:  {EXE_HASH_PREFIX}");
    println!("runtime root:     {RUNTIME_ROOT}");
    println!("disk dir:         {DISK_DIR}");
    println!("analysis running: {}", analysis_running());
    for c in runtime_cache_dirs() {
        println!("runtime cache:    {}", c.display());
        let (real, links) = project_entries(&c);
        match (real, links.len()) {
            (Some(r), _) => {
                let (b, f) = dir_stats(&r);
                println!(
                    "  project dir:    {} ({f} files, {b} B) — ON TMPFS (volatile!)",
                    r.display()
                );
            }
            (None, 0) => println!("  project dir:    none"),
            (None, n) => println!("  symlink present: {n} (persisted to disk)"),
        }
    }
    if let Ok(entries) = fs::read_dir(DISK_DIR) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(EXE_HASH_PREFIX) {
                let (b, f) = dir_stats(&e.path());
                println!("disk project:    {} ({f} files, {b} B)", e.path().display());
            } else if name == "watch.log" {
                println!("watch log:       {}", e.path().display());
            }
        }
    }
    Ok(0)
}

fn main() {
    let _ = fs::create_dir_all(DISK_DIR);
    let arg = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "status".to_string());
    let result = match arg.as_str() {
        "persist" => persist(),
        "restore" => restore(),
        "watch" => watch(),
        "status" => status(),
        other => Err(format!(
            "unknown subcommand '{other}' (use: status | persist | restore | watch)"
        )),
    };
    match result {
        Ok(c) => std::process::exit(c),
        Err(e) => {
            log(format!("ERROR: {e}"));
            std::process::exit(1);
        }
    }
}