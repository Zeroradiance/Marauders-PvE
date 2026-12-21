// Embedded-media signature scanner (the skipped Ghidra "Embedded Media" pass equivalent).
// Read-only magic-byte scan of the game exe for embedded image/media payloads.
// Rust, std-only. Usage: media_scan [path]  (defaults to the PHtest shipping exe)
use std::fs;

const DEFAULT_EXE: &str =
    "/home/zeroradiance/mnt/nvme1n1p1/SteamLibrary/steamapps/common/PHtest/RaidGame/Binaries/Win64/RaidGame-Win64-Shipping.exe";

fn scan(data: &[u8], sig: &[u8]) -> Vec<usize> {
    let mut hits = Vec::new();
    if sig.len() == 0 || data.len() < sig.len() {
        return hits;
    }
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

fn report(name: &str, hits: &[usize]) -> usize {
    println!("{:<9} {:>6} hit(s)", name, hits.len());
    for h in hits.iter().take(10) {
        println!("           0x{:x}", h);
    }
    if hits.len() > 10 {
        println!("           ... (+{} more)", hits.len() - 10);
    }
    hits.len()
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| DEFAULT_EXE.to_string());
    let data = fs::read(&path).unwrap_or_else(|e| {
        eprintln!("failed to read {}: {}", path, e);
        std::process::exit(1);
    });
    println!("scanning {} ({} bytes)\n", path, data.len());

    let sigs: [(&str, &[u8]); 6] = [
        ("PNG", &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        // JPEG SOI + a plausible following marker (reduces random-byte false positives)
        ("JPEG", &[0xFF, 0xD8, 0xFF]),
        ("GIF87a", &[0x47, 0x49, 0x46, 0x38, 0x37, 0x61]),
        ("GIF89a", &[0x47, 0x49, 0x46, 0x38, 0x39, 0x61]),
        ("TIFF-LE", &[0x49, 0x49, 0x2A, 0x00]),
        ("TIFF-BE", &[0x4D, 0x4D, 0x00, 0x2A]),
    ];

    let mut total = 0usize;
    for (name, sig) in sigs {
        let hits = scan(&data, sig);
        // For the 3-byte JPEG SOI, keep only hits whose next byte is a valid JPEG marker.
        let hits: Vec<usize> = if name == "JPEG" {
            hits.into_iter()
                .filter(|h| {
                    data.get(h + 3).map(|b| (0xE0..=0xEF).contains(b) || *b == 0xDB || *b == 0xC4 || *b == 0xDD || *b == 0xFE || *b == 0xFF).unwrap_or(false)
                })
                .collect()
        } else {
            hits
        };
        total += report(name, &hits);
    }

    // WebP: "RIFF" <size:u32le> "WEBP"
    let mut webp = Vec::new();
    if data.len() >= 12 {
        let mut i = 0;
        while i + 12 <= data.len() {
            if &data[i..i + 4] == b"RIFF" && &data[i + 8..i + 12] == b"WEBP" {
                webp.push(i);
            }
            i += 1;
        }
    }
    total += report("WebP", &webp);

    println!("\nTOTAL embedded-media hits: {}", total);
    if total == 0 {
        println!("No embedded media found — the exe carries no image/media payloads (expected for a UE shipping exe; media lives in the paks).");
    }
}