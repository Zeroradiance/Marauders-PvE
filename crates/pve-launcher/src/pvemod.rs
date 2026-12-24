//! The Rust mod's files in the game folder's Mods (built by scripts/build-mod.sh, never committed).
use std::fs;
use std::path::Path;

/// Tell the copied mod where the project is. Returns what to tell the player when it cannot run.
pub fn finish_pve_mod(mods: &Path, project: &str) -> Option<String> {
    let dlls = mods.join("PvEMod/dlls");
    if !["main.dll", "pve_mod.dll"].iter().all(|f| dlls.join(f).is_file()) {
        return Some("PvE mod not built: run scripts/build-mod.sh".to_string());
    }
    fs::write(dlls.join("pveproject.txt"), format!("{project}\n"))
        .err()
        .map(|e| format!("can't write the PvE mod's project file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir;

    #[test]
    fn mod_files_get_project_path() {
        let mods = testdir("pvemod-built");
        let dlls = mods.join("PvEMod/dlls");
        std::fs::create_dir_all(&dlls).unwrap();
        std::fs::write(dlls.join("main.dll"), "x").unwrap();
        std::fs::write(dlls.join("pve_mod.dll"), "x").unwrap();
        assert_eq!(finish_pve_mod(&mods, "Z:/p/Marauders-PvE/"), None);
        assert_eq!(std::fs::read_to_string(dlls.join("pveproject.txt")).unwrap(), "Z:/p/Marauders-PvE/\n");
    }

    #[test]
    fn missing_mod_dll_is_reported() {
        let mods = testdir("pvemod-unbuilt");
        let said = "PvE mod not built: run scripts/build-mod.sh";
        assert_eq!(finish_pve_mod(&mods, "Z:/p/").as_deref(), Some(said));
        std::fs::create_dir_all(mods.join("PvEMod/dlls")).unwrap();
        std::fs::write(mods.join("PvEMod/dlls/main.dll"), "x").unwrap();
        assert_eq!(finish_pve_mod(&mods, "Z:/p/").as_deref(), Some(said));
    }
}
