//! Player pictures. The overlay's profile card puts up a loading ring and only takes it down when the download of
//! `avatar_uri` ends; an empty URI never ends it (UE4.26 `DownloadImage("")` fires neither pin, seen in game
//! 2026-12-25). So every player gets a picture from us: yours is the one Steam has cached, anyone else (and you,
//! without one) gets a plain head-and-shoulders shape.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The port we listen on, set once at start.
pub static PORT: OnceLock<u16> = OnceLock::new();

pub fn uri_for(player_id: &str) -> String {
    uri(*PORT.get_or_init(|| 7352), player_id)
}

pub const PATH: &str = "/avatar/";
const NOBODY: &[u8] = include_bytes!("no_avatar.png");

/// What goes in `avatar_uri`. The game's Blueprint splits it at every `"` and downloads the fourth piece
/// (`PgosOverlay_QuickViewFrame_WBP`, `ParseIntoArray` then `Array_Get` 3), so the URL sits in a JSON object.
pub fn uri(port: u16, player_id: &str) -> String {
    format!(r#"{{"url":"http://127.0.0.1:{port}{PATH}{player_id}.png"}}"#)
}

/// Where Steam keeps its cache of pictures on this PC.
pub fn steam_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    vec![home.join(".local/share/Steam"), home.join(".steam/steam"), PathBuf::from("C:/Program Files (x86)/Steam")]
}

/// The picture for a request of `path`. `steam_id` is yours; it names a file, so only digits are taken.
pub fn image(path: &str, you: &str, steam_id: &str, steam: &[PathBuf]) -> Vec<u8> {
    let asked = path.strip_prefix(PATH).and_then(|p| p.strip_suffix(".png"));
    let digits = !steam_id.is_empty() && steam_id.bytes().all(|b| b.is_ascii_digit());
    let yours = (asked == Some(you) && digits)
        .then(|| steam.iter().find_map(|d| std::fs::read(d.join(format!("config/avatarcache/{steam_id}.png"))).ok()))
        .flatten();
    yours.unwrap_or_else(|| NOBODY.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the Blueprint does with `avatar_uri`.
    fn as_the_game_reads_it(uri: &str) -> &str {
        uri.split('"').nth(3).unwrap_or("")
    }

    #[test]
    fn the_game_finds_the_url_in_the_uri() {
        assert_eq!(as_the_game_reads_it(&uri(7352, "1000001")), "http://127.0.0.1:7352/avatar/1000001.png");
        assert!(serde_json::from_str::<serde_json::Value>(&uri(7352, "1")).is_ok());
    }

    #[test]
    fn yours_is_steams_and_others_are_plain() {
        let dir = std::env::temp_dir().join(format!("pve-avatar-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("config/avatarcache")).unwrap();
        std::fs::write(dir.join("config/avatarcache/765.png"), b"mine").unwrap();
        let steam = [PathBuf::from("/nowhere"), dir.clone()];
        assert_eq!(image("/avatar/1000001.png", "1000001", "765", &steam), b"mine");
        assert_eq!(image("/avatar/3000002.png", "1000001", "765", &steam), NOBODY);
        assert_eq!(image("/avatar/1000001.png", "1000001", "999", &steam), NOBODY);
        assert_eq!(image("/avatar/1000001.png", "1000001", "../765", &steam), NOBODY);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(NOBODY.starts_with(b"\x89PNG"));
    }
}
