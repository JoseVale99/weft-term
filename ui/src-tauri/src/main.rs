#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod session;
mod workspaces;

use session::{DesktopSessions, Snapshot};
use std::sync::Arc;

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
async fn terminal_create(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    settings: tauri::State<'_, SettingsPath>,
    cols: usize,
    rows: usize,
    cwd: Option<String>,
) -> Result<u64, String> {
    let sessions = Arc::clone(state.inner());
    let path = settings.0.clone();
    background(move || {
        let config = weft_config::Config::load(path).map_err(|error| error.to_string())?;
        if config.terminal.shell.is_none() && cwd.is_none() {
            sessions.create(cols, rows)
        } else {
            sessions.create_in(
                cols,
                rows,
                cwd.as_deref().map(std::path::Path::new),
                config.terminal.shell.as_deref(),
            )
        }
    })
    .await
}

#[tauri::command]
async fn terminal_input(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
    text: String,
) -> Result<(), String> {
    let sessions = Arc::clone(state.inner());
    background(move || sessions.input(id, &text)).await
}

#[tauri::command]
async fn terminal_resize(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
    cols: usize,
    rows: usize,
) -> Result<(), String> {
    let sessions = Arc::clone(state.inner());
    background(move || sessions.resize(id, cols, rows)).await
}

#[tauri::command]
async fn terminal_snapshot(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
    revision: Option<u64>,
    scroll: Option<usize>,
) -> Result<Option<Snapshot>, String> {
    let sessions = Arc::clone(state.inner());
    background(move || sessions.snapshot_scrolled(id, revision, scroll.unwrap_or(0))).await
}

#[tauri::command]
async fn terminal_close(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
) -> Result<(), String> {
    let sessions = Arc::clone(state.inner());
    background(move || sessions.close(id)).await
}

async fn background<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

fn main() {
    let store = weft_store::Store::open_default()
        .expect("open Weft storage; close another Weft instance if its database is busy");
    let config_path = std::env::var_os("WEFT_CONFIG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| store.root().join("config.toml"));
    tauri::Builder::default()
        .manage(Arc::new(DesktopSessions::default()))
        .manage(SettingsPath(config_path))
        .manage(Arc::new(workspaces::DesktopStore(std::sync::Mutex::new(
            store,
        ))))
        .invoke_handler(tauri::generate_handler![
            terminal_create,
            terminal_input,
            terminal_resize,
            terminal_snapshot,
            terminal_close,
            settings_load,
            settings_save,
            workspaces::workspace_list,
            workspaces::workspace_save,
            workspaces::workspace_open
        ])
        .run(tauri::generate_context!())
        .expect("Weft desktop event loop");
}
