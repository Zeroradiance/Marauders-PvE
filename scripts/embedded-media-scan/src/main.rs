use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Media signatures to hunt for. `weak` = short signature, random hits expected
/// in a file this size (e.g. FFD8FF occurs by chance ~15x per 246 MB).
/// NOTE: 2-byte sigs like "BM" are deliberately excluded — pure noise at this size.
const SIGS: &[(&str, &[u8], bool)] = &[
    ("PNG", &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A], false),
    ("JPEG", &[0xFF, 0xD8, 0xFF], true),
    ("GIF", b"GIF8", true),
    ("WEBP", b"WEBP", false), // requires "RIFF" 4 bytes before (checked contextually)
    ("WAV", b"WAVE", false),  // requires "RIFF" 4 bytes before
    ("MP4-ftyp", b"ftyp", true),
    ("OGG", b"OggS", false),
    ("FLAC", b"fLaC", false),
    ("WEBM/MKV", &[0x1A, 0x45, 0xDF, 0xA3], false),
];

const CHUNK: usize = 8 * 1024 * 1024;
/// Overlap so a signature starting near a chunk end still fits entirely in the buffer.
/// Longest effective need = 4 (RIFF pre) + 8 (PNG) = 12; 64 is ample.
const OVERLAP: usize = 64;

struct Section {
    name: String,
    vaddr: u64,
    raw_size: u64,
    raw_ptr: u64,
}

fn pe_header(path: &Path) -> Option<(u64, Vec<Section>)> {
    let mut f = File::open(path).ok()?;
    let mut dos = [0u8; 0x40];
    f.read_exact(&mut dos).ok()?;
    let e_lfanew = u32::from_le_bytes([dos[0x3C], dos[0x3D], dos[0x3E], dos[0x3F]]) as u64;
    f.seek(SeekFrom::Start(e_lfanew)).ok()?;
    let mut sig = [0u8; 4];
    f.read_exact(&mut sig).ok()?;
    if &sig != b"PE\0\0" {
        return None;
    }
    let mut head = [0u8; 24];
    f.read_exact(&mut head).ok()?;
    let num_sections = u16::from_le_bytes([head[2], head[3]]) as usize;
    let size_opt = u16::from_le_bytes([head[16], head[17]]) as u64;
    // PE32+ ImageBase: u64 at optional-header offset 24
    let mut opt = [0u8; 32];
    f.seek(SeekFrom::Start(e_lfanew + 24)).ok()?;
    f.read_exact(&mut opt).ok()?;
    let image_base = u64::from_le_bytes([
        opt[24], opt[25], opt[26], opt[27], opt[28], opt[29], opt[30], opt[31],
    ]);
    f.seek(SeekFrom::Start(e_lfanew + 24 + size_opt)).ok()?;
    let mut out = Vec::new();
    for _ in 0..num_sections {
        let mut ent = [0u8; 40];
        if f.read_exact(&mut ent).is_err() {
            break;
        }
        out.push(Section {
            name: String::from_utf8_lossy(&ent[0..8])
                .trim_end_matches('\0')
                .to_string(),
            vaddr: u32::from_le_bytes([ent[12], ent[13], ent[14], ent[15]]) as u64,
            raw_size: u32::from_le_bytes([ent[16], ent[17], ent[18], ent[19]]) as u64,
            raw_ptr: u32::from_le_bytes([ent[20], ent[21], ent[22], ent[23]]) as u64,
        });
    }
    Some((image_base, out))
}

fn attribute(sections: &[Section], off: u64, image_base: u64) -> String {
    for s in sections {
        if off >= s.raw_ptr && off < s.raw_ptr.saturating_add(s.raw_size) {
            let vma = image_base + s.vaddr + (off - s.raw_ptr);
            return format!("{} (VMA 0x{:X})", s.name, vma);
        }
    }
    "?? (outside sections)".to_string()
}

fn scan(path: &Path) {
    println!("== embedded-media-scan: {} ==", path.display());
    let (image_base, sections) = pe_header(path).unwrap_or((0x140000000, vec![]));
    println!("sections: {} | image base: 0x{:X}", sections.len(), image_base);
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cannot open: {e}");
            std::process::exit(1);
        }
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    println!("size: {len} bytes\n");

    let mut hits: Vec<(&str, Vec<u64>)> = SIGS.iter().map(|(n, _, _)| (*n, Vec::new())).collect();
    let mut buf = vec![0u8; CHUNK + OVERLAP];
    let mut pos: u64 = 0;
    while pos < len {
        f.seek(SeekFrom::Start(pos)).unwrap();
        let want = ((CHUNK as u64) + OVERLAP as u64).min(len - pos) as usize;
        let n = f.read(&mut buf[..want]).unwrap();
        if n == 0 {
            break;
        }
        // Each chunk scans start positions in [pos, pos+CHUNK) — exactly once across
        // the whole file; the overlap only guarantees signatures fit in the buffer.
        let new_end = (pos + CHUNK as u64).min(len);
        for (i, (name, sig, _weak)) in SIGS.iter().enumerate() {
            let riff_ctx = *name == "WEBP" || *name == "WAV";
            let pre = if riff_ctx { 4 } else { 0 };
            let mut j = pre;
            while j + sig.len() <= n {
                let start_off = pos + j as u64;
                if start_off >= new_end {
                    break;
                }
                if &buf[j..j + sig.len()] == *sig {
                    if riff_ctx && buf[j - 4..j] != *b"RIFF" {
                        j += 1;
                        continue;
                    }
                    // report the container start (RIFF header) for WEBP/WAV
                    hits[i].1.push(start_off - pre as u64);
                }
                j += 1;
            }
        }
        pos += CHUNK as u64;
    }

    for (i, (name, offs)) in hits.iter().enumerate() {
        let weak = SIGS[i].2;
        print!(
            "{name}: {} hit(s){}",
            offs.len(),
            if weak {
                "  [weak signature — random hits expected]"
            } else {
                ""
            }
        );
        println!();
        for off in offs.iter().take(40) {
            println!(
                "    file offset 0x{:X}  ->  {}",
                off,
                attribute(&sections, *off, image_base)
            );
        }
        if offs.len() > 40 {
            println!("    ... and {} more", offs.len() - 40);
        }
    }
    println!();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: embedded-media-scan <file> [more files...]");
        std::process::exit(1);
    }
    for path_str in &args[1..] {
        scan(Path::new(path_str));
    }
}