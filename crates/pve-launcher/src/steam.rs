//! Finding the game through Steam's own library files. Read only.

use std::fs;
use std::path::{Path, PathBuf};

pub const EXE_REL: &str = "RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe";

pub struct SteamGame {
    pub dir: PathBuf,
    pub library: PathBuf,
    pub build_id: String,
}

/// The value of the first `"key"  "value"` line in one of Steam's text files.
fn value(line: &str, key: &str) -> Option<String> {
    let rest = line.trim().strip_prefix('"')?.strip_prefix(key)?.strip_prefix('"')?;
    let rest = rest.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].replace("\\\\", "\\"))
}

pub fn library_folders(vdf: &str) -> Vec<PathBuf> {
    vdf.lines().filter_map(|l| value(l, "path")).map(PathBuf::from).collect()
}

/// `(installdir, buildid)` from an `appmanifest_<id>.acf`.
pub fn parse_manifest(acf: &str) -> Option<(String, String)> {
    let get = |key| acf.lines().find_map(|l| value(l, key));
    Some((get("installdir")?, get("buildid")?))
}

pub fn find_game(steam_roots: &[PathBuf], app_id: &str) -> Option<SteamGame> {
    for root in steam_roots {
        let mut libraries = vec![root.clone()];
        if let Ok(vdf) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            libraries.extend(library_folders(&vdf));
        }
        for library in libraries {
            if let Some(game) = in_library(&library, app_id) {
                return Some(game);
            }
        }
    }
    None
}

fn in_library(library: &Path, app_id: &str) -> Option<SteamGame> {
    let acf = fs::read_to_string(library.join(format!("steamapps/appmanifest_{app_id}.acf"))).ok()?;
    let (installdir, build_id) = parse_manifest(&acf)?;
    let dir = library.join("steamapps/common").join(installdir);
    dir.join(EXE_REL).is_file().then(|| SteamGame { dir, library: library.to_path_buf(), build_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Steam root whose library list names a second library holding the game's manifest.
    fn steam(name: &str, with_exe: bool) -> (PathBuf, PathBuf) {
        let root = crate::testdir(name);
        let lib = crate::testdir("library");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}", lib.display()),
        )
        .unwrap();
        let game = lib.join("steamapps/common/PHtest");
        fs::create_dir_all(Path::new(&game).join(EXE_REL).parent().unwrap()).unwrap();
        if with_exe {
            fs::write(game.join(EXE_REL), "exe").unwrap();
        }
        fs::write(
            lib.join("steamapps/appmanifest_1789480.acf"),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"PHtest\"\n\t\"buildid\"\t\t\"15398774\"\n}",
        )
        .unwrap();
        (root, lib)
    }

    #[test]
    fn manifest_gives_installdir_and_build() {
        let acf = "\"AppState\"\n{\n\t\"installdir\"\t\t\"PHtest\"\n\t\"buildid\"\t\t\"15398774\"\n}";
        assert_eq!(parse_manifest(acf), Some(("PHtest".into(), "15398774".into())));
    }

    #[test]
    fn finds_the_game_in_a_second_library() {
        let (root, lib) = steam("second", true);
        let found = find_game(&[root], "1789480").unwrap();
        assert_eq!(found.dir, lib.join("steamapps/common/PHtest"));
        assert_eq!(found.library, lib);
        assert_eq!(found.build_id, "15398774");
    }

    #[test]
    fn manifest_without_the_exe_is_not_a_game() {
        let (root, _) = steam("noexe", false);
        assert!(find_game(&[root], "1789480").is_none());
    }
}
