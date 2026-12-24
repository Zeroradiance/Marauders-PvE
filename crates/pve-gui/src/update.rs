// Is there a newer public test build, and installing it in place — Rust port of launcher/update.py.
// The request to GitHub carries nothing about the player: a fixed User-Agent, no cookies or
// tokens. Offline or rate-limited just means no badge. Install keeps player data (KEEP below),
// verifies every download against GitHub's SHA-256, and backs up replaced files so a half-finished
// update is rolled back.

use std::path::Path;

use serde_json::Value;

pub struct Release {
    pub tag: String,
    pub page: String,
    pub zip_url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

const LATEST_URL: &str = "https://api.github.com/repos/HaywireHayley/Marauders-PvE/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/HaywireHayley/Marauders-PvE/releases/latest";
const UA: &str = "MaraudersOffline-launcher";

/// public-test-20261116.3 -> (20261116, 3); a build with no suffix is .1. None if it isn't ours.
pub fn build_key(tag: &str) -> Option<(i64, i64)> {
    let t = tag.trim();
    let t = t.strip_prefix("public-test-").unwrap_or(t);
    let (date, num) = match t.split_once('.') {
        Some((d, n)) => (d, n.parse::<i64>().ok()?),
        None => (t, 1),
    };
    if date.len() != 8 || !date.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((date.parse().ok()?, num))
}

pub fn installed(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join("version.txt"))
        .ok()
        .map(|t| t.lines().next().unwrap_or("").trim().to_string())
        .filter(|t| !t.is_empty())
}

/// The release zip alone: MaraudersOffline-<build>.zip, not the -deps- parts.
fn is_release_zip(name: &str) -> bool {
    name.starts_with("MaraudersOffline-")
        && name.ends_with(".zip")
        && !name.contains("-deps-")
}

fn is_dep_zip(name: &str) -> bool {
    name.starts_with("MaraudersOffline-") && name.contains("-deps-") && name.ends_with(".zip")
}

pub struct DepAsset {
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

pub struct Latest {
    pub rel: Release,
    pub deps: Vec<(String, DepAsset)>,
}

fn sha_of(asset: &Value) -> Option<String> {
    let d = asset["digest"].as_str().unwrap_or("");
    d.strip_prefix("sha256:").map(|s| s.to_lowercase())
}

/// The newest release, or None for anything that goes wrong (offline, rate-limited, no zip).
pub fn latest() -> Option<Latest> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(6))
        .build();
    let body = agent
        .get(LATEST_URL)
        .set("User-Agent", UA)
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()?
        .into_string()
        .ok()?;
    let rel: Value = serde_json::from_str(&body).ok()?;
    let assets = rel["assets"].as_array()?;
    let zip = assets
        .iter()
        .find(|a| is_release_zip(a["name"].as_str().unwrap_or("")))?;
    let mut deps = Vec::new();
    for a in assets {
        let name = a["name"].as_str().unwrap_or("");
        if is_dep_zip(name) {
            let part = name
                .trim_start_matches("MaraudersOffline-")
                .trim_end_matches(".zip")
                .rsplit_once("-deps-")
                .map(|(_, p)| p.to_string())?;
            deps.push((
                part,
                DepAsset {
                    url: a["browser_download_url"].as_str().unwrap_or("").to_string(),
                    size: a["size"].as_u64().unwrap_or(0),
                    sha256: sha_of(a),
                },
            ));
        }
    }
    Some(Latest {
        rel: Release {
            tag: rel["tag_name"].as_str().unwrap_or("").to_string(),
            page: rel["html_url"]
                .as_str()
                .unwrap_or(RELEASES_PAGE)
                .to_string(),
            zip_url: zip["browser_download_url"].as_str().unwrap_or("").to_string(),
            size: zip["size"].as_u64().unwrap_or(0),
            sha256: sha_of(zip),
        },
        deps,
    })
}

/// True when the release is a later build than the one installed.
pub fn newer(rel: &Release, current: &str) -> bool {
    match (build_key(current), build_key(&rel.tag)) {
        (Some(have), Some(got)) => got > have,
        _ => false,
    }
}

// ---- install half: verified downloads, in-place install with backup + rollback ----

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// Every release zip puts the game under this folder; nothing outside it is trusted.
const ZIP_TOP: &str = "MaraudersOffline/";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// One release asset to dest, verified against GitHub's SHA-256. Damaged downloads are deleted.
pub fn fetch(url: &str, sha256: Option<&str>, dest: &Path) -> std::io::Result<PathBuf> {
    let want = sha256.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "GitHub gave no checksum")
    })?;
    let name = url.rsplit('/').next().unwrap_or("asset").to_string();
    let out = dest.join(name);
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(60))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", UA)
        .call()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(&out)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        h.update(&buf[..n]);
    }
    if hex(&h.finalize()) != want {
        let _ = fs::remove_file(&out);
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the download is damaged (checksum mismatch)",
        ));
    }
    Ok(out)
}

/// The deps manifest shipped inside a release zip: which extra part files belong to which part.
pub fn zip_deps(zip: &Path) -> std::io::Result<Value> {
    let f = fs::File::open(zip)?;
    let mut z = zip::ZipArchive::new(f)?;
    let mut s = String::new();
    match z.by_name(&format!("{ZIP_TOP}deps.json")) {
        Ok(mut f) => {
            f.read_to_string(&mut s)?;
        }
        Err(_) => return Ok(Value::Object(serde_json::Map::new())),
    }
    Ok(serde_json::from_str(&s).unwrap_or(Value::Object(
        serde_json::Map::new(),
    )))
}

/// Parts whose files on disk are missing or differ from the manifest — download and reinstall those.
pub fn stale_deps(manifest: &Value, root: &Path) -> Vec<String> {
    let empty = serde_json::Map::new();
    let parts = manifest
        .get("parts")
        .and_then(|p| p.as_object())
        .unwrap_or(&empty);
    let mut names: Vec<&String> = parts.keys().collect();
    names.sort();
    let mut stale = Vec::new();
    for name in names {
        let files = parts[name].as_object().unwrap_or(&empty);
        let bad = files.iter().any(|(rel, want)| {
            let Some(w) = want.as_str() else { return true };
            match sha256_file(&root.join(rel)) {
                Ok(got) => got != w,
                Err(_) => true,
            }
        });
        if bad {
            stale.push((*name).clone());
        }
    }
    stale
}

/// Player data the installer must never touch (port of update.py's KEEP list).
pub fn keep(rel: &str) -> bool {
    if rel.starts_with("bridge/") || rel.starts_with("cover/") {
        return true;
    }
    if rel.starts_with("config/") {
        return rel != "config/mods.txt" && rel != "config/UE4SS-settings.ini";
    }
    if rel.starts_with("backend/saves/") {
        return true;
    }
    if let Some(tail) = rel.strip_prefix("backend/state") {
        return tail.ends_with(".json") && !tail.contains('/');
    }
    false
}

/// Release zip + every stale part zip, all verified. Returns the paths to install.
pub fn download_update(l: &Latest, dest: &Path, root: &Path) -> std::io::Result<Vec<PathBuf>> {
    fs::create_dir_all(dest)?;
    let zips = fetch(&l.rel.zip_url, l.rel.sha256.as_deref(), dest)?;
    let manifest = zip_deps(&zips)?;
    let stale = stale_deps(&manifest, root);
    let mut out = vec![zips];
    for part in &stale {
        let asset = l
            .deps
            .iter()
            .find(|(p, _)| p == part)
            .map(|(_, a)| a)
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("release {} has no {part} part", l.rel.tag),
                )
            })?;
        out.push(fetch(&asset.url, asset.sha256.as_deref(), dest)?);
    }
    Ok(out)
}

/// Install the zips in place: replace code files, keep player data, back up what is replaced and
/// roll back if anything fails halfway. Returns the new build string.
pub fn install(zips: &[PathBuf], root: &Path) -> std::io::Result<Option<String>> {
    let mut archives = Vec::new();
    let mut entries: Vec<(usize, String)> = Vec::new();
    let mut new_version = String::new();
    for (i, p) in zips.iter().enumerate() {
        let f = fs::File::open(p)?;
        let mut z = zip::ZipArchive::new(f)?;
        let names: Vec<String> = z
            .file_names()
            .filter_map(|n| n.ok())
            .filter(|n| !n.ends_with('/'))
            .map(|n| n.into_owned())
            .collect();
        if names.is_empty() || !names.iter().all(|n| n.starts_with(ZIP_TOP)) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "not a Marauders Offline release zip",
            ));
        }
        if i == 0 {
            let mut v = String::new();
            match z.by_name(&format!("{ZIP_TOP}version.txt")) {
                Ok(mut f) => {
                    f.read_to_string(&mut v)?;
                }
                Err(_) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "release zip has no version.txt",
                    ))
                }
            }
            new_version = v.lines().next().unwrap_or("").trim().to_string();
            if new_version.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "release zip has an empty version.txt",
                ));
            }
        }
        for n in names {
            let rel = &n[ZIP_TOP.len()..];
            if rel.contains(':') || rel.split('/').any(|p| p == "..") {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("unsafe path in zip: {n}"),
                ));
            }
            entries.push((i, n));
        }
        archives.push(z);
    }

    let backup = std::env::temp_dir().join(format!(
        "pve-update-backup-{}-{}",
        std::process::id(),
        nanos()
    ));
    fs::create_dir_all(&backup)?;
    let mut replaced: Vec<String> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    let mut failure: Option<std::io::Error> = None;
    for (i, n) in &entries {
        let rel = &n[ZIP_TOP.len()..];
        let target = root.join(rel);
        let exists = target.is_file();
        if exists && keep(rel) {
            continue;
        }
        if exists && !replaced.iter().any(|r| r == rel) {
            let saved = backup.join(rel);
            let r = (|| -> std::io::Result<()> {
                if let Some(parent) = saved.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&target, &saved)?;
                Ok(())
            })();
            if r.is_err() {
                failure = r.err();
                break;
            }
            replaced.push(rel.to_string());
        } else if !exists {
            added.push(rel.to_string());
        }
        let r = (|| -> std::io::Result<()> {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut src = archives[*i].by_name(n)?;
            let mut dst = fs::File::create(&target)?;
            std::io::copy(&mut src, &mut dst)?;
            Ok(())
        })();
        if r.is_err() {
            failure = r.err();
            break;
        }
    }
    if failure.is_some() {
        for rel in &replaced {
            let _ = fs::copy(backup.join(rel), root.join(rel));
        }
        for rel in &added {
            let _ = fs::remove_file(root.join(rel));
        }
        let _ = fs::remove_dir_all(&backup);
        return Err(failure.unwrap());
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(Some(new_version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_keys_order() {
        assert_eq!(build_key("public-test-20261116.3"), Some((20261116, 3)));
        assert_eq!(build_key("20261116"), Some((20261116, 1)));
        assert_eq!(build_key("rust-backend"), None);
        let old = Release {
            tag: "public-test-20261116.2".into(),
            page: String::new(),
            zip_url: String::new(),
            size: 0,
            sha256: None,
        };
        assert!(newer(&old, "public-test-20261116.1"));
        assert!(!newer(&old, "public-test-20261116.2"));
        assert!(!newer(&old, "dev-checkout"));
    }

    // Opt-in live check (network): cargo test -p pve-gui -- --ignored
    #[test]
    #[ignore]
    fn live_latest_answers() {
        let l = latest();
        println!("latest tag: {:?}", l.as_ref().map(|x| x.rel.tag.clone()));
        assert!(l.is_some(), "GitHub should answer from this PC");
    }

    #[test]
    fn asset_classifiers() {
        assert!(is_release_zip("MaraudersOffline-public-test-20261116.3.zip"));
        assert!(!is_release_zip("MaraudersOffline-public-test-20261116.3-deps-female-2of6.zip"));
        assert!(is_dep_zip("MaraudersOffline-public-test-20261116.3-deps-female-2of6.zip"));
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let f = fs::File::create(path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        for (name, data) in files {
            w.start_file((*name).to_string(), zip::write::FileOptions::<()>::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn keep_protects_player_data() {
        assert!(keep("config/whatever.txt"));
        assert!(!keep("config/mods.txt"));
        assert!(!keep("config/UE4SS-settings.ini"));
        assert!(keep("backend/saves/slot1/state.json"));
        assert!(keep("backend/state.json"));
        assert!(!keep("backend/state/deep.json"));
        assert!(keep("bridge/some.dll"));
        assert!(keep("cover/pic.png"));
        assert!(!keep("version.txt"));
        assert!(!keep("Mods/MaraudersPvE.pak"));
    }

    #[test]
    fn install_replaces_code_but_keeps_player_data() {
        let dir = std::env::temp_dir().join(format!("pve-install-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("root");
        fs::create_dir_all(root.join("config")).unwrap();
        fs::create_dir_all(root.join("backend")).unwrap();
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("version.txt"), "public-test-20260101.1").unwrap();
        fs::write(root.join("config/mods.txt"), "old-shipped").unwrap();
        fs::write(root.join("backend/state.json"), "live").unwrap();
        fs::write(root.join("mods/x.txt"), "old").unwrap();
        let zip = dir.join("rel.zip");
        make_zip(
            &zip,
            &[
                ("MaraudersOffline/version.txt", b"public-test-20261224.9\n"),
                ("MaraudersOffline/mods/x.txt", b"new"),
                ("MaraudersOffline/config/mods.txt", b"zip-loses"),
                ("MaraudersOffline/backend/state.json", b"zip-loses"),
            ],
        );
        let v = install(&[zip], &root).unwrap();
        assert_eq!(v.as_deref(), Some("public-test-20261224.9"));
        assert_eq!(
            fs::read_to_string(root.join("version.txt")).unwrap().trim(),
            "public-test-20261224.9"
        );
        assert_eq!(fs::read_to_string(root.join("mods/x.txt")).unwrap(), "new");
        assert_eq!(
            fs::read_to_string(root.join("config/mods.txt")).unwrap(),
            "zip-loses"
        );
        assert_eq!(
            fs::read_to_string(root.join("backend/state.json")).unwrap(),
            "live"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_rejects_zip_without_top_folder() {
        let dir = std::env::temp_dir().join(format!("pve-install-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zip = dir.join("bad.zip");
        make_zip(&zip, &[("version.txt", b"x")]);
        assert!(install(&[zip], &dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_deps_detects_missing_and_differing_files() {
        let dir = std::env::temp_dir().join(format!("pve-stale-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.txt"), "one").unwrap();
        let manifest = serde_json::json!({
            "parts": { "p1": { "a.txt": sha256_file(&dir.join("a.txt")).unwrap() } }
        });
        assert!(stale_deps(&manifest, &dir).is_empty());
        fs::write(dir.join("a.txt"), "two").unwrap();
        assert_eq!(stale_deps(&manifest, &dir), vec!["p1".to_string()]);
        fs::remove_file(dir.join("a.txt")).unwrap();
        assert_eq!(stale_deps(&manifest, &dir), vec!["p1".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }
}