//! doc-check — the consistency gate for the Marauders RE workspace.
//!
//! This repo has no source to rebuild, so fnv-decomp's byte-match CI check has no direct
//! equivalent here; the honest equivalent is this consistency gate. It verifies:
//!   1. shard integrity   — every saved-C shard parses; ok-counts match each summary
//!   2. coverage          — expected coverage (summary + recovery shards) vs what docs claim
//!   3. doc numbers       — no doc states a stale/unknown coverage number
//!   4. index complete    — every slice is in 00-INDEX; every scripts/ entry is in 40-TOOLING
//!   5. evidence refs     — every stageN-*.json[l] a doc cites actually exists
//!   6. gitignore hygiene — the required ignores are present
//!   7. push-readiness    — tracked files >100 MiB (the push-time hazard list)
//!
//! Run (convention: clear the Qwen env lib path):
//!   env -u LD_LIBRARY_PATH ./target/release/doc-check [repo-root] [--out <report.json>]
//! Default report: <repo-root>/exe-re-specs/disasm/doc-check-report.json. Exit 1 on any FAIL.
//!
//! Std-only by convention (no dependencies).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

// ============================== minimal JSON parser ==============================

#[derive(Debug, Clone)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(BTreeMap<String, J>),
}

impl J {
    fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.get(key),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match self {
            J::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&Vec<J>> {
        match self {
            J::Arr(a) => Some(a),
            _ => None,
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while matches!(self.b.get(self.i), Some(&c) if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r')
        {
            self.i += 1;
        }
    }

    fn value(&mut self) -> Result<J, String> {
        self.ws();
        match self.b.get(self.i).copied() {
            Some(b'{') => self.obj(),
            Some(b'[') => self.arr(),
            Some(b'"') => Ok(J::Str(self.string()?)),
            Some(b't') => {
                self.lit("true")?;
                Ok(J::Bool(true))
            }
            Some(b'f') => {
                self.lit("false")?;
                Ok(J::Bool(false))
            }
            Some(b'n') => {
                self.lit("null")?;
                Ok(J::Null)
            }
            Some(_) => self.num(),
            None => Err("unexpected eof".into()),
        }
    }

    fn lit(&mut self, s: &str) -> Result<(), String> {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            Ok(())
        } else {
            Err(format!("expected `{}`", s))
        }
    }

    fn obj(&mut self) -> Result<J, String> {
        self.i += 1;
        let mut m = BTreeMap::new();
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(J::Obj(m));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            if self.b.get(self.i) != Some(&b':') {
                return Err("expected `:`".into());
            }
            self.i += 1;
            let v = self.value()?;
            m.insert(k, v);
            self.ws();
            match self.b.get(self.i).copied() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(J::Obj(m));
                }
                _ => return Err("expected `,` or `}`".into()),
            }
        }
    }

    fn arr(&mut self) -> Result<J, String> {
        self.i += 1;
        let mut a = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(J::Arr(a));
        }
        loop {
            let v = self.value()?;
            a.push(v);
            self.ws();
            match self.b.get(self.i).copied() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(J::Arr(a));
                }
                _ => return Err("expected `,` or `]`".into()),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.b.get(self.i) != Some(&b'"') {
            return Err("expected `\"`".into());
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = match self.b.get(self.i) {
                Some(&c) => c,
                None => return Err("eof inside string".into()),
            };
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = match self.b.get(self.i) {
                        Some(&e) => e,
                        None => return Err("eof inside escape".into()),
                    };
                    self.i += 1;
                    match e {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let cp = self.hex4()?;
                            if (0xD800..0xDC00).contains(&cp) {
                                if self.b.get(self.i) == Some(&b'\\')
                                    && self.b.get(self.i + 1) == Some(&b'u')
                                {
                                    self.i += 2;
                                    let lo = self.hex4()?;
                                    if !(0xDC00..0xE000).contains(&lo) {
                                        return Err("lone low surrogate".into());
                                    }
                                    let c = 0x10000
                                        + ((cp as u32 - 0xD800) << 10)
                                        + (lo as u32 - 0xDC00);
                                    push_char(&mut out, c)?;
                                } else {
                                    return Err("lone high surrogate".into());
                                }
                            } else {
                                push_char(&mut out, cp as u32)?;
                            }
                        }
                        _ => return Err("invalid escape".into()),
                    }
                }
                _ => out.push(c), // raw UTF-8 bytes pass through unchanged
            }
        }
        String::from_utf8(out).map_err(|e| format!("invalid utf-8 in string: {}", e))
    }

    fn hex4(&mut self) -> Result<u16, String> {
        if self.i + 4 > self.b.len() {
            return Err("eof inside \\u escape".into());
        }
        let mut v: u16 = 0;
        for k in 0..4 {
            let c = self.b[self.i + k];
            let d = match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                b'A'..=b'F' => c - b'A' + 10,
                _ => return Err("invalid hex digit in \\u escape".into()),
            };
            v = v * 16 + d as u16;
        }
        self.i += 4;
        Ok(v)
    }

    fn num(&mut self) -> Result<J, String> {
        let start = self.i;
        if matches!(self.b.get(self.i), Some(&b'-') | Some(&b'+')) {
            self.i += 1;
        }
        let mut digits = 0;
        while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
            digits += 1;
        }
        if matches!(self.b.get(self.i), Some(&b'.')) {
            self.i += 1;
            while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
                digits += 1;
            }
        }
        if matches!(self.b.get(self.i), Some(&b'e') | Some(&b'E')) {
            self.i += 1;
            if matches!(self.b.get(self.i), Some(&b'-') | Some(&b'+')) {
                self.i += 1;
            }
            while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return Err("invalid number".into());
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|e| e.to_string())?;
        s.parse::<f64>()
            .map(J::Num)
            .map_err(|e| format!("number parse: {}", e))
    }
}

fn push_char(out: &mut Vec<u8>, cp: u32) -> Result<(), String> {
    let ch = char::from_u32(cp).ok_or_else(|| format!("bad codepoint {}", cp))?;
    let mut buf = [0u8; 4];
    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    Ok(())
}

fn parse_json(b: &[u8]) -> Result<J, String> {
    let mut p = Parser { b, i: 0 };
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("trailing bytes at offset {}", p.i));
    }
    Ok(v)
}

// ============================== report types ==============================

#[derive(Debug, Clone, Copy, PartialEq)]
enum Status {
    Pass,
    Fail,
    Warn,
    Info,
}

impl Status {
    fn tag(&self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Warn => "WARN",
            Status::Info => "INFO",
        }
    }
}

struct Check {
    id: &'static str,
    name: String,
    status: Status,
    lines: Vec<String>,
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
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
    out
}

// ============================== helpers ==============================

fn read_bytes(p: &Path) -> std::io::Result<Vec<u8>> {
    fs::read(p)
}

fn read_str(p: &Path) -> std::io::Result<String> {
    fs::read_to_string(p)
}

fn sorted_jsonl(dir: &Path, pred: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.file_name().map(|n| pred(&n.to_string_lossy())).unwrap_or(false))
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort();
    v
}

/// A line that failed full JSON parse. `trailing` = last non-blank line of the file,
/// the shape a writer killed mid-write leaves behind. `entry`/`status` come from a
/// tolerant scan so callers can adjudicate the record (e.g. "already banked complete
/// elsewhere") WITHOUT counting it as a recovered function.
struct BrokenLine {
    line: usize,
    err: String,
    entry: Option<String>,
    status: Option<String>,
    trailing: bool,
}

/// Parse one JSONL shard. Returns (records, broken_lines, parse_errors).
/// record = (entry, status, c_len). Lines that fail full parse are NEVER in `records`;
/// they are reported as `broken_lines` and carry a tolerant entry/status scan.
fn parse_shard(path: &Path) -> (Vec<(String, String, usize)>, Vec<BrokenLine>, Vec<String>) {
    let mut records = Vec::new();
    let mut broken: Vec<BrokenLine> = Vec::new();
    let mut errors = Vec::new();
    let bytes = match read_bytes(path) {
        Ok(b) => b,
        Err(e) => {
            errors.push(format!("read error: {}", e));
            return (records, broken, errors);
        }
    };
    let lines: Vec<&[u8]> = bytes
        .split(|b| *b == b'\n')
        .filter(|l| !(l.is_empty() || l.iter().all(|b| *b == b' ' || *b == b'\r')))
        .collect();
    let last_idx = lines.len().saturating_sub(1);
    for (idx, line) in lines.iter().enumerate() {
        let ln = idx + 1;
        match parse_json(line) {
            Ok(J::Obj(_)) => {}
            Ok(_) => errors.push(format!("line {}: not an object", ln)),
            Err(e) => {
                let s = std::str::from_utf8(line).ok();
                let entry = s.and_then(|t| scan_str_field(t, "entry"));
                let status = s.and_then(|t| scan_str_field(t, "status"));
                broken.push(BrokenLine {
                    line: ln,
                    err: e,
                    entry,
                    status,
                    trailing: idx == last_idx,
                });
            }
        }
    }
    // Second pass: tolerant field scan for parsed lines only (avoids re-parsing 1.3 GB).
    let broken_lines: HashSet<usize> = broken.iter().map(|b| b.line).collect();
    for (idx, line) in lines.iter().enumerate() {
        let ln = idx + 1;
        if broken_lines.contains(&ln) {
            continue;
        }
        let s = match std::str::from_utf8(line) {
            Ok(s) => s,
            Err(_) => continue, // invalid UTF-8 fails parse_json above only if also unparsable; safe here
        };
        let entry = scan_str_field(s, "entry");
        let status = scan_str_field(s, "status");
        let clen = scan_c_len(s);
        match (entry, status) {
            (Some(e), Some(st)) => records.push((e, st, clen)),
            _ => {
                if errors.len() < 25 {
                    errors.push(format!("line {}: missing entry/status field", ln));
                }
            }
        }
    }
    (records, broken, errors)
}

/// Tolerant top-level string-field scan: finds "field":"value" without full parsing.
fn scan_str_field(s: &str, field: &str) -> Option<String> {
    let pat = format!("\"{}\":", field);
    let start = s.find(&pat)? + pat.len();
    let rest = s.get(start..)?;
    let rest = rest.trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => {
                match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'u' => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            hex.push(chars.next()?);
                        }
                        if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                        }
                    }
                    c => out.push(c),
                }
            }
            c => out.push(c),
        }
    }
}

/// Length of the "c" field's decoded value (approximate is fine — we only need a
/// non-trivial-size signal). Decodes escapes exactly like scan_str_field.
fn scan_c_len(s: &str) -> usize {
    let pat = "\"c\":";
    let Some(start) = s.find(pat) else {
        return 0;
    };
    let rest = &s[start + pat.len()..];
    let rest = rest.trim_start();
    if !rest.starts_with('"') {
        return 0;
    }
    let mut n = 0usize;
    let mut chars = rest[1..].chars();
    loop {
        match chars.next() {
            None => break,
            Some('"') => break,
            Some('\\') => {
                n += 1;
                match chars.next() {
                    Some('u') => {
                        for _ in 0..4 {
                            chars.next();
                        }
                        n += 1;
                    }
                    Some(_) => n += 1,
                    None => break,
                }
            }
            Some(_) => n += 1,
        }
    }
    n
}

// ============================== checks ==============================

struct SweepInfo {
    total: u64,
    ok: u64,
    empty: u64,
    timeout: u64,
    failed: u64,
    failures_kept: u64,
    failures_len: usize,
    shard_files: usize,
    shard_records: u64,
    shard_ok: u64,
    parse_errors: Vec<String>,
    dup_entries: Vec<String>,
    ok_entries: HashSet<String>,
}

fn check_exe_sweep(root: &Path) -> (Check, Option<SweepInfo>) {
    let dir = root.join("exe-re-specs/disasm/full-decomp");
    let summary_path = dir.join("decomp-all-summary.json");
    let mut lines = Vec::new();

    let summary = match read_bytes(&summary_path) {
        Ok(b) => match parse_json(&b) {
            Ok(j) => j,
            Err(e) => {
                return (
                    Check {
                        id: "1-exe-sweep",
                        name: "exe saved-C sweep integrity".into(),
                        status: Status::Fail,
                        lines: vec![format!("summary json unparsable: {}", e)],
                    },
                    None,
                )
            }
        },
        Err(e) => {
            return (
                Check {
                    id: "1-exe-sweep",
                    name: "exe saved-C sweep integrity".into(),
                    status: Status::Fail,
                    lines: vec![format!("missing/unreadable {}: {}", summary_path.display(), e)],
                },
                None,
            )
        }
    };

    let total = summary.get("total_functions").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let ok = summary.get("ok").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let empty = summary.get("empty").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let timeout = summary.get("timeout").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let failed = summary.get("failed").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let failures_kept = summary.get("failures_kept").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let failures_len = summary.get("failures").and_then(|v| v.as_arr()).map(|a| a.len()).unwrap_or(0);

    let mut status = Status::Pass;
    if ok + empty + timeout + failed != total {
        status = Status::Fail;
        lines.push(format!(
            "summary arithmetic broken: ok({})+empty({})+timeout({})+failed({}) != total({})",
            ok, empty, timeout, failed, total
        ));
    }
    if failures_len as u64 != failures_kept || failures_kept != timeout + failed {
        status = Status::Fail;
        lines.push(format!(
            "failure accounting broken: failures[]={} failures_kept={} timeout+failed={}",
            failures_len,
            failures_kept,
            timeout + failed
        ));
    }

    let shards = sorted_jsonl(&dir, |n| n.starts_with("decomp-all-") && n.ends_with(".jsonl"));
    let mut shard_records = 0u64;
    let mut shard_ok = 0u64;
    let mut parse_errors: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut dup_entries: Vec<String> = Vec::new();
    let mut ok_entries: HashSet<String> = HashSet::new();

    for sp in &shards {
        let fname = sp.file_name().unwrap_or_default().to_string_lossy().to_string();
        let (records, brk, errs) = parse_shard(sp);
        let mut file_ok = 0u64;
        for (entry, st, _clen) in &records {
            if st == "ok" {
                file_ok += 1;
                if !seen.insert(entry.clone()) && dup_entries.len() < 10 {
                    dup_entries.push(format!("{} (in {})", entry, fname));
                }
                ok_entries.insert(entry.clone());
            }
        }
        shard_records += records.len() as u64;
        shard_ok += file_ok;
        lines.push(format!("{}: {} records, {} ok", fname, records.len(), file_ok));
        for e in errs {
            parse_errors.push(format!("{}: {}", fname, e));
        }
        for b in &brk {
            parse_errors.push(format!(
                "{}: line {} parse error: {}{}",
                fname,
                b.line,
                b.err,
                if b.trailing { " (trailing record)" } else { "" }
            ));
        }
    }

    if !parse_errors.is_empty() {
        status = Status::Fail;
        lines.push(format!("parse/field errors ({}):", parse_errors.len()));
        for e in parse_errors.iter().take(20) {
            lines.push(format!("  {}", e));
        }
    }
    if !dup_entries.is_empty() {
        status = Status::Fail;
        lines.push(format!("duplicate entries across shards ({} shown):", dup_entries.len()));
        for d in &dup_entries {
            lines.push(format!("  {}", d));
        }
    }
    if shard_ok != ok {
        status = Status::Fail;
        lines.push(format!(
            "shard ok-count {} != summary ok {}",
            shard_ok, ok
        ));
    } else {
        lines.push(format!("shard ok-count matches summary: {}", ok));
    }

    (
        Check {
            id: "1-exe-sweep",
            name: "exe saved-C sweep integrity".into(),
            status,
            lines,
        },
        Some(SweepInfo {
            total,
            ok,
            empty,
            timeout,
            failed,
            failures_kept,
            failures_len,
            shard_files: shards.len(),
            shard_records,
            shard_ok,
            parse_errors,
            dup_entries,
            ok_entries,
        }),
    )
}

struct RecoveryInfo {
    banked: Vec<(String, usize)>, // (entry, c_len)
    unique: usize,
    empty_files: Vec<String>,
    errors: Vec<String>,
}

fn check_recovery(root: &Path, sweep: &Option<SweepInfo>) -> (Check, RecoveryInfo) {
    let dir = root.join("exe-re-specs/disasm/full-decomp");
    let shards = sorted_jsonl(&dir, |n| n.contains("recovery") && n.ends_with(".jsonl"));
    let mut lines = Vec::new();
    let mut banked: Vec<(String, usize)> = Vec::new();
    let mut empty_files = Vec::new();
    let mut errors = Vec::new();
    let mut broken: Vec<(String, BrokenLine)> = Vec::new();

    for sp in &shards {
        let fname = sp.file_name().unwrap_or_default().to_string_lossy().to_string();
        let meta = match fs::metadata(sp) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() == 0 {
            empty_files.push(fname);
            continue;
        }
        let (records, brk, errs) = parse_shard(sp);
        let mut ok_n = 0;
        for (entry, st, clen) in records {
            if st == "ok" && clen >= 100 {
                banked.push((entry, clen));
                ok_n += 1;
            }
        }
        lines.push(format!("{}: {} banked (status=ok, c>=100 chars)", fname, ok_n));
        for e in errs {
            errors.push(format!("{}: {}", fname, e));
        }
        for b in brk {
            broken.push((fname.clone(), b));
        }
    }

    // dedupe by entry (keep the largest c_len)
    let mut best: BTreeMap<String, usize> = BTreeMap::new();
    for (e, l) in &banked {
        match best.get(e) {
            Some(&cur) if cur >= *l => {}
            _ => {
                best.insert(e.clone(), *l);
            }
        }
    }
    let unique = best.len();
    lines.push(format!(
        "recovery banked: {} records, {} unique functions (parsed records only)",
        banked.len(),
        unique
    ));
    if !empty_files.is_empty() {
        lines.push(format!("empty recovery shards (0 records, expected for halted runs): {}", empty_files.join(", ")));
    }

    // Adjudicate broken (unparsable) records. A truncated trailing record is benign ONLY
    // when its function is already fully banked from a parsed record; otherwise the
    // coverage claim is overstated. Evidence files are kept as-is in every case.
    let mut broken_notes = Vec::new();
    let mut broken_fails = Vec::new();
    for (fname, b) in &broken {
        let shape = if b.trailing {
            "trailing record — writer killed mid-write"
        } else {
            "mid-file corruption"
        };
        match &b.entry {
            Some(e) if best.contains_key(e) => broken_notes.push(format!(
                "{} line {} ({}): {} — entry {} IS fully banked from a parsed record; no coverage impact; evidence kept as-is",
                fname, b.line, shape, b.err, e
            )),
            Some(e) => broken_fails.push(format!(
                "{} line {} ({}): {} — entry {} is NOT fully banked anywhere: coverage would be overstated by 1",
                fname, b.line, shape, b.err, e
            )),
            None => broken_fails.push(format!(
                "{} line {} ({}): {} — entry unrecoverable: cannot adjudicate",
                fname, b.line, shape, b.err
            )),
        }
    }

    // cross-check: recovered functions must NOT be in the main sweep's ok set
    let mut overlap = Vec::new();
    if let Some(sw) = sweep {
        for e in best.keys() {
            if sw.ok_entries.contains(e) && overlap.len() < 10 {
                overlap.push(e.clone());
            }
        }
    }
    let mut status = Status::Pass;
    if !broken_fails.is_empty() || !errors.is_empty() || !overlap.is_empty() {
        status = Status::Fail;
    } else if !broken_notes.is_empty() {
        status = Status::Warn;
    }
    if !broken_fails.is_empty() {
        lines.push(format!("unbanked/unadjudicated broken records: {}", broken_fails.len()));
        for f in broken_fails.iter().take(10) {
            lines.push(format!("  {}", f));
        }
    }
    if !broken_notes.is_empty() {
        lines.push(format!(
            "broken records adjudicated — no coverage impact: {}",
            broken_notes.len()
        ));
        for n in broken_notes.iter().take(10) {
            lines.push(format!("  {}", n));
        }
    }
    if !errors.is_empty() {
        lines.push(format!("parse errors: {}", errors.len()));
        for e in errors.iter().take(10) {
            lines.push(format!("  {}", e));
        }
    }
    if !overlap.is_empty() {
        lines.push(format!(
            "recovered entries ALSO in main ok-shards (double-count risk): {}",
            overlap.join(", ")
        ));
    }

    (
        Check {
            id: "2-recovery",
            name: "recovery-shard integrity".into(),
            status,
            lines,
        },
        RecoveryInfo {
            banked,
            unique,
            empty_files,
            errors,
        },
    )
}

/// Extract every "232,8xx" / "232xxx" coverage number from a text, with line numbers.
fn extract_coverage_numbers(text: &str) -> Vec<(usize, u32)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut line = 1usize;
    let mut i = 0usize;
    while i + 3 <= b.len() {
        if b[i] == b'\n' {
            line += 1;
        }
        if b[i] == b'2' && i + 5 <= b.len() && b[i + 1] == b'3' && b[i + 2] == b'2' {
            let prev_digit = i > 0 && b[i - 1].is_ascii_digit();
            if !prev_digit {
                let mut j = i + 3;
                if j < b.len() && (b[j] == b',' || b[j] == b'.') {
                    j += 1; // optional thousands separator: "232,874" == "232874"
                }
                if j + 3 <= b.len()
                    && b[j].is_ascii_digit()
                    && b[j + 1].is_ascii_digit()
                    && b[j + 2].is_ascii_digit()
                {
                    let after = if j + 3 < b.len() { b[j + 3] } else { 0 };
                    if !after.is_ascii_digit() {
                        let digits = [b[j], b[j + 1], b[j + 2]];
                        let v = 232_000
                            + (digits[0] - b'0') as u32 * 100
                            + (digits[1] - b'0') as u32 * 10
                            + (digits[2] - b'0') as u32;
                        out.push((line, v));
                        i = j + 2; // continue scanning past the matched digits
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out
}

fn check_doc_numbers(root: &Path, sweep: &Option<SweepInfo>, rec: &RecoveryInfo) -> Check {
    let mut lines = Vec::new();
    let (total, ok, expected_current) = match sweep {
        Some(s) => {
            // recovered functions are disjoint from the sweep's ok set (verified in check 2)
            (s.total, s.ok, s.ok + rec.unique as u64)
        }
        None => return Check {
            id: "3-doc-numbers",
            name: "coverage-number consistency".into(),
            status: Status::Fail,
            lines: vec!["no sweep summary — cannot compute expected coverage".into()],
        },
    };

    // allowed set: total, every cumulative coverage state ok..ok+unique_new, and the
    // post-ae8d20 projection expected_current+1
    let mut allowed: HashSet<u32> = HashSet::new();
    allowed.insert(total as u32);
    for k in 0..=rec.unique {
        allowed.insert((ok + k as u64) as u32);
    }
    allowed.insert((expected_current + 1) as u32);
    lines.push(format!(
        "expected coverage: {}/{} (sweep ok {} + {} recovered); allowed numbers: total + {}..={} + projection {}",
        expected_current, total, ok, rec.unique, ok, expected_current, expected_current + 1
    ));

    // scan md files: root, docs/, exe-re-specs/, exe-re-specs/disasm/, .qwen/skills/
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(root) {
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                files.push(p);
            }
        }
    }
    for sub in ["docs", "exe-re-specs", "exe-re-specs/disasm"] {
        if let Ok(rd) = fs::read_dir(root.join(sub)) {
            for e in rd.filter_map(|e| e.ok()) {
                let p = e.path();
                if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                    files.push(p);
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(root.join(".qwen/skills")) {
        for e in rd.filter_map(|e| e.ok()) {
            let sk = e.path().join("SKILL.md");
            if sk.is_file() {
                files.push(sk);
            }
        }
    }
    files.sort();

    let mut bad: Vec<String> = Vec::new();
    let mut live_docs_missing = Vec::new();
    for f in &files {
        let text = match read_str(f) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let rel = f
            .strip_prefix(root)
            .unwrap_or(f)
            .to_string_lossy()
            .to_string();
        let nums = extract_coverage_numbers(&text);
        for (ln, v) in &nums {
            if !allowed.contains(&v) {
                bad.push(format!("{}:{} → {} (not an allowed coverage number)", rel, ln, v));
            }
        }
        // live-state docs must state the current coverage
        if matches!(rel.as_str(), "AGENTS.md" | "README.md" | "RE-STEP-TRACKER.md") {
            if !nums.iter().any(|(_, v)| *v == expected_current as u32) {
                live_docs_missing.push(rel);
            }
        }
    }

    let mut status = Status::Pass;
    if !bad.is_empty() {
        status = Status::Fail;
        lines.push(format!("stale/unknown coverage numbers ({}):", bad.len()));
        for b in bad.iter().take(30) {
            lines.push(format!("  {}", b));
        }
    } else {
        lines.push("every coverage number in every doc is an allowed state".into());
    }
    if !live_docs_missing.is_empty() {
        status = Status::Fail;
        lines.push(format!(
            "live-state docs do NOT state the current coverage ({}): {}",
            expected_current,
            live_docs_missing.join(", ")
        ));
    }

    Check {
        id: "3-doc-numbers",
        name: "coverage-number consistency".into(),
        status,
        lines,
    }
}

fn check_dll_sweeps(root: &Path) -> Check {
    let dir = root.join("exe-re-specs/disasm/dll-decomp");
    let mut lines = Vec::new();
    let mut status = Status::Pass;
    let mut dirs_with_summary = 0;
    let mut mismatches: Vec<String> = Vec::new();
    let mut parse_errs: Vec<String> = Vec::new();

    let subdirs: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(rd) => {
            let mut v: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            v.sort();
            v
        }
        Err(e) => {
            return Check {
                id: "4-dll-sweeps",
                name: "DLL sweep integrity".into(),
                status: Status::Fail,
                lines: vec![format!("cannot read {}: {}", dir.display(), e)],
            }
        }
    };

    for d in &subdirs {
        let name = d.file_name().unwrap_or_default().to_string_lossy().to_string();
        let sp = d.join("decomp-all-summary.json");
        if !sp.is_file() {
            continue; // dirs without a summary (import-only?) — skipped, counted below
        }
        dirs_with_summary += 1;
        let summary = match read_bytes(&sp)
            .map_err(|e| e.to_string())
            .and_then(|b| parse_json(&b).map_err(|e| e.to_string()))
        {
            Ok(j) => j,
            Err(e) => {
                parse_errs.push(format!("{}: summary unparsable: {}", name, e));
                continue;
            }
        };
        let ok = summary.get("ok").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        let shards = sorted_jsonl(d, |n| n.starts_with("decomp-all-") && n.ends_with(".jsonl"));
        let mut shard_ok = 0u64;
        for sh in &shards {
            let (records, brk, errs) = parse_shard(sh);
            shard_ok += records.iter().filter(|(_, st, _)| st == "ok").count() as u64;
            for e in errs {
                parse_errs.push(format!("{}: {}", name, e));
            }
            for b in &brk {
                parse_errs.push(format!(
                    "{}: {} line {} parse error: {}{}",
                    name,
                    sh.file_name().unwrap_or_default().to_string_lossy(),
                    b.line,
                    b.err,
                    if b.trailing { " (trailing record)" } else { "" }
                ));
            }
        }
        if shard_ok != ok {
            mismatches.push(format!("{}: shard ok {} != summary ok {}", name, shard_ok, ok));
        }
    }

    lines.push(format!("{} DLL dirs with summaries verified", dirs_with_summary));
    if !parse_errs.is_empty() {
        status = Status::Fail;
        lines.push(format!("parse errors ({}):", parse_errs.len()));
        for e in parse_errs.iter().take(15) {
            lines.push(format!("  {}", e));
        }
    }
    if !mismatches.is_empty() {
        status = Status::Fail;
        lines.push(format!("ok-count mismatches ({}):", mismatches.len()));
        for m in &mismatches {
            lines.push(format!("  {}", m));
        }
    }

    Check {
        id: "4-dll-sweeps",
        name: "DLL sweep integrity".into(),
        status,
        lines,
    }
}

fn check_index_completeness(root: &Path) -> Check {
    let mut lines = Vec::new();
    let mut status = Status::Pass;
    let mut missing_slices: Vec<String> = Vec::new();
    let mut missing_tools: Vec<String> = Vec::new();

    let index = read_str(&root.join("docs/00-INDEX.md")).unwrap_or_default();
    if let Ok(rd) = fs::read_dir(root.join("exe-re-specs")) {
        let mut slices: Vec<String> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .map(|n| {
                            let n = n.to_string_lossy().to_string();
                            n.starts_with("slice") && n.ends_with(".md")
                        })
                        .unwrap_or(false)
            })
            .filter_map(|p| Some(p.file_name()?.to_string_lossy().to_string()))
            .collect();
        slices.sort();
        for s in &slices {
            if !index.contains(s) {
                missing_slices.push(s.clone());
            }
        }
        lines.push(format!("{} slice specs checked against 00-INDEX", slices.len()));
    }

    let tooling = read_str(&root.join("docs/40-TOOLING.md")).unwrap_or_default();
    if let Ok(rd) = fs::read_dir(root.join("scripts")) {
        let mut tools: Vec<String> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| Some(e.file_name().to_string_lossy().to_string()))
            .collect();
        tools.sort();
        for t in &tools {
            if !tooling.contains(t) {
                missing_tools.push(t.clone());
            }
        }
        lines.push(format!("{} scripts/ entries checked against 40-TOOLING", tools.len()));
    }

    if !missing_slices.is_empty() {
        status = Status::Fail;
        lines.push(format!("slices NOT in 00-INDEX: {}", missing_slices.join(", ")));
    }
    if !missing_tools.is_empty() {
        status = Status::Fail;
        lines.push(format!(
            "scripts/ entries NOT in 40-TOOLING: {}",
            missing_tools.join(", ")
        ));
    }

    Check {
        id: "5-index",
        name: "index completeness (slices + tooling)".into(),
        status,
        lines,
    }
}

fn check_evidence_refs(root: &Path) -> Check {
    let mut lines = Vec::new();
    let mut status = Status::Pass;

    // build the set of every file name under exe-re-specs/disasm/ (recursive)
    let disasm = root.join("exe-re-specs/disasm");
    let mut available: HashSet<String> = HashSet::new();
    fn walk(dir: &Path, out: &mut HashSet<String>) {
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.filter_map(|e| e.ok()) {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if let Some(n) = p.file_name() {
                    out.insert(n.to_string_lossy().to_string());
                }
            }
        }
    }
    walk(&disasm, &mut available);

    // scan docs that cite stage files
    let mut sources: Vec<PathBuf> = Vec::new();
    for sub in ["exe-re-specs", "exe-re-specs/disasm"] {
        if let Ok(rd) = fs::read_dir(root.join(sub)) {
            for e in rd.filter_map(|e| e.ok()) {
                let p = e.path();
                if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                    sources.push(p);
                }
            }
        }
    }
    sources.sort();

    let mut missing: Vec<String> = Vec::new();
    let mut annotated: Vec<String> = Vec::new();
    let mut cited = 0usize;
    for f in &sources {
        let text = match read_str(f) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let rel = f
            .strip_prefix(root)
            .unwrap_or(f)
            .to_string_lossy()
            .to_string();
        let b = text.as_bytes();
        let mut i = 0usize;
        while i < b.len() {
            // find "stage" followed by a digit
            if b[i] == b's'
                && i + 5 < b.len()
                && &b[i..i + 5] == b"stage"
                && b[i + 5].is_ascii_digit()
            {
                let mut j = i + 5;
                while j < b.len()
                    && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_' || b[j] == b'-')
                {
                    j += 1;
                }
                let token = &text[i..j.min(text.len())];
                if token.ends_with(".json") || token.ends_with(".jsonl") {
                    cited += 1;
                    if !available.contains(token) {
                        // A missing citation is an explained absence (INFO, not FAIL) only when
                        // the SAME line explicitly annotates it as never-written/PLANNED — e.g. a
                        // halted run whose planned output was never produced. The gate stays green
                        // but the report still lists every annotated absence, so nothing is silent.
                        let line_start = text[..i].rfind('\n').map(|p| p + 1).unwrap_or(0);
                        let line_end = text[i..].find('\n').map(|p| i + p).unwrap_or(text.len());
                        let ctx = &text[line_start..line_end];
                        let explained = ctx.contains("never written")
                            || ctx.contains("PLANNED")
                            || ctx.contains("not written")
                            || ctx.contains("not produced");
                        if explained {
                            annotated.push(format!("{} cites {} (annotated: not written)", rel, token));
                        } else {
                            missing.push(format!("{} cites {} (not found under disasm/)", rel, token));
                        }
                    }
                }
                i = j;
                continue;
            }
            i += 1;
        }
    }

    lines.push(format!("{} stageN citations checked", cited));
    if !missing.is_empty() {
        status = Status::Fail;
        lines.push(format!("missing evidence files ({}):", missing.len()));
        for m in missing.iter().take(30) {
            lines.push(format!("  {}", m));
        }
    }
    if !annotated.is_empty() {
        if status == Status::Pass {
            status = Status::Info;
        }
        lines.push(format!(
            "explained absences ({}): citations annotated in-doc as never-written/PLANNED",
            annotated.len()
        ));
        for a in annotated.iter().take(30) {
            lines.push(format!("  {}", a));
        }
    }

    Check {
        id: "6-evidence-refs",
        name: "evidence citations resolve".into(),
        status,
        lines,
    }
}

fn check_gitignore(root: &Path) -> Check {
    let required = [
        ".ghidra-cache/",
        "ghidra-db",
        "pak-test/",
        "**/target/",
        "ghidra-db-dlls/",
        "ghidra-12.2-scratch/",
        "ghidra-12.2-dl/",
        "!.qwen/skills/",
    ];
    let mut lines = Vec::new();
    let text = match read_str(&root.join(".gitignore")) {
        Ok(t) => t,
        Err(e) => {
            return Check {
                id: "7-gitignore",
                name: "gitignore hygiene".into(),
                status: Status::Fail,
                lines: vec![format!("cannot read .gitignore: {}", e)],
            }
        }
    };
    let mut missing: Vec<&str> = Vec::new();
    for r in required {
        if !text.lines().any(|l| l.trim() == r) {
            missing.push(r);
        }
    }
    let mut status = Status::Pass;
    lines.push(format!("{} required ignore entries", required.len()));
    if !missing.is_empty() {
        status = Status::Fail;
        lines.push(format!("MISSING: {}", missing.join(", ")));
    }
    Check {
        id: "7-gitignore",
        name: "gitignore hygiene".into(),
        status,
        lines,
    }
}

fn check_push_readiness(root: &Path) -> Check {
    let mut lines = Vec::new();
    let out = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output();
    let out = match out {
        Ok(o) if o.status.success() => o,
        _ => {
            return Check {
                id: "8-push-readiness",
                name: "push-readiness (>100 MiB tracked files)".into(),
                status: Status::Warn,
                lines: vec!["git unavailable — skipped (run on a git checkout)".into()],
            }
        }
    };
    let mut hazards: Vec<(String, u64)> = Vec::new();
    let mut near: Vec<(String, u64)> = Vec::new();
    let limit = 100u64 * 1024 * 1024;
    let near_limit = 95u64 * 1024 * 1024;
    for path in out.stdout.split(|b| *b == 0) {
        if path.is_empty() {
            continue;
        }
        let p = root.join(Path::new(std::str::from_utf8(path).unwrap_or_default()));
        if let Ok(m) = fs::metadata(&p) {
            let sz = m.len();
            if sz > limit {
                hazards.push((
                    std::str::from_utf8(path).unwrap_or("?").to_string(),
                    sz,
                ));
            } else if sz >= near_limit {
                near.push((
                    std::str::from_utf8(path).unwrap_or("?").to_string(),
                    sz,
                ));
            }
        }
    }
    let mut status = Status::Pass;
    if !hazards.is_empty() {
        status = Status::Warn; // expected until the push decision — listed, not failed
        lines.push(format!(
            "{} tracked file(s) exceed GitHub's 100 MiB limit (push-time hazards):",
            hazards.len()
        ));
        for (n, s) in &hazards {
            lines.push(format!("  {} ({:.1} MiB)", n, *s as f64 / 1048576.0));
        }
    }
    if !near.is_empty() {
        lines.push(format!(
            "{} tracked file(s) within 5 MiB of the limit (watch at push time):",
            near.len()
        ));
        for (n, s) in &near {
            lines.push(format!("  {} ({:.1} MiB)", n, *s as f64 / 1048576.0));
        }
    }
    if hazards.is_empty() && near.is_empty() {
        lines.push("no tracked file near the 100 MiB limit".into());
    }
    Check {
        id: "8-push-readiness",
        name: "push-readiness (>100 MiB tracked files)".into(),
        status,
        lines,
    }
}

// ============================== main ==============================

fn find_repo_root(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start.to_path_buf());
    while let Some(d) = cur {
        if d.join("AGENTS.md").is_file() {
            return Some(d);
        }
        cur = d.parent().map(|p| p.to_path_buf());
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut work_dir: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                if i + 1 < args.len() {
                    out_path = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                } else {
                    eprintln!("--out requires a path");
                    std::process::exit(2);
                }
            }
            a if !a.starts_with("--") => {
                work_dir = Some(PathBuf::from(a));
            }
            a => {
                eprintln!("unknown argument: {}", a);
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let start = work_dir.unwrap_or_else(|| std::env::current_dir().unwrap());
    let root = match find_repo_root(&start) {
        Some(r) => r,
        None => {
            eprintln!(
                "doc-check: no AGENTS.md found at or above {} — is this the repo root?",
                start.display()
            );
            std::process::exit(2);
        }
    };

    println!("doc-check — consistency gate for {}", root.display());
    println!();

    let (c1, sweep) = check_exe_sweep(&root);
    let (c2, rec) = check_recovery(&root, &sweep);
    let c3 = check_doc_numbers(&root, &sweep, &rec);
    let c4 = check_dll_sweeps(&root);
    let c5 = check_index_completeness(&root);
    let c6 = check_evidence_refs(&root);
    let c7 = check_gitignore(&root);
    let c8 = check_push_readiness(&root);

    let checks = vec![c1, c2, c3, c4, c5, c6, c7, c8];
    let mut fails = 0;
    let mut warns = 0;
    let mut infos = 0;
    for c in &checks {
        println!("[{}] {} — {}", c.status.tag(), c.id, c.name);
        for l in &c.lines {
            println!("    {}", l);
        }
        match c.status {
            Status::Fail => fails += 1,
            Status::Warn => warns += 1,
            Status::Info => infos += 1,
            Status::Pass => {}
        }
    }

    // write the JSON report
    let out = out_path.unwrap_or_else(|| root.join("exe-re-specs/disasm/doc-check-report.json"));
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (total, ok, expected_current) = match &sweep {
        Some(s) => (s.total, s.ok, s.ok + rec.unique as u64),
        None => (0, 0, 0),
    };
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str(&format!("  \"generated_unix\": {},\n", epoch));
    json.push_str(&format!(
        "  \"repo_root\": \"{}\",\n",
        json_escape(&root.to_string_lossy())
    ));
    json.push_str("  \"coverage\": {\n");
    json.push_str(&format!("    \"total_functions\": {},\n", total));
    json.push_str(&format!("    \"sweep_ok\": {},\n", ok));
    json.push_str(&format!("    \"recovered_unique\": {},\n", rec.unique));
    json.push_str(&format!("    \"expected_current\": {}\n", expected_current));
    json.push_str("  },\n");
    json.push_str("  \"checks\": [\n");
    for (k, c) in checks.iter().enumerate() {
        json.push_str("    {\n");
        json.push_str(&format!("      \"id\": \"{}\",\n", c.id));
        json.push_str(&format!("      \"name\": \"{}\",\n", json_escape(&c.name)));
        json.push_str(&format!("      \"status\": \"{}\",\n", c.status.tag()));
        json.push_str("      \"details\": [\n");
        for (j, l) in c.lines.iter().enumerate() {
            json.push_str(&format!("        \"{}\"{}", json_escape(l), if j + 1 < c.lines.len() { "," } else { "" }));
            json.push('\n');
        }
        json.push_str("      ]\n");
        json.push_str(if k + 1 < checks.len() { "    },\n" } else { "    }\n" });
    }
    json.push_str("  ],\n");
    json.push_str(&format!(
        "  \"overall\": \"{}\"\n",
        if fails > 0 { "FAIL" } else { "PASS" }
    ));
    json.push_str("}\n");
    if let Err(e) = fs::write(&out, json) {
        eprintln!("doc-check: cannot write report to {}: {}", out.display(), e);
    }

    println!();
    let info_note = if infos > 0 {
        format!(", {} INFO", infos)
    } else {
        String::new()
    };
    println!(
        "{} — {} checks, {} FAIL, {} WARN{} — report: {}",
        if fails > 0 { "RESULT: FAIL" } else { "RESULT: PASS" },
        checks.len(),
        fails,
        warns,
        info_note,
        out.display()
    );
    if fails > 0 {
        std::process::exit(1);
    }
}