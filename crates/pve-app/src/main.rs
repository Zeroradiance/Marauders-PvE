// The Marauders PvE launcher window. The screens are the plain HTML/CSS/JS in ui/; everything they do goes
// through one command, `api`, answered by ops.rs from the same files the game, its mod and pve-launcher read.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use serde_json::{json, Value};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

mod art;
mod ops;
mod proton;

/// The folder holding config/, backend/ and assets/: MARAUDERS_ROOT, else the one holding
/// config/game_path.txt above the program or the working folder (as pve-launcher looks), else this checkout.
fn find_root() -> PathBuf {
    if let Some(root) = std::env::var_os("MARAUDERS_ROOT") {
        return PathBuf::from(root);
    }
    [std::env::current_exe().ok(), std::env::current_dir().ok()]
        .into_iter()
        .flatten()
        .flat_map(|p| p.ancestors().map(PathBuf::from).collect::<Vec<_>>())
        .find(|p| p.join("config/game_path.txt").is_file())
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

#[tauri::command]
async fn api(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, ops::Launcher>,
    op: String,
    args: Value,
) -> Result<Value, String> {
    // what only the window can do
    let done = |r: tauri::Result<()>| r.map(|_| Value::Null).map_err(|e| e.to_string());
    match op.as_str() {
        "window_close" => return done(window.close()),
        "window_minimize" => return done(window.minimize()),
        "window_maximize" => {
            return done(match window.is_maximized() {
                Ok(true) => window.unmaximize(),
                _ => window.maximize(),
            })
        }
        "window_drag" => return done(window.start_dragging()),
        "frame_set" => {
            let on = args["on"].as_bool().unwrap_or(true);
            state.set_frame(on)?;
            return done(window.set_decorations(on));
        }
        _ => {}
    }
    let launcher = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || launcher.call(&op, &args))
        .await
        .map_err(|e| e.to_string())?
}

fn main() {
    let launcher = ops::Launcher::new(find_root());
    let protocol = launcher.clone();
    tauri::Builder::default()
        .manage(launcher)
        .register_uri_scheme_protocol("art", move |_, request| {
            let found = art::read(&protocol.root, request.uri().path());
            let (status, kind, bytes) = match found {
                Some((kind, bytes)) => (200, kind, bytes),
                None => (404, "text/plain", Vec::new()),
            };
            tauri::http::Response::builder()
                .status(status)
                .header("content-type", kind)
                .body(bytes)
                .expect("a plain response")
        })
        .invoke_handler(tauri::generate_handler![api])
        .setup(|app| {
            let launcher = app.state::<ops::Launcher>();
            let root = launcher.root.clone();
            std::thread::spawn(move || art::fetch_store(&root));
            let boot = json!({
                "page": std::env::var("PVE_APP_PAGE").unwrap_or_default(),
                "frame": launcher.frame(),
                "windows": cfg!(windows),
            });
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Marauders PvE Launcher")
                .inner_size(1200.0, 780.0)
                .min_inner_size(900.0, 620.0)
                .decorations(launcher.frame())
                .initialization_script(format!("window.BOOT = {boot};"))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the launcher window");
}
