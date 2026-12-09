#![forbid(unsafe_code)]

mod session;

use session::{DesktopSessions, Snapshot};

struct SettingsPath(std::path::PathBuf);

#[tauri::command]
fn settings_load(path: tauri::State<'_, SettingsPath>) -> Result<weft_config::Config, String> {
    weft_config::Config::load(&path.0).map_err(|error| error.to_string())
}

#[tauri::command]
fn settings_save(
    path: tauri::State<'_, SettingsPath>,
    theme: String,
    font_size: u16,
) -> Result<(), String> {
    let mut config = weft_config::Config::load(&path.0).map_err(|error| error.to_string())?;
    config.terminal.theme = theme;
    config.terminal.font_size = font_size;
    config.save(&path.0).map_err(|error| error.to_string())
}

#[tauri::command]
fn terminal_create(
    state: tauri::State<'_, DesktopSessions>,
    cols: usize,
    rows: usize,
) -> Result<u64, String> {
    state.create(cols, rows)
}

#[tauri::command]
fn terminal_input(
    state: tauri::State<'_, DesktopSessions>,
    id: u64,
    text: String,
) -> Result<(), String> {
    state.input(id, &text)
}

#[tauri::command]
fn terminal_resize(
    state: tauri::State<'_, DesktopSessions>,
    id: u64,
    cols: usize,
    rows: usize,
) -> Result<(), String> {
    state.resize(id, cols, rows)
}

#[tauri::command]
fn terminal_snapshot(
    state: tauri::State<'_, DesktopSessions>,
    id: u64,
    revision: Option<u64>,
) -> Result<Option<Snapshot>, String> {
    state.snapshot(id, revision)
}

#[tauri::command]
fn terminal_close(state: tauri::State<'_, DesktopSessions>, id: u64) -> Result<(), String> {
    state.close(id)
}

fn main() {
    let config_path = std::env::var_os("WEFT_CONFIG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            weft_store::Store::open_default()
                .map(|store| store.root().join("config.toml"))
                .expect(
                    "open Weft data directory; close another Weft instance if its database is busy",
                )
        });
    tauri::Builder::default()
        .manage(DesktopSessions::default())
        .manage(SettingsPath(config_path))
        .invoke_handler(tauri::generate_handler![
            terminal_create,
            terminal_input,
            terminal_resize,
            terminal_snapshot,
            terminal_close,
            settings_load,
            settings_save
        ])
        .run(tauri::generate_context!())
        .expect("Weft desktop event loop");
}
