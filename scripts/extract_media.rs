// Verify + extract embedded media found in the Marauders shipping exe.
// The Ghidra "Embedded Media" pass equivalent, done in Rust (std-only), read-only on the exe.
// PNG: signature scan -> IHDR dims -> full chunk walk with CRC32 verification -> IEND.
// JPEG: SOI scan -> segment walk -> SOF dims -> SOS -> first 0xFFD9 (EOI).
// Extracted images + manifest land in exe-re-specs/media/.
// Usage: extract_media [exe_path]
use std::fs;

const DEFAULT_EXE: &str =
    "/home/zeroradiance/mnt/nvme1n1p1/SteamLibrary/steamapps/common/PHtest/RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe";
const OUT_DIR: &str = "/home/zeroradiance/Projects/marauders/exe-re-specs/media";

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// Returns (width, height, total_len) if the PNG at `start` is fully valid (IHDR..IEND, all CRCs).
fn verify_png(data: &[u8], start: usize) -> Option<(u32, u32, usize)> {
    const SIG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if start + 8 > data.len() || data[start..start + 8] != SIG {
        return None;
    }
    let mut p = start + 8;
    let (mut width, mut height) = (0u32, 0u32);
    let (mut ihdr_ok, mut iend) = (false, false);
    loop {
        if p + 12 > data.len() {
            return None;
        }
        let len = u32::from_be_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as usize;
        let typ = &data[p + 4..p + 8];
        if len > 64 * 1024 * 1024 || p + 12 + len > data.len() {
            return None;
        }
        let stored =
            u32::from_be_bytes([data[p + 8 + len], data[p + 9 + len], data[p + 10 + len], data[p + 11 + len]]);
        if crc32(&data[p + 4..p + 8 + len]) != stored {
            return None; // CRC mismatch -> not a real PNG chunk stream
        }
        if typ == b"IHDR" {
            if len != 13 || ihdr_ok {
                return None;
            }
            width = u32::from_be_bytes([data[p + 8], data[p + 9], data[p + 10], data[p + 11]]);
            height = u32::from_be_bytes([data[p + 12], data[p + 13], data[p + 14], data[p + 15]]);
            ihdr_ok = true;
        } else if !ihdr_ok {
            return None; // chunk before IHDR
        }
        p += 12 + len;
        if typ == b"IEND" {
            iend = true;
            break;
        }
    }
    if ihdr_ok && iend {
        Some((width, height, p - start))
    } else {
        None
    }
}

/// Returns (width, height, total_len) if the JPEG at `start` parses SOI..EOI with an SOF.
fn verify_jpeg(data: &[u8], start: usize) -> Option<(u32, u32, usize)> {
    if start + 4 > data.len() || data[start] != 0xFF || data[start + 1] != 0xD8 {
        return None;
    }
    let mut p = start + 2;
    let (mut width, mut height, mut sof) = (0u32, 0u32, false);
    loop {
        if p + 2 > data.len() || data[p] != 0xFF {
            return None;
        }
        let mut marker = data[p + 1];
        while marker == 0xFF {
            p += 1;
            if p + 1 >= data.len() || data[p] != 0xFF {
                break;
            }
            marker = data[p + 1];
        }
        if marker == 0xD9 {
            // EOI
            return if sof { Some((width, height, p + 2 - start)) } else { None };
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            p += 2; // standalone markers (TEM, RSTn)
            continue;
        }
        if p + 4 > data.len() {
            return None;
        }
        let len = u16::from_be_bytes([data[p + 2], data[p + 3]]) as usize;
        if len < 2 {
            return None;
        }
        if marker == 0xDA {
            // SOS: entropy-coded data follows; 0xFF in it is byte-stuffed,
            // so the first 0xFFD9 onward is the EOI.
            let mut q = p + 2 + len;
            while q + 1 < data.len() {
                if data[q] == 0xFF && data[q + 1] == 0xD9 {
                    return if sof { Some((width, height, q + 2 - start)) } else { None };
                }
                q += 1;
            }
            return None;
        }
        if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
            // SOF: precision at +4, height +5..7, width +7..9 (segment content starts at p+4)
            if p + 9 > data.len() {
                return None;
            }
            height = u16::from_be_bytes([data[p + 5], data[p + 6]]) as u32;
            width = u16::from_be_bytes([data[p + 7], data[p + 8]]) as u32;
            sof = true;
        }
        p += 2 + len;
        if p - start > 64 * 1024 * 1024 {
            return None;
        }
    }
}

fn sig_hits(data: &[u8], sig: &[u8]) -> Vec<usize> {
    let mut hits = Vec::new();
    let mut i = 0;
    while i + sig.len() <= data.len() {
        if &data[i..i + sig.len()] == sig {
            hits.push(i);
            i += sig.len();
        } else {
            i += 1;
        }
    }
    hits
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| DEFAULT_EXE.to_string());
    let data = fs::read(&path).unwrap_or_else(|e| {
        eprintln!("failed to read {}: {}", path, e);
        std::process::exit(1);
    });
    println!("scanning {} ({} bytes)", path, data.len());
    fs::create_dir_all(OUT_DIR).unwrap_or_else(|e| {
        eprintln!("failed to create {}: {}", OUT_DIR, e);
        std::process::exit(1);
    });

    let mut manifest = String::new();
    let mut extracted = 0usize;
    let mut rejected = 0usize;

    // --- PNG ---
    let png_hits = sig_hits(&data, &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
    println!("\nPNG signature hits: {}", png_hits.len());
    let mut idx = 0;
    for h in png_hits {
        match verify_png(&data, h) {
            Some((w, ht, len)) => {
                let name = format!("png_{:03}_0x{:x}_{}x{}.png", idx, h, w, ht);
                fs::write(format!("{}/{}", OUT_DIR, name), &data[h..h + len]).unwrap();
                println!("  VALID   0x{:09x}  {:>5}x{:<5}  {:>9} B  -> {}", h, w, ht, len, name);
                manifest.push_str(&format!("png\t0x{:x}\t{}x{}\t{}\t{}\n", h, w, ht, len, name));
                extracted += 1;
                idx += 1;
            }
            None => {
                println!("  INVALID 0x{:09x}  (chunk walk/CRC failed -> false positive)", h);
                rejected += 1;
            }
        }
    }

    // --- JPEG (SOI + valid following marker, same filter as media_scan) ---
    let jpeg_hits: Vec<usize> = sig_hits(&data, &[0xFF, 0xD8, 0xFF])
        .into_iter()
        .filter(|h| {
            data.get(h + 3)
                .map(|b| (0xE0..=0xEF).contains(b) || matches!(b, 0xDB | 0xC4 | 0xDD | 0xFE))
                .unwrap_or(false)
        })
        .collect();
    println!("\nJPEG SOI hits (filtered): {}", jpeg_hits.len());
    let mut idx = 0;
    let mut covered: Vec<(usize, usize)> = Vec::new(); // avoid extracting a hit inside another
    for h in jpeg_hits {
        if covered.iter().any(|(s, e)| h >= *s && h < *e) {
            println!("  SKIP    0x{:09x}  (inside an already-extracted image)", h);
            continue;
        }
        match verify_jpeg(&data, h) {
            Some((w, ht, len)) => {
                let name = format!("jpg_{:03}_0x{:x}_{}x{}.jpg", idx, h, w, ht);
                fs::write(format!("{}/{}", OUT_DIR, name), &data[h..h + len]).unwrap();
                println!("  VALID   0x{:09x}  {:>5}x{:<5}  {:>9} B  -> {}", h, w, ht, len, name);
                manifest.push_str(&format!("jpg\t0x{:x}\t{}x{}\t{}\t{}\n", h, w, ht, len, name));
                covered.push((h, h + len));
                extracted += 1;
                idx += 1;
            }
            None => {
                println!("  INVALID 0x{:09x}  (no SOF..EOI parse -> false positive)", h);
                rejected += 1;
            }
        }
    }

    manifest.push_str(&format!("# extracted={} rejected={} source={}\n", extracted, rejected, path));
    fs::write(format!("{}/media_manifest.tsv", OUT_DIR), &manifest).unwrap();

    println!("\nTOTAL: {} valid images extracted, {} false positives rejected", extracted, rejected);
    println!("output: {}", OUT_DIR);
}