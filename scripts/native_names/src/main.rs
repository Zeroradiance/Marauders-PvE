// native_names — PE name->VA locator.
//
// Scans a Windows PE (read-only) for one or more name strings (ASCII and
// UTF-16LE) and reports the virtual address of each occurrence. This is the
// missing "name -> address" bridge: SUBSYSTEM-MAP lists native class/function
// names but no addresses, and ghidra-query can only resolve by address /
// Ghidra symbol / pointer-table. Feed the emitted VAs to ghidra-query (data
// mode) to pull xrefs_to and follow a name into real code.
//
// std-only. The binary is opened read-only and never modified.

use std::env;
use std::fs;
use std::process::exit;

#[derive(Debug, Clone)]
struct Section {
    name: String,
    virtual_size: u32,
    virtual_address: u32,
    size_of_raw_data: u32,
    pointer_to_raw_data: u32,
    characteristics: u32,
}

#[derive(Debug)]
struct Pe {
    image_base: u64,
    sections: Vec<Section>,
}

#[derive(Debug, Clone)]
struct Hit {
    target: String,
    va: u64,
    rva: u64,
    file_offset: u64,
    section: String,
    encoding: &'static str,
    exact: bool, // string starts at a boundary (preceded by 0x00) vs mid-buffer
}

fn rd_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn rd_u64(b: &[u8], o: usize) -> u64 {
    let mut v = 0u64;
    let mut i = 0;
    while i < 8 {
        v |= (b[o + i] as u64) << (8 * i);
        i += 1;
    }
    v
}

fn parse_pe(data: &[u8]) -> Result<Pe, String> {
    if data.len() < 0x40 {
        return Err("file too small for DOS header".into());
    }
    if &data[0..2] != b"MZ" {
        return Err("not a PE (no MZ)".into());
    }
    let lfanew = rd_u32(data, 0x3c) as usize;
    if lfanew + 24 > data.len() {
        return Err("e_lfanew out of range".into());
    }
    if &data[lfanew..lfanew + 4] != b"PE\0\0" {
        return Err("no PE signature at e_lfanew".into());
    }
    let coff = lfanew + 4;
    let num_sections = rd_u16(data, coff + 2) as usize;
    let size_opt = rd_u16(data, coff + 16) as usize;
    let opt = coff + 20;
    if opt + 24 > data.len() {
        return Err("optional header out of range".into());
    }
    let magic = rd_u16(data, opt);
    // PE32+ (0x20b): ImageBase is 8 bytes at optional-header offset 24.
    // PE32  (0x10b): ImageBase is 4 bytes at offset 28.
    let image_base = if magic == 0x20b {
        rd_u64(data, opt + 24)
    } else if magic == 0x10b {
        rd_u32(data, opt + 28) as u64
    } else {
        return Err(format!("unsupported optional-header magic {magic:#x}"));
    };

    let sec_table = opt + size_opt;
    let mut sections = Vec::with_capacity(num_sections);
    for i in 0..num_sections {
        let s = sec_table + i * 40;
        if s + 40 > data.len() {
            return Err("section table out of range".into());
        }
        let name_bytes = &data[s..s + 8];
        let name = String::from_utf8_lossy(name_bytes)
            .trim_matches('\0')
            .trim_end_matches(|c: char| c == '\0')
            .to_string();
        sections.push(Section {
            name,
            virtual_size: rd_u32(data, s + 8),
            virtual_address: rd_u32(data, s + 12),
            size_of_raw_data: rd_u32(data, s + 16),
            pointer_to_raw_data: rd_u32(data, s + 20),
            characteristics: rd_u32(data, s + 36),
        });
    }
    Ok(Pe { image_base, sections })
}

// Map a file offset to (rva, section_name). Returns None if the offset is not
// inside a section's raw data.
fn offset_to_rva(pe: &Pe, fo: usize) -> Option<(u64, String)> {
    for s in &pe.sections {
        let start = s.pointer_to_raw_data as usize;
        let len = s.size_of_raw_data as usize;
        if len == 0 {
            continue;
        }
        if fo >= start && fo < start + len {
            let rva = s.virtual_address as u64 + (fo as u64 - start as u64);
            return Some((rva, s.name.clone()));
        }
    }
    None
}

// Find all occurrences of `pat` in `data`. Returns file offsets.
fn find_all(data: &[u8], pat: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if pat.is_empty() || pat.len() > data.len() {
        return out;
    }
    let first = pat[0];
    let mut i = 0usize;
    while i + pat.len() <= data.len() {
        // fast skip to first byte
        if data[i] == first {
            if data[i..i + pat.len()] == *pat {
                out.push(i);
                i += pat.len();
                continue;
            }
        }
        i += 1;
    }
    out
}

fn to_utf16le(s: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len() * 2);
    for c in s.chars() {
        // Names are ASCII in practice; encode as UTF-16 code units.
        let mut buf = [0u16; 2];
        let n = c.encode_utf16(&mut buf);
        for u in n {
            v.push((*u & 0xff) as u8);
            v.push((*u >> 8) as u8);
        }
    }
    v
}

fn main() {
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut exe: Option<String> = None;
    let mut targets: Vec<String> = Vec::new();
    let mut out: Option<String> = None;
    let mut max_per_target: usize = 40;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--targets" | "-t" => {
                i += 1;
                if i >= argv.len() {
                    eprintln!("error: --targets needs a value");
                    exit(2);
                }
                targets = argv[i]
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--out" | "-o" => {
                i += 1;
                if i >= argv.len() {
                    eprintln!("error: --out needs a value");
                    exit(2);
                }
                out = Some(argv[i].clone());
            }
            "--max" => {
                i += 1;
                if i >= argv.len() {
                    eprintln!("error: --max needs a value");
                    exit(2);
                }
                max_per_target = argv[i].parse().unwrap_or(40);
            }
            other => {
                if exe.is_none() && !other.starts_with('-') {
                    exe = Some(other.to_string());
                } else {
                    eprintln!("error: unknown argument: {other}");
                    exit(2);
                }
            }
        }
        i += 1;
    }

    let exe = match exe {
        Some(e) => e,
        None => {
            eprintln!("usage: native_names <exe> --targets \"Name1,Name2,...\" [--out file.json] [--max N]");
            exit(2);
        }
    };
    if targets.is_empty() {
        eprintln!("error: --targets is required (comma-separated names)");
        exit(2);
    }

    let data = match fs::read(&exe) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: read {exe}: {e}");
            exit(1);
        }
    };
    let pe = match parse_pe(&data) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: parse_pe: {e}");
            exit(1);
        }
    };

    eprintln!(
        "native_names: exe={} size={} image_base={:#x} sections={}",
        exe,
        data.len(),
        pe.image_base,
        pe.sections.len()
    );
    for s in &pe.sections {
        eprintln!(
            "  section {:<10} va={:#010x} vsize={:#010x} raw={:#010x} rawsize={:#010x} chars={:#010x}",
            s.name, s.virtual_address, s.virtual_size, s.pointer_to_raw_data, s.size_of_raw_data, s.characteristics
        );
    }

    let mut hits: Vec<Hit> = Vec::new();
    let mut per_target_count: Vec<(String, usize)> = Vec::new();

    for t in &targets {
        let ascii = t.as_bytes().to_vec();
        let utf16 = to_utf16le(t);
        let mut count = 0usize;
        for (pat, enc) in [(&ascii, "ascii"), (&utf16, "utf16")] {
            for off in find_all(&data, pat) {
                let (rva, sec) = match offset_to_rva(&pe, off) {
                    Some(x) => x,
                    None => continue,
                };
                // boundary: is the byte just before the match a 0x00 (string start)?
                let exact = off == 0 || data[off - 1] == 0;
                hits.push(Hit {
                    target: t.clone(),
                    va: pe.image_base + rva,
                    rva,
                    file_offset: off as u64,
                    section: sec,
                    encoding: enc,
                    exact,
                });
                count += 1;
                if count >= max_per_target {
                    break;
                }
            }
            if count >= max_per_target {
                break;
            }
        }
        per_target_count.push((t.clone(), count));
    }

    // Emit JSON.
    let mut j = String::new();
    j.push_str("{\n  \"exe\": \"");
    j.push_str(&exe.replace('\\', "/"));
    j.push_str("\",\n  \"image_base\": \"");
    j.push_str(&format!("{:#x}", pe.image_base));
    j.push_str("\",\n  \"hits\": [\n");
    for (idx, h) in hits.iter().enumerate() {
        if idx > 0 {
            j.push_str(",\n");
        }
        j.push_str("    {\"target\": \"");
        j.push_str(&h.target);
        j.push_str("\", \"va\": \"");
        j.push_str(&format!("{:#x}", h.va));
        j.push_str("\", \"rva\": \"");
        j.push_str(&format!("{:#x}", h.rva));
        j.push_str("\", \"file_offset\": ");
        j.push_str(&h.file_offset.to_string());
        j.push_str(", \"section\": \"");
        j.push_str(&h.section);
        j.push_str("\", \"encoding\": \"");
        j.push_str(h.encoding);
        j.push_str("\", \"exact\": ");
        j.push_str(if h.exact { "true" } else { "false" });
        j.push_str(" }");
    }
    j.push_str("\n  ]\n}\n");

    match &out {
        Some(p) => {
            if let Err(e) = fs::write(p, &j) {
                eprintln!("error: write {p}: {e}");
                exit(1);
            }
            eprintln!("native_names: wrote {} hits to {}", hits.len(), p);
        }
        None => print!("{}", j),
    }

    // Summary to stderr.
    eprintln!("--- per-target hit counts ---");
    for (t, c) in &per_target_count {
        eprintln!("  {t}: {c}");
    }
}