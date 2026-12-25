//! Downloading and checking Proton builds, as Faugus Launcher does (MIT), into Steam's compatibilitytools.d so
//! the builds are shared. Nothing is put where Steam would see it until the archive has matched the checksum its
//! release publishes and every entry has stayed inside its own folder.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};

const UA: &str = "marauders-launcher";
/// Staging folders: never listed as builds, since they hold no `proton` file of their own.
const STAGING: &str = ".marauders-download-";

pub struct Source {
    pub id: &'static str,
    pub label: &'static str,
    pub from: &'static str,
    api: &'static str,
    endings: &'static [&'static str],
}

pub const SOURCES: [Source; 4] = [
    Source {
        id: "ge",
        label: "GE-Proton",
        from: "github.com/GloriousEggroll/proton-ge-custom",
        api: "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases?per_page=8",
        endings: &[".tar.gz", ".tar.xz"],
    },
    Source {
        id: "cachyos",
        label: "Proton-CachyOS",
        from: "github.com/CachyOS/proton-cachyos",
        api: "https://api.github.com/repos/CachyOS/proton-cachyos/releases?per_page=20",
        endings: &["-x86_64.tar.xz"],
    },
    Source {
        id: "dw",
        label: "DW-Proton",
        from: "dawn.wine/dawn-winery/dwproton",
        api: "https://dawn.wine/api/v1/repos/dawn-winery/dwproton/releases?limit=8",
        endings: &["-x86_64.tar.xz"],
    },
    Source {
        id: "wineland",
        label: "Proton-Wineland (nanomatters)",
        from: "github.com/nanomatters/proton-cachyos",
        api: "https://api.github.com/repos/nanomatters/proton-cachyos/releases?per_page=8",
        endings: &["-x86_64.tar.xz"],
    },
];

#[derive(Clone, Debug, PartialEq)]
pub enum Sum {
    Sha256(String),
    /// A .sha512sum file beside the archive.
    Sha512At(String),
}

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub size: u64,
    pub url: String,
    pub sum: Sum,
    pub date: String,
}

fn ours(url: &str) -> bool {
    url.starts_with("https://github.com/") || url.starts_with("https://dawn.wine/")
}

/// The releases in an API answer that have an x86_64 archive and a published checksum.
pub fn parse(source: &Source, body: &Value) -> Vec<Release> {
    let flag = |v: &Value, k: &str| v[k].as_bool().unwrap_or(false);
    body.as_array()
        .into_iter()
        .flatten()
        .filter(|r| !flag(r, "draft") && !flag(r, "prerelease"))
        .filter_map(|r| {
            let assets = r["assets"].as_array()?;
            let name = |a: &Value| a["name"].as_str().unwrap_or("").to_string();
            let asset = assets.iter().find(|a| {
                let n = name(a);
                source.endings.iter().any(|e| n.ends_with(e)) && !n.contains("aarch64") && !n.contains("arm64")
            })?;
            let file = name(asset);
            let url = asset["browser_download_url"].as_str().filter(|u| ours(u))?;
            let sum = match asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")) {
                Some(hex) => Sum::Sha256(hex.to_lowercase()),
                None => {
                    let want = format!("{}.sha512sum", stem(&file));
                    let beside = assets.iter().find(|a| name(a) == want)?;
                    Sum::Sha512At(beside["browser_download_url"].as_str().filter(|u| ours(u))?.to_string())
                }
            };
            Some(Release {
                tag: r["tag_name"].as_str()?.to_string(),
                size: asset["size"].as_u64().unwrap_or(0),
                url: url.to_string(),
                date: r["published_at"].as_str().unwrap_or("").chars().take(10).collect(),
                name: file,
                sum,
            })
        })
        .collect()
}

fn get(url: &str) -> Result<ureq::Response, String> {
    // no limit on the whole request: a build is hundreds of megabytes
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();
    agent.get(url).set("User-Agent", UA).call().map_err(|e| match e {
        ureq::Error::Status(403 | 429, _) => "The site is limiting requests just now. Try again later.".to_string(),
        ureq::Error::Status(code, _) => format!("The site answered {code}."),
        e => format!("Couldn't reach the site: {e}"),
    })
}

pub fn releases(source: &Source) -> Result<Vec<Release>, String> {
    let body = get(source.api)?.into_string().map_err(|e| e.to_string())?;
    let body: Value = serde_json::from_str(&body).map_err(|_| "The site's answer was not a release list.")?;
    Ok(parse(source, &body))
}

fn stem(file: &str) -> &str {
    [".tar.gz", ".tar.xz"].iter().find_map(|e| file.strip_suffix(e)).unwrap_or(file)
}

/// Whether a build folder (by its name and `version` file) is this release.
pub fn is_installed(release: &Release, dir_name: &str, version: &str) -> bool {
    let version = version.split_whitespace().nth(1).unwrap_or("");
    dir_name == stem(&release.name)
        || dir_name == release.tag
        || version == release.tag
        || version.starts_with(&format!("{}-", release.tag))
}

/// Removes its folder however the install ends.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub const CANCELLED: &str = "Cancelled.";

fn stop_if(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads `release` and unpacks it into `tools` (a compatibilitytools.d). Answers the new folder.
pub fn install(
    release: &Release,
    tools: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(&str, u64),
) -> Result<PathBuf, String> {
    let io = |what: &str, e: std::io::Error| format!("Couldn't {what}: {e}");
    let scratch = Scratch(tools.join(format!("{STAGING}{}-{}", std::process::id(), stem(&release.name))));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let out = scratch.0.join("out");
    std::fs::create_dir_all(&out).map_err(|e| io("make the download folder", e))?;

    let want = match &release.sum {
        Sum::Sha256(hex) => hex.clone(),
        Sum::Sha512At(url) => {
            let body = get(url)?.into_string().map_err(|e| e.to_string())?;
            body.lines()
                .filter_map(|l| l.split_once(char::is_whitespace))
                .find(|(_, file)| file.trim().trim_start_matches('*') == release.name)
                .map(|(sum, _)| sum.to_lowercase())
                .ok_or("The release's checksum file does not name this archive.")?
        }
    };

    let archive = scratch.0.join("archive");
    let mut from = get(&release.url)?.into_reader();
    let mut to = std::fs::File::create(&archive).map_err(|e| io("write the download", e))?;
    let (mut h256, mut h512) = (Sha256::new(), Sha512::new());
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0;
    loop {
        stop_if(cancel)?;
        let n = from.read(&mut buf).map_err(|e| io("finish the download", e))?;
        if n == 0 {
            break;
        }
        to.write_all(&buf[..n]).map_err(|e| io("write the download", e))?;
        match release.sum {
            Sum::Sha256(_) => h256.update(&buf[..n]),
            Sum::Sha512At(_) => h512.update(&buf[..n]),
        }
        done += n as u64;
        progress("Downloading", done);
    }
    drop(to);

    progress("Checking", done);
    let got = match release.sum {
        Sum::Sha256(_) => hex(&h256.finalize()),
        Sum::Sha512At(_) => hex(&h512.finalize()),
    };
    if got != want {
        return Err("The download does not match the release's checksum, so it was thrown away.".into());
    }

    // names first: nothing is unpacked from an archive that names a place outside its own folder
    let listed = Command::new("tar")
        .args(["--list", "--quoting-style=escape", "--file"])
        .arg(&archive)
        .output()
        .map_err(|e| io("run tar", e))?;
    if !listed.status.success() {
        return Err("The download is not an archive tar can read.".into());
    }
    let names = String::from_utf8_lossy(&listed.stdout);
    if names.lines().any(|n| n.starts_with('/') || n.split('/').any(|part| part == "..")) {
        return Err("The archive names files outside its own folder, so it was thrown away.".into());
    }

    stop_if(cancel)?;
    progress("Unpacking", done);
    // GNU tar holds back links that point elsewhere until the end, so nothing is written through one
    let mut tar = Command::new("tar")
        .args(["--extract", "--no-same-owner", "--file"])
        .arg(&archive)
        .arg("--directory")
        .arg(&out)
        .spawn()
        .map_err(|e| io("run tar", e))?;
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = tar.kill();
            let _ = tar.wait();
            return Err(CANCELLED.into());
        }
        if let Some(status) = tar.try_wait().map_err(|e| io("unpack", e))? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if !status.success() {
        return Err("Unpacking failed (is there room on the disk?). Nothing was installed.".into());
    }

    let top: Vec<PathBuf> =
        std::fs::read_dir(&out).map_err(|e| io("read what was unpacked", e))?.flatten().map(|e| e.path()).collect();
    let real = |p: &Path| std::fs::symlink_metadata(p).ok();
    let [build] = top.as_slice() else {
        return Err("The archive is not one Proton folder. Nothing was installed.".into());
    };
    let name = build.file_name().and_then(|n| n.to_str()).filter(|n| !n.starts_with('.'));
    let is_build = real(build).is_some_and(|m| m.is_dir()) && real(&build.join("proton")).is_some_and(|m| m.is_file());
    let Some(name) = name.filter(|_| is_build) else {
        return Err("The archive is not a Proton build. Nothing was installed.".into());
    };
    check_links(build, 0)?;
    let dest = tools.join(name);
    if real(&dest).is_some() {
        return Err(format!("There is already a build called {name}."));
    }
    stop_if(cancel)?;
    std::fs::rename(build, &dest).map_err(|e| io("move the build into place", e))?;
    Ok(dest)
}

/// Every link in the build points inside it, or at the system's own read-only files (Wineland links
/// /etc/drirc). `depth` is how far below the build folder `dir` is.
fn check_links(dir: &Path, depth: usize) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("Couldn't check what was unpacked: {e}"))?.flatten() {
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            check_links(&path, depth + 1)?;
        } else if kind.is_symlink() {
            let target = std::fs::read_link(&path).map_err(|e| e.to_string())?;
            let fine = if target.is_absolute() {
                (target.starts_with("/etc") || target.starts_with("/usr"))
                    && !target.components().any(|c| c == Component::ParentDir)
            } else {
                let mut level = depth as isize;
                target.components().all(|c| {
                    match c {
                        Component::ParentDir => level -= 1,
                        Component::Normal(_) => level += 1,
                        _ => {}
                    }
                    level >= 0
                })
            };
            if !fine {
                return Err("The archive links to files outside its own folder, so it was thrown away.".into());
            }
        }
    }
    Ok(())
}

/// Folders left by a download that was cut off with the launcher.
pub fn sweep(tools: &Path) {
    for entry in std::fs::read_dir(tools).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let pid = name.strip_prefix(STAGING).and_then(|r| r.split('-').next()).and_then(|p| p.parse::<u32>().ok());
        if pid.is_some_and(|p| p != std::process::id() && !Path::new(&format!("/proc/{p}")).exists()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::TcpListener;
    use std::sync::Arc;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pve-proton-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A tiny web server that answers every request with `body`.
    fn serve(body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/fake.tar.gz", listener.local_addr().unwrap());
        let body = Arc::new(body);
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let _ = s.read(&mut [0; 4096]);
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        url
    }

    /// An archive of a folder prepared by `fill`, with extra options for tar.
    fn archive(work: &Path, options: &[&str], fill: impl Fn(&Path)) -> Vec<u8> {
        let build = work.join("src/Fake-Proton");
        let _ = std::fs::remove_dir_all(work.join("src"));
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(build.join("proton"), "#!/bin/sh\n").unwrap();
        fill(&build);
        let file = work.join("fake.tar.gz");
        let ok = Command::new("tar")
            .arg("-czf")
            .arg(&file)
            .args(options)
            .arg("-C")
            .arg(work.join("src"))
            .arg("Fake-Proton")
            .status()
            .unwrap();
        assert!(ok.success());
        std::fs::read(file).unwrap()
    }

    fn release(bytes: &[u8]) -> Release {
        Release {
            tag: "Fake-Proton".into(),
            name: "fake.tar.gz".into(),
            size: bytes.len() as u64,
            url: serve(bytes.to_vec()),
            sum: Sum::Sha256(hex(&Sha256::digest(bytes))),
            date: String::new(),
        }
    }

    fn left_in(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()
    }

    #[test]
    fn a_checked_build_is_installed_and_nothing_else_is_left() {
        use std::os::unix::fs::symlink;
        let work = temp("good");
        let tools = work.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        let bytes = archive(&work, &[], |b| {
            std::fs::create_dir_all(b.join("files/lib")).unwrap();
            symlink("../../proton", b.join("files/lib/inside")).unwrap();
            symlink("/etc/drirc", b.join("files/drirc")).unwrap();
        });
        let dest = install(&release(&bytes), &tools, &AtomicBool::new(false), &|_, _| {}).unwrap();
        assert!(dest.join("proton").is_file());
        assert_eq!(left_in(&tools), ["Fake-Proton"]);
        let again = install(&release(&bytes), &tools, &AtomicBool::new(false), &|_, _| {}).unwrap_err();
        assert!(again.contains("already"), "{again}");
    }

    #[test]
    fn a_bad_checksum_a_cancel_or_a_broken_archive_installs_nothing() {
        let work = temp("bad");
        let tools = work.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        let bytes = archive(&work, &[], |_| {});
        let mut wrong = release(&bytes);
        wrong.sum = Sum::Sha256("0".repeat(64));
        let why = install(&wrong, &tools, &AtomicBool::new(false), &|_, _| {}).unwrap_err();
        assert!(why.contains("checksum"), "{why}");
        let cancel = AtomicBool::new(false);
        let why = install(&release(&bytes), &tools, &cancel, &|_, _| cancel.store(true, Ordering::Relaxed)).unwrap_err();
        assert_eq!(why, CANCELLED);
        assert!(install(&release(&bytes[..bytes.len() / 2]), &tools, &AtomicBool::new(false), &|_, _| {}).is_err());
        assert!(left_in(&tools).is_empty(), "{:?}", left_in(&tools));
    }

    #[test]
    fn entries_that_leave_the_folder_are_refused() {
        use std::os::unix::fs::symlink;
        let work = temp("escape");
        let tools = work.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        let cases = [
            archive(&work, &["-P", "--transform=s,^Fake-Proton/proton$,../escaped,"], |_| {}),
            archive(&work, &["-P", &format!("--transform=s,^Fake-Proton/proton$,{}/escaped,", work.display())], |_| {}),
            archive(&work, &[], |b| symlink("../../escaped", b.join("out")).unwrap()),
            archive(&work, &[], |b| symlink(&work, b.join("out")).unwrap()),
        ];
        for (i, bytes) in cases.iter().enumerate() {
            let got = install(&release(bytes), &tools, &AtomicBool::new(false), &|_, _| {});
            assert!(got.is_err(), "case {i} was installed");
            assert!(left_in(&tools).is_empty(), "case {i} left {:?}", left_in(&tools));
        }
        assert!(!work.join("escaped").exists());
    }

    #[test]
    fn only_builds_with_a_published_checksum_from_the_named_sites_are_listed() {
        let asset = |name: &str, url: &str, digest: Value| {
            json!({"name": name, "size": 5, "digest": digest, "browser_download_url": url})
        };
        let gh = "https://github.com/x/y/releases/download/t/";
        let body = json!([
            {"tag_name": "nightly", "prerelease": true, "assets": [asset("a-x86_64.tar.xz", &format!("{gh}a"), json!("sha256:AB"))]},
            {"tag_name": "digest", "published_at": "2026-12-04T00:00:00Z", "assets": [
                asset("p-arm64.tar.xz", &format!("{gh}p-arm64"), json!("sha256:cd")),
                asset("p-x86_64.tar.xz", &format!("{gh}p"), json!("sha256:AB"))]},
            {"tag_name": "sumfile", "assets": [
                asset("q-x86_64.tar.xz", &format!("{gh}q"), Value::Null),
                asset("q-x86_64.sha512sum", &format!("{gh}q.sum"), Value::Null)]},
            {"tag_name": "unchecked", "assets": [asset("r-x86_64.tar.xz", &format!("{gh}r"), Value::Null)]},
            {"tag_name": "elsewhere", "assets": [asset("s-x86_64.tar.xz", "https://example.com/s", json!("sha256:ab"))]},
        ]);
        let got = parse(&SOURCES[1], &body);
        assert_eq!(got.iter().map(|r| r.tag.as_str()).collect::<Vec<_>>(), ["digest", "sumfile"]);
        assert_eq!(got[0].sum, Sum::Sha256("ab".into()));
        assert_eq!(got[1].sum, Sum::Sha512At(format!("{gh}q.sum")));
        assert!(is_installed(&got[0], "p-x86_64", ""));
        assert!(is_installed(&got[0], "Latest", "1797523047 digest-12-gabc"));
        assert!(!is_installed(&got[0], "Latest", "1797523047 other"));
    }
}
