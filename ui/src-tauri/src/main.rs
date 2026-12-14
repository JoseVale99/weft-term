#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod browser;
mod project;
mod prompt_actions;
mod session;
mod settings;
#[path = "../../shared/shell.rs"]
mod shell;
mod themes;
mod window;
mod workspaces;

use session::{DesktopSessions, Snapshot};
use std::sync::Arc;
use tauri::Manager as _;

struct SettingsPath(std::path::PathBuf);

#[tauri::command]
async fn terminal_create(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    settings: tauri::State<'_, SettingsPath>,
    cols: usize,
    rows: usize,
    cwd: Option<String>,
    parent: Option<u64>,
) -> Result<u64, String> {
    let sessions = Arc::clone(state.inner());
    let path = settings.0.clone();
    background(move || {
        let config = weft_config::Config::load(path).map_err(|error| error.to_string())?;
        if let Some(parent) = parent {
            sessions.create_child(parent, cols, rows, config.terminal.shell.as_deref())
        } else {
            let cwd = cwd.or_else(appimage_shell_home);
            if config.terminal.shell.is_none() && cwd.is_none() {
                return sessions.create(cols, rows);
            }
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
    theme: Option<String>,
    palette: Option<themes::Palette>,
    wait: Option<u64>,
) -> Result<Option<Snapshot>, String> {
    let sessions = Arc::clone(state.inner());
    // A waiting call returns as soon as the screen changes, so typing never
    // lands in a polling gap. The cap keeps a stalled pane from holding a
    // worker thread for long.
    let wait = std::time::Duration::from_millis(wait.unwrap_or(0).min(1_000));
    background(move || {
        sessions.snapshot_themed(
            id,
            revision,
            scroll.unwrap_or(0),
            palette
                .as_ref()
                .unwrap_or_else(|| themes::resolve(theme.as_deref().unwrap_or("weft-dark"))),
            wait,
        )
    })
    .await
}

#[tauri::command]
async fn terminal_close(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
) -> Result<(), String> {
    let sessions = Arc::clone(state.inner());
    background(move || sessions.close(id)).await
}

pub(crate) async fn background<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

fn desktop_identifier(base: &str, development: bool) -> String {
    if development {
        format!("{base}.dev")
    } else {
        base.to_owned()
    }
}

#[test]
fn development_cannot_intercept_installed_app_activation() {
    let base = "dev.weft.terminal";
    assert_eq!(desktop_identifier(base, false), base);
    assert_eq!(desktop_identifier(base, true), "dev.weft.terminal.dev");
}

#[test]
fn appimage_starts_outside_the_read_only_bundle() {
    use std::path::Path;
    let bundle = &std::env::temp_dir().join(".mount_Weft");
    let home = Path::new("/home/user");
    assert_eq!(
        appimage_directory(&bundle.join("usr"), bundle, home),
        Some(home)
    );
    assert_eq!(appimage_directory(Path::new("/work"), bundle, home), None);
}

// AppRun changes into the read-only bundle before launching the host.
fn appimage_directory<'a>(
    cwd: &std::path::Path,
    bundle: &std::path::Path,
    home: &'a std::path::Path,
) -> Option<&'a std::path::Path> {
    (bundle.is_absolute() && cwd.starts_with(bundle)).then_some(home)
}

// WebKit resolves its helpers relative to AppRun's working directory.
// Override only the shell directory, keeping the host in the bundle.
fn appimage_shell_home() -> Option<String> {
    let bundle = std::env::var_os("APPDIR")?;
    let home = std::env::var("HOME").ok()?;
    appimage_directory(
        &std::env::current_dir().ok()?,
        bundle.as_ref(),
        home.as_ref(),
    )?;
    Some(home)
}

fn main() {
    let development = tauri::is_dev();
    let mut context = tauri::generate_context!();
    context.config_mut().identifier = desktop_identifier(&context.config().identifier, development);
    // A leftover headless instance holds the database lock and would eat
    // every launcher click with a silent panic: the process dies before any
    // window exists and the menu shows nothing. Say so in a dialog.
    let store = match weft_store::Store::open_profile(development) {
        Ok(store) => Arc::new(std::sync::Mutex::new(store)),
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("Weft")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!(
                    "Weft ya está corriendo: otra ventana está usando su base de datos.\nCierra esa ventana y vuelve a intentarlo.\n\n{error}"
                ))
                .show();
            std::process::exit(1);
        }
    };
    let config_path = std::env::var_os("WEFT_CONFIG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            store
                .lock()
                .map(|store| store.root().to_path_buf())
                .unwrap_or_default()
                .join("config.toml")
        });
    let sessions = Arc::new(DesktopSessions::new(config_path.clone()));
    let assistant = agent::DesktopAgent::new(
        Arc::clone(&store),
        Arc::new(SettingsPath(config_path.clone())),
        Arc::clone(&sessions),
    );
    // Opening the ledger and pruning it must not delay the first frame.
    {
        let store = Arc::clone(&store);
        let path = config_path.clone();
        let _ = std::thread::Builder::new()
            .name("weft-usage-prune".to_owned())
            .spawn(move || agent::prune_usage(&store, &path));
    }
    tauri::Builder::default()
        .manage(sessions)
        .manage(SettingsPath(config_path))
        .manage(Arc::new(workspaces::DesktopStore(store)))
        .manage(assistant)
        .setup(|app| {
            app.manage(agent::EmitterState::for_app(app.handle().clone()));
            let window = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .expect("the configuration has a main window");
            let builder = tauri::WebviewWindowBuilder::from_config(app, window)?;
            let (builder, saved) = window::restore(app, builder);
            let window = window::decorate(builder)
                .enable_clipboard_access()
                .build()?;
            // Wayland and some X11 setups ignore the bundle icon in dev: the
            // window gets the drawn icon explicitly.
            window
                .set_icon(tauri::include_image!("icons/128x128.png"))
                .map_err(|error| error.to_string())?;
            window::configure_rendering(&window)?;
            window::track(&window, saved);
            if saved.is_some_and(|geometry| geometry.maximized) {
                let _ = window.maximize();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            terminal_create,
            terminal_input,
            terminal_resize,
            terminal_snapshot,
            terminal_close,
            window::window_controls,
            browser::open_terminal_url,
            project::project_roots,
            project::project_git_context,
            prompt_actions::prompt_choices,
            project::project_list,
            project::project_preview,
            project::project_save,
            project::terminal_blocks,
            settings::settings_load,
            settings::terminal_fonts,
            settings::settings_save,
            settings::settings_save_theme,
            settings::settings_import,
            settings::settings_export,
            workspaces::pane_change,
            workspaces::tab_close,
            workspaces::tab_reopen,
            workspaces::workspace_list,
            workspaces::workspace_save,
            workspaces::workspace_open,
            agent::agent_info,
            agent::agent_connection_save,
            agent::agent_connection_test,
            agent::agent_prompt,
            agent::agent_cancel,
            agent::agent_decision,
            agent::agent_retry,
            agent::agent_usage,
            agent::agent_usage_clear
        ])
        .build(context)
        .expect("Weft desktop event loop")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<Arc<DesktopSessions>>().shutdown();
            }
        });
}
