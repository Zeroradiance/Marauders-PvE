// Report a problem (issue #96) — Rust port of launcher/report.py: one zip with what a bug
// report needs, on the Desktop. Holds the mod's logs, the game's UE4SS.log tail, the newest
// crash report from the last three days, version.txt, and a save's files if one is given.
// Before zipping, text loses what identifies the player: the home path, the user name, Steam
// IDs and the account's own names.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::saves::R;

const TAIL: u64 = 4 * 1024 * 1024;
const CRASH_DAYS: f64 = 3.0 * 86_400.0;

fn tail(path: &Path) -> R<String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let size = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let start = size.saturating_sub(TAIL);
    f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    f.read_to_end(&mut data).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&data).into_owned();
    Ok(if size > TAIL {
        format!("[... earlier lines cut ...]\n{text}")
    } else {
        text
    })
}

// The account's own names from the live save (what the game shows for you).
fn names(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(state) = std::fs::read_to_string(root.join("backend/state.json")) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<Value>(&state) else {
        return out;
    };
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, val) in m {
                    if (k == "display_name" || k == "username") && val.is_string() {
                        out.push(val.as_str().unwrap_or("").to_string());
                    }
                    walk(val, out);
                }
            }
            Value::Array(a) => {
                for x in a {
                    walk(x, out);
                }
            }
            _ => {}
        }
    }
    walk(&v, &mut out);
    out.retain(|n| n.len() >= 3 && !n.eq_ignore_ascii_case("marauder") && !n.eq_ignore_ascii_case("offline"));
    out.sort();
    out.dedup();
    out
}

fn scrub(text: &str, names: &[String]) -> String {
    let mut text = text.to_string();
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() {
        text = text.replace(&home, "%USERPROFILE%");
    }
    let user = std::env::var("USERNAME")
        .ok()
        .filter(|u| u.len() >= 3)
        .or_else(|| home.rsplit('/').next().map(|s| s.to_string()).filter(|s| s.len() >= 3));
    if let Some(user) = user {
        // word-boundary-ish, case-insensitive, like the Python original's lookarounds
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let lower = user.to_lowercase();
        let mut i = 0;
        while i < text.len() {
            if text[i..].len() >= lower.len()
                && text[i..i + lower.len()].eq_ignore_ascii_case(&lower)
                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
                && (i + lower.len() >= bytes.len() || !bytes[i + lower.len()].is_ascii_alphanumeric())
            {
                out.push_str("<user>");
                i += lower.len();
            } else {
                out.push(text[i..].chars().next().unwrap());
                i += text[i..].chars().next().unwrap().len_utf8();
            }
        }
        text = out;
    }
    // Steam IDs: 7656119 followed by exactly ten digits.
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with("7656119")
            && i + 17 <= text.len()
            && text[i + 7..i + 17].chars().all(|c| c.is_ascii_digit())
            && (i + 17 >= text.len() || !text.as_bytes()[i + 17].is_ascii_digit())
        {
            out.push_str("<steamid>");
            i += 17;
        } else {
            out.push(text[i..].chars().next().unwrap());
            i += text[i..].chars().next().unwrap().len_utf8();
        }
    }
    text = out;
    for n in names {
        text = text.replace(n, "<player>");
    }
    text
}

// The newest crash folder from the last three days (Windows layout, like the old launcher).
fn newest_crash() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var("LOCALAPPDATA").ok()?)
        .join("RaidGame/Saved/Crashes");
    let rd = std::fs::read_dir(&base).ok()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let mut best: Option<(PathBuf, f64)> = None;
    for e in rd.filter_map(|e| e.ok()) {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let m = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(|t| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0))
            .unwrap_or(0.0);
        if now - m < CRASH_DAYS && best.as_ref().map(|(_, bm)| m > *bm).unwrap_or(true) {
            best = Some((p, m));
        }
    }
    best.map(|(p, _)| p)
}

/// Builds the report zip. Returns (path, included file list).
pub fn build(
    root: &Path,
    game_folder: Option<&Path>,
    save_dir: Option<&Path>,
    crash: bool,
    out_dir: Option<&Path>,
) -> R<(PathBuf, Vec<String>)> {
    let names = names(root);
    let stamp = crate::saves::stamp_public();
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_string()));
    let mut out = out_dir.map(|p| p.to_path_buf()).unwrap_or_else(|| home.join("Desktop"));
    if !out.is_dir() {
        out = home;
    }
    let path = out.join(format!("MaraudersOffline-report-{stamp}.zip"));
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut w = zip::ZipWriter::new(file);
    let mut included: Vec<String> = Vec::new();

    let mut texts: Vec<(String, PathBuf)> = Vec::new();
    for (name, rel) in [
        ("last_game.log", "backend/last_game.log"),
        ("server.log", "backend/server.log"),
        ("standin_err.log", "backend/standin_err.log"),
        ("coverage.json", "backend/coverage.json"),
        ("launcher_errors.log", "backend/launcher_errors.log"),
        ("linux_launch.log", "backend/linux_launch.log"),
        ("version.txt", "version.txt"),
    ] {
        texts.push((name.to_string(), root.join(rel)));
    }
    if let Some(g) = game_folder {
        texts.push(("UE4SS.log".to_string(), g.join("RaidGame/Binaries/Win64/UE4SS.log")));
    }
    if let Some(sd) = save_dir {
        for extra in ["state.json", "meta.json", "before-last-raid.json", "state.damaged.json", "state.json.bak", "state.json.tmp"] {
            texts.push((format!("save/{extra}"), sd.join(extra)));
        }
        // every file's size and time, even ones not included
        let mut listing = String::new();
        if let Ok(rd) = std::fs::read_dir(sd) {
            let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file()).collect();
            files.sort();
            for p in files {
                let m = std::fs::metadata(&p)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|t| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0))
                    .unwrap_or(0.0);
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                listing.push_str(&format!(
                    "{}  {} bytes  {}\n",
                    p.file_name().unwrap_or_default().to_string_lossy(),
                    size,
                    crate::saves::day_string(m)
                ));
            }
        }
        let data = listing.into_bytes();
        w.start_file("save/files.txt", zip::write::FileOptions::<()>::default())
            .map_err(|e| e.to_string())?;
        w.write_all(&data).map_err(|e| e.to_string())?;
        included.push("save file list".to_string());
    }

    for (name, src) in &texts {
        if src.is_file() {
            let body = match tail(src) {
                Ok(t) => scrub(&t, &names),
                Err(_) => continue,
            };
            w.start_file(name, zip::write::FileOptions::<()>::default())
                .map_err(|e| e.to_string())?;
            w.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
            included.push(name.to_string());
        }
    }

    if crash {
        if let Some(cdir) = newest_crash() {
            let ctx = cdir.join("CrashContext.runtime-xml");
            if ctx.is_file() {
                if let Ok(t) = tail(&ctx) {
                    w.start_file("crash/CrashContext.runtime-xml", zip::write::FileOptions::<()>::default())
                        .map_err(|e| e.to_string())?;
                    w.write_all(scrub(&t, &names).as_bytes()).map_err(|e| e.to_string())?;
                    included.push("crash report".to_string());
                }
            }
            let dmp = cdir.join("UE4Minidump.dmp");
            if dmp.is_file() {
                let data = std::fs::read(&dmp).map_err(|e| e.to_string())?;
                w.start_file("crash/UE4Minidump.dmp", zip::write::FileOptions::<()>::default())
                    .map_err(|e| e.to_string())?;
                w.write_all(&data).map_err(|e| e.to_string())?;
                included.push("crash dump".to_string());
            }
        }
    }

    let info = serde_json::json!({
        "made": stamp,
        "platform": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        "tool": "pve-gui (Rust)",
        "files": included,
    });
    w.start_file("about.json", zip::write::FileOptions::<()>::default())
        .map_err(|e| e.to_string())?;
    w.write_all(serde_json::to_string_pretty(&info).unwrap_or_default().as_bytes())
        .map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok((path, included))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_removes_identifiers() {
        let home = std::env::var("HOME").unwrap_or_default();
        let text = format!("path {home}/SteamUser 76561198012345678 and Marauder123 here");
        let out = scrub(&text, &["Marauder123".to_string()]);
        assert!(!out.contains(&home), "home path must go");
        assert!(out.contains("%USERPROFILE%"));
        assert!(!out.contains("76561198012345678"));
        assert!(out.contains("<steamid>"));
        assert!(!out.contains("Marauder123"));
        assert!(out.contains("<player>"));
    }

    #[test]
    fn build_zip_exists() {
        let root = std::env::temp_dir().join(format!("pve-gui-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("backend")).unwrap();
        std::fs::write(root.join("backend/last_game.log"), "hello log\n").unwrap();
        std::fs::write(root.join("version.txt"), "public-test-20261224.1\n").unwrap();
        let out = root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let (path, included) = build(&root, None, None, false, Some(&out)).unwrap();
        assert!(path.exists());
        assert!(included.contains(&"last_game.log".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }
}