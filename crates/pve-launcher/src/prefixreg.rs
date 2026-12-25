//! The launcher's Proton prefix: where its registry says Steam's client library is.

use std::path::Path;

const SECTION: &str = r"[Software\\Valve\\Steam\\ActiveProcess]";
const KEY64: &str = "\"SteamClientDll64\"=";
const KEY32: &str = "\"SteamClientDll\"=";
const OURS64: &str = r#""SteamClientDll64"="C:\\steamemu\\steamclient64.dll""#;
const OURS32: &str = r#""SteamClientDll"="C:\\steamemu\\steamclient.dll""#;

const STOCK64: &str = r#""SteamClientDll64"="C:\\Program Files (x86)\\Steam\\steamclient64.dll""#;
const STOCK32: &str = r#""SteamClientDll"="C:\\Program Files (x86)\\Steam\\steamclient.dll""#;

/// The whole lines that were there before, `None` where there was no value.
#[derive(Debug, Default, PartialEq)]
pub struct Previous {
    pub dll64: Option<String>,
    pub dll32: Option<String>,
}

/// The lines of the ActiveProcess section: (the header's index, one past its last value line).
fn section(lines: &[String]) -> Option<(usize, usize)> {
    let header = lines.iter().position(|l| l.starts_with(SECTION))?;
    let end = lines[header + 1..]
        .iter()
        .position(|l| l.is_empty() || l.starts_with('['))
        .map_or(lines.len(), |i| header + 1 + i);
    Some((header, end))
}

/// Set one value in the section, returning the line it replaced.
fn set(lines: &mut Vec<String>, key: &str, ours: &str) -> Option<String> {
    let (header, end) = section(lines).expect("the section was made above");
    match (header + 1..end).find(|&i| lines[i].starts_with(key)) {
        Some(i) => Some(std::mem::replace(&mut lines[i], ours.to_string())),
        None => {
            lines.insert(end, ours.to_string());
            None
        }
    }
}

fn join(lines: Vec<String>) -> String {
    lines.join("\n") + "\n"
}

/// The registry text with Steam's client libraries pointed at the emulator in C:\steamemu.
pub fn point_steam_client(reg: &str) -> (String, Previous) {
    let mut lines: Vec<String> = reg.lines().map(str::to_string).collect();
    if section(&lines).is_none() {
        lines.push(String::new());
        lines.push(SECTION.to_string());
    }
    let dll64 = set(&mut lines, KEY64, OURS64);
    let dll32 = set(&mut lines, KEY32, OURS32);
    (join(lines), Previous { dll64, dll32 })
}

pub fn restore_steam_client(reg: &str, previous: &Previous) -> String {
    let mut lines: Vec<String> = reg.lines().map(str::to_string).collect();
    for (key, ours, was) in [(KEY64, OURS64, &previous.dll64), (KEY32, OURS32, &previous.dll32)] {
        let Some((header, end)) = section(&lines) else { break };
        let Some(i) = (header + 1..end).find(|&i| lines[i].starts_with(key)) else { continue };
        match was {
            Some(line) => lines[i] = line.clone(),
            // only take away what we put there
            None if lines[i] == ours => {
                lines.remove(i);
            }
            None => {}
        }
    }
    join(lines)
}

/// The registry text with any pointer at the emulator put back to Proton's own Steam client. Other values stay.
pub fn unpoint_steam_client(reg: &str) -> String {
    reg.replace(OURS64, STOCK64).replace(OURS32, STOCK32)
}

pub fn needs_init(prefix: &Path) -> bool {
    !prefix.join("pfx/user.reg").is_file()
}

/// Whether this Proton's Wine will update the prefix before running anything in it. The update
/// writes Proton's own Steam client values (wine.inf), so it has to happen before ours go in.
pub fn needs_update(prefix: &Path, proton: &Path) -> bool {
    // Wine's own test: the stamp holds the mtime of the wine.inf the prefix was last updated from
    let Ok(inf) = std::fs::metadata(proton.join("files/share/wine/wine.inf")) else { return false };
    let Ok(mtime) = inf.modified() else { return false };
    let Ok(mtime) = mtime.duration_since(std::time::UNIX_EPOCH) else { return false };
    let stamp = std::fs::read_to_string(prefix.join("pfx/.update-timestamp")).unwrap_or_default();
    let stamp = stamp.trim();
    stamp != "disable" && stamp != mtime.as_secs().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: &str = "WINE REGISTRY Version 2\n\n[Software\\\\Valve\\\\Steam\\\\ActiveProcess] 1766000000\n#time=1dc0000000\n\"SteamClientDll\"=\"C:\\\\Program Files (x86)\\\\Steam\\\\steamclient.dll\"\n\"SteamClientDll64\"=\"C:\\\\Program Files (x86)\\\\Steam\\\\steamclient64.dll\"\n\n[Software\\\\Wine] 1766000000\n\"A\"=\"b\"\n";
    const SECTION_ONLY: &str = "WINE REGISTRY Version 2\n\n[Software\\\\Valve\\\\Steam\\\\ActiveProcess] 1766000000\n#time=1dc0000000\n\"pid\"=dword:00000000\n\n[Software\\\\Wine] 1766000000\n\"A\"=\"b\"\n";
    const NO_SECTION: &str = "WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1766000000\n\"A\"=\"b\"\n";

    #[test]
    fn sets_both_values_in_every_shape_of_registry() {
        for reg in [BOTH, SECTION_ONLY, NO_SECTION] {
            let (out, _) = point_steam_client(reg);
            assert_eq!(out.matches(OURS64).count(), 1, "{out}");
            assert_eq!(out.matches(OURS32).count(), 1, "{out}");
            // both inside the ActiveProcess section, not wherever
            let section = out.split("ActiveProcess]").nth(1).unwrap();
            let section = section.split("\n[").next().unwrap();
            assert!(section.contains(OURS64) && section.contains(OURS32), "{out}");
        }
    }

    #[test]
    fn restore_gives_back_the_original_values() {
        for reg in [BOTH, SECTION_ONLY] {
            let (out, prev) = point_steam_client(reg);
            assert_eq!(restore_steam_client(&out, &prev).trim_end(), reg.trim_end());
        }
    }

    #[test]
    fn a_prefix_without_a_registry_needs_setting_up() {
        let prefix = crate::testdir("prefix");
        assert!(needs_init(&prefix));
        std::fs::create_dir_all(prefix.join("pfx")).unwrap();
        std::fs::write(prefix.join("pfx/user.reg"), BOTH).unwrap();
        assert!(!needs_init(&prefix));
    }

    #[test]
    fn a_prefix_made_by_another_wine_needs_updating() {
        let dir = crate::testdir("prefix-update");
        let (prefix, proton) = (dir.join("prefix"), dir.join("proton"));
        std::fs::create_dir_all(prefix.join("pfx")).unwrap();
        std::fs::create_dir_all(proton.join("files/share/wine")).unwrap();
        let stamp = prefix.join("pfx/.update-timestamp");
        // a Proton without wine.inf: nothing to compare with
        std::fs::write(&stamp, "5").unwrap();
        assert!(!needs_update(&prefix, &proton));

        let inf = proton.join("files/share/wine/wine.inf");
        std::fs::write(&inf, "").unwrap();
        let mtime = std::fs::metadata(&inf).unwrap().modified().unwrap();
        let mtime = mtime.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!(needs_update(&prefix, &proton), "another wine's stamp");
        std::fs::write(&stamp, mtime.to_string()).unwrap();
        assert!(!needs_update(&prefix, &proton), "this wine's stamp");
        std::fs::write(&stamp, "disable\n").unwrap();
        assert!(!needs_update(&prefix, &proton), "updates switched off");
        std::fs::remove_file(&stamp).unwrap();
        assert!(needs_update(&prefix, &proton), "never stamped");
    }
}
