// unsec-parse: the UN perf flush in mods/PvEDirector/Scripts/main.lua wrote its numbers with
// f:write(fmt, ...), which concatenates instead of formatting, so bridge/unsec.log holds glued
// number runs (N, A..J back to back). This splits each run back into its 11 Lua-written numbers:
// a token is valid iff Lua's tostring (which is C "%.14g") would have produced exactly it.
// Temporary tooling for the 2026-12-24 raid fps bisect; delete with the temp timers.
use std::fs;

const SEG: [&str; 10] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"];

// Lua 5.4 tostring() for floats is C "%.14g": 14 significant digits, trailing zeros
// stripped, fixed notation while the exponent is in [-4, 14). This log never leaves that
// range, so anything outside it is rejected outright.
fn lua_g(f: f64) -> String {
    if f == 0.0 {
        return "0".to_string();
    }
    let e = f.abs().log10().floor() as i32;
    if e < -4 || e >= 14 {
        return String::new();
    }
    let dec = (13 - e).max(0) as usize;
    let s = format!("{:.*}", dec, f);
    let s = s.trim_end_matches('0');
    let s = s.trim_end_matches('.');
    s.to_string()
}

fn lua_num_ok(t: &str) -> bool {
    if t.is_empty() {
        return false;
    }
    match t.parse::<f64>() {
        Ok(f) => !lua_g(f).is_empty() && lua_g(f) == t,
        Err(_) => false,
    }
}

fn dfs(s: &str, need: usize, cur: &mut Vec<String>, out: &mut Vec<Vec<String>>, max_keep: usize) {
    if out.len() >= max_keep {
        return;
    }
    if need == 0 {
        if s.is_empty() {
            out.push(cur.clone());
        }
        return;
    }
    let max = s.len().min(24);
    for l in (1..=max).rev() {
        let t = &s[..l];
        if !lua_num_ok(t) {
            continue;
        }
        cur.push(t.to_string());
        dfs(&s[l..], need - 1, cur, out, max_keep);
        cur.pop();
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "bridge/unsec.log".to_string());
    let body = fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("read {path}: {e}");
        std::process::exit(1);
    });
    let mut unparsed = 0;
    for (li, line) in body.lines().enumerate() {
        // Each write emitted "<fmt>\n<numbers>"; a physical line is either pure fmt
        // (starts with '[') or "<numbers><fmt>".
        let nums = match line.find('[') {
            Some(i) => &line[..i],
            None => line,
        };
        if nums.is_empty() {
            continue;
        }
        let mut all: Vec<Vec<String>> = Vec::new();
        dfs(nums, 11, &mut Vec::new(), &mut all, 8);
        if all.is_empty() {
            unparsed += 1;
            println!("line {li}: UNPARSED {nums}");
            continue;
        }
        println!("line {li}: {} split(s)", all.len());
        for sp in &all {
            let n: f64 = sp[0].parse().unwrap_or(0.0);
            let vals: Vec<f64> = sp[1..].iter().map(|s| s.parse().unwrap_or(0.0)).collect();
            let (mi, &mv) = vals
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .unwrap();
            let row: Vec<String> = SEG
                .iter()
                .zip(vals.iter())
                .map(|(name, v)| format!("{name}={v:.1}"))
                .collect();
            println!(
                "  N={n:.0} | {} | max {} ({mv:.1} ms)",
                row.join(" "),
                SEG[mi]
            );
        }
    }
    if unparsed > 0 {
        println!("({unparsed} unparsed lines)");
    }
}