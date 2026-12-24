//! The launcher's own copy of the game. The source folder is only ever read.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::steam::{SteamGame, EXE_REL};

const MANIFEST: &str = ".pve-copy.json";
const PARTIAL: &str = ".pve-copy.partial";
const TEMP_SUFFIX: &str = ".pve-tmp";

/// The only files that are linked instead of copied: large, and nothing writes to them.
const LINKED: &[&str] = &[
    "RaidGame/Content/Paks/pakchunk0-WindowsNoEditor.pak",
    "RaidGame/Content/Paks/pakchunk0-WindowsNoEditor.sig",
];

/// What offline adds to Binaries/Win64; online removes exactly these (same list as mode.ps1 / pvemode).
pub const ADDED: &[&str] = &[
    "dwmapi.dll", "UE4SS.dll", "UE4SS-settings.ini", "Mods", "UE4SS.log", "UE4SS_ObjectDump.txt",
    "CXXHeaderDump", "Mappings.usmap", "../../Content/Paks/LogicMods",
    "../../Content/Characters/MainPlayer/Meshes/BodieF",
    "../../Content/Characters/MainPlayer/Meshes/HeadF",
    "../../Content/Characters/MainPlayer/Meshes/AccessorieF",
    "../../Content/Characters/MainPlayer/Meshes/MesheF",
];

/// True for a file or folder (path from the game folder, `/` separated) that a mod or a crash left there.
pub fn is_mod_leftover(rel: &str) -> bool {
    let rel = rel.to_ascii_lowercase();
    let parts: Vec<&str> = rel.split('/').collect();
    let name = parts.last().copied().unwrap_or("");
    if parts.contains(&"steam_settings")
        || name == "imgui.ini"
        || name == "pvenet.dll" // our own network library, left beside the exe by earlier setups
        || [".dmp", ".log", ".proxy11"].iter().any(|e| name.ends_with(e))
    {
        return true;
    }
    ADDED.iter().any(|added| {
        let full = match added.strip_prefix("../../") {
            Some(rest) => format!("RaidGame/{rest}"),
            None => format!("RaidGame/Binaries/Win64/{added}"),
        }
        .to_ascii_lowercase();
        rel.strip_prefix(&full).is_some_and(|r| r.is_empty() || r.starts_with('/'))
    })
}

#[derive(Debug, Default)]
pub struct CopyReport {
    pub linked: u32,
    pub copied: u32,
    pub unchanged: u32,
    pub removed: u32,
}

#[derive(Debug)]
pub enum CopyError {
    SourceMissing(PathBuf),
    UnsafeDestination(PathBuf),
    Io { path: PathBuf, error: io::Error },
}

impl fmt::Display for CopyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CopyError::SourceMissing(p) => write!(
                f,
                "the game isn't at {}: install it in Steam, or set config/game_path.txt",
                p.display()
            ),
            CopyError::UnsafeDestination(p) => write!(
                f,
                "won't build the game copy in {}: choose an empty folder outside the Steam game \
                 (config/game_copy.txt)",
                p.display()
            ),
            CopyError::Io { path, error } => write!(
                f,
                "couldn't copy the game at {}: {error}. Check the disk space and permissions, then \
                 try again",
                path.display()
            ),
        }
    }
}

impl std::error::Error for CopyError {}

pub type Linker = dyn Fn(&Path, &Path) -> io::Result<()>;

/// A hard link, or on Unix a symlink when the two are on different drives.
pub fn system_link(src: &Path, dst: &Path) -> io::Result<()> {
    let hard = fs::hard_link(src, dst);
    #[cfg(unix)]
    let hard = hard.or_else(|_| std::os::unix::fs::symlink(src, dst));
    hard
}

#[derive(Serialize, Deserialize, Default)]
struct Manifest {
    build_id: String,
    source: PathBuf,
    exe_sha256: String,
    files: BTreeMap<String, Entry>,
}

/// The source file as it was when we last took it.
#[derive(Serialize, Deserialize)]
struct Entry {
    len: u64,
    mtime: u64,
    linked: bool,
}

fn at<T>(path: &Path, r: io::Result<T>) -> Result<T, CopyError> {
    r.map_err(|error| CopyError::Io { path: path.to_path_buf(), error })
}

/// The canonical path, also for a folder that does not exist yet.
fn resolve(p: &Path) -> io::Result<PathBuf> {
    let p = std::path::absolute(p)?;
    for base in p.ancestors() {
        if let Ok(real) = fs::canonicalize(base) {
            let rest = p.strip_prefix(base).expect("an ancestor is a prefix");
            return Ok(if rest.as_os_str().is_empty() { real } else { real.join(rest) });
        }
    }
    Ok(p)
}

fn check_destination(source: &Path, dest: &Path) -> Result<(), CopyError> {
    let unsafe_ = || CopyError::UnsafeDestination(dest.to_path_buf());
    let (s, d) = (at(source, resolve(source))?, at(dest, resolve(dest))?);
    if d.starts_with(&s) || s.starts_with(&d) || dest.components().any(|c| c.as_os_str() == "..") {
        return Err(unsafe_());
    }
    if dest.exists() {
        let ours = dest.join(MANIFEST).is_file() || dest.join(PARTIAL).is_file();
        let empty = fs::read_dir(dest).map(|mut d| d.next().is_none()).unwrap_or(false);
        if !ours && !empty {
            return Err(unsafe_());
        }
    }
    Ok(())
}

/// Every file of the game, as paths from the game folder, without mod leftovers.
fn list(source: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), CopyError> {
    let dir = source.join(rel);
    for entry in at(&dir, fs::read_dir(&dir))? {
        let entry = at(&dir, entry)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        if is_mod_leftover(&child) {
            continue;
        }
        let meta = at(&entry.path(), fs::metadata(entry.path()))?;
        if meta.is_dir() {
            list(source, &child, out)?;
        } else {
            out.push(child);
        }
    }
    Ok(())
}

fn temp_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(TEMP_SUFFIX);
    PathBuf::from(name)
}

/// Put `src` at `dst` through a temporary name, so a link already there is never written into.
/// Returns true when it was linked.
fn place(src: &Path, dst: &Path, link: Option<&Linker>) -> io::Result<bool> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = temp_of(dst);
    let _ = fs::remove_file(&tmp);
    let linked = link.is_some_and(|link| link(src, &tmp).is_ok());
    if !linked {
        let _ = fs::remove_file(&tmp);
        fs::copy(src, &tmp)?;
        // on the disk before the manifest can say we have it
        fs::OpenOptions::new().write(true).open(&tmp).or_else(|_| fs::File::open(&tmp))?.sync_all()?;
    }
    fs::rename(&tmp, dst)?;
    // renaming a hard link onto the same file does nothing and leaves the temporary behind
    let _ = fs::remove_file(&tmp);
    Ok(linked)
}

/// Files nothing ever rewrites in the copy: a different size there means the copy is damaged.
fn never_changed(rel: &str) -> bool {
    let rel = rel.to_ascii_lowercase();
    let swapped = ["steam_api64.dll", "steamclient64.dll", "pgos_client.dll"];
    LINKED.iter().any(|l| l.eq_ignore_ascii_case(&rel))
        || rel.ends_with(".exe")
        || (rel.ends_with(".dll") && !swapped.iter().any(|name| rel.ends_with(name)))
}

/// The Steam folder this copy was made from; `None` for a folder that is not a finished copy of ours.
pub fn copy_source(dest: &Path) -> Option<PathBuf> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(dest.join(MANIFEST)).ok()?).ok()?;
    Some(manifest.source)
}

fn sha256(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Bring `dest` up to date with the Steam game. A file is left alone while the *source* file is as it
/// was, so what the launcher changes in the copy stays changed.
pub fn ensure_copy(game: &SteamGame, dest: &Path, link: &Linker) -> Result<CopyReport, CopyError> {
    if !game.dir.join(EXE_REL).is_file() {
        return Err(CopyError::SourceMissing(game.dir.clone()));
    }
    let source = at(&game.dir, fs::canonicalize(&game.dir))?;
    check_destination(&source, dest)?;
    at(dest, fs::create_dir_all(dest))?;
    let partial = dest.join(PARTIAL);
    at(&partial, fs::write(&partial, ""))?;

    let manifest_path = dest.join(MANIFEST);
    let old: Manifest = fs::read(&manifest_path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut new = Manifest {
        build_id: game.build_id.clone(),
        source: source.clone(),
        exe_sha256: old.exe_sha256.clone(),
        files: BTreeMap::new(),
    };
    let mut report = CopyReport::default();
    let mut files = Vec::new();
    list(&source, "", &mut files)?;
    for rel in files {
        let (src, dst) = (source.join(&rel), dest.join(&rel));
        let meta = at(&src, fs::metadata(&src))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let same = old.files.get(&rel).filter(|e| e.len == meta.len() && e.mtime == mtime);
        let linked = match same {
            Some(e)
                if fs::metadata(&dst)
                    .is_ok_and(|d| d.is_file() && (!never_changed(&rel) || d.len() == meta.len())) =>
            {
                report.unchanged += 1;
                e.linked
            }
            _ => {
                let may_link = LINKED.contains(&rel.as_str()).then_some(link);
                let linked = at(&dst, place(&src, &dst, may_link))?;
                if linked {
                    report.linked += 1;
                } else {
                    report.copied += 1;
                }
                if rel == EXE_REL {
                    new.exe_sha256 = at(&src, sha256(&src))?;
                }
                linked
            }
        };
        new.files.insert(rel, Entry { len: meta.len(), mtime, linked });
    }
    for rel in old.files.keys() {
        if !new.files.contains_key(rel) && fs::remove_file(dest.join(rel)).is_ok() {
            report.removed += 1;
        }
    }
    let tmp = temp_of(&manifest_path);
    let json = serde_json::to_vec_pretty(&new).expect("a manifest is always valid JSON");
    at(&manifest_path, fs::write(&tmp, json))?;
    at(&manifest_path, fs::File::open(&tmp).and_then(|f| f.sync_all()))?;
    at(&manifest_path, fs::rename(&tmp, &manifest_path))?;
    at(&partial, fs::remove_file(&partial))?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAK: &str = "RaidGame/Content/Paks/pakchunk0-WindowsNoEditor.pak";
    const SIG: &str = "RaidGame/Content/Paks/pakchunk0-WindowsNoEditor.sig";
    const INI: &str = "RaidGame/Binaries/pgos_res/pgos_config.ini";
    const DLL: &str = "RaidGame/Binaries/Win64/nakama-cpp.dll";

    fn put(base: &Path, rel: &str, text: &str) {
        let p = base.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn fixture(name: &str) -> (SteamGame, PathBuf) {
        let library = crate::testdir(name);
        let dir = library.join("steamapps/common/PHtest");
        for (rel, text) in [(EXE_REL, "exe"), (PAK, "pak"), (SIG, "sig"), (INI, "original"), (DLL, "dll")] {
            put(&dir, rel, text);
        }
        let dest = library.join("marauders-pve/game");
        (SteamGame { dir, library, build_id: "15398774".into() }, dest)
    }

    #[test]
    fn links_only_the_pak_and_copies_the_rest() {
        let (game, dest) = fixture("links");
        let r = ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!((r.linked, r.copied), (2, 3));
    }

    #[test]
    fn changing_a_copied_file_leaves_steam_untouched() {
        let (game, dest) = fixture("changed");
        ensure_copy(&game, &dest, &system_link).unwrap();
        fs::write(dest.join(INI), "changed").unwrap();
        assert_eq!(fs::read_to_string(game.dir.join(INI)).unwrap(), "original");
        let r = ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!(fs::read_to_string(dest.join(INI)).unwrap(), "changed");
        assert_eq!((r.linked, r.copied, r.unchanged), (0, 0, 5));
    }

    #[test]
    fn mod_leftovers_are_not_copied() {
        let (game, dest) = fixture("leftovers");
        for rel in [
            "RaidGame/Binaries/Win64/dwmapi.dll",
            "RaidGame/Binaries/Win64/Mods/x.lua",
            "RaidGame/Binaries/Win64/steam_settings/configs.user.ini",
            "RaidGame/Binaries/Win64/crash_1.dmp",
            "RaidGame/Binaries/Win64/pgos_client.dll.proxy11",
            "RaidGame/Binaries/Win64/pvenet.dll",
            "imgui.ini",
        ] {
            put(&game.dir, rel, "mod");
        }
        let r = ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!((r.linked, r.copied), (2, 3));
        assert!(!dest.join("RaidGame/Binaries/Win64/dwmapi.dll").exists());
        assert!(!dest.join("RaidGame/Binaries/Win64/Mods").exists());
    }

    #[test]
    fn falls_back_to_copying_when_linking_fails() {
        let (game, dest) = fixture("nolink");
        let no = |_: &Path, _: &Path| Err(io::Error::other("cross-device"));
        let r = ensure_copy(&game, &dest, &no).unwrap();
        assert_eq!((r.linked, r.copied), (0, 5));
        assert_eq!(fs::read_to_string(dest.join(PAK)).unwrap(), "pak");
    }

    #[test]
    fn finishes_an_interrupted_copy() {
        let (game, dest) = fixture("interrupted");
        ensure_copy(&game, &dest, &system_link).unwrap();
        fs::remove_file(dest.join(".pve-copy.json")).unwrap();
        fs::write(dest.join(".pve-copy.partial"), "").unwrap();
        fs::remove_file(dest.join(INI)).unwrap();
        ensure_copy(&game, &dest, &system_link).unwrap();
        assert!(dest.join(INI).is_file() && dest.join(".pve-copy.json").is_file());
        assert!(!dest.join(".pve-copy.partial").exists());
    }

    #[test]
    fn a_steam_update_refreshes_the_linked_pak() {
        let (game, dest) = fixture("update");
        ensure_copy(&game, &dest, &system_link).unwrap();
        // Steam replaces files, it does not edit them in place
        fs::remove_file(game.dir.join(PAK)).unwrap();
        fs::write(game.dir.join(PAK), "new bigger pak").unwrap();
        ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!(fs::read_to_string(dest.join(PAK)).unwrap(), "new bigger pak");
    }

    #[test]
    fn a_file_steam_dropped_is_removed_from_the_copy() {
        let (game, dest) = fixture("dropped");
        ensure_copy(&game, &dest, &system_link).unwrap();
        fs::remove_file(game.dir.join(DLL)).unwrap();
        put(&dest, "RaidGame/Binaries/Win64/ours.dll", "ours");
        let r = ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!(r.removed, 1);
        assert!(!dest.join(DLL).exists());
        assert!(dest.join("RaidGame/Binaries/Win64/ours.dll").exists());
    }

    #[test]
    fn a_leftover_temporary_link_is_never_written_through() {
        let (game, dest) = fixture("tmplink");
        ensure_copy(&game, &dest, &system_link).unwrap();
        fs::remove_file(dest.join(".pve-copy.json")).unwrap();
        fs::write(dest.join(".pve-copy.partial"), "").unwrap();
        fs::hard_link(game.dir.join(INI), dest.join(format!("{INI}.pve-tmp"))).unwrap();
        ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!(fs::read_to_string(game.dir.join(INI)).unwrap(), "original");
        // relinking a pak that is already linked leaves no temporary behind
        assert!(!dest.join(format!("{PAK}.pve-tmp")).exists());
    }

    #[test]
    fn a_damaged_file_in_the_copy_is_replaced() {
        let (game, dest) = fixture("damaged");
        ensure_copy(&game, &dest, &system_link).unwrap();
        fs::write(dest.join(EXE_REL), "").unwrap();
        ensure_copy(&game, &dest, &system_link).unwrap();
        assert_eq!(fs::read_to_string(dest.join(EXE_REL)).unwrap(), "exe");
    }

    #[test]
    fn a_missing_source_is_reported() {
        let (mut game, dest) = fixture("nosource");
        game.dir = game.library.join("gone");
        assert!(matches!(ensure_copy(&game, &dest, &system_link), Err(CopyError::SourceMissing(_))));
    }

    #[test]
    fn refuses_unsafe_destinations() {
        let (game, _) = fixture("unsafe");
        let other = game.library.join("other");
        put(&other, "keep.txt", "mine");
        for bad in [game.dir.clone(), game.dir.join("inside"), game.library.clone(), other] {
            assert!(
                matches!(ensure_copy(&game, &bad, &system_link), Err(CopyError::UnsafeDestination(_))),
                "{}",
                bad.display()
            );
        }
        assert!(!game.dir.join("inside").exists());
    }
}
