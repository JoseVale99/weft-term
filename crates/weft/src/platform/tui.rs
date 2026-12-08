//! Interactive full-screen front-end (Unix).
//!
//! One reader thread per pane, one reader thread for the keyboard, and a main
//! thread that owns the shared [`App`] state and paints it with ANSI escapes.
//! Every decision — tabs, splits, palette, focus — lives in `crate::app`, so
//! this module is only I/O and drawing.

use std::io::{self, Read, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;

use crate::app::{App, Message, READ_BUFFER};
use crate::render::{self, PaneView};
use crate::theme::{self, Theme};

const STATUS_HEIGHT: usize = 1;

/// Runs the interactive terminal until the last shell exits.
pub fn run() -> io::Result<()> {
    let config = match weft_config::Config::load(crate::config_path()) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("weft: invalid config: {error}");
            return Err(io::Error::other(error.to_string()));
        }
    };
    let theme: &Theme = theme::resolve_config(&config);
    let shell = config
        .terminal
        .shell
        .filter(|shell| !shell.trim().is_empty())
        .unwrap_or_else(crate::platform::default_shell);
    let (cols, rows) = crate::platform::window_size().unwrap_or((80, 24));
    let dimensions = (cols, rows.saturating_sub(STATUS_HEIGHT).max(1));

    let store = weft_store::Store::open_default()
        .map(|store| store.with_limits(config.store.history_limit, config.store.session_limit))
        .ok();
    // The previous run left a layout and a directory; both are hints, so a
    // store that cannot be read only costs the user a fresh window.
    let saved = store
        .as_ref()
        .and_then(|store| store.layout().ok())
        .flatten()
        .and_then(|record| weft_term::layout::WindowLayout::decode(&record));
    let (mut app, receiver) = match App::new_with_layout(&shell, dimensions, theme, saved) {
        Ok(opened) => opened,
        Err(error) => {
            eprintln!("weft: could not start the shell: {error}");
            App::new(&shell, dimensions, theme)?
        }
    };
    if let Some(store) = &store {
        app.set_sessions(
            store
                .recent_sessions(64)
                .unwrap_or_default()
                .into_iter()
                .map(|entry| crate::app::SessionItem {
                    when: entry.when,
                    command: entry.command,
                    exit_code: entry.exit_code,
                })
                .collect(),
        );
    }
    if let Some(directory) = store.as_ref().and_then(weft_store::Store::last_directory)
        && std::path::Path::new(&directory).is_dir()
    {
        let _ = std::env::set_current_dir(&directory);
    }
    app.set_store(store);
    if let Some(focus) = app.saved_focus() {
        app.focus_saved_tab(focus);
    }
    app.restore_sidebar();
    app.set_flows(crate::load_flows());
    let sender = app.input_sender();
    let raw = crate::platform::enter_raw()?;

    // Reader thread for the keyboard.
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut stdin = stdin.lock();
        let mut buffer = [0u8; READ_BUFFER];
        loop {
            match stdin.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    if sender
                        .send(Message::Input(buffer[..count].to_vec()))
                        .is_err()
                    {
                        return;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = sender.send(Message::InputClosed);
    });

    enter_screen()?;
    let mut dirty = true;
    let mut window_title = String::new();
    loop {
        if dirty {
            app.sync_titles();
            let title = app.title();
            if title != window_title {
                window_title.clone_from(&title);
                set_title(&window_title)?;
            }
            let frame = paint(&mut app);
            let mut stdout = io::stdout();
            stdout.write_all(frame.as_bytes())?;
            stdout.flush()?;
            dirty = false;
        }

        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(Message::Input(bytes)) => {
                // Ctrl-Shift-F opens the search; while it is open every key
                // goes to it, including a plain Ctrl-F, and none reach the
                // shell, so the query can never run as a command.
                if bytes.as_slice() == b"\x06" && app.search.is_none() {
                    app.open_search();
                } else {
                    app.handle_input(&bytes)?;
                }
                dirty = true;
            }
            Ok(Message::Output { tab, pane, bytes }) => {
                app.handle_output(tab, pane, &bytes)?;
                dirty = true;
            }
            Ok(Message::Closed { tab, pane }) => {
                app.handle_closed(tab, pane);
                dirty = true;
            }
            Ok(Message::InputClosed) => break,
            Err(RecvTimeoutError::Timeout) => {
                // A scroll key split across reads waits at most one tick.
                app.flush_pending()?;
                if let Ok((cols, rows)) = crate::platform::window_size() {
                    let rows = rows.saturating_sub(STATUS_HEIGHT).max(1);
                    if (cols, rows) != app.dimensions {
                        app.resize((cols, rows));
                        dirty = true;
                    }
                }
                if app.poll_children() {
                    dirty = true;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if app.quit {
            break;
        }
    }

    leave_screen()?;
    drop(raw);
    println!("weft: session ended");
    Ok(())
}

/// Paints one frame: every pane of the active tab, separators, the palette and
/// the status bar.
fn paint(app: &mut App) -> String {
    let layout = app.layout();
    let tab = &app.tabs[app.active_tab];
    let mut views = Vec::with_capacity(layout.panes.len());
    let focused_search = app.search.as_ref();
    for (id, rect) in &layout.panes {
        if let Some(pane) = tab.panes.iter().find(|pane| pane.id == *id) {
            // The search only marks the pane it was opened on.
            let search = focused_search.filter(|_| *id == tab.focus);
            let (matches, match_style) = render::matches(
                search,
                pane.terminal.grid.cols(),
                pane.terminal.grid.rows(),
                app.theme,
            );
            views.push(PaneView {
                grid: &pane.terminal.grid,
                active: *id == tab.focus,
                row: rect.y,
                column: rect.x,
                offset: pane.scroll,
                matches,
                match_style,
            });
        }
    }
    let status = app.status_line();
    app.notice.clear();
    let mut frame =
        String::with_capacity(app.dimensions.0 * (app.dimensions.1 + STATUS_HEIGHT) * 4);
    render::split(
        &views,
        &layout.separators,
        app.dimensions.1,
        app.dimensions.0,
        &status,
        app.theme,
        &mut frame,
    );
    let gap = app.sidebar_width();
    if gap > 0 {
        let labels = app.sidebar_labels();
        let selected = app
            .sidebar
            .as_ref()
            .map_or(0, super::super::app::Sidebar::selected);
        render::sidebar(
            &labels,
            selected,
            app.dimensions.1,
            gap,
            app.dimensions.0,
            app.theme,
            &mut frame,
        );
    }
    // Above the status line, so the user knows what the keys are doing.
    if let Some(search) = &app.search {
        let current = search
            .current()
            .map(|current| (current, search.hits().len()));
        render::search_line(search.query(), current, app.theme, &mut frame);
    }
    app.poll_agent();
    if !app.agent_lines().is_empty() {
        render::form(
            &app.agent_lines(),
            None,
            app.theme,
            app.dimensions.0,
            &mut frame,
        );
    }
    if let Some(open) = &app.palette {
        let items: Vec<&str> = crate::app::PALETTE
            .iter()
            .map(|(label, _)| *label)
            .collect();
        let count = app.dimensions.1.saturating_sub(2).max(1).min(items.len());
        let start = open.selected().saturating_sub(count - 1);
        render::palette(
            &items[start..start + count],
            open.selected() - start,
            app.theme,
            app.dimensions.0,
            &mut frame,
        );
    }
    if app.picker.is_some() {
        render::overlay(
            app.picker_title(),
            &app.picker_labels(),
            app.picker_selected(),
            "Up/Down choose | Enter open | Esc close",
            app.theme,
            app.dimensions.0,
            &mut frame,
        );
    } else if !app.flow_lines().is_empty() {
        render::form(
            &app.flow_lines(),
            None,
            app.theme,
            app.dimensions.0,
            &mut frame,
        );
    }
    frame
}

fn set_title(title: &str) -> io::Result<()> {
    let mut stdout = io::stdout();
    if title.is_empty() {
        stdout.write_all(b"\x1b]0;weft\x07")?;
    } else {
        let _ = write!(stdout, "\x1b]0;{title}\x07");
    }
    stdout.flush()
}

fn enter_screen() -> io::Result<()> {
    let mut stdout = io::stdout();
    // Alternate screen keeps the user's previous terminal contents intact.
    stdout.write_all(b"\x1b[?1049h\x1b[?25l\x1b[2J\x1b[H")?;
    stdout.flush()
}

fn leave_screen() -> io::Result<()> {
    let mut stdout = io::stdout();
    stdout.write_all(b"\x1b[0m\x1b[?25h\x1b[?1049l")?;
    stdout.flush()
}
