//! The environment the game is started with.

/// Without this, Proton loads its own Steam client over the emulator's and the game stops at
/// "create pipe failed".
const STEAM_FIX: &str = "PROTON_DISABLE_LSTEAMCLIENT";

/// The user's variables, plus what the game needs to start, which they cannot override.
pub fn game_env(user: &[(String, String)], emulator: bool) -> Vec<(String, String)> {
    let mut env = user.to_vec();
    if emulator {
        env.retain(|(k, _)| k != STEAM_FIX);
        env.push((STEAM_FIX.to_string(), "1".to_string()));
    }
    env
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
    fn without_the_emulator_the_users_values_are_left_alone() {
        let user = [("A".to_string(), "1".to_string())];
        assert_eq!(game_env(&user, false), user.to_vec());
    }
}
