// jsonx — std-only JSON reader for RE evidence files.
//
// Loads a .json file (typically a ghidra-query or native_names output), runs a
// jq-style path query, and prints the matching value(s) as compact JSON or raw
// text. Replaces ad-hoc Python glue so all analysis tooling stays Rust.
//
// Query syntax (dot-separated path, leading '.' optional):
//   .field              -> value of "field" in an object
//   .a.b                -> nested object field
//   .results[0]         -> index into an array (numeric segment)
//   .results[0].name    -> combined
//   results[0].decompile (no leading dot also accepted)
//
// Output:
//   - String values are printed raw (unquoted), one per line.
//   - Non-string values are printed as compact JSON.
//   - If the query resolves to nothing, prints "(null)" and exits 1.
//
// Read-only: the input file is never modified.

use std::env;
use std::fs;
use std::process::exit;

// ---- JSON value model ----

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        if let Json::Obj(pairs) = self {
            pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
        } else {
            None
        }
    }
    fn index(&self, i: usize) -> Option<&Json> {
        if let Json::Arr(items) = self {
            items.get(i)
        } else {
            None
        }
    }
}

// ---- Parser ----

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Parser { b: s.as_bytes(), i: 0 }
    }

    fn ws(&mut self) {
        while self.i < self.b.len() {
            match self.b[self.i] {
                b' ' | b'\t' | b'\n' | b'\r' => self.i += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.i).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        let c = self.peek().ok_or("unexpected EOF")?;
        match c {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(Json::Str),
            b't' => self.parse_lit("true", Json::Bool(true)),
            b'f' => self.parse_lit("false", Json::Bool(false)),
            b'n' => self.parse_lit("null", Json::Null),
            _ => self.parse_num(),
        }
    }

    fn parse_lit(&mut self, lit: &str, v: Json) -> Result<Json, String> {
        for &ch in lit.as_bytes() {
            if self.peek() != Some(ch) {
                return Err(format!("expected '{}'", lit));
            }
            self.i += 1;
        }
        Ok(v)
    }

    fn parse_num(&mut self) -> Result<Json, String> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let mut seen_digit = false;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c.is_ascii_digit() {
                seen_digit = true;
                self.i += 1;
            } else if c == b'.' || c == b'e' || c == b'E' || c == b'+' || c == b'-' {
                self.i += 1;
            } else {
                break;
            }
        }
        if !seen_digit {
            return Err("invalid number".into());
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|e| e.to_string())?;
        s.parse::<f64>().map(Json::Num).map_err(|e| e.to_string())
    }

    fn parse_str(&mut self) -> Result<String, String> {
        // assumes current char is '"'
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let e = self.peek().ok_or("EOF in escape")?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let cp = self.parse_hex4()?;
                            // handle surrogate pairs
                            if (0xD800..0xDC00).contains(&cp) {
                                if self.peek() == Some(b'\\') {
                                    self.i += 1;
                                    if self.peek() == Some(b'u') {
                                        self.i += 1;
                                        let lo = self.parse_hex4()?;
                                        let combined = 0x10000
                                            + (((cp as u32 - 0xD800) as u32) << 10)
                                            + (lo as u32 - 0xDC00);
                                        if let Some(ch) = char::from_u32(combined) {
                                            out.push(ch);
                                        }
                                        continue;
                                    }
                                }
                            }
                            if let Some(ch) = char::from_u32(cp as u32) {
                                out.push(ch);
                            }
                        }
                        _ => return Err("invalid escape".into()),
                    }
                }
                _ => {
                    // multi-byte UTF-8: copy raw bytes
                    if c < 0x80 {
                        out.push(c as char);
                    } else {
                        // gather the full sequence
                        let mut seq = vec![c];
                        let extra = if c >= 0xF0 {
                            3
                        } else if c >= 0xE0 {
                            2
                        } else {
                            1
                        };
                        for _ in 0..extra {
                            if let Some(n) = self.b.get(self.i) {
                                seq.push(*n);
                                self.i += 1;
                            }
                        }
                        if let Ok(s) = std::str::from_utf8(&seq) {
                            out.push_str(s);
                        }
                    }
                }
            }
        }
        Err("unterminated string".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let start = self.i;
        for _ in 0..4 {
            if self.peek().is_none() {
                return Err("EOF in \\u".into());
            }
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|e| e.to_string())?;
        u16::from_str_radix(s, 16).map_err(|e| e.to_string())
    }

    fn parse_arr(&mut self) -> Result<Json, String> {
        self.i += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                }
                Some(b']') => {
                    self.i += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("expected , or ] in array".into()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<Json, String> {
        self.i += 1; // '{'
        let mut pairs = Vec::new();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(Json::Obj(pairs));
        }
        loop {
            self.ws();
            if self.peek() != Some(b'"') {
                return Err("expected string key".into());
            }
            let k = self.parse_str()?;
            self.ws();
            if self.peek() != Some(b':') {
                return Err("expected : after key".into());
            }
            self.i += 1;
            let v = self.parse_value()?;
            pairs.push((k, v));
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                }
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Json::Obj(pairs));
                }
                _ => return Err("expected , or } in object".into()),
            }
        }
    }
}

// ---- Output ----

fn to_compact(v: &Json) -> String {
    match v {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Num(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{}", n)
            }
        }
        Json::Str(s) => format!("\"{}\"", s),
        Json::Arr(items) => {
            let inner: Vec<String> = items.iter().map(to_compact).collect();
            format!("[{}]", inner.join(","))
        }
        Json::Obj(pairs) => {
            let inner: Vec<String> = pairs
                .iter()
                .map(|(k, v)| format!("\"{}\":{}", k, to_compact(v)))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
    }
}

// Write one line to stdout, tolerating a closed pipe (e.g. `jsonx ... | head`):
// a broken pipe is a normal end-of-consumer condition, not an error to panic on.
fn emit(line: &str) {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut h = stdout.lock();
    let _ = h.write_all(line.as_bytes());
    let _ = h.write_all(b"\n");
    let _ = h.flush();
}

fn print_value(v: &Json) {
    match v {
        Json::Str(s) => emit(s),
        other => emit(&to_compact(other)),
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: jsonx <file.json> <query>");
        eprintln!("  query: .field / .a.b / .results[0] / .results[0].name");
        eprintln!("  (leading dot optional)");
        exit(2);
    }
    let path = &args[1];
    let query = args[2].trim().trim_start_matches('.').to_string();

    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("jsonx: cannot read {}: {}", path, e);
            exit(1);
        }
    };

    let mut parser = Parser::new(&text);
    let root = match parser.parse_value() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("jsonx: parse error in {}: {}", path, e);
            exit(1);
        }
    };

    // Split query into segments.
    let mut segments: Vec<String> = Vec::new();
    let mut cur = String::new();
    let bytes: Vec<char> = query.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            '.' => {
                if !cur.is_empty() {
                    segments.push(cur.clone());
                    cur.clear();
                }
                i += 1;
            }
            '[' => {
                if !cur.is_empty() {
                    segments.push(cur.clone());
                    cur.clear();
                }
                // read until ']'
                i += 1;
                let mut idx = String::new();
                while i < bytes.len() && bytes[i] != ']' {
                    idx.push(bytes[i]);
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1; // ']'
                }
                segments.push(format!("#{}", idx));
            }
            c => {
                cur.push(c);
                i += 1;
            }
        }
    }
    if !cur.is_empty() {
        segments.push(cur);
    }

    // Walk the path.
    let mut node: &Json = &root;
    let mut matched = true;
    for seg in &segments {
        if seg.starts_with('#') {
            let idx_str = &seg[1..];
            match idx_str.parse::<usize>() {
                Ok(n) => match node.index(n) {
                    Some(next) => node = next,
                    None => {
                        matched = false;
                        break;
                    }
                },
                Err(_) => {
                    eprintln!("jsonx: bad index '{}'", idx_str);
                    exit(1);
                }
            }
        } else {
            match node.get(seg) {
                Some(next) => node = next,
                None => {
                    matched = false;
                    break;
                }
            }
        }
    }

    if !matched {
        emit("(null)");
        exit(1);
    }

    print_value(node);
}