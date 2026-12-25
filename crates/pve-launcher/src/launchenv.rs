//! The environment the game is started with.

/// Without this, Proton loads its own Steam client over the emulator's and the game stops at
/// "create pipe failed".
pub(crate) const STEAM_FIX: &str = "PROTON_DISABLE_LSTEAMCLIENT";

/// Variables the launcher itself works out for each start; a user's value would break the start.
pub const OWN: [&str; 6] = ["PROTONPATH", "WINEPREFIX", "STEAM_COMPAT_DATA_PATH", "GAMEID", "SteamAppId", "SteamGameId"];

/// Whether the user may not set `name` in their own variables.
pub fn protected(name: &str) -> bool {
    name == STEAM_FIX || OWN.contains(&name)
}

/// config/linux_env.txt: one NAME=value a line; blank lines and # comments are passed over.
pub fn parse_env_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// config/linux_toggles.txt: the switches on the Linux page, one word a line.
pub fn toggled(text: &str, name: &str) -> bool {
    text.lines().any(|l| l.trim() == name)
}

/// The variables the switches stand for (GameMode is a wrapper program instead).
pub fn toggle_env(text: &str) -> Vec<(String, String)> {
    [("mangohud", "MANGOHUD"), ("wayland", "PROTON_ENABLE_WAYLAND")]
        .into_iter()
        .filter(|(word, _)| toggled(text, word))
        .map(|(_, var)| (var.to_string(), "1".to_string()))
        .collect()
}

/// The user's variables, plus what the game needs to start, which they cannot override.
pub fn game_env(user: &[(String, String)], emulator: bool) -> Vec<(String, String)> {
    let mut env = user.to_vec();
    env.retain(|(k, _)| !OWN.contains(&k.as_str()));
    if emulator {
        env.retain(|(k, _)| k != STEAM_FIX);
        env.push((STEAM_FIX.to_string(), "1".to_string()));
    }
    env
}

/// A Linux path as Wine sees it, on its Z: drive.
pub fn wine_path(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    format!("Z:{}", s.trim_end_matches('/'))
}

/// The user's WINEDLLOVERRIDES with UE4SS's loader taken from the game folder.
pub fn dll_overrides(current: &str) -> String {
    let mut parts: Vec<&str> =
        current.split(';').filter(|p| !p.is_empty() && !p.to_lowercase().starts_with("dwmapi=")).collect();
    parts.push("dwmapi=n,b");
    parts.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emulator_forces_the_fix_over_the_users_value() {
        let env = game_env(
            &[("PROTON_DISABLE_LSTEAMCLIENT".into(), "0".into()), ("WINEDEBUG".into(), "-all".into())],
            true,
        );
        let v: Vec<_> = env.iter().filter(|(k, _)| k == "PROTON_DISABLE_LSTEAMCLIENT").collect();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, "1");
        assert!(env.contains(&("WINEDEBUG".into(), "-all".into())));
    }

    #[test]
    fn the_launchers_own_variables_and_the_switches() {
        let user = parse_env_lines("# c\n\nPROTONPATH=/x\n A = b=c \nnonsense\n");
        assert_eq!(game_env(&user, false), [("A".to_string(), "b=c".to_string())]);
        assert_eq!(toggle_env("wayland\ngamemode\n"), [("PROTON_ENABLE_WAYLAND".to_string(), "1".to_string())]);
        assert!(toggled("gamemode\n", "gamemode") && !toggled("", "mangohud"));
    }

    #[test]
    fn without_the_emulator_the_users_values_are_left_alone() {
        let user = [("A".to_string(), "1".to_string())];
        assert_eq!(game_env(&user, false), user.to_vec());
    }
}
