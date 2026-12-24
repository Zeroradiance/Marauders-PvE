// Is there a newer public test build? — Rust port of the check half of launcher/update.py.
// The request to GitHub carries nothing about the player: a fixed User-Agent, no cookies or
// tokens. Offline or rate-limited just means no badge. (Installing a release in place is the
// next lane; this is the check the old launcher's badge did.)

use std::path::Path;

use serde_json::Value;

pub struct Release {
    pub tag: String,
    pub page: String,
    pub zip_url: String,
    pub size: u64,
}

const LATEST_URL: &str = "https://api.github.com/repos/HaywireHayley/Marauders-PvE/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/HaywireHayley/Marauders-PvE/releases/latest";
const UA: &str = "MaraudersOffline-launcher";

/// public-test-20261116.3 -> (20261116, 3); a build with no suffix is .1. None if it isn't ours.
pub fn build_key(tag: &str) -> Option<(i64, i64)> {
    let t = tag.trim();
    let t = t.strip_prefix("public-test-").unwrap_or(t);
    let (date, num) = match t.split_once('.') {
        Some((d, n)) => (d, n.parse::<i64>().ok()?),
        None => (t, 1),
    };
    if date.len() != 8 || !date.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((date.parse().ok()?, num))
}

pub fn installed(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join("version.txt"))
        .ok()
        .map(|t| t.lines().next().unwrap_or("").trim().to_string())
        .filter(|t| !t.is_empty())
}

/// The release zip alone: MaraudersOffline-<build>.zip, not the -deps- parts.
fn is_release_zip(name: &str) -> bool {
    name.starts_with("MaraudersOffline-")
        && name.ends_with(".zip")
        && !name.contains("-deps-")
}

fn is_dep_zip(name: &str) -> bool {
    name.starts_with("MaraudersOffline-") && name.contains("-deps-") && name.ends_with(".zip")
}

pub struct DepAsset {
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

pub struct Latest {
    pub rel: Release,
    pub deps: Vec<(String, DepAsset)>,
}

fn sha_of(asset: &Value) -> Option<String> {
    let d = asset["digest"].as_str().unwrap_or("");
    d.strip_prefix("sha256:").map(|s| s.to_lowercase())
}

/// The newest release, or None for anything that goes wrong (offline, rate-limited, no zip).
pub fn latest() -> Option<Latest> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(6))
        .build();
    let body = agent
        .get(LATEST_URL)
        .set("User-Agent", UA)
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()?
        .into_string()
        .ok()?;
    let rel: Value = serde_json::from_str(&body).ok()?;
    let assets = rel["assets"].as_array()?;
    let zip = assets
        .iter()
        .find(|a| is_release_zip(a["name"].as_str().unwrap_or("")))?;
    let mut deps = Vec::new();
    for a in assets {
        let name = a["name"].as_str().unwrap_or("");
        if is_dep_zip(name) {
            let part = name
                .trim_start_matches("MaraudersOffline-")
                .trim_end_matches(".zip")
                .rsplit_once("-deps-")
                .map(|(_, p)| p.to_string())?;
            deps.push((
                part,
                DepAsset {
                    url: a["browser_download_url"].as_str().unwrap_or("").to_string(),
                    size: a["size"].as_u64().unwrap_or(0),
                    sha256: sha_of(a),
                },
            ));
        }
    }
    Some(Latest {
        rel: Release {
            tag: rel["tag_name"].as_str().unwrap_or("").to_string(),
            page: rel["html_url"]
                .as_str()
                .unwrap_or(RELEASES_PAGE)
                .to_string(),
            zip_url: zip["browser_download_url"].as_str().unwrap_or("").to_string(),
            size: zip["size"].as_u64().unwrap_or(0),
        },
        deps,
    })
}

/// True when the release is a later build than the one installed.
pub fn newer(rel: &Release, current: &str) -> bool {
    match (build_key(current), build_key(&rel.tag)) {
        (Some(have), Some(got)) => got > have,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_keys_order() {
        assert_eq!(build_key("public-test-20261116.3"), Some((20261116, 3)));
        assert_eq!(build_key("20261116"), Some((20261116, 1)));
        assert_eq!(build_key("rust-backend"), None);
        let old = Release {
            tag: "public-test-20261116.2".into(),
            page: String::new(),
            zip_url: String::new(),
            size: 0,
        };
        assert!(newer(&old, "public-test-20261116.1"));
        assert!(!newer(&old, "public-test-20261116.2"));
        assert!(!newer(&old, "dev-checkout"));
    }

    // Opt-in live check (network): cargo test -p pve-gui -- --ignored
    #[test]
    #[ignore]
    fn live_latest_answers() {
        let l = latest();
        println!("latest tag: {:?}", l.as_ref().map(|x| x.rel.tag.clone()));
        assert!(l.is_some(), "GitHub should answer from this PC");
    }

    #[test]
    fn asset_classifiers() {
        assert!(is_release_zip("MaraudersOffline-public-test-20261116.3.zip"));
        assert!(!is_release_zip("MaraudersOffline-public-test-20261116.3-deps-female-2of6.zip"));
        assert!(is_dep_zip("MaraudersOffline-public-test-20261116.3-deps-female-2of6.zip"));
    }
}