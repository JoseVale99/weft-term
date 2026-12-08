#![forbid(unsafe_code)]

mod session;

use session::{DesktopSessions, Snapshot};

#[tauri::command]
fn terminal_create(state: tauri::State<'_, DesktopSessions>, cols: usize, rows: usize) -> Result<u64, String> {
    state.create(cols, rows)
}

#[tauri::command]
fn terminal_input(state: tauri::State<'_, DesktopSessions>, id: u64, text: String) -> Result<(), String> {
    state.input(id, &text)
}

#[tauri::command]
fn terminal_resize(state: tauri::State<'_, DesktopSessions>, id: u64, cols: usize, rows: usize) -> Result<(), String> {
    state.resize(id, cols, rows)
}

#[tauri::command]
fn terminal_snapshot(state: tauri::State<'_, DesktopSessions>, id: u64, revision: Option<u64>) -> Result<Option<Snapshot>, String> {
    state.snapshot(id, revision)
}

#[tauri::command]
fn terminal_close(state: tauri::State<'_, DesktopSessions>, id: u64) -> Result<(), String> {
    state.close(id)
}

fn main() {
    tauri::Builder::default()
        .manage(DesktopSessions::default())
        .invoke_handler(tauri::generate_handler![terminal_create, terminal_input, terminal_resize, terminal_snapshot, terminal_close])
        .run(tauri::generate_context!())
        .expect("Weft desktop event loop");
}
