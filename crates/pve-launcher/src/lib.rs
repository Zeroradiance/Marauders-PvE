pub mod account;
pub mod gamecopy;
pub mod launchenv;
pub mod player;
pub mod pvemod;
pub mod prefixreg;
pub mod second;
pub mod steam;

/// A fresh empty folder under the system temp dir.
#[cfg(test)]
pub(crate) fn testdir(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "pve-launcher-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
