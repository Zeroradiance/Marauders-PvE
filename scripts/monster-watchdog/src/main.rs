// monster-watchdog — post-stage131/135 automation for the Marauders RE program.
//
// Waits for the ae8d20 (monster 5) solo re-run chain to finish, then runs the
// DLL failure-recovery pipeline (stage132/133/134) per dll-recovery-runbook.md.
// Rationale: the runbook's precondition is "monster-5 work fully done / RAM
// free" — a CONTENTION gate, not "ae8d20 succeeded". The 32 DLL funcs are
// independent of ae8d20, so DLL recovery is the approved next step whether
// ae8d20 banks (5/5) or its attempts are exhausted (honest residual).
//
// ae8d20 chain handling:
//   - waits on the stage131 wrapper pid (3460248) to exit;
//   - if not banked, waits for the user-approved 24h relaunch (stage135, armed
//     via scripts/auto-relaunch-stage135.sh = bg_98471a8b, the SOLE firer) by
//     watching its log for the "firing stage135" / "stage135 exited" markers;
//   - verifies whatever banked record exists (parseable JSONL, status=ok, char
//     count) and appends an automation note.
//
// The ae8d20 chain is NOT touched by this tool (kill/relaunch forbidden by
// standing user policy); it only waits on pids and reads shards/logs.
//
// std-only. No external crates. Game install never touched.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PROJECT: &str = "/home/zeroradiance/Projects/marauders";
const SCRIPT_DIR: &str = "/home/zeroradiance/Projects/marauders/scripts/ghidra-query/share";
const ANALYZE_HEADLESS: &str =
    "/home/zeroradiance/Projects/marauders/ghidra-12.2-dl/ghidra_12.2_PUBLIC/support/analyzeHeadless";
const JAVA_HOME: &str = "/usr/lib/jvm/java-27-openjdk";

const STAGE131_WRAPPER_PID: i32 = 3460248; // bash -c wrapper for the 12h solo run
const STAGE135_SHARD: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/full-decomp/decomp-recovery-12.2-ae8d20-24h.jsonl";
const STAGE131_SHARD: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/full-decomp/decomp-recovery-12.2-ae8d20-solo.jsonl";

const NOTE_LOG: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/monster-watchdog.log";
const AUTOFIRE_LOG: &str =
    "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/auto-relaunch-stage135.log";
const DONE_FLAG: &str = "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/.monster-watchdog-done";
const POLL_SECS: u64 = 60;
const DLL_SCRATCH: &str = "/home/zeroradiance/Projects/marauders/ghidra-12.2-dlls-scratch";
const DLL_PROJECT: &str = "dlls-project";

struct DllStage {
    stage: &'static str,
    program: &'static str,
    params: &'static str,
    log: &'static str,
    shard: &'static str,
    expected: usize,
}

const DLL_STAGES: &[DllStage] = &[
    DllStage {
        stage: "stage132",
        program: "pgos_client.dll",
        params: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/.fix122-dll-pgos-params.json",
        log: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/stage132-dll-pgos-12.2.log",
        shard: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/dll-decomp/pgos_client.dll/decomp-recovery-12.2.jsonl",
        expected: 7,
    },
    DllStage {
        stage: "stage133",
        program: "steamclient64.dll",
        params: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/.fix122-dll-steamclient64-params.json",
        log: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/stage133-dll-steamclient64-12.2.log",
        shard: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/dll-decomp/steamclient64.dll/decomp-recovery-12.2.jsonl",
        expected: 2,
    },
    DllStage {
        stage: "stage134",
        program: "libcef.dll",
        params: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/.fix122-dll-libcef-params.json",
        log: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/stage134-dll-libcef-12.2.log",
        shard: "/home/zeroradiance/Projects/marauders/exe-re-specs/disasm/dll-decomp/libcef.dll/decomp-recovery-12.2.jsonl",
        expected: 23,
    },
];

fn now() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("[watchdog {d}]")
}

fn note(msg: &str) {
    let line = format!("{} {msg}\n", now());
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(NOTE_LOG) {
        let _ = f.write_all(line.as_bytes());
    }
    println!("{}", line.trim_end());
}

fn pid_alive(pid: i32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

fn pid_is_ghidra(pid: i32) -> bool {
    let Ok(cmd) = fs::read_to_string(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    cmd.contains("marauders122") || cmd.contains("analyzeHeadless") || cmd.contains("decompile")
}

// Wait until pid is gone (with a pid-reuse guard). Returns true if gone.
fn wait_pid_gone(pid: i32) -> bool {
    loop {
        if !pid_alive(pid) {
            return true;
        }
        if !pid_is_ghidra(pid) {
            note(&format!("pid {pid} reused by non-Ghidra process; treating as exited"));
            return true;
        }
        thread::sleep(Duration::from_secs(POLL_SECS));
    }
}

fn shard_has_ok(shard: &str) -> bool {
    match fs::read_to_string(shard) {
        Ok(t) => t.lines().any(|l| l.contains("\"status\":\"ok\"") || l.contains("\"status\": \"ok\"")),
        Err(_) => false,
    }
}

fn verify_record(shard: &str) -> Option<(usize, usize)> {
    // returns (records, chars) for the ok record(s)
    let t = fs::read_to_string(shard).ok()?;
    let mut records = 0usize;
    let mut chars = 0usize;
    for line in t.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(v) = serde_minimal_parse(line) else { continue };
        if v.status == "ok" {
            records += 1;
            chars += v.chars;
        }
    }
    if records == 0 { None } else { Some((records, chars)) }
}

struct Rec {
    status: String,
    chars: usize,
}

// Minimal JSONL field extraction (no serde dep): pull "status" and "c"/"chars".
fn serde_minimal_parse(line: &str) -> Result<Rec, ()> {
    let status = extract_str(line, "status").ok_or(())?;
    let chars = extract_num(line, "chars")
        .or_else(|| extract_num(line, "c"))
        .ok_or(())?;
    Ok(Rec {
        status,
        chars: chars as usize,
    })
}

fn extract_str(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let i = line.find(&pat)? + pat.len();
    let rest = line.get(i..)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_num(line: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\"");
    let i = line.find(&pat)? + pat.len();
    let rest = line.get(i..)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn run_fix122(params: &str, project_dir: &str, project: &str, program: &str, log: &str) -> std::io::Result<()> {
    let logf = fs::File::create(log)?;
    let loge = logf.try_clone()?;
    let mut cmd = Command::new(ANALYZE_HEADLESS);
    cmd.arg(project_dir)
        .arg(project)
        .arg("-process")
        .arg(program)
        .arg("-noanalysis")
        .arg("-scriptPath")
        .arg(SCRIPT_DIR)
        .arg("-postscript")
        .arg("Fix122.java")
        .env("JAVA_HOME", JAVA_HOME)
        .env("GHIDRA_HEADLESS_MAXMEM", "12G")
        .env("CRAFT_FIX122_PARAMS", params)
        .current_dir(PROJECT)
        .stdout(logf)
        .stderr(loge);
    let status = cmd.status()?;
    note(&format!("analyzeHeadless exit {:?} (params={params})", status.code()));
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dry_run = args.any(|a| a == "--dry-run");
    if fs::metadata(DONE_FLAG).is_ok() {
        println!("done flag present ({DONE_FLAG}); nothing to do");
        return;
    }

    note("armed; waiting for stage131 (ae8d20 12h solo) wrapper pid 3460248");

    // 1) wait for stage131 to exit
    wait_pid_gone(STAGE131_WRAPPER_PID);
    thread::sleep(Duration::from_secs(10));

    let mut banked = shard_has_ok(STAGE131_SHARD);
    if banked {
        note(&format!("stage131 BANKED ae8d20 (ok record in {STAGE131_SHARD})"));
        if let Some((n, c)) = verify_record(STAGE131_SHARD) {
            note(&format!("verify: {n} ok record(s), {c} chars"));
        }
    } else {
        note("stage131 NOT banked — waiting for stage135 (24h auto-relaunch, sole firer bg_98471a8b)");
        // 2) wait for the auto-fire script to announce stage135 (it logs
        //    "firing stage135" before launching), then wait for its exit line.
        let mut waited = 0u64;
        loop {
            if autofire_said("firing stage135") {
                break;
            }
            thread::sleep(Duration::from_secs(POLL_SECS));
            waited += POLL_SECS;
            if waited > 3600 {
                note("auto-fire never announced stage135 after 1h — aborting watchdog (do NOT fire manually; bg_98471a8b is sole firer)");
                return;
            }
        }
        note(&format!("auto-fire announced stage135 after {waited}s; waiting for stage135 to exit"));
        let mut waited2 = 0u64;
        loop {
            if autofire_said("stage135 exited") {
                break;
            }
            thread::sleep(Duration::from_secs(POLL_SECS));
            waited2 += POLL_SECS;
            if waited2 > 90_000 {
                note("stage135 did not exit within 25h of announcement — aborting watchdog");
                return;
            }
        }
        thread::sleep(Duration::from_secs(10));
        banked = shard_has_ok(STAGE135_SHARD);
        if banked {
            note(&format!("stage135 BANKED ae8d20 (ok record in {STAGE135_SHARD})"));
            if let Some((n, c)) = verify_record(STAGE135_SHARD) {
                note(&format!("verify: {n} ok record(s), {c} chars"));
            }
        } else {
            note("ae8d20 STILL not banked after stage135 — handing off to DLL failure-recovery (stage132/133/134) per runbook");
        }
    }

    // The ae8d20 chain has now terminated (banked or exhausted). Per the
    // established post-monster sequence, DLL failure-recovery is the next step
    // in BOTH cases: the runbook's precondition is "monster-5 work fully done /
    // RAM free" (a contention gate), not "ae8d20 succeeded". The 32 DLL funcs are
    // independent of ae8d20. Proceed unless dry-run.
    if dry_run {
        note(&format!("dry-run: chain terminated (banked={banked}); would run DLL recovery now. Stopping."));
        return;
    }
    run_dll_recovery();

    if let Err(e) = fs::write(DONE_FLAG, format!("{}\n", now())) {
        note(&format!("failed to write done flag: {e}"));
    }
    note(if banked {
        "watchdog complete: ae8d20 banked (5/5), DLL recovery executed. Exiting."
    } else {
        "watchdog complete: ae8d20 attempts exhausted (honest residual), DLL recovery executed. Exiting."
    });
}

fn autofire_said(needle: &str) -> bool {
    fs::read_to_string(AUTOFIRE_LOG)
        .map(|t| t.contains(needle))
        .unwrap_or(false)
}

fn run_dll_recovery() {
    // step 1: copy the DLL DB project to a 12.2 scratch (original stays intact)
    if Path::new(DLL_SCRATCH).exists() {
        note(&format!("{DLL_SCRATCH} already exists; skipping copy"));
    } else {
        note(&format!("copying ghidra-db-dlls -> {DLL_SCRATCH} (3.6G)"));
        let src = "/home/zeroradiance/Projects/marauders/ghidra-db-dlls";
        let out = Command::new("cp").arg("-a").arg(src).arg(DLL_SCRATCH).status();
        match out {
            Ok(s) if s.success() => note("copy done"),
            Ok(s) => note(&format!("cp -a exit {:?} — aborting DLL recovery", s.code())),
            Err(e) => note(&format!("cp -a failed: {e} — aborting DLL recovery")),
        }
        if !Path::new(DLL_SCRATCH).exists() {
            return;
        }
    }

    // step 2: run each DLL stage sequentially
    for st in DLL_STAGES {
        note(&format!("{}: {} ({} queries) starting", st.stage, st.program, st.expected));
        if let Err(e) = run_fix122(st.params, DLL_SCRATCH, DLL_PROJECT, st.program, st.log) {
            note(&format!("{}: launch failed: {e}", st.stage));
            continue;
        }
        match verify_record(st.shard) {
            Some((n, c)) => note(&format!("{}: {} ok record(s), {} chars (expected {} queries)", st.stage, n, c, st.expected)),
            None => note(&format!("{}: NO ok records (shard={})", st.stage, st.shard)),
        }
    }
}