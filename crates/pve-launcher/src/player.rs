//! The Steam ID this install plays under, made once and kept in config/player_id.txt.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::time::SystemTime;
use std::{fs, io};

/// Steam's IDs for ordinary accounts are this plus a 32-bit account number (never zero).
const ACCOUNT_BASE: u64 = 76561197960265728;

pub fn player_id(root: &Path) -> io::Result<u64> {
    let path = root.join("config/player_id.txt");
    let valid = |id: &u64| *id > ACCOUNT_BASE && *id <= ACCOUNT_BASE + u32::MAX as u64;
    match fs::read_to_string(&path) {
        Ok(text) => {
            if let Some(id) = text.trim().parse().ok().filter(valid) {
                return Ok(id);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    // RandomState is seeded from the operating system, so two installs get different numbers
    let random = RandomState::new().hash_one(SystemTime::now());
    let id = ACCOUNT_BASE + 1 + random % u64::from(u32::MAX);
    fs::create_dir_all(root.join("config"))?;
    fs::write(&path, format!("{id}\n"))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u64 = 76561197960265728;

    #[test]
    fn id_is_valid_and_stays_the_same() {
        let root = crate::testdir("id");
        let a = player_id(&root).unwrap();
        assert!(a > BASE && a <= BASE + u32::MAX as u64);
        assert_eq!(player_id(&root).unwrap(), a);
    }

    #[test]
    fn two_installs_differ() {
        let (a, b) = (crate::testdir("one"), crate::testdir("two"));
        assert_ne!(player_id(&a).unwrap(), player_id(&b).unwrap());
    }

    #[test]
    fn rubbish_in_the_file_is_replaced() {
        let root = crate::testdir("rubbish");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config/player_id.txt"), "abc\n").unwrap();
        let a = player_id(&root).unwrap();
        assert!(a > BASE && a <= BASE + u32::MAX as u64);
        assert_eq!(std::fs::read_to_string(root.join("config/player_id.txt")).unwrap(), format!("{a}\n"));
    }
}
