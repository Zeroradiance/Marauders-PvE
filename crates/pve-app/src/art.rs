// Pictures read at run time: what Steam has saved on this PC (none of it is shipped with us), the player's own
// in config/artwork/, and the deck plans in assets/minimap/. Our own artwork is built into ui/art/.

use std::path::{Path, PathBuf};

use pve_launcher::steam::library_folders;

const APP_ID: &str = "1789480";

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
}

/// Every picture found, in an order that stays the same between calls.
pub fn pictures(root: &Path, steam: &[PathBuf]) -> Vec<Picture> {
    let mut out: Vec<Picture> = Vec::new();
    for path in entries(&root.join("config/artwork")) {
        if image_type(&path).is_some() {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            out.push(Picture { name, path });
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
            if let Some(path) = files.iter().find(|p| p.file_name().is_some_and(|n| n == file)) {
                out.push(Picture { name: name.into(), path: path.clone() });
            }
        }
        // the player's own screenshots of the game
        let mut shots: Vec<PathBuf> = entries(&root.join("userdata"))
            .iter()
            .flat_map(|user| entries(&user.join("760/remote").join(APP_ID).join("screenshots")))
            .filter(|p| p.is_file() && image_type(p).is_some())
            .collect();
        shots.reverse();
        for (n, path) in shots.into_iter().take(12).enumerate() {
            out.push(Picture { name: format!("Your screenshot {}", n + 1), path });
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
        "pic" => pictures(root, &steam_roots()).into_iter().nth(id.parse().ok()?)?.path,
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
        assert_eq!(names, ["Steam library banner", "Steam store header"]);
        assert_eq!(read(&root, "/map/MoonBase_01"), Some(("image/png", b"m".to_vec())));
        assert_eq!(read(&root, "/map/..%2F..%2Fsecret"), None);
        assert_eq!(read(&root, "/map/../minimap/MoonBase_01"), None);
        assert_eq!(read(&root, "/other/1"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
