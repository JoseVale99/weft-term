//! Native PTY sessions and incremental terminal snapshots for the desktop host.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::themes::{self, Palette};
use serde::Serialize;
use weft_term::{Cell, Color, Session, Terminal, Wide};

const INPUT_LIMIT: usize = 64 * 1024;
const INPUT_QUEUE_CAPACITY: usize = 16;

/// xterm mouse tracking state, mirroring `weft_term::MouseMode`.
#[derive(Debug, Serialize)]
pub struct MouseDto {
    pub click: bool,
    pub drag: bool,
    pub any: bool,
    pub sgr: bool,
}

#[derive(Debug, Serialize)]
pub struct CursorDto {
    pub x: usize,
    pub y: usize,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CellDto {
    pub text: std::borrow::Cow<'static, str>,
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// One for an ordinary cell, two for a wide leading cell, zero for its tail.
    pub wide: u8,
}

// Keep full native rows for selection and tests. Only the wire format
// omits default padding. An empty array clears a row, null retains it.
fn serialize_lines<S: serde::Serializer>(
    lines: &[Option<Vec<CellDto>>],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let blank = CellDto {
        text: " ".into(),
        fg: None,
        bg: None,
        bold: false,
        italic: false,
        underline: false,
        wide: 1,
    };
    serializer.collect_seq(lines.iter().map(|line| {
        line.as_ref().map(|cells| {
            let end = cells
                .iter()
                .rposition(|cell| cell != &blank)
                .map_or(0, |i| i + 1);
            &cells[..end]
        })
    }))
}

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub id: u64,
    pub revision: u64,
    pub cols: usize,
    pub rows: usize,
    pub title: String,
    pub cursor: CursorDto,
    /// A `null` row is unchanged since the previous snapshot of this session.
    #[serde(serialize_with = "serialize_lines")]
    pub lines: Vec<Option<Vec<CellDto>>>,
    pub wraps: Vec<usize>,
    pub exited: bool,
    pub history_len: usize,
    pub scroll: usize,
    pub bracketed_paste: bool,
    /// xterm mouse tracking the program asked for; the UI forwards the mouse when active.
    pub mouse: MouseDto,
    pub cwd: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct BlockDto {
    id: u64,
    pane: u64,
    command: String,
    cwd: String,
    output: String,
    exit_code: Option<i32>,
    running: bool,
    interrupted: bool,
}

struct Screen {
    terminal: Terminal,
    revision: u64,
    exited: bool,
    cwd: Option<String>,
    error: Option<String>,
    /// The last grid sent to the interface, so a continuation can omit unchanged rows.
    sent: Option<SentGrid>,
}

/// Rows already delivered for one palette, scroll offset and revision.
struct SentGrid {
    palette: String,
    scroll: usize,
    revision: u64,
    cols: usize,
    rows: Vec<Vec<Cell>>,
}

impl Screen {
    fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let replies = self.terminal.feed(bytes);
        for event in self.terminal.take_events() {
            if let weft_term::Event::Cwd(uri) = event {
                let directory = weft_term::osc::cwd_from_uri(&uri);
                if !directory.is_empty() {
                    self.cwd = Some(platform::directory(directory));
                }
            }
        }
        self.revision = self.revision.saturating_add(1);
        replies
    }

    /// Builds a snapshot. `expected` is the revision the interface already has: only
    /// then can the rows it still holds be omitted from the payload.
    fn snapshot(
        &mut self,
        id: u64,
        scroll: usize,
        expected: Option<u64>,
        palette: &Palette,
    ) -> Snapshot {
        let bracketed_paste = self.terminal.bracketed_paste();
        let mouse = self.terminal.mouse();
        let grid = &self.terminal.grid;
        let (cols, rows) = (grid.cols(), grid.rows());
        let history_len = grid.history_len();
        let scroll = scroll.min(history_len);
        let cursor = grid.cursor();
        let (cursor_x, cursor_y) = (cursor.x, cursor.y);
        let cursor_visible = grid.cursor_visible;
        let title = grid.title.clone();
        let wraps = (0..rows).map(|y| grid.view_row_wrap(y, scroll)).collect();
        let sent = self.sent.get_or_insert_with(|| SentGrid {
            palette: palette.name.clone(),
            scroll,
            revision: self.revision,
            cols,
            rows: Vec::new(),
        });
        let incremental = Some(sent.revision) == expected
            && sent.scroll == scroll
            && sent.palette == palette.name
            && sent.cols == cols
            && sent.rows.len() == rows;
        sent.rows.resize_with(rows, Vec::new);
        // Compare native cells before allocating strings or resolving colors.
        let lines = sent
            .rows
            .iter_mut()
            .enumerate()
            .map(|(y, cached)| {
                let row = grid.view_row(y, scroll);
                if incremental && cached.as_slice() == row {
                    return None;
                }
                cached.clear();
                cached.extend_from_slice(row);
                Some(
                    row.iter()
                        .copied()
                        .chain(std::iter::repeat(Cell::default()))
                        .take(cols)
                        .map(|value| cell(&value, palette))
                        .collect(),
                )
            })
            .collect();
        sent.palette.clone_from(&palette.name);
        sent.scroll = scroll;
        sent.revision = self.revision;
        sent.cols = cols;
        Snapshot {
            id,
            revision: self.revision,
            cols,
            rows,
            title,
            cursor: CursorDto {
                x: cursor_x,
                y: cursor_y,
                visible: cursor_visible && !self.exited && scroll == 0,
            },
            lines,
            wraps,
            exited: self.exited,
            history_len,
            scroll,
            bracketed_paste,
            mouse: MouseDto {
                click: mouse.click,
                drag: mouse.drag,
                any: mouse.any,
                sgr: mouse.sgr,
            },
            cwd: self.cwd.clone(),
            error: self.error.clone(),
        }
    }
}

struct RunningSession {
    shell: String,
    process: Mutex<Option<Session>>,
    project_root: PathBuf,
    screen: Mutex<Screen>,
    /// Wakes the waiting snapshot calls whenever the screen changes.
    changed: Condvar,
    input: SyncSender<Vec<u8>>,
    stopped: AtomicBool,
}

impl RunningSession {
    fn mark_exited(&self) -> Result<(), String> {
        let mut screen = lock(&self.screen)?;
        if !screen.exited {
            screen.exited = true;
            screen.revision = screen.revision.saturating_add(1);
            self.changed.notify_all();
        }
        Ok(())
    }

    fn terminate(&self) -> Result<(), String> {
        self.stopped.store(true, Ordering::Release);
        // Release the mutex before waiting for the child to terminate.
        let process = lock(&self.process)?.take();
        if let Some(mut process) = process {
            process.kill();
        }
        self.mark_exited()
    }

    fn write_failed(&self, error: &std::io::Error) {
        if !self.stopped.load(Ordering::Acquire)
            && let Ok(mut screen) = lock(&self.screen)
            && !screen.exited
        {
            screen.error = Some(format!("could not write to terminal: {error}"));
            screen.revision = screen.revision.saturating_add(1);
            self.changed.notify_all();
        }
        let _ = self.terminate();
    }
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    closing: bool,
    sessions: BTreeMap<u64, Arc<RunningSession>>,
}

#[derive(Default)]
pub struct DesktopSessions {
    registry: Mutex<Registry>,
    integration: Option<crate::shell::ShellIntegration>,
}

impl DesktopSessions {
    pub fn new(config: PathBuf) -> Self {
        Self {
            registry: Mutex::default(),
            integration: Some(crate::shell::ShellIntegration::new(config)),
        }
    }

    pub fn create(&self, cols: usize, rows: usize) -> Result<u64, String> {
        self.create_in(cols, rows, None, None)
    }

    pub fn create_in(
        &self,
        cols: usize,
        rows: usize,
        directory: Option<&Path>,
        shell: Option<&str>,
    ) -> Result<u64, String> {
        self.create_with_root(cols, rows, directory, shell, None)
    }

    pub fn create_child(
        &self,
        source: u64,
        cols: usize,
        rows: usize,
        shell: Option<&str>,
    ) -> Result<u64, String> {
        let cwd = self.cwd(source)?;
        let root = self.project_root(source)?;
        self.create_with_root(cols, rows, cwd.as_deref().map(Path::new), shell, Some(root))
    }

    fn create_with_root(
        &self,
        cols: usize,
        rows: usize,
        directory: Option<&Path>,
        shell: Option<&str>,
        root: Option<PathBuf>,
    ) -> Result<u64, String> {
        let preferences = self
            .integration
            .as_ref()
            .map(|integration| {
                weft_config::Config::load(integration.config_path())
                    .map(|config| config.desktop)
                    .map_err(|e| e.to_string())
            })
            .transpose()?
            .unwrap_or_default();
        let configured = platform::shell(preferences.listing_icons || preferences.terminal_context);
        let shell = shell.unwrap_or(&configured);
        if shell.trim().is_empty() || shell.chars().any(char::is_control) {
            return Err(
                "shell executable must be non-empty and contain no control characters".to_owned(),
            );
        }
        let startup = match &self.integration {
            Some(integration) => integration.startup(shell, &preferences)?,
            None => crate::shell::Startup::default(),
        };
        self.start_program(shell, startup, cols, rows, directory, root)
    }

    #[cfg(all(test, unix))]
    fn create_program(
        &self,
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
    ) -> Result<u64, String> {
        self.start_program(
            program,
            crate::shell::Startup {
                args: args.iter().map(|arg| (*arg).to_owned()).collect(),
                ..Default::default()
            },
            cols,
            rows,
            None,
            None,
        )
    }

    fn start_program(
        &self,
        program: &str,
        startup: crate::shell::Startup,
        cols: usize,
        rows: usize,
        directory: Option<&Path>,
        root: Option<PathBuf>,
    ) -> Result<u64, String> {
        dimensions(cols, rows)?;
        let directory = directory
            .map(std::path::absolute)
            .transpose()
            .map_err(|error| error.to_string())?;
        if directory.as_ref().is_some_and(|path| !path.is_dir()) {
            return Err("working directory does not exist or is not a directory".to_owned());
        }
        let project_root = match root {
            Some(root) => root,
            None => directory
                .clone()
                .map_or_else(std::env::current_dir, Ok)
                .and_then(|path| path.canonicalize())
                .map_err(|error| error.to_string())?,
        };
        let cwd = Some(
            directory
                .as_ref()
                .unwrap_or(&project_root)
                .to_string_lossy()
                .into_owned(),
        );
        let args: Vec<_> = startup.args.iter().map(String::as_str).collect();
        let process = Session::spawn_stamped_in(
            program,
            &args,
            cols,
            rows,
            &startup.env,
            directory.as_deref(),
        )
        .map_err(|error| format!("could not start shell: {error}"))?;
        let mut reader = process
            .try_clone_master()
            .map_err(|error| error.to_string())?;
        let mut writer = process
            .try_clone_writer()
            .map_err(|error| error.to_string())?;
        let (input, writes) = sync_channel::<Vec<u8>>(INPUT_QUEUE_CAPACITY);
        let mut terminal = Terminal::new(cols, rows);
        terminal.enable_block_output();
        let session = Arc::new(RunningSession {
            shell: Path::new(program)
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase(),
            process: Mutex::new(Some(process)),
            project_root,
            screen: Mutex::new(Screen {
                terminal,
                revision: 1,
                exited: false,
                cwd,
                error: None,
                sent: None,
            }),
            changed: Condvar::new(),
            input,
            stopped: AtomicBool::new(false),
        });
        let mut registry = lock(&self.registry)?;
        if registry.closing {
            return Err("terminal host is closing".to_owned());
        }
        let id = registry
            .next_id
            .checked_add(1)
            .ok_or("session identifiers exhausted")?;
        registry.next_id = id;
        registry.sessions.insert(id, Arc::clone(&session));
        drop(registry);
        let writing = Arc::downgrade(&session);
        if let Err(error) = std::thread::Builder::new()
            .name(format!("weft-pty-writer-{id}"))
            .spawn(move || {
                while let Ok(bytes) = writes.recv() {
                    if writing
                        .upgrade()
                        .is_none_or(|session| session.stopped.load(Ordering::Acquire))
                    {
                        break;
                    }
                    // The writer owns its file independently of process/model locks.
                    if let Err(error) = writer.write_all(&bytes).and_then(|()| writer.flush()) {
                        if let Some(session) = writing.upgrade() {
                            session.write_failed(&error);
                        }
                        break;
                    }
                }
            })
        {
            let _ = self.close(id);
            return Err(format!("could not start PTY writer: {error}"));
        }
        let background = Arc::clone(&session);
        if let Err(error) = std::thread::Builder::new()
            .name(format!("weft-pty-{id}"))
            .spawn(move || {
                let mut buffer = [0; 8192];
                loop {
                    // Reading can block indefinitely, so no session/model lock is held here.
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(count) => {
                            let replies = match lock(&background.screen) {
                                Ok(mut screen) => {
                                    let replies = screen.feed(&buffer[..count]);
                                    background.changed.notify_all();
                                    replies
                                }
                                Err(_) => break,
                            };
                            if !replies.is_empty() {
                                // Preserve protocol responses with backpressure outside every lock.
                                // Closing the process releases a blocked write and disconnects this send.
                                if background.input.send(replies).is_err() {
                                    break;
                                }
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
                let _ = background.mark_exited();
            })
        {
            let _ = self.close(id);
            return Err(format!("could not start PTY reader: {error}"));
        }
        Ok(id)
    }

    pub fn input(&self, id: u64, text: &str) -> Result<(), String> {
        if text.len() > INPUT_LIMIT {
            return Err("input exceeds 64 KiB".to_owned());
        }
        let session = self.session(id)?;
        if session.stopped.load(Ordering::Acquire) {
            return Err("session is closed".to_owned());
        }
        session
            .input
            .try_send(text.as_bytes().to_vec())
            .map_err(|error| match error {
                TrySendError::Full(_) => {
                    "terminal input queue is full; wait for the process to read input".to_owned()
                }
                TrySendError::Disconnected(_) => "terminal input writer is closed".to_owned(),
            })
    }

    pub fn resize(&self, id: u64, cols: usize, rows: usize) -> Result<(), String> {
        dimensions(cols, rows)?;
        let session = self.session(id)?;
        let process = lock(&session.process)?;
        let mut screen = lock(&session.screen)?;
        // Keep output prompted by SIGWINCH out of the grid until its dimensions match.
        process
            .as_ref()
            .ok_or("session is closed")?
            .resize(cols, rows)
            .map_err(|error| error.to_string())?;
        if screen.terminal.grid.cols() != cols || screen.terminal.grid.rows() != rows {
            screen.terminal.resize(cols, rows);
            screen.revision = screen.revision.saturating_add(1);
            screen.sent = None;
            session.changed.notify_all();
        }
        Ok(())
    }

    pub fn project_root(&self, id: u64) -> Result<PathBuf, String> {
        Ok(self.session(id)?.project_root.clone())
    }

    pub fn blocks(&self, id: u64, query: &str) -> Result<Vec<BlockDto>, String> {
        let session = self.session(id)?;
        let screen = lock(&session.screen)?;
        Ok(screen
            .terminal
            .blocks
            .iter()
            .rev()
            .filter(|block| block.state != weft_term::BlockState::Prompt)
            .take(100)
            .filter_map(|block| {
                let output = screen.terminal.block_output(block.id).unwrap_or_default();
                if !query.is_empty()
                    && ![block.command.as_str(), block.cwd.as_str(), output]
                        .iter()
                        .any(|text| text.to_lowercase().contains(query))
                {
                    return None;
                }
                Some(BlockDto {
                    id: block.id.0,
                    pane: id,
                    command: block.command.clone(),
                    cwd: block.cwd.clone(),
                    output: output.to_owned(),
                    exit_code: block.exit_code,
                    running: block.state == weft_term::BlockState::Running && !screen.exited,
                    interrupted: block.aborted
                        || (block.state == weft_term::BlockState::Running && screen.exited),
                })
            })
            .take(if query.is_empty() { 100 } else { 20 })
            .collect())
    }

    pub fn shell(&self, id: u64) -> Result<String, String> {
        Ok(self.session(id)?.shell.clone())
    }

    pub fn cwd(&self, id: u64) -> Result<Option<String>, String> {
        let session = self.session(id)?;
        Ok(lock(&session.screen)?.cwd.clone())
    }

    #[cfg(test)]
    pub fn snapshot(&self, id: u64, revision: Option<u64>) -> Result<Option<Snapshot>, String> {
        self.snapshot_scrolled(id, revision, 0)
    }

    /// The caller sends no revision when its requested scroll offset changes.
    #[cfg(test)]
    pub fn snapshot_scrolled(
        &self,
        id: u64,
        revision: Option<u64>,
        scroll: usize,
    ) -> Result<Option<Snapshot>, String> {
        self.snapshot_themed(
            id,
            revision,
            scroll,
            themes::resolve("weft-dark"),
            Duration::ZERO,
        )
    }

    /// A theme change requires a fresh snapshot with no previous revision.
    /// `wait` lets the call block until output arrives instead of polling.
    pub fn snapshot_themed(
        &self,
        id: u64,
        revision: Option<u64>,
        scroll: usize,
        palette: &themes::Palette,
        wait: Duration,
    ) -> Result<Option<Snapshot>, String> {
        let session = self.session(id)?;
        let deadline = Instant::now() + wait;
        loop {
            let exited = {
                let mut process = lock(&session.process)?;
                process
                    .as_mut()
                    .map(|process| process.try_wait())
                    .transpose()
                    .map_err(|error| error.to_string())?
                    .flatten()
                    .is_some()
            };
            if exited {
                session.mark_exited()?;
            }
            let mut screen = lock(&session.screen)?;
            if revision != Some(screen.revision) {
                return Ok(Some(screen.snapshot(id, scroll, revision, palette)));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let (guard, _) = session
                .changed
                .wait_timeout(screen, remaining)
                .map_err(|_| "session state is unavailable".to_owned())?;
            drop(guard);
        }
    }

    pub fn close(&self, id: u64) -> Result<(), String> {
        let session = lock(&self.registry)?
            .sessions
            .remove(&id)
            .ok_or("unknown session")?;
        session.terminate()
    }

    pub fn close_many(&self, ids: impl IntoIterator<Item = u64>) -> Result<(), String> {
        let ids: Vec<_> = ids.into_iter().collect();
        let removed = {
            let mut registry = lock(&self.registry)?;
            if ids.iter().any(|id| !registry.sessions.contains_key(id)) {
                return Err("unknown session".to_owned());
            }
            ids.into_iter()
                .filter_map(|id| registry.sessions.remove(&id))
                .collect::<Vec<_>>()
        };
        let mut result = Ok(());
        for session in removed {
            result = result.and(session.terminate());
        }
        result
    }

    pub fn shutdown(&self) {
        let sessions = {
            let mut registry = self
                .registry
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.closing = true;
            std::mem::take(&mut registry.sessions)
        };
        for session in sessions.into_values() {
            let _ = session.terminate();
        }
    }

    fn session(&self, id: u64) -> Result<Arc<RunningSession>, String> {
        lock(&self.registry)?
            .sessions
            .get(&id)
            .cloned()
            .ok_or_else(|| "unknown session".to_owned())
    }
}

impl Drop for DesktopSessions {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|_| "session state is unavailable".to_owned())
}

fn dimensions(cols: usize, rows: usize) -> Result<(), String> {
    if !(2..=300).contains(&cols) || !(1..=160).contains(&rows) {
        return Err("terminal size must be 2–300 columns and 1–160 rows".to_owned());
    }
    Ok(())
}

fn color(color: Color, palette: &Palette) -> Option<[u8; 3]> {
    match color {
        Color::Default => None,
        Color::Rgb(red, green, blue) => Some([red, green, blue]),
        Color::Indexed(index @ 0..=15) => Some(palette.ansi[usize::from(index)]),
        Color::Indexed(index @ 16..=231) => {
            let index = index - 16;
            let levels = [0, 95, 135, 175, 215, 255];
            Some([
                levels[usize::from(index / 36)],
                levels[usize::from(index / 6 % 6)],
                levels[usize::from(index % 6)],
            ])
        }
        Color::Indexed(index) => Some([8 + (index - 232) * 10; 3]),
    }
}

fn cell(cell: &Cell, palette: &Palette) -> CellDto {
    let mut fg = color(cell.fg, palette);
    let mut bg = color(cell.bg, palette);
    if cell.attrs.reverse {
        (fg, bg) = (
            Some(bg.unwrap_or(palette.background)),
            Some(fg.unwrap_or(palette.foreground)),
        );
    }
    if cell.attrs.dim {
        let foreground = fg.unwrap_or(palette.foreground);
        let background = bg.unwrap_or(palette.background);
        fg = Some(std::array::from_fn(|index| {
            ((u16::from(foreground[index]) + u16::from(background[index])) / 2) as u8
        }));
    }
    let wide = match cell.wide {
        Wide::No => 1,
        Wide::Leading => 2,
        Wide::Trailing => 0,
    };
    CellDto {
        text: if cell.attrs.hidden || wide == 0 {
            "".into()
        } else if cell.ch == ' ' {
            " ".into()
        } else {
            cell.ch.to_string().into()
        },
        fg,
        bg,
        bold: cell.attrs.bold,
        italic: cell.attrs.italic,
        underline: cell.attrs.underline,
        wide,
    }
}

mod platform {
    #[cfg(unix)]
    pub fn directory(path: String) -> String {
        path
    }

    #[cfg(windows)]
    pub fn directory(mut path: String) -> String {
        let bytes = path.as_bytes();
        let drive_root = bytes.len() >= 4
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
            && bytes[3] == b'/';
        let drive = bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'/';
        if drive_root {
            path.remove(0);
        }
        // PowerShell reports OSC 7 with forward slashes, and a `/` cannot
        // appear inside a Windows file name: drive paths compare against
        // native backslash paths. A URI without a drive letter is a POSIX
        // path (for example from a remote shell) and stays untouched.
        if drive_root || drive {
            path.replace('/', "\\")
        } else {
            path
        }
    }

    #[cfg(unix)]
    pub fn shell(_customized: bool) -> String {
        std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty())
            .unwrap_or_else(|| "/bin/sh".to_owned())
    }

    #[cfg(windows)]
    pub fn shell(customized: bool) -> String {
        if customized {
            return "powershell.exe".to_owned();
        }
        std::env::var("COMSPEC")
            .ok()
            .filter(|shell| !shell.is_empty())
            .unwrap_or_else(|| "cmd.exe".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// One row of a full snapshot; diffs never reach the tests.
    fn row(snapshot: &Snapshot, index: usize) -> &Vec<CellDto> {
        snapshot.lines[index]
            .as_ref()
            .expect("a full snapshot has every row")
    }

    fn text(snapshot: &Snapshot) -> String {
        snapshot
            .lines
            .iter()
            .flatten()
            .flat_map(|line| line.iter())
            .map(|cell| cell.text.as_ref())
            .collect()
    }

    fn wait_for(sessions: &DesktopSessions, id: u64, needle: &str) -> Snapshot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let snapshot = sessions
                .snapshot(id, None)
                .expect("snapshot")
                .expect("initial snapshot");
            let text = text(&snapshot);
            if text.contains(needle) {
                return snapshot;
            }
            assert!(Instant::now() < deadline, "missing {needle:?} in {text:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn invalid_sessions_and_sizes_are_rejected() {
        let sessions = DesktopSessions::default();
        assert!(sessions.create(1, 24).is_err());
        assert!(sessions.create(80, 161).is_err());
        assert!(sessions.input(999, "test").is_err());
        assert!(sessions.resize(999, 80, 24).is_err());
        assert!(sessions.snapshot(999, None).is_err());
        assert!(sessions.close(999).is_err());
        assert!(sessions.create_in(80, 24, None, Some(" ")).is_err());
        assert!(sessions.create_in(80, 24, None, Some("/bin/sh\0")).is_err());
        assert!(
            sessions
                .create_in(
                    80,
                    24,
                    Some(Path::new("/weft-nonexistent-working-directory")),
                    None
                )
                .is_err()
        );
    }

    #[test]
    fn cell_dtos_preserve_colors_and_wide_character_positions() {
        let mut terminal = Terminal::new(20, 2);
        terminal.feed("\x1b[1;3;4;38;5;196m界\x1b[0m\x1b[7mR".as_bytes());
        let first = cell(&terminal.grid.cell(0, 0), themes::resolve("weft-dark"));
        assert_eq!(first.fg, Some([255, 0, 0]));
        assert!(first.bold && first.italic && first.underline);
        assert_eq!(first.wide, 2);
        let trailing = cell(&terminal.grid.cell(1, 0), themes::resolve("weft-dark"));
        assert_eq!(trailing.wide, 0);
        assert!(trailing.text.is_empty());
        let reverse = cell(&terminal.grid.cell(2, 0), themes::resolve("weft-dark"));
        assert_eq!(reverse.fg, Some(themes::resolve("weft-dark").background));
        assert_eq!(reverse.bg, Some(themes::resolve("weft-dark").foreground));
        assert_eq!(
            color(Color::Indexed(255), themes::resolve("weft-dark")),
            Some([238; 3])
        );
    }

    #[test]
    fn light_theme_reverse_and_dim_use_its_own_default_colors() {
        let palette = themes::resolve("weft-light");
        let mut terminal = Terminal::new(20, 2);
        terminal.feed(b"\x1b[7mR\x1b[0m\x1b[2mD\x1b[0m\x1b[38;2;10;20;30mT");
        let reversed = cell(&terminal.grid.cell(0, 0), palette);
        assert_eq!(reversed.fg, Some(palette.background));
        assert_eq!(reversed.bg, Some(palette.foreground));
        let dimmed = cell(&terminal.grid.cell(1, 0), palette);
        let expected = std::array::from_fn(|index| {
            ((u16::from(palette.foreground[index]) + u16::from(palette.background[index])) / 2)
                as u8
        });
        assert_eq!(dimmed.fg, Some(expected));
        assert_eq!(
            cell(&terminal.grid.cell(2, 0), palette).fg,
            Some([10, 20, 30])
        );
    }

    #[cfg(unix)]
    #[test]
    fn changing_theme_recolors_ansi_without_changing_terminal_contents() {
        let sessions = DesktopSessions::default();
        let id = sessions
            .create_program("/bin/sh", &["-c", "exec sleep 30"], 20, 2)
            .expect("quiet shell");
        let session = sessions.session(id).expect("session");
        lock(&session.screen)
            .expect("screen")
            .feed(b"\x1b[34mA\x1b[38;2;1;2;3mB");
        let dark = sessions
            .snapshot_themed(id, None, 0, themes::resolve("weft-dark"), Duration::ZERO)
            .expect("dark")
            .expect("snapshot");
        let ocean = sessions
            .snapshot_themed(id, None, 0, themes::resolve("weft-ocean"), Duration::ZERO)
            .expect("ocean")
            .expect("snapshot");
        assert_eq!(dark.revision, ocean.revision);
        assert_eq!(row(&dark, 0)[0].text, row(&ocean, 0)[0].text);
        assert_ne!(row(&dark, 0)[0].fg, row(&ocean, 0)[0].fg);
        assert_eq!(row(&dark, 0)[1].fg, Some([1, 2, 3]));
        assert_eq!(row(&dark, 0)[1].fg, row(&ocean, 0)[1].fg);
        sessions.close(id).expect("close");
    }

    #[test]
    fn wire_rows_preserve_colored_spaces_and_distinguish_clears_from_diffs() {
        let palette = themes::resolve("weft-dark");
        let mut screen = Screen {
            terminal: Terminal::new(160, 2),
            revision: 1,
            exited: false,
            cwd: None,
            error: None,
            sent: None,
        };
        screen.feed(b"x\x1b[41m \x1b[0m");
        let first = screen.snapshot(1, 0, None, palette);
        let json = serde_json::to_value(&first).expect("serialize");
        assert_eq!(json["lines"][0].as_array().expect("row").len(), 2);
        assert_eq!(json["lines"][1], serde_json::json!([]));
        screen.feed(b"\r\x1b[2K");
        let next = screen.snapshot(1, 0, Some(first.revision), palette);
        assert_eq!(
            serde_json::to_value(next).expect("serialize")["lines"],
            serde_json::json!([[], null])
        );
    }

    #[test]
    fn unchanged_rows_are_omitted_from_a_continuation() {
        let palette = themes::resolve("weft-dark");
        let mut screen = Screen {
            terminal: Terminal::new(20, 3),
            revision: 1,
            exited: false,
            cwd: None,
            error: None,
            sent: None,
        };
        screen.feed(b"one\r\ntwo\r\nthree");
        let first = screen.snapshot(1, 0, None, palette);
        assert!(first.lines.iter().all(Option::is_some));
        screen.feed(b"X");
        let next = screen.snapshot(1, 0, Some(first.revision), palette);
        let changed: Vec<usize> = next
            .lines
            .iter()
            .enumerate()
            .filter_map(|(row, line)| line.is_some().then_some(row))
            .collect();
        assert_eq!(changed, [2], "only the written row travels");
        // A client that lost the previous frame gets every row again.
        let stale = screen.snapshot(1, 0, Some(first.revision), palette);
        assert!(stale.lines.iter().all(Option::is_some));
        // A theme change recolors every row.
        let other = screen.snapshot(1, 0, Some(next.revision), themes::resolve("weft-ocean"));
        assert!(other.lines.iter().all(Option::is_some));
    }

    #[cfg(unix)]
    #[test]
    fn a_waiting_snapshot_returns_when_output_arrives_and_times_out_when_quiet() {
        let sessions = DesktopSessions::default();
        let id = sessions
            .create_program("/bin/sh", &["-c", "exec sleep 30"], 20, 2)
            .expect("shell");
        let session = sessions.session(id).expect("session");
        let first = sessions
            .snapshot(id, None)
            .expect("snapshot")
            .expect("initial");
        let writer = Arc::downgrade(&session);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            if let Some(session) = writer.upgrade()
                && let Ok(mut screen) = lock(&session.screen)
            {
                screen.feed(b"late");
                session.changed.notify_all();
            }
        });
        let started = Instant::now();
        let next = sessions
            .snapshot_themed(
                id,
                Some(first.revision),
                0,
                themes::resolve("weft-dark"),
                Duration::from_secs(5),
            )
            .expect("waiting snapshot")
            .expect("changed while waiting");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(text(&next).contains("late"));
        let started = Instant::now();
        assert!(
            sessions
                .snapshot_themed(
                    id,
                    Some(next.revision),
                    0,
                    themes::resolve("weft-dark"),
                    Duration::from_millis(120)
                )
                .expect("quiet snapshot")
                .is_none()
        );
        assert!(started.elapsed() >= Duration::from_millis(100));
        sessions.close(id).expect("close");
    }

    #[test]
    fn directory_reports_are_incremental_and_do_not_accumulate_terminal_events() {
        let mut screen = Screen {
            terminal: Terminal::new(20, 2),
            revision: 1,
            exited: false,
            cwd: Some("initial".to_owned()),
            error: None,
            sent: None,
        };
        screen.feed(b"\x1b]7;file://localhost/tmp/hello%20");
        assert_eq!(screen.cwd.as_deref(), Some("initial"));
        screen.feed(b"world\x07");
        assert_eq!(screen.cwd.as_deref(), Some("/tmp/hello world"));
        assert!(screen.terminal.take_events().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_real_pty_reports_output_replies_resize_and_close() {
        let sessions = DesktopSessions::default();
        let quiet = sessions
            .create_program("/bin/sh", &["-c", "exec sleep 30"], 80, 24)
            .expect("quiet shell");
        let first = sessions
            .snapshot(quiet, None)
            .expect("snapshot")
            .expect("first");
        assert!(
            sessions
                .snapshot(quiet, Some(first.revision))
                .expect("unchanged snapshot")
                .is_none()
        );
        sessions.close(quiet).expect("close quiet shell");
        let id = sessions
            .create_program("/bin/sh", &[], 80, 24)
            .expect("shell");
        sessions
            .input(id, "printf '\\033[31mweft-native-ready\\033[0m\\n'\r")
            .expect("input");
        let snapshot = wait_for(&sessions, id, "weft-native-ready");
        assert_eq!(snapshot.cols, 80);
        sessions.resize(id, 90, 30).expect("resize");
        let resized = sessions
            .snapshot(id, Some(snapshot.revision))
            .expect("snapshot")
            .expect("changed");
        assert_eq!((resized.cols, resized.rows), (90, 30));
        assert_eq!(resized.lines.len(), 30);
        assert_eq!(row(&resized, 0).len(), 90);
        assert!(sessions.input(id, &"x".repeat(INPUT_LIMIT + 1)).is_err());
        sessions.close(id).expect("close");
        assert!(sessions.snapshot(id, None).is_err());

        let reply = sessions.create_program("/bin/sh", &["-c", "stty raw -echo; printf '\\033[6n'; dd bs=1 count=6 2>/dev/null | od -An -tx1; printf 'REPLY-END\\r\\n'"], 80, 24).expect("reply session");
        let snapshot = wait_for(&sessions, reply, "REPLY-END");
        let text = text(&snapshot);
        // BSD od (macOS) pads hex bytes with more spaces than GNU od, so the
        // check ignores whitespace instead of matching one exact layout.
        let hex: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            hex.contains("1b5b313b3152"),
            "device status response missing: {text}"
        );
        sessions.close(reply).expect("close reply session");
    }

    #[cfg(unix)]
    #[test]
    fn bash_customization_renders_in_the_pty_and_preserves_piped_ls() {
        // bash reports the canonical working directory (macOS mounts /var as a
        // symlink to /private/var), so HOME must be canonical for the prompt's
        // $HOME prefix to collapse into `~`. temp_dir exists, so it resolves.
        let base = std::env::temp_dir()
            .canonicalize()
            .unwrap_or_else(|_| std::env::temp_dir());
        let home = base.join(format!("weft listing {}", std::process::id()));
        let directory = home.join("prompt-directory");
        std::fs::create_dir_all(&directory).expect("directory");
        std::fs::write(
            home.join(".bashrc"),
            "custom_prompt() { PS1='custom-prompt> '; }\nPROMPT_COMMAND=custom_prompt\n",
        )
        .expect("profile");
        std::fs::write(home.join("listing-file"), "").expect("file");

        let sessions = DesktopSessions::default();
        let integration = crate::shell::ShellIntegration::new(home.join("config.toml"));
        let preferences = weft_config::Desktop {
            terminal_context: true,
            prompt_hide_git: true,
            listing_icons: true,
            ..Default::default()
        };
        let mut startup = integration
            .startup("bash", &preferences)
            .expect("bash startup");
        startup
            .env
            .push(("HOME", home.to_string_lossy().into_owned()));
        let id = sessions
            .start_program("bash", startup, 100, 40, Some(&home), None)
            .expect("shell");
        let initial = text(&wait_for(&sessions, id, "> "));
        assert!(!initial.contains("custom-prompt>"));
        sessions
            .input(
                id,
                "ll\rls -la\rls | grep -x listing-file && printf '%s-%s\\n' native listing\r",
            )
            .expect("listings");
        wait_for(&sessions, id, "native-listing");
        sessions.input(id, "cd prompt-directory\r").expect("cd");
        let snapshot = wait_for(&sessions, id, "▸ ~/prompt-directory");
        // The integration publishes a short, clean tab title after each cd.
        assert_eq!(snapshot.title, "prompt-directory");
        let output = text(&snapshot);
        assert!(output.contains("> "));
        assert!(!output.contains("custom-prompt>"));
        assert_eq!(output.matches("▪ -").count(), 4);
        assert!(output.contains("native-listing"));
        sessions.close(id).expect("close");
        let native = weft_config::Desktop {
            terminal_context: false,
            ..preferences
        };
        let mut startup = integration
            .startup("bash", &native)
            .expect("native prompt startup");
        startup
            .env
            .push(("HOME", home.to_string_lossy().into_owned()));
        let id = sessions
            .start_program("bash", startup, 100, 40, Some(&home), None)
            .expect("shell");
        let output = text(&wait_for(&sessions, id, "custom-prompt>"));
        assert!(!output.contains("▸ ~"));
        sessions.close(id).expect("close");
        std::fs::remove_dir_all(home).expect("cleanup");
    }

    #[cfg(unix)]
    #[test]
    fn the_prompt_shows_the_active_node_version_when_enabled() {
        let base = std::env::temp_dir()
            .canonicalize()
            .unwrap_or_else(|_| std::env::temp_dir());
        let home = base.join(format!("weft node {}", std::process::id()));
        let fake_bin = home.join("bin");
        std::fs::create_dir_all(&fake_bin).expect("bin");
        std::fs::write(fake_bin.join("node"), "#!/bin/sh\necho v22.0.0\n").expect("fake node");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            fake_bin.join("node"),
            std::fs::Permissions::from_mode(0o755),
        )
        .expect("chmod");

        let sessions = DesktopSessions::default();
        let integration = crate::shell::ShellIntegration::new(home.join("config.toml"));
        let preferences = weft_config::Desktop {
            terminal_context: true,
            prompt_node: true,
            ..Default::default()
        };
        let mut startup = integration.startup("bash", &preferences).expect("startup");
        // A home without `.bashrc` keeps the runner's own profile from
        // reordering PATH ahead of the fake node above.
        startup
            .env
            .push(("HOME", home.to_string_lossy().into_owned()));
        let path = std::env::var("PATH").unwrap_or_default();
        startup
            .env
            .push(("PATH", format!("{}:{path}", fake_bin.to_string_lossy())));
        let id = sessions
            .start_program("bash", startup, 100, 40, None, None)
            .expect("shell");
        wait_for(&sessions, id, "Node v22.0.0");
        sessions.close(id).expect("close");
        std::fs::remove_dir_all(home).expect("cleanup");
    }

    #[cfg(unix)]
    #[test]
    fn zsh_reports_the_directory_without_percent_artifacts() {
        // zsh ships on macOS and most CI images; skip the test where it does not.
        let probe = std::process::Command::new("zsh").arg("--version").output();
        if probe.map(|output| !output.status.success()).unwrap_or(true) {
            return;
        }
        let base = std::env::temp_dir()
            .canonicalize()
            .unwrap_or_else(|_| std::env::temp_dir());
        let home = base.join(format!("weft zsh pct {}", std::process::id()));
        let directory = home.join("pct%dir");
        std::fs::create_dir_all(&directory).expect("directory");

        let sessions = DesktopSessions::default();
        let integration = crate::shell::ShellIntegration::new(home.join("config.toml"));
        let preferences = weft_config::Desktop {
            terminal_context: true,
            ..Default::default()
        };
        let mut startup = integration.startup("zsh", &preferences).expect("startup");
        // A home without `.zshrc` keeps the runner's own profile from
        // interfering with the emitted cwd.
        startup
            .env
            .push(("HOME", home.to_string_lossy().into_owned()));
        let id = sessions
            .start_program("zsh", startup, 100, 40, Some(&home), None)
            .expect("shell");
        sessions.input(id, "cd 'pct%dir'\r").expect("cd");
        // The command echo matches before the shell reports the new cwd, so
        // poll the snapshot instead of waiting for text.
        let expected = directory.to_str().expect("utf8 directory");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let snapshot = loop {
            let snapshot = sessions
                .snapshot(id, None)
                .expect("snapshot")
                .expect("initial");
            if snapshot.cwd.as_deref() == Some(expected) {
                break snapshot;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "cwd never became {expected}: {:?}",
                snapshot.cwd
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        // A zsh pattern quirk used to append `%25` to every OSC 7 payload,
        // which decoded into a trailing `%` and broke splitting from the pane.
        assert_eq!(snapshot.cwd.as_deref(), directory.to_str());
        sessions.close(id).expect("close");
        std::fs::remove_dir_all(home).expect("cleanup");
    }

    #[cfg(unix)]
    #[test]
    fn a_created_shell_keeps_its_native_starting_directory_in_snapshots() {
        let directory =
            std::env::temp_dir().join(format!("weft desktop cwd 日本語 {}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("directory");
        let sessions = DesktopSessions::default();
        let id = sessions
            .create_in(80, 24, Some(&directory), Some("/bin/sh"))
            .expect("shell");
        let snapshot = sessions
            .snapshot(id, None)
            .expect("snapshot")
            .expect("initial");
        assert_eq!(snapshot.cwd.as_deref(), directory.to_str());
        sessions.input(id, "pwd\r").expect("pwd");
        wait_for(&sessions, id, "weft desktop cwd");
        sessions.close(id).expect("close");
        std::fs::remove_dir(directory).expect("cleanup");
    }

    #[cfg(unix)]
    #[test]
    fn scrollback_snapshots_clamp_history_and_leave_the_live_grid_untouched() {
        let sessions = DesktopSessions::default();
        let id = sessions
            .create_program("/bin/sh", &["-c", "exec sleep 30"], 20, 3)
            .expect("quiet shell");
        let session = sessions.session(id).expect("session");
        lock(&session.screen)
            .expect("screen")
            .feed(b"one\r\ntwo\r\nthree\r\nfour");
        let live = sessions.snapshot(id, None).expect("live").expect("initial");
        let text = |snapshot: &Snapshot, index: usize| {
            row(snapshot, index)
                .iter()
                .map(|cell| cell.text.as_ref())
                .collect::<String>()
                .trim_end()
                .to_owned()
        };
        assert_eq!(text(&live, 0), "two");
        let history = sessions
            .snapshot_scrolled(id, None, usize::MAX)
            .expect("history")
            .expect("snapshot");
        assert_eq!(history.scroll, live.history_len);
        assert_eq!(history.scroll, 1);
        assert_eq!(text(&history, 0), "one");
        assert!(!history.cursor.visible);
        let again = sessions
            .snapshot(id, None)
            .expect("live again")
            .expect("snapshot");
        assert_eq!(text(&again, 0), "two");
        assert_eq!(again.scroll, 0);
        assert_eq!(again.revision, live.revision);
        sessions.resize(id, 30, 3).expect("resize");
        let resized = sessions
            .snapshot_scrolled(id, None, usize::MAX)
            .expect("resized")
            .expect("snapshot");
        assert_eq!(row(&resized, 0).len(), 30);
        lock(&session.screen)
            .expect("screen")
            .feed(b"\x1b[?1049hALT");
        let alternate = sessions
            .snapshot_scrolled(id, None, usize::MAX)
            .expect("alternate")
            .expect("snapshot");
        assert_eq!(alternate.scroll, 0);
        assert_eq!(alternate.history_len, 0);
        assert!(alternate.cursor.visible);
        sessions.close(id).expect("close");
    }

    #[cfg(unix)]
    #[test]
    fn blocked_input_is_bounded_and_does_not_block_snapshot_resize_or_close() {
        let sessions = Arc::new(DesktopSessions::default());
        let id = sessions
            .create_program(
                "/bin/sh",
                &["-c", "stty raw -echo; printf BLOCKED-READY; exec sleep 30"],
                80,
                24,
            )
            .expect("shell");
        wait_for(&sessions, id, "BLOCKED-READY");
        let session = sessions.session(id).expect("session");
        let weak = Arc::downgrade(&session);
        drop(session);
        let (sender, receiver) = std::sync::mpsc::channel();
        let writing = Arc::clone(&sessions);
        std::thread::spawn(move || {
            let input = "x".repeat(INPUT_LIMIT);
            let mut result = Err("queue did not fill".to_owned());
            for _ in 0..INPUT_QUEUE_CAPACITY * 4 {
                if let Err(error) = writing.input(id, &input) {
                    result = Ok(error);
                    break;
                }
            }
            let _ = sender.send(result);
        });
        let error = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("input remains responsive")
            .expect("bounded queue");
        assert!(error.contains("queue is full"));
        let (sender, receiver) = std::sync::mpsc::channel();
        let control = Arc::clone(&sessions);
        std::thread::spawn(move || {
            let result = control
                .snapshot(id, None)
                .and_then(|_| control.resize(id, 90, 30))
                .and_then(|()| control.close(id));
            let _ = sender.send(result);
        });
        receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("snapshot resize and close stay responsive")
            .expect("control operations");
        assert!(sessions.snapshot(id, None).is_err());
        let deadline = Instant::now() + Duration::from_secs(5);
        while weak.upgrade().is_some() {
            assert!(
                Instant::now() < deadline,
                "PTY reader retained a closed session"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(unix)]
    #[test]
    fn writer_errors_are_visible_in_changed_snapshots() {
        let sessions = DesktopSessions::default();
        let id = sessions
            .create_program("/bin/sh", &["-c", "exec sleep 30"], 80, 24)
            .expect("shell");
        let before = sessions
            .snapshot(id, None)
            .expect("snapshot")
            .expect("initial");
        let session = sessions.session(id).expect("session");
        session.write_failed(&std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "test input failure",
        ));
        let after = sessions
            .snapshot(id, Some(before.revision))
            .expect("snapshot")
            .expect("changed");
        assert!(
            after
                .error
                .as_deref()
                .is_some_and(|error| error.contains("test input failure"))
        );
        assert!(after.exited);
        assert!(sessions.input(id, "x").is_err());
        sessions.close(id).expect("close");
    }

    #[cfg(windows)]
    #[test]
    fn windows_shells_report_directory_changes_to_new_panes() {
        let root = std::env::temp_dir().join(format!("weft cwd {}", std::process::id()));
        let child = root.join("carpeta ñ;100%20");
        std::fs::create_dir_all(&child).expect("fixture");
        let config = root.join("config.toml");
        let sessions = DesktopSessions::new(config.clone());
        let cmd = sessions
            .create_in(160, 24, Some(&root), Some("cmd.exe"))
            .expect("CMD");
        sessions
            .input(cmd, "cd \"carpeta ñ;100%20\"\r")
            .expect("cd");

        let integration = crate::shell::ShellIntegration::new(config);
        let mut startup = integration
            .startup(
                "powershell.exe",
                &weft_config::Desktop {
                    terminal_context: true,
                    prompt_hide_git: true,
                    ..Default::default()
                },
            )
            .expect("PowerShell integration");
        startup.args.insert(0, "-NoProfile".into());
        startup
            .args
            .last_mut()
            .unwrap()
            .push_str("\nSet-Location -LiteralPath 'carpeta ñ;100%20'");
        let ps = sessions
            .start_program("powershell.exe", startup, 160, 24, Some(&root), None)
            .expect("PowerShell");

        let deadline = Instant::now() + Duration::from_secs(20);
        // The temp dir may be reported as an 8.3 short name (RUNNER~1) by
        // std::env::temp_dir while the shell reports the long one: both are
        // the same directory, so the comparison canonicalizes.
        let same_directory = |left: &Path, right: &Path| {
            left.canonicalize().ok() == right.canonicalize().ok() && left.exists()
        };
        for id in [cmd, ps] {
            loop {
                let cwd = sessions.cwd(id).expect("directory").expect("cwd");
                if same_directory(Path::new(&cwd), &child) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "pane {id} reported {cwd:?}, expected {child:?}"
                );
                std::thread::sleep(Duration::from_millis(30));
            }
            let sibling = sessions
                .create_child(id, 120, 24, Some("cmd.exe"))
                .expect("split");
            let sibling_cwd = PathBuf::from(sessions.cwd(sibling).unwrap().unwrap());
            assert!(
                same_directory(&sibling_cwd, &child),
                "split reported {sibling_cwd:?}, expected {child:?}"
            );
            sessions.close(sibling).expect("close split");
            sessions.close(id).expect("close shell");
        }
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[cfg(windows)]
    #[test]
    fn a_real_conpty_reports_output_resize_and_close() {
        let sessions = DesktopSessions::default();
        let id = sessions.create(80, 24).expect("shell");
        sessions
            .input(id, "echo weft-native-ready\r")
            .expect("input");
        wait_for(&sessions, id, "weft-native-ready");
        sessions.resize(id, 90, 30).expect("resize");
        let snapshot = sessions
            .snapshot(id, None)
            .expect("snapshot")
            .expect("grid");
        assert_eq!((snapshot.cols, snapshot.rows), (90, 30));
        assert_eq!(row(&snapshot, 0).len(), 90);
        sessions.close(id).expect("close");
        assert!(sessions.snapshot(id, None).is_err());
    }
}
