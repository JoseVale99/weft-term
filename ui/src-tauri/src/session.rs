//! Native PTY sessions and incremental terminal snapshots for the desktop host.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use weft_term::{Cell, Color, Session, Terminal, Wide};

const INPUT_LIMIT: usize = 64 * 1024;
const INPUT_QUEUE_CAPACITY: usize = 16;
const DEFAULT_FG: [u8; 3] = [214, 217, 224];
const DEFAULT_BG: [u8; 3] = [18, 21, 26];
const PALETTE: [[u8; 3]; 16] = [
    [23, 28, 36],
    [224, 108, 117],
    [152, 195, 121],
    [229, 192, 123],
    [97, 175, 239],
    [198, 120, 221],
    [86, 182, 194],
    [214, 217, 224],
    [92, 99, 112],
    [239, 127, 136],
    [173, 213, 145],
    [240, 207, 145],
    [126, 190, 245],
    [213, 151, 234],
    [119, 203, 213],
    [245, 247, 250],
];

#[derive(Debug, Serialize)]
pub struct CursorDto {
    pub x: usize,
    pub y: usize,
    pub visible: bool,
}

#[derive(Debug, Serialize)]
pub struct CellDto {
    pub text: String,
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// One for an ordinary cell, two for a wide leading cell, zero for its tail.
    pub wide: u8,
}

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub id: u64,
    pub revision: u64,
    pub cols: usize,
    pub rows: usize,
    pub title: String,
    pub cursor: CursorDto,
    pub lines: Vec<Vec<CellDto>>,
    pub exited: bool,
    pub history_len: usize,
    pub scroll: usize,
    pub bracketed_paste: bool,
    pub cwd: Option<String>,
    pub error: Option<String>,
}

struct Screen {
    terminal: Terminal,
    revision: u64,
    exited: bool,
    cwd: Option<String>,
    error: Option<String>,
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
}

struct RunningSession {
    process: Mutex<Option<Session>>,
    screen: Mutex<Screen>,
    input: SyncSender<Vec<u8>>,
    stopped: AtomicBool,
}

impl RunningSession {
    fn mark_exited(&self) -> Result<(), String> {
        let mut screen = lock(&self.screen)?;
        if !screen.exited {
            screen.exited = true;
            screen.revision = screen.revision.saturating_add(1);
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
        }
        let _ = self.terminate();
    }
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    sessions: BTreeMap<u64, Arc<RunningSession>>,
}

#[derive(Default)]
pub struct DesktopSessions {
    registry: Mutex<Registry>,
}

impl DesktopSessions {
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
        let configured = platform::shell();
        let shell = shell.unwrap_or(&configured);
        if shell.trim().is_empty() || shell.chars().any(char::is_control) {
            return Err(
                "shell executable must be non-empty and contain no control characters".to_owned(),
            );
        }
        self.start_program(shell, &[], cols, rows, directory)
    }

    #[cfg(test)]
    fn create_program(
        &self,
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
    ) -> Result<u64, String> {
        self.start_program(program, args, cols, rows, None)
    }

    fn start_program(
        &self,
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
        directory: Option<&Path>,
    ) -> Result<u64, String> {
        dimensions(cols, rows)?;
        let directory = directory
            .map(std::path::absolute)
            .transpose()
            .map_err(|error| error.to_string())?;
        if directory.as_ref().is_some_and(|path| !path.is_dir()) {
            return Err("working directory does not exist or is not a directory".to_owned());
        }
        let cwd = directory
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .map(|path| path.to_string_lossy().into_owned());
        let process =
            Session::spawn_stamped_in(program, args, cols, rows, &[], directory.as_deref())
                .map_err(|error| format!("could not start shell: {error}"))?;
        let mut reader = process
            .try_clone_master()
            .map_err(|error| error.to_string())?;
        let mut writer = process
            .try_clone_writer()
            .map_err(|error| error.to_string())?;
        let (input, writes) = sync_channel::<Vec<u8>>(INPUT_QUEUE_CAPACITY);
        let session = Arc::new(RunningSession {
            process: Mutex::new(Some(process)),
            screen: Mutex::new(Screen {
                terminal: Terminal::new(cols, rows),
                revision: 1,
                exited: false,
                cwd,
                error: None,
            }),
            input,
            stopped: AtomicBool::new(false),
        });
        let mut registry = lock(&self.registry)?;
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
                                Ok(mut screen) => screen.feed(&buffer[..count]),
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
        {
            let process = lock(&session.process)?;
            process
                .as_ref()
                .ok_or("session is closed")?
                .resize(cols, rows)
                .map_err(|error| error.to_string())?;
        }
        let mut screen = lock(&session.screen)?;
        if screen.terminal.grid.cols() != cols || screen.terminal.grid.rows() != rows {
            screen.terminal.resize(cols, rows);
            screen.revision = screen.revision.saturating_add(1);
        }
        Ok(())
    }

    pub fn snapshot(&self, id: u64, revision: Option<u64>) -> Result<Option<Snapshot>, String> {
        self.snapshot_scrolled(id, revision, 0)
    }

    /// The caller sends no revision when its requested scroll offset changes.
    pub fn snapshot_scrolled(
        &self,
        id: u64,
        revision: Option<u64>,
        scroll: usize,
    ) -> Result<Option<Snapshot>, String> {
        let session = self.session(id)?;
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
        let screen = lock(&session.screen)?;
        if revision == Some(screen.revision) {
            return Ok(None);
        }
        let grid = &screen.terminal.grid;
        let scroll = scroll.min(grid.history_len());
        let cursor = grid.cursor();
        Ok(Some(Snapshot {
            id,
            revision: screen.revision,
            cols: grid.cols(),
            rows: grid.rows(),
            title: grid.title.clone(),
            cursor: CursorDto {
                x: cursor.x,
                y: cursor.y,
                visible: grid.cursor_visible && !screen.exited && scroll == 0,
            },
            lines: (0..grid.rows())
                .map(|row| {
                    (0..grid.cols())
                        .map(|column| cell(&grid.view_cell(column, row, scroll)))
                        .collect()
                })
                .collect(),
            exited: screen.exited,
            history_len: grid.history_len(),
            scroll,
            bracketed_paste: screen.terminal.bracketed_paste(),
            cwd: screen.cwd.clone(),
            error: screen.error.clone(),
        }))
    }

    pub fn close(&self, id: u64) -> Result<(), String> {
        let session = lock(&self.registry)?
            .sessions
            .remove(&id)
            .ok_or("unknown session")?;
        session.terminate()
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
        // A poisoned registry must still release its child processes.
        let registry = self
            .registry
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for session in registry.sessions.values() {
            let _ = session.terminate();
        }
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

fn color(color: Color) -> Option<[u8; 3]> {
    match color {
        Color::Default => None,
        Color::Rgb(red, green, blue) => Some([red, green, blue]),
        Color::Indexed(index @ 0..=15) => Some(PALETTE[usize::from(index)]),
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

fn cell(cell: &Cell) -> CellDto {
    let mut fg = color(cell.fg);
    let mut bg = color(cell.bg);
    if cell.attrs.reverse {
        (fg, bg) = (
            Some(bg.unwrap_or(DEFAULT_BG)),
            Some(fg.unwrap_or(DEFAULT_FG)),
        );
    }
    if cell.attrs.dim {
        fg = Some(fg.unwrap_or(DEFAULT_FG).map(|channel| channel / 2));
    }
    let wide = match cell.wide {
        Wide::No => 1,
        Wide::Leading => 2,
        Wide::Trailing => 0,
    };
    CellDto {
        text: if cell.attrs.hidden || wide == 0 {
            String::new()
        } else {
            cell.ch.to_string()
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
        if bytes.len() >= 4
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
            && bytes[3] == b'/'
        {
            path.remove(0);
        }
        path
    }

    #[cfg(unix)]
    pub fn shell() -> String {
        std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty())
            .unwrap_or_else(|| "/bin/sh".to_owned())
    }

    #[cfg(windows)]
    pub fn shell() -> String {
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

    fn wait_for(sessions: &DesktopSessions, id: u64, needle: &str) -> Snapshot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let snapshot = sessions
                .snapshot(id, None)
                .expect("snapshot")
                .expect("initial snapshot");
            let text: String = snapshot
                .lines
                .iter()
                .flat_map(|line| line.iter())
                .map(|cell| cell.text.as_str())
                .collect();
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
        let first = cell(&terminal.grid.cell(0, 0));
        assert_eq!(first.fg, Some([255, 0, 0]));
        assert!(first.bold && first.italic && first.underline);
        assert_eq!(first.wide, 2);
        let trailing = cell(&terminal.grid.cell(1, 0));
        assert_eq!(trailing.wide, 0);
        assert!(trailing.text.is_empty());
        let reverse = cell(&terminal.grid.cell(2, 0));
        assert_eq!(reverse.fg, Some(DEFAULT_BG));
        assert_eq!(reverse.bg, Some(DEFAULT_FG));
        assert_eq!(color(Color::Indexed(255)), Some([238; 3]));
    }

    #[test]
    fn directory_reports_are_incremental_and_do_not_accumulate_terminal_events() {
        let mut screen = Screen {
            terminal: Terminal::new(20, 2),
            revision: 1,
            exited: false,
            cwd: Some("initial".to_owned()),
            error: None,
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
        assert_eq!(resized.lines[0].len(), 90);
        assert!(sessions.input(id, &"x".repeat(INPUT_LIMIT + 1)).is_err());
        sessions.close(id).expect("close");
        assert!(sessions.snapshot(id, None).is_err());

        let reply = sessions.create_program("/bin/sh", &["-c", "stty raw -echo; printf '\\033[6n'; dd bs=1 count=6 2>/dev/null | od -An -tx1; printf 'REPLY-END\\r\\n'"], 80, 24).expect("reply session");
        let snapshot = wait_for(&sessions, reply, "REPLY-END");
        let text: String = snapshot
            .lines
            .iter()
            .flat_map(|line| line.iter())
            .map(|cell| cell.text.as_str())
            .collect();
        assert!(
            text.contains("1b 5b 31 3b 31 52"),
            "device status response missing: {text}"
        );
        sessions.close(reply).expect("close reply session");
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
        let text = |snapshot: &Snapshot, row: usize| {
            snapshot.lines[row]
                .iter()
                .map(|cell| cell.text.as_str())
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
        assert_eq!(resized.lines[0].len(), 30);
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
        sessions.close(id).expect("close");
        assert!(sessions.snapshot(id, None).is_err());
    }
}
