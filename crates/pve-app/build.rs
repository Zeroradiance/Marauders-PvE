/// Lists whatever pictures are in assets/art/, to be built into the program. The folder may be empty or absent.
fn list_art() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/art");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jpg" || x == "png" || x == "webp"))
        .collect();
    files.sort();
    let list: String = files
        .iter()
        .map(|p| format!("({:?}, include_bytes!({:?}) as &[u8]),", p.file_name().unwrap_or_default(), p))
        .collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("art.rs");
    std::fs::write(out, format!("&[{list}]")).expect("write the list of pictures");
}

fn main() {
    list_art();
    tauri_build::build()
}
