// dll-sweep — import every game-install DLL into a SEPARATE Ghidra project and
// run the same DecompAll.java saved-C sweep used for the exe, so "every DLL
// function has saved pseudo-C" is true. Closes the "53 DLLs inventoried but
// never decompiled" gap (slice18 §3's "on-demand only" framing is superseded by
// the full-decomp directive).
//
// std-only. The game install is opened READ-ONLY (we only read DLL bytes via
// Ghidra -import); nothing is ever written there. All output lives in the repo.
//
// Runs in its own project dir (ghidra-db-dlls) => separate DB => separate lock,
// so it can run in PARALLEL with the exe sweep (which holds the exe project).
// Two-phase per DLL so a failed sweep never re-triggers the expensive analysis:
//   phase A: analyzeHeadless <proj-dir> <proj> -import <dll>   (import + analyze)
//   phase B: analyzeHeadless <proj-dir> <proj> -process <name> -noanalysis
//            -readOnly -scriptPath <share> -postscript DecompAll.java
// Resume: phase A skipped if <out>/<program>/.imported marker exists; the whole
// DLL skipped if <out>/<program>/decomp-all-summary.json exists.
//
// Dedup: DLLs are grouped by sha256 (from a sha256sum manifest); identical
// binaries are swept once and the duplicate install paths are recorded against
// the swept copy in dll-manifest.json.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DEFAULT_INSTALL_ROOT: &str =
    "/home/zeroradiance/mnt/nvme1n1p1/SteamLibrary/steamapps/common/PHtest";
const DEFAULT_SHA256_FILE: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/.dll-sha256.txt";
const DEFAULT_OUT_ROOT: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/dll-decomp";
const DEFAULT_MANIFEST: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/dll-manifest.json";
const DEFAULT_PROJECT_DIR: &str = "/home/zeroradiance/Projects/marauders/ghidra-db-dlls";
const DEFAULT_PROJECT_NAME: &str = "dlls-project";
const DEFAULT_SCRIPT_DIR: &str = "/home/zeroradiance/Projects/marauders/scripts/ghidra-query/share";
const DEFAULT_GHIDRA_BIN: &str =
    "/home/zeroradiance/.config/craft-anything/engines/ghidra/ghidra_12.1.4_PUBLIC/support/analyzeHeadless";

#[derive(Default)]
struct Args {
    install_root: PathBuf,
    sha256_file: PathBuf,
    out_root: PathBuf,
    manifest: PathBuf,
    project_dir: PathBuf,
    project_name: String,
    script_dir: PathBuf,
    analyze_headless: PathBuf,
    java: Option<PathBuf>,
    maxmem: String,
    timeout_s: u32,
    shard_size: u32,
    dry_run: bool,
    only: Vec<String>,
    maxdll: usize,
}

struct Entry {
    program: String,
    canonical: PathBuf,
    size: u64,
    sha256: String,
    all_paths: Vec<String>,
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!(
                "usage: dll-sweep [options]\n\
                 options: --install-root <dir> --sha256-file <file> --out-root <dir>\n\
                 \x20        --manifest <file> --project-dir <dir> --project-name <name>\n\
                 \x20        --script-dir <dir> --analyze-headless <path> --java <path>\n\
                 \x20        --maxmem <size> --timeout-s <s> --shard-size <n>\n\
                 \x20        --dry-run --only <program> [--only ...] --maxdll <n>"
            );
            std::process::exit(2);
        }
    };

    let sha_text = fs::read_to_string(&args.sha256_file)
        .unwrap_or_else(|e| die(&format!("read {}: {e}", args.sha256_file.display())));

    // group by sha256, preserve deterministic ordering
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total_files = 0usize;
    for line in sha_text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        // sha256sum text format: "<hash>  <path>" (hash + >=2 spaces + path)
        let sp = line
            .find("  ")
            .unwrap_or_else(|| die(&format!("malformed sha256 line: {line}")));
        let hash = line[..sp].to_string();
        let mut path = line[sp..].trim().to_string();
        if path.starts_with("./") {
            path = path[2..].to_string();
        }
        groups.entry(hash).or_default().push(path);
        total_files += 1;
    }

    // build deduped entries
    let mut entries: Vec<Entry> = Vec::new();
    let mut dup_groups: Vec<(String, String, Vec<String>)> = Vec::new(); // (sha, canonical, dups)
    for (sha, paths) in &groups {
        let canonical_rel = pick_canonical(paths);
        let canonical = args.install_root.join(&canonical_rel);
        let size = fs::metadata(&canonical)
            .unwrap_or_else(|e| die(&format!("stat {}: {e}", canonical.display())))
            .len();
        let program = program_name(&canonical_rel);
        let dups: Vec<String> = paths.iter().filter(|p| **p != canonical_rel).cloned().collect();
        if !dups.is_empty() {
            dup_groups.push((sha.clone(), canonical_rel.clone(), dups.clone()));
        }
        entries.push(Entry {
            program,
            canonical,
            size,
            sha256: sha.clone(),
            all_paths: paths.clone(),
        });
    }
    // order: smallest first (quick completions early), tie-break by program name
    entries.sort_by(|a, b| a.size.cmp(&b.size).then_with(|| a.program.cmp(&b.program)));

    // optional filters
    if !args.only.is_empty() {
        entries.retain(|e| args.only.iter().any(|o| o == &e.program));
    }
    if args.maxdll > 0 && args.maxdll < entries.len() {
        entries.truncate(args.maxdll);
    }

    fs::create_dir_all(&args.out_root).unwrap_or_else(|e| die(&format!("mkdir: {e}")));

    // write manifest artifact
    write_manifest(&args, total_files, &entries, &dup_groups);

    println!(
        "dll-sweep: install={} total_dll_files={} unique_binaries={} (selected={})",
        args.install_root.display(),
        total_files,
        groups.len(),
        entries.len()
    );
    println!(
        "dll-sweep: project_dir={} project={} out_root={}",
        args.project_dir.display(),
        args.project_name,
        args.out_root.display()
    );

    if args.dry_run {
        println!("dll-sweep: DRY RUN — plan (no Ghidra invocation):");
        for (i, e) in entries.iter().enumerate() {
            let out = args.out_root.join(&e.program);
            let done = out.join("decomp-all-summary.json").is_file();
            let imported = out.join(".imported").is_file();
            let phase = if done {
                "DONE".to_string()
            } else if imported {
                "B(sweep-only)".to_string()
            } else {
                "A(import)+B(sweep)".to_string()
            };
            println!(
                "  {:>2}. {} ({} B) [{}]",
                i + 1,
                e.program,
                e.size,
                phase
            );
        }
        return;
    }

    let analyze_headless = args.analyze_headless.clone();
    if !analyze_headless.is_file() {
        eprintln!(
            "error: analyzeHeadless not found: {} (pass --analyze-headless)",
            analyze_headless.display()
        );
        std::process::exit(2);
    }
    let script_path = args.script_dir.join("DecompAll.java");
    if !script_path.is_file() {
        eprintln!("error: DecompAll.java not found: {}", script_path.display());
        std::process::exit(2);
    }
    fs::create_dir_all(&args.project_dir)
        .unwrap_or_else(|e| die(&format!("mkdir project-dir: {e}")));

    let (java, java_home) = resolve_java(args.java.as_deref()).unwrap_or_else(|e| die(&e));
    eprintln!("dll-sweep: java={}", java.display());

    let started = std::time::Instant::now();
    let mut done: Vec<String> = Vec::new();
    let mut failed: Vec<(String, String)> = Vec::new(); // (program, phase+error)

    for (i, e) in entries.iter().enumerate() {
        let out = args.out_root.join(&e.program);
        fs::create_dir_all(&out).unwrap_or_else(|er| die(&format!("mkdir: {er}")));
        let summary = out.join("decomp-all-summary.json");
        if summary.is_file() {
            println!("[{}/{}] {} — already swept, skip", i + 1, entries.len(), e.program);
            done.push(e.program.clone());
            continue;
        }
        println!(
            "[{}/{}] {} — {} B, sha {}",
            i + 1,
            entries.len(),
            e.program,
            e.size,
            &e.sha256[..12]
        );

        // phase A: import + analyze (skip if marker present)
        let imported_marker = out.join(".imported");
        if !imported_marker.is_file() {
            let log = out.join("import.log");
            let ok = run_analyze(
                &analyze_headless, &args.project_dir, &args.project_name,
                Some(&e.canonical), None, &args.maxmem, java_home.as_deref(), &log,
            );
            match ok {
                PhaseResult::Success => {
                    write_marker(&imported_marker);
                }
                PhaseResult::AlreadyExists => {
                    println!("      import: program already in project — marking imported");
                    write_marker(&imported_marker);
                }
                PhaseResult::Failed(msg) => {
                    println!("      import FAILED: {msg}");
                    failed.push((e.program.clone(), format!("import: {msg}")));
                    continue;
                }
            }
        } else {
            println!("      import: marker present, skip phase A");
        }

        // phase B: DecompAll sweep
        let params_path = out.join("decomp-all-params.json");
        let params = format!(
            "{{\"out_dir\":{},\"timeout_s\":{},\"shard_size\":{},\"resume\":true}}",
            json_string(&out.to_string_lossy()),
            args.timeout_s,
            args.shard_size
        );
        fs::write(&params_path, params).unwrap_or_else(|er| die(&format!("write params: {er}")));

        // phase B: DecompAll sweep (stdout/stderr inherited so progress lands in the job log)
        let mut cmd = Command::new(&analyze_headless);
        cmd.arg(args.project_dir.to_string_lossy().as_ref())
            .arg(&args.project_name)
            .arg("-process")
            .arg(&e.program)
            .arg("-noanalysis")
            .arg("-readOnly")
            .arg("-scriptPath")
            .arg(args.script_dir.to_string_lossy().as_ref())
            .arg("-postscript")
            .arg("DecompAll.java")
            .env("CRAFT_DECOMP_ALL_PARAMS", &params_path)
            .env("GHIDRA_HEADLESS_MAXMEM", &args.maxmem)
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        if let Some(ref jh) = java_home {
            cmd.env("JAVA_HOME", jh);
        }
        let status = cmd.status();
        match status {
            Ok(st) if st.success() && summary.is_file() => {
                println!("      sweep OK — {}", summary.display());
                done.push(e.program.clone());
            }
            Ok(st) => {
                let msg = format!("exit {st} (summary present: {})", summary.is_file());
                println!("      sweep FAILED: {msg}");
                failed.push((e.program.clone(), format!("sweep: {msg}")));
            }
            Err(er) => {
                println!("      sweep spawn error: {er}");
                failed.push((e.program.clone(), format!("sweep spawn: {er}")));
            }
        }
    }

    // final summary
    let elapsed = started.elapsed().as_secs();
    let mut s = String::from("{\n");
    s.push_str(&format!("  \"total_dll_files\": {total_files},\n"));
    s.push_str(&format!("  \"unique_binaries\": {},\n", groups.len()));
    s.push_str(&format!("  \"selected\": {},\n", entries.len()));
    s.push_str(&format!("  \"done\": {},\n", done.len()));
    s.push_str(&format!("  \"failed\": {},\n", failed.len()));
    s.push_str(&format!("  \"elapsed_s\": {elapsed},\n"));
    s.push_str("  \"done_list\": [");
    for (i, d) in done.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&json_string(d));
    }
    s.push_str("],\n  \"failures\": [");
    for (i, (p, m)) in failed.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&format!("{{\"program\":{},\"error\":{}}}", json_string(p), json_string(m)));
    }
    s.push_str("]\n}\n");
    let summary_path = args.out_root.join("dll-sweep-summary.json");
    fs::write(&summary_path, s).unwrap_or_else(|e| die(&format!("write summary: {e}")));
    println!(
        "dll-sweep: DONE done={} failed={} elapsed={}s — {}",
        done.len(),
        failed.len(),
        elapsed,
        summary_path.display()
    );
    if !failed.is_empty() {
        std::process::exit(1);
    }
}

enum PhaseResult {
    Success,
    AlreadyExists,
    Failed(String),
}

/// Run analyzeHeadless for phase A (import) — stdout inherited, stderr captured
/// to `log` so we can detect "already exists". Returns the phase result.
#[allow(clippy::too_many_arguments)]
fn run_analyze(
    bin: &Path,
    project_dir: &Path,
    project_name: &str,
    import: Option<&Path>,
    process: Option<&str>,
    maxmem: &str,
    java_home: Option<&Path>,
    log: &Path,
) -> PhaseResult {
    let mut cmd = Command::new(bin);
    cmd.arg(project_dir.to_string_lossy().as_ref())
        .arg(project_name);
    if let Some(p) = import {
        cmd.arg("-import").arg(p.to_string_lossy().as_ref());
    }
    if let Some(p) = process {
        cmd.arg("-process").arg(p);
    }
    cmd.env("GHIDRA_HEADLESS_MAXMEM", maxmem);
    if let Some(jh) = java_home {
        cmd.env("JAVA_HOME", jh);
    }
    cmd.stdout(Stdio::inherit()).stderr(Stdio::piped());
    let out = match cmd.output() {
        Ok(o) => o,
        Err(e) => return PhaseResult::Failed(format!("spawn: {e}")),
    };
    let _ = fs::write(log, &out.stderr);
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        return PhaseResult::Success;
    }
    let low = stderr.to_lowercase();
    if low.contains("already exists") || low.contains("already in project") {
        return PhaseResult::AlreadyExists;
    }
    // return a trimmed tail of stderr for the message
    let tail: String = stderr
        .lines()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");
    PhaseResult::Failed(if tail.is_empty() { "unknown".into() } else { tail })
}

/// Pick the canonical install path for a dedup group: prefer the real game
/// binary dir (RaidGame/Binaries/Win64), else lexicographically first.
fn pick_canonical(paths: &[String]) -> String {
    if let Some(p) = paths
        .iter()
        .find(|p| p.contains("RaidGame/Binaries/Win64/"))
    {
        return p.clone();
    }
    paths[0].clone()
}

/// Ghidra program name = the file's full base name INCLUDING the ".dll"
/// extension. Verified empirically (Ghidra 12.1.4 PE import): importing
/// aws-c-compression.dll saves the program as "/aws-c-compression.dll", and
/// `-process aws-c-compression.dll` resolves while the extension-stripped
/// name errors "Requested project program file(s) not found". All 50 unique
/// DLLs have distinct full base names, so this is collision-free.
fn program_name(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_string()
}

fn write_marker(p: &Path) {
    if let Err(e) = fs::write(p, b"imported\n") {
        eprintln!("warn: write marker {}: {e}", p.display());
    }
}

#[allow(clippy::too_many_arguments)]
fn write_manifest(
    args: &Args,
    total_files: usize,
    entries: &[Entry],
    dup_groups: &[(String, String, Vec<String>)],
) {
    let mut s = String::from("{\n");
    s.push_str(&format!(
        "  \"generated_by\": \"scripts/dll-sweep\",\n  \"install_root\": {},\n  \"sha256_file\": {},\n",
        json_string(&args.install_root.to_string_lossy()),
        json_string(&args.sha256_file.to_string_lossy())
    ));
    s.push_str(&format!(
        "  \"project_dir\": {},\n  \"project_name\": {},\n  \"out_root\": {},\n",
        json_string(&args.project_dir.to_string_lossy()),
        json_string(&args.project_name),
        json_string(&args.out_root.to_string_lossy())
    ));
    s.push_str(&format!(
        "  \"total_dll_files\": {total_files},\n  \"unique_binaries\": {},\n",
        entries.len()
    ));
    s.push_str("  \"duplicate_groups\": [");
    for (i, (sha, canon, dups)) in dup_groups.iter().enumerate() {
        if i > 0 {
            s.push_str(",");
        }
        s.push_str(&format!(
            "\n    {{\"sha256\":{},\"canonical\":{},\"duplicates\":[{}",
            json_string(sha),
            json_string(canon),
            dups.iter()
                .map(|d| json_string(d))
                .collect::<Vec<_>>()
                .join(",")
        ));
        s.push_str("]}");
    }
    s.push_str("\n  ],\n  \"entries\": [\n");
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            s.push_str(",\n");
        }
        s.push_str(&format!(
            "    {{\"program\":{},\"canonical\":{},\"size\":{},\"sha256\":{},\"all_paths\":[{}],\"out_dir\":{}}}",
            json_string(&e.program),
            json_string(&e.canonical.to_string_lossy()),
            e.size,
            json_string(&e.sha256),
            e.all_paths.iter().map(|p| json_string(p)).collect::<Vec<_>>().join(","),
            json_string(&args.out_root.join(&e.program).to_string_lossy())
        ));
    }
    s.push_str("\n  ]\n}\n");
    if let Err(er) = fs::write(&args.manifest, s) {
        eprintln!("warn: write manifest {}: {er}", args.manifest.display());
    } else {
        eprintln!("dll-sweep: manifest written to {}", args.manifest.display());
    }
}

fn resolve_java(explicit: Option<&Path>) -> Result<(PathBuf, Option<PathBuf>), String> {
    if let Some(p) = explicit {
        return Ok((p.to_path_buf(), None));
    }
    if let Ok(entries) = fs::read_dir("/run/user") {
        for e in entries.filter_map(|e| e.ok()) {
            let runtime = e.path();
            let engines = runtime.join("craft-anything-1000");
            if !engines.is_dir() {
                continue;
            }
            if let Ok(subs) = fs::read_dir(&engines) {
                for s in subs.filter_map(|s| s.ok()) {
                    let cand = s.path().join("jdk");
                    if cand.is_dir() {
                        if let Ok(jdks) = fs::read_dir(&cand) {
                            for j in jdks.filter_map(|j| j.ok()) {
                                let bin = j.path().join("bin/java");
                                if bin.is_file() {
                                    eprintln!(
                                        "note: using Craft Anything bundled JDK at {} (tmpfs — re-provisioned on reboot)",
                                        j.path().display()
                                    );
                                    return Ok((bin, Some(j.path().to_path_buf())));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(jh) = env::var("JAVA_HOME") {
        let bin = PathBuf::from(&jh).join("bin/java");
        if bin.is_file() {
            return Ok((PathBuf::from(jh.clone()), Some(PathBuf::from(jh))));
        }
    }
    Err("no Java found (pass --java; JAVA_HOME unset)".to_string())
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn die(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1);
}

fn parse_args() -> Result<Args, String> {
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut a = Args {
        install_root: PathBuf::from(DEFAULT_INSTALL_ROOT),
        sha256_file: PathBuf::from(DEFAULT_SHA256_FILE),
        out_root: PathBuf::from(DEFAULT_OUT_ROOT),
        manifest: PathBuf::from(DEFAULT_MANIFEST),
        project_dir: PathBuf::from(DEFAULT_PROJECT_DIR),
        project_name: DEFAULT_PROJECT_NAME.to_string(),
        script_dir: PathBuf::from(DEFAULT_SCRIPT_DIR),
        analyze_headless: PathBuf::from(DEFAULT_GHIDRA_BIN),
        java: None,
        maxmem: "6G".to_string(),
        timeout_s: 60,
        shard_size: 50000,
        dry_run: false,
        only: Vec::new(),
        maxdll: 0,
    };
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        let mut next = |name: &str| -> Result<String, String> {
            i += 1;
            argv.get(i).cloned().ok_or_else(|| format!("{name} needs a value"))
        };
        match arg {
            "--install-root" => a.install_root = PathBuf::from(next("--install-root")?),
            "--sha256-file" => a.sha256_file = PathBuf::from(next("--sha256-file")?),
            "--out-root" => a.out_root = PathBuf::from(next("--out-root")?),
            "--manifest" => a.manifest = PathBuf::from(next("--manifest")?),
            "--project-dir" => a.project_dir = PathBuf::from(next("--project-dir")?),
            "--project-name" => a.project_name = next("--project-name")?,
            "--script-dir" => a.script_dir = PathBuf::from(next("--script-dir")?),
            "--analyze-headless" => {
                a.analyze_headless = PathBuf::from(next("--analyze-headless")?)
            }
            "--java" => a.java = Some(PathBuf::from(next("--java")?)),
            "--maxmem" => a.maxmem = next("--maxmem")?,
            "--timeout-s" => {
                a.timeout_s = next("--timeout-s")?.parse::<u32>().map_err(|e| e.to_string())?
            }
            "--shard-size" => {
                a.shard_size =
                    next("--shard-size")?.parse::<u32>().map_err(|e| e.to_string())?
            }
            "--dry-run" => a.dry_run = true,
            "--only" => a.only.push(next("--only")?),
            "--maxdll" => a.maxdll = next("--maxdll")?.parse::<usize>().map_err(|e| e.to_string())?,
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(a)
}