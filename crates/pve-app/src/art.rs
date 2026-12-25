// The pictures: what Steam has saved on this PC, whatever was in assets/art/ when the program was built, the
// game's store screenshots (fetched once from Steam and kept in config/artwork/), the player's own, and the
// deck plans in assets/minimap/. With none of those the window is plain.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pve_launcher::steam::library_folders;
use serde_json::Value;

const APP_ID: &str = "1789480";
/// (file name, contents) of the pictures in assets/art/, listed by build.rs.
const BUILT_IN: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/art.rs"));
const STORE: &str = "https://store.steampowered.com/api/appdetails?appids=1789480&filters=screenshots";
const STORE_PREFIX: &str = "store-";
/// The largest of the store's screenshots is about half a megabyte.
const PICTURE_LIMIT: u64 = 4 * 1024 * 1024;
const PICTURES: usize = 20;

/// On unless config/store_art.txt says off.
pub fn store_art(root: &Path) -> bool {
    std::fs::read_to_string(root.join("config/store_art.txt")).map(|t| t.trim() != "off").unwrap_or(true)
}

/// The full-size screenshot addresses in the store's answer, on Steam's own picture hosts only.
fn store_urls(body: &Value) -> Vec<String> {
    body[APP_ID]["data"]["screenshots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|shot| shot["path_full"].as_str())
        .filter(|url| {
            url.strip_prefix("https://")
                .and_then(|rest| rest.split_once('/'))
                .is_some_and(|(host, _)| host.ends_with(".steamstatic.com") && !host.contains(['@', ':']))
        })
        .take(PICTURES)
        .map(str::to_string)
        .collect()
}

fn download(agent: &ureq::Agent, url: &str, limit: u64) -> Option<Vec<u8>> {
    let reply = agent.get(url).set("User-Agent", "marauders-launcher").call().ok()?;
    if reply.status() != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    reply.into_reader().take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Fetches the store screenshots, once. Offline, or anything unexpected, leaves things as they were.
pub fn fetch_store(root: &Path) {
    let dir = root.join("config/artwork");
    let have = entries(&dir).iter().any(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(STORE_PREFIX)));
    if have || !store_art(root) {
        return;
    }
    // no redirects: nothing is read from a host that was not checked
    let agent = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(30)).build();
    let Some(body) = download(&agent, STORE, 1024 * 1024).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        return;
    };
    for (n, url) in store_urls(&body).iter().enumerate() {
        let Some(bytes) = download(&agent, url, PICTURE_LIMIT).filter(|b| b.starts_with(&[0xff, 0xd8, 0xff])) else {
            continue;
        };
        let part = dir.join(format!(".{STORE_PREFIX}part"));
        let done = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&part, bytes))
            .and_then(|_| std::fs::rename(&part, dir.join(format!("{STORE_PREFIX}{:02}.jpg", n + 1))));
        if done.is_err() {
            return;
        }
    }
}

pub fn steam_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut roots: Vec<PathBuf> = [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ]
    .iter()
    .map(|r| home.join(r))
    .filter(|p| p.is_dir())
    .collect();
    if cfg!(windows) {
        if let Some(pf) = std::env::var_os("ProgramFiles(x86)") {
            roots.push(PathBuf::from(pf).join("Steam"));
        }
    }
    let mut seen = Vec::new();
    roots.retain(|p| {
        let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        let new = !seen.contains(&real);
        seen.push(real);
        new
    });
    roots
}

/// Steam's library folders, the Steam folders themselves first.
pub fn libraries() -> Vec<PathBuf> {
    let mut libs = steam_roots();
    for root in steam_roots() {
        if let Ok(vdf) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            libs.extend(library_folders(&vdf));
        }
    }
    libs
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> =
        std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    found.sort();
    found
}

fn image_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

pub struct Picture {
    pub name: String,
    pub path: PathBuf,
    /// Set for a picture built into the program; `path` is then only its file name.
    pub built: Option<&'static [u8]>,
}

impl Picture {
    fn file(name: String, path: PathBuf) -> Self {
        Self { name, path, built: None }
    }
}

/// Every picture found, in an order that stays the same between calls: Steam's library art first, then the
/// built-in ones, the store's screenshots, and the player's own.
pub fn pictures(root: &Path, steam: &[PathBuf]) -> Vec<Picture> {
    let mut out: Vec<Picture> = Vec::new();
    let (mut store, mut own) = (Vec::new(), Vec::new());
    for path in entries(&root.join("config/artwork")) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        if image_type(&path).is_none() {
            continue;
        }
        match name.strip_prefix(STORE_PREFIX) {
            Some(n) if store_art(root) => {
                store.push(Picture::file(format!("Store screenshot {}", n.trim_start_matches('0')), path))
            }
            Some(_) => {}
            None => own.push(Picture::file(name, path)),
        }
    }
    // Steam's library art: older clients keep it flat, newer ones in a folder per file.
    for root in steam {
        let cache = root.join("appcache/librarycache").join(APP_ID);
        let mut files = entries(&cache);
        for sub in files.clone() {
            files.extend(entries(&sub));
        }
        for (file, name) in [("library_hero.jpg", "Steam library banner"), ("header.jpg", "Steam store header")] {
            if !out.iter().any(|p| p.name == name) {
                if let Some(path) = files.iter().find(|p| p.file_name().is_some_and(|n| n == file)) {
                    out.push(Picture::file(name.into(), path.clone()));
                }
            }
        }
    }
    out.extend(BUILT_IN.iter().map(|(file, bytes)| Picture {
        name: file.rsplit_once('.').map_or(*file, |f| f.0).to_string(),
        path: PathBuf::from(file),
        built: Some(*bytes),
    }));
    out.append(&mut store);
    out.append(&mut own);
    for root in steam {
        // the player's own screenshots of the game
        let mut shots: Vec<PathBuf> = entries(&root.join("userdata"))
            .iter()
            .flat_map(|user| entries(&user.join("760/remote").join(APP_ID).join("screenshots")))
            .filter(|p| p.is_file() && image_type(p).is_some())
            .collect();
        shots.reverse();
        for (n, path) in shots.into_iter().take(12).enumerate() {
            out.push(Picture::file(format!("Your screenshot {}", n + 1), path));
        }
    }
    out
}

/// `/pic/<n>` or `/map/<Name>`: nothing else on the disk can be asked for.
pub fn read(root: &Path, url_path: &str) -> Option<(&'static str, Vec<u8>)> {
    // the window may hand the slashes over encoded
    let url_path = url_path.replace("%2F", "/").replace("%2f", "/");
    let (kind, id) = url_path.trim_start_matches('/').split_once('/')?;
    let path = match kind {
        "pic" => {
            let found = pictures(root, &steam_roots()).into_iter().nth(id.parse().ok()?)?;
            if let Some(bytes) = found.built {
                return Some((image_type(&found.path)?, bytes.to_vec()));
            }
            found.path
        }
        "map" => {
            if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return None;
            }
            root.join("assets/minimap").join(format!("{id}.png"))
        }
        _ => return None,
    };
    Some((image_type(&path)?, std::fs::read(path).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_pictures_come_from_steams_own_hosts_only() {
        let shot = |u: &str| serde_json::json!({"path_full": u});
        let body = serde_json::json!({"1789480": {"data": {"screenshots": [
            shot("https://shared.akamai.steamstatic.com/a.jpg"), shot("http://shared.akamai.steamstatic.com/b.jpg"),
            shot("https://steamstatic.com.example.com/c.jpg"), shot("https://x.steamstatic.com@example.com/d.jpg"),
            shot("https://example.com/e.steamstatic.com/")]}}});
        assert_eq!(store_urls(&body), ["https://shared.akamai.steamstatic.com/a.jpg"]);
    }

    #[test]
    fn steam_art_is_found_in_both_layouts_and_nothing_else_can_be_read() {
        let dir = std::env::temp_dir().join(format!("pve-app-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = dir.join("steam/appcache/librarycache/1789480");
        std::fs::create_dir_all(cache.join("abc123")).unwrap();
        std::fs::create_dir_all(dir.join("root/assets/minimap")).unwrap();
        std::fs::write(cache.join("header.jpg"), "h").unwrap();
        std::fs::write(cache.join("abc123/library_hero.jpg"), "l").unwrap();
        std::fs::write(dir.join("root/assets/minimap/MoonBase_01.png"), "m").unwrap();
        let root = dir.join("root");
        let names: Vec<String> = pictures(&root, &[dir.join("steam")]).into_iter().map(|p| p.name).collect();
        assert_eq!(names[..2], ["Steam library banner", "Steam store header"]);
        std::fs::create_dir_all(root.join("config/artwork")).unwrap();
        std::fs::write(root.join("config/artwork/store-01.jpg"), "s").unwrap();
        std::fs::write(root.join("config/artwork/mine.png"), "o").unwrap();
        let found = |root: &Path| -> Vec<String> {
            pictures(root, &[]).into_iter().filter(|p| p.built.is_none()).map(|p| p.name).collect()
        };
        assert_eq!(found(&root), ["Store screenshot 1", "mine"]);
        std::fs::write(root.join("config/store_art.txt"), "off\n").unwrap();
        assert_eq!(found(&root), ["mine"]);
        assert_eq!(read(&root, "/map/MoonBase_01"), Some(("image/png", b"m".to_vec())));
        assert_eq!(read(&root, "/map/..%2F..%2Fsecret"), None);
        assert_eq!(read(&root, "/map/../minimap/MoonBase_01"), None);
        assert_eq!(read(&root, "/other/1"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
