// ghidra-query — drive Ghidra headless against a completed analysis DB and
// extract decompilation / disassembly / xrefs for a list of queries.
// std-only. The game exe itself is never touched: only the Ghidra project DB.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Default)]
struct Args {
    db: Option<PathBuf>,
    program: String,
    out: Option<PathBuf>,
    java: Option<PathBuf>,
    analyze_headless: Option<PathBuf>,
    script: Option<PathBuf>,
    maxmem: String,
    read_only: bool,
    max_disasm: u32,
    timeout_s: u32,
    timeout_min: Option<u32>,
    queries: Vec<String>,
    print_results: bool,
}

const DEFAULT_DB: &str =
    "/home/zeroradiance/Projects/marauders/.ghidra-cache/eae97d2fc03db25e-f2dfab6faedc84f0";
const DEFAULT_PROGRAM: &str = "target-eae97d2fc03d";
const DEFAULT_GHIDRA_BIN: &str = "/home/zeroradiance/.config/craft-anything/engines/ghidra/ghidra_12.1.4_PUBLIC/support/analyzeHeadless";

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!(
                "usage: ghidra-query --query <addr|name> [--query ...] [options]\n\
                 options: --db <dir> --program <name> --out <file> --java <path>\n\
                 \x20        --analyze-headless <path> --script <path> --maxmem <size>\n\
                 \x20        --no-readonly --max-disasm <n> --timeout <s> --timeout-min <m> --print"
            );
            std::process::exit(2);
        }
    };

    if args.queries.is_empty() {
        eprintln!("error: at least one --query is required");
        std::process::exit(2);
    }

    let db = args.db.unwrap_or_else(|| PathBuf::from(DEFAULT_DB));
    if !db.is_dir() {
        eprintln!("error: db dir not found: {}", db.display());
        std::process::exit(2);
    }
    // project name = .gpr file stem
    let gpr = fs::read_dir(&db)
        .unwrap_or_else(|e| die(&format!("read {}: {e}", db.display())))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.extension().map(|x| x == "gpr").unwrap_or(false))
        .unwrap_or_else(|| die(&format!("no .gpr in {}", db.display())));
    let project = gpr
        .file_stem()
        .unwrap_or_else(|| die("gpr has no stem"))
        .to_string_lossy()
        .into_owned();

    let analyze_headless = args
        .analyze_headless
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GHIDRA_BIN));
    if !analyze_headless.is_file() {
        eprintln!(
            "error: analyzeHeadless not found: {} (pass --analyze-headless)",
            analyze_headless.display()
        );
        std::process::exit(2);
    }

    let script = resolve_script(args.script.as_deref()).unwrap_or_else(|e| die(&e));

    let (java, java_home) = resolve_java(args.java.as_deref())
        .unwrap_or_else(|e| die(&e));

    let out = args.out.unwrap_or_else(|| PathBuf::from("ghidra-query-results.json"));
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).unwrap_or_else(|e| die(&format!("mkdir: {e}")));
        }
    }

    // params file for the Ghidra script
    let params_path = out.with_extension("params.json");
    let mut qjson = String::from("[");
    for (i, q) in args.queries.iter().enumerate() {
        if i > 0 {
            qjson.push(',');
        }
        qjson.push_str(&json_string(q));
    }
    qjson.push(']');
    // decompile_timeout_min: explicit per-function decompile cap in MINUTES
    // that CraftQuery.java honors verbatim (runaway backstop not applied) —
    // for deliberate long retries of known-huge functions.
    let timeout_min_json = match args.timeout_min {
        Some(m) => format!(r#","decompile_timeout_min":{m}"#),
        None => String::new(),
    };
    let params = format!(
        "{{\"queries\":{qjson},\"out\":{},\"max_disasm_lines\":{},\"decompile_timeout_s\":{}{}}}",
        json_string(&out.to_string_lossy()),
        args.max_disasm,
        args.timeout_s,
        timeout_min_json
    );
    fs::write(&params_path, params).unwrap_or_else(|e| die(&format!("write params: {e}")));

    let mut cmd = Command::new(&analyze_headless);
    cmd.arg(db.to_string_lossy().as_ref())
        .arg(&project)
        .arg("-process")
        .arg(&args.program)
        .arg("-noanalysis");
    if args.read_only {
        cmd.arg("-readOnly");
    }
    // register the script's directory as a Ghidra script path, then reference
    // the script by base name (absolute -postscript paths fail source-bundle
    // resolution outside registered script dirs)
    let script_dir = script
        .parent()
        .ok_or("script path has no parent")
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|e| die(&e));
    let script_name = script
        .file_name()
        .ok_or("script path has no file name")
        .map(|p| p.to_os_string())
        .unwrap_or_else(|e| die(&e));
    cmd.arg("-scriptPath")
        .arg(script_dir.to_string_lossy().as_ref())
        .arg("-postscript")
        .arg(&script_name);

    cmd.env("CRAFT_QUERY_PARAMS", &params_path);
    cmd.env("GHIDRA_HEADLESS_MAXMEM", &args.maxmem);
    if let Some(ref jh) = java_home {
        cmd.env("JAVA_HOME", jh);
    }
    cmd.stdout(Stdio::inherit()).stderr(Stdio::inherit());

    eprintln!(
        "ghidra-query: project={} program={} queries={} maxmem={} readonly={}",
        project,
        args.program,
        args.queries.len(),
        args.maxmem,
        args.read_only
    );
    eprintln!("ghidra-query: java={}", java.display());

    let status = cmd
        .status()
        .unwrap_or_else(|e| die(&format!("spawn analyzeHeadless: {e}")));
    if !status.success() {
        eprintln!("error: analyzeHeadless exited with {status}");
        std::process::exit(1);
    }

    // read results
    let text = fs::read_to_string(&out)
        .unwrap_or_else(|e| die(&format!("read results {}: {e}", out.display())));
    eprintln!("ghidra-query: results written to {}", out.display());

    if args.print_results {
        println!("{}", text);
    } else {
        print_summary(&text);
    }

    // keep params file only on failure for debugging
    if fs::metadata(&out).is_ok() {
        let _ = fs::remove_file(&params_path);
    }
}

fn print_summary(text: &str) {
    // minimal JSON walk without a crate: find each {"query":...} object at top level
    // and pull a few scalar fields. Good enough for a console summary.
    let mut depth = 0i32;
    let mut obj_start: Option<usize> = None;
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    let mut escape = false;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if in_string {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if !in_string {
            if c == '{' {
                depth += 1;
                if depth == 2 && obj_start.is_none() {
                    obj_start = Some(i);
                }
            } else if c == '}' {
                if depth == 2 && obj_start == Some(i) {
                    let chunk = &text[obj_start.unwrap()..=i];
                    summarize_item(chunk);
                    obj_start = None;
                }
                depth -= 1;
            }
        }
        i += 1;
    }
}

fn summarize_item(chunk: &str) {
    let q = extract_scalar(chunk, "query").unwrap_or_else(|| "?".to_string());
    let entry = extract_scalar(chunk, "entry");
    let name = extract_scalar(chunk, "name");
    let err = extract_scalar(chunk, "error");
    let derr = extract_scalar(chunk, "decompile_error");
    let size = extract_field(chunk, "size_bytes");
    let kind = extract_scalar(chunk, "kind");
    let n_callers = count_array(chunk, "callers");
    let n_callees = count_array(chunk, "callees");
    let n_strings = count_array(chunk, "strings");
    let n_xrefs = count_array(chunk, "xrefs_to_entry");
    let n_xrefs_to = count_array(chunk, "xrefs_to");
    let decomp_len = extract_field(chunk, "decompile_len");

    match err.as_deref() {
        Some(e) => println!("  [ERR ] {q}: {e}"),
        None => {
            if kind.as_deref() == Some("data") {
                let sv = extract_scalar(chunk, "string_value");
                match sv {
                    Some(v) => println!(
                        "  [DATA] {q}: string {:?} ({} xrefs)",
                        v.chars().take(80).collect::<String>(),
                        n_xrefs_to
                    ),
                    None => println!("  [DATA] {q}: no string value ({n_xrefs_to} xrefs)"),
                }
            } else {
                println!(
                    "  [FUNC] {q}: {} @ {} ({} B, {} callers, {} callees, {} strings, {} xrefs){}",
                    name.as_deref().unwrap_or("?"),
                    entry.as_deref().unwrap_or("?"),
                    size.as_deref().unwrap_or("?"),
                    n_callers,
                    n_callees,
                    n_strings,
                    n_xrefs,
                    if decomp_len.is_some() {
                        format!(", decompile {} chars", decomp_len.unwrap())
                    } else {
                        String::new()
                    }
                );
                if let Some(e) = derr {
                    println!("         decompile_error: {e}");
                }
            }
        }
    }
}

/// Extract "key":"value" (string) from a JSON chunk, first occurrence.
fn extract_scalar(chunk: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = chunk.find(&pat)? + pat.len();
    let mut out = String::new();
    let mut escape = false;
    for c in chunk[start..].chars() {
        if escape {
            out.push(c);
            escape = false;
        } else if c == '\\' {
            escape = true;
        } else if c == '"' {
            break;
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Extract numeric field "key":123
fn extract_field(chunk: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":");
    let start = chunk.find(&pat)? + pat.len();
    let rest = &chunk[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(rest[..end].to_string())
    }
}

/// Count elements of "key":[ ... ] (top-level within the chunk).
fn count_array(chunk: &str, key: &str) -> usize {
    let pat = format!("\"{key}\":[");
    let Some(start) = chunk.find(&pat) else {
        return 0;
    };
    let mut i = start + pat.len();
    let mut depth = 1i32;
    let mut in_string = false;
    let mut escape = false;
    let mut count = 0;
    let bytes = chunk.as_bytes();
    while i < bytes.len() {
        let c = bytes[i] as char;
        if in_string {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else {
            match c {
                '[' | '{' => depth += 1,
                ']' | '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                ',' if depth == 1 => count += 1,
                _ => {}
            }
        }
        i += 1;
    }
    if count == 0 && chunk[start + pat.len()..].starts_with(']') {
        0
    } else if chunk[start + pat.len()..].starts_with(']') {
        0
    } else {
        count + 1
    }
}

fn resolve_script(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(format!("script not found: {}", p.display()));
    }
    if let Ok(p) = env::var("CRAFT_QUERY_SCRIPT") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    // look next to the executable: <exe>/share/CraftQuery.java and <exe>/../share/CraftQuery.java
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cands = [dir.join("share/CraftQuery.java"), dir.join("../share/CraftQuery.java")];
            for c in cands {
                if c.is_file() {
                    return Ok(c);
                }
            }
        }
    }
    let cwd = env::current_dir().unwrap_or_default();
    let c = cwd.join("share/CraftQuery.java");
    if c.is_file() {
        return Ok(c);
    }
    Err(
        "CraftQuery.java not found (pass --script or run from the ghidra-query crate dir)"
            .to_string(),
    )
}

fn resolve_java(explicit: Option<&Path>) -> Result<(PathBuf, Option<PathBuf>), String> {
    if let Some(p) = explicit {
        return Ok((p.to_path_buf(), None));
    }
    // 1. Craft Anything's bundled JDK (proven with this Ghidra version) — tmpfs caveat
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
    // 2. JAVA_HOME
    if let Ok(jh) = env::var("JAVA_HOME") {
        let bin = PathBuf::from(&jh).join("bin/java");
        if bin.is_file() {
            return Ok((bin, Some(PathBuf::from(jh))));
        }
    }
    // 3. java on PATH
    if let Ok(out) = Command::new("java")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if out.success() {
            return Ok((PathBuf::from("java"), None));
        }
    }
    Err("no Java found (pass --java)".to_string())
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
        program: DEFAULT_PROGRAM.to_string(),
        maxmem: "12G".to_string(),
        read_only: true,
        max_disasm: 20000,
        timeout_s: 120,
        ..Default::default()
    };
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        let mut next = |name: &str| -> Result<String, String> {
            i += 1;
            argv.get(i).cloned().ok_or_else(|| format!("{name} needs a value"))
        };
        match arg {
            "--db" => a.db = Some(PathBuf::from(next("--db")?)),
            "--program" => a.program = next("--program")?,
            "--out" => a.out = Some(PathBuf::from(next("--out")?)),
            "--java" => a.java = Some(PathBuf::from(next("--java")?)),
            "--analyze-headless" => {
                a.analyze_headless = Some(PathBuf::from(next("--analyze-headless")?))
            }
            "--script" => a.script = Some(PathBuf::from(next("--script")?)),
            "--maxmem" => a.maxmem = next("--maxmem")?,
            "--max-disasm" => {
                a.max_disasm = next("--max-disasm")?.parse::<u32>().map_err(|e| e.to_string())?
            }
            "--timeout" => {
                a.timeout_s = next("--timeout")?.parse::<u32>().map_err(|e| e.to_string())?
            }
            "--timeout-min" => {
                a.timeout_min =
                    Some(next("--timeout-min")?.parse::<u32>().map_err(|e| e.to_string())?)
            }
            "--no-readonly" => a.read_only = false,
            "--print" => a.print_results = true,
            "--query" | "-q" => a.queries.push(next("--query")?),
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(a)
}