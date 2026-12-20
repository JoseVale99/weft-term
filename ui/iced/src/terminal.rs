use crate::Message;
use iced::{
    Task,
    futures::{SinkExt, Stream, StreamExt, channel::mpsc, stream},
    keyboard::{Key, Modifiers, key::Named},
    widget::{canvas, pane_grid::Pane},
};
use pollster::block_on;
use std::{
    io::{self, Read, Write},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};
use weft_term::{Session, Terminal};

type PtyData = Result<Vec<u8>, String>;
const REDRAW: &[u8] = b"\x1b[24;5~"; // Ctrl+F12
fn redraw_key(shell: &str) -> &'static [u8] {
    // Bash 3.2 on macOS only supports two-byte bindings for bind -x.
    if shell == "bash" { b"\x18\x1d" } else { REDRAW }
}

// Drain already queued reads only. Never delay an interactive keystroke for a batch.
fn batches(rx: mpsc::Receiver<PtyData>) -> impl Stream<Item = PtyData> {
    stream::unfold((rx, None), |(mut rx, mut pending)| async move {
        let mut item = match pending.take() {
            Some(e) => Err(e),
            None => rx.next().await?,
        };
        if let Ok(bytes) = &mut item {
            for _ in 1..4 {
                match rx.try_recv() {
                    Ok(Ok(chunk)) => bytes.extend_from_slice(&chunk),
                    Ok(Err(e)) => {
                        pending = Some(e);
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        Some((item, (rx, pending)))
    })
}
#[derive(Default)]
struct LineMatches {
    query: String,
    rows: Vec<(usize, String)>,
}
struct FrozenView {
    cells: Vec<weft_term::Cell>,
    wraps: Vec<usize>,
    cols: usize,
}
pub struct Screen {
    frozen: Option<FrozenView>,
    matches: std::cell::RefCell<LineMatches>,
    pub term: Terminal,
    session: Option<Session>,
    pub input: Option<std::sync::Arc<SyncSender<Vec<u8>>>>,
    pub directory: String,
    pub directory_fallback: bool,
    pub initial_focus: bool,
    pub selection: Option<(usize, usize)>,
    pub branch: String,
    pub node: String,
    pub shell: String,
    pub prompt_ready: bool,
    pub awaiting_echo: std::cell::Cell<bool>,
    pub prompt_epoch: u64,
    pub epoch: u64,
    pub started_with: Option<crate::shell_settings::Options>,
    redraw: Option<tempfile::TempDir>,
    pub offset: usize,
    pub cache: canvas::Cache,
    links: std::cell::OnceCell<Vec<crate::links::Link>>,
    pub error: Option<String>,
}

impl Screen {
    pub fn new() -> Self {
        Self::with_size(80, 24)
    }
    pub(super) fn with_size(cols: usize, rows: usize) -> Self {
        Self {
            matches: Default::default(),
            term: {
                let mut t = Terminal::new(cols, rows);
                t.enable_block_output();
                t
            },
            session: None,
            input: None,
            directory: String::new(),
            directory_fallback: false,
            initial_focus: false,
            selection: None,
            frozen: None,
            branch: String::new(),
            node: String::new(),
            shell: String::new(),
            prompt_ready: false,
            awaiting_echo: false.into(),
            prompt_epoch: 0,
            epoch: 0,
            started_with: None,
            redraw: None,
            offset: 0,
            cache: canvas::Cache::default(),
            links: Default::default(),
            error: None,
        }
    }
    pub fn resolve_directory(&mut self) {
        let path = std::path::Path::new(&self.directory);
        if !path.is_absolute() || !path.is_dir() {
            self.directory_fallback = !self.directory.is_empty();
            self.directory = crate::workspace::home_directory();
        }
    }
    pub fn start(
        &mut self,
        tab: u64,
        id: Pane,
        prefs: &crate::workspace::Preferences,
    ) -> Task<Message> {
        self.resolve_directory();
        match self.spawn(tab, id, prefs) {
            Ok(task) => task,
            Err(e) => {
                self.error = Some(e.to_string());
                Task::none()
            }
        }
    }
    pub fn outdated(&self, settings: crate::shell_settings::Options) -> bool {
        self.input.is_some() && self.started_with.is_some_and(|s| s != settings)
    }
    pub fn refresh_prompt(&self) {
        // The shell opts in after registering its own redraw handler. Never
        // synthesize Enter, interrupt a process, or edit the current line.
        if self.prompt_ready
            && !self.term.grid.alt_active()
            && !self.awaiting_echo.get()
            && self
                .redraw
                .as_ref()
                .is_some_and(|dir| dir.path().join("ready").is_file())
            && let Some(tx) = &self.input
        {
            let _ = tx.try_send(redraw_key(&self.shell).to_vec());
        }
    }
    pub fn restart(
        &mut self,
        tab: u64,
        id: Pane,
        prefs: &crate::workspace::Preferences,
    ) -> io::Result<Task<Message>> {
        let mut next = Screen::new();
        next.directory = self.directory.clone();
        next.resolve_directory();
        next.epoch = self.epoch + 1;
        next.prompt_epoch = self.prompt_epoch + 1;
        next.term
            .resize(self.term.grid.cols(), self.term.grid.rows());
        // Keep the old session alive until its replacement has opened successfully.
        let task = next.spawn(tab, id, prefs)?;
        *self = next;
        Ok(task)
    }
    fn spawn(
        &mut self,
        tab: u64,
        id: Pane,
        prefs: &crate::workspace::Preferences,
    ) -> io::Result<Task<Message>> {
        static HOOKS: std::sync::OnceLock<crate::shell::ShellIntegration> =
            std::sync::OnceLock::new();
        let hooks = HOOKS.get_or_init(|| {
            crate::shell::ShellIntegration::new(crate::workspace::profile().join("config.toml"))
        });
        let configured = crate::workspace::configured_shell(&crate::workspace::config(), prefs);
        let shell = crate::shell::selected(configured.as_deref());
        let shell = crate::shell::find_executable(&shell).unwrap_or(shell);
        self.shell = std::path::Path::new(&shell)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let mut settings = prefs.desktop.clone();
        settings.terminal_context = prefs.context;
        let mut init = hooks.startup(&shell, &settings).map_err(io::Error::other)?;
        if init.env.iter().any(|(key, _)| *key == "WEFT_SHELL_OPTIONS")
            && let Ok(dir) = tempfile::tempdir()
        {
            init.env.push((
                "WEFT_REDRAW_READY",
                dir.path().join("ready").display().to_string(),
            ));
            self.redraw = Some(dir);
        }
        init.env.extend([
            ("TERM", "xterm-256color".into()),
            ("COLORTERM", "truecolor".into()),
        ]);
        let args = init.args.iter().map(String::as_str).collect::<Vec<_>>();
        let dir = std::path::Path::new(&self.directory);
        let session = Session::spawn_stamped_in(
            &shell,
            &args,
            self.term.grid.cols(),
            self.term.grid.rows(),
            &init.env,
            dir.is_absolute().then_some(dir),
        )?;
        self.branch = branch(&self.directory);
        let mut reader = session.try_clone_master()?;
        let mut writer = session.try_clone_writer()?;
        let (input, rx) = sync_channel::<Vec<u8>>(128);
        let (mut tx, output) = mpsc::channel(8);
        let mut errors = tx.clone();
        let epoch = self.epoch;
        thread::Builder::new()
            .name("iced-input".into())
            .spawn(move || {
                for bytes in rx {
                    if let Err(e) = writer.write_all(&bytes) {
                        let _ = block_on(errors.send(Err(e.to_string())));
                        break;
                    }
                }
            })?;
        thread::Builder::new()
            .name("iced-output".into())
            .spawn(move || {
                let mut buf = [0; 16384];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if block_on(tx.send(Ok(buf[..n].to_vec()))).is_err() {
                                return;
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let _ = block_on(tx.send(Err("Sesión terminada".into())));
            })?;
        self.input = Some(std::sync::Arc::new(input));
        self.session = Some(session);
        Ok(Task::stream(batches(output).map(move |item| match item {
            Ok(bytes) => Message::Output(tab, id, epoch, bytes),
            Err(e) => Message::Ended(tab, id, epoch, e),
        })))
    }
    // Repainting the panel or expanding a block should not rescan scrollback.
    pub fn matching_lines(&self, needle: &str) -> std::cell::Ref<'_, [(usize, String)]> {
        let mut cache = self.matches.borrow_mut();
        if cache.query != needle {
            cache.query = needle.to_owned();
            let g = &self.term.grid;
            cache.rows = (0..g.history_len() + g.rows())
                .rev()
                .filter_map(|n| {
                    let offset = g.history_len().saturating_sub(n);
                    let value = g.view_line(n.saturating_sub(g.history_len()), offset);
                    value
                        .to_lowercase()
                        .contains(needle)
                        .then_some((offset, value))
                })
                .take(60)
                .collect();
        }
        drop(cache);
        std::cell::Ref::map(self.matches.borrow(), |m| m.rows.as_slice())
    }
    pub fn links(&self) -> &[crate::links::Link] {
        self.links
            .get_or_init(|| crate::links::visible(&self.term.grid, self.offset))
    }
    pub fn end(&mut self, reason: String) {
        self.clear_selection();
        self.input = None;
        self.session = None;
        self.error = Some(reason);
        self.matches.get_mut().query.clear();
        self.links.take();
        self.cache.clear();
    }
    /// Only bypass the application update when no UI state needs clearing.
    /// Failure leaves the key unhandled so the usual error path still runs.
    pub fn queue_live_text(&self, text: &str) -> bool {
        if text.is_empty()
            || self.prompt_ready
            || self.directory_fallback
            || self.offset != 0
            || self.selection.is_some()
            || self.error.is_some()
        {
            return false;
        }
        let Some(tx) = &self.input else { return false };
        if tx.try_send(text.as_bytes().to_vec()).is_err() {
            return false;
        }
        self.awaiting_echo.set(true);
        true
    }
    pub fn write(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.directory_fallback = false;
        if let Some(tx) = &self.input
            && let Err(err) = tx.try_send(bytes)
        {
            self.error = Some(err.to_string());
        }
    }
    pub fn select(&mut self, a: usize, b: usize) {
        if a == b {
            self.clear_selection();
        } else {
            self.selection = Some((a, b));
        }
    }
    pub fn clear_selection(&mut self) {
        self.selection = None;
        if self.frozen.take().is_some() {
            self.links.take();
            self.cache.clear();
        }
    }
    pub fn visible_row(&self, y: usize) -> &[weft_term::Cell] {
        if let Some(view) = &self.frozen {
            &view.cells[y * view.cols..(y + 1) * view.cols]
        } else {
            self.term.grid.view_row(y, self.offset)
        }
    }
    pub fn feed(&mut self, data: &[u8]) {
        // Snapshot only the visible cells, and only if output arrives during selection.
        if self.selection.is_some() && self.frozen.is_none() {
            let grid = &self.term.grid;
            let mut cells = Vec::with_capacity(grid.cols() * grid.rows());
            let mut wraps = Vec::with_capacity(grid.rows());
            for y in 0..grid.rows() {
                cells.extend_from_slice(grid.view_row(y, self.offset));
                wraps.push(grid.view_row_wrap(y, self.offset));
            }
            self.links();
            self.frozen = Some(FrozenView {
                cells,
                wraps,
                cols: grid.cols(),
            });
        }
        let reply = self.term.feed(data);
        for event in self.term.take_events() {
            match event {
                weft_term::Event::PromptStart => {
                    self.prompt_ready = true;
                    self.prompt_epoch += 1;
                }
                weft_term::Event::CommandStart => self.prompt_ready = false,
                weft_term::Event::Cwd(uri) => {
                    if matches!(self.shell.as_str(), "pwsh" | "powershell") {
                        self.prompt_ready = true;
                        self.prompt_epoch += 1;
                    }

                    let directory = weft_term::osc::cwd_from_uri(&uri);
                    if std::path::Path::new(&directory).is_absolute() {
                        self.directory = directory;
                    }
                    self.branch = branch(&self.directory);
                }
                _ => {}
            }
        }
        if self.prompt_ready
            && !self.term.grid.alt_active()
            && self.term.grid.cursor().y < self.term.grid.rows()
        {
            let y = self.term.grid.cursor().y;
            for i in (y.saturating_sub(2)..=y).rev() {
                let line = self.term.grid.view_line(i, 0);
                if let Some((_, version)) = line.rsplit_once("Node v")
                    && let Some(v) = version.split_whitespace().next()
                    && v.len() < 24
                    && v.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
                {
                    self.node = format!("v{v}");
                    break;
                }
            }
        }
        self.write(reply);
        self.offset = self.offset.min(self.term.grid.history_len());
        self.matches.get_mut().query.clear();
        if self.frozen.is_none() {
            self.links.take();
            self.cache.clear();
        }
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        if (cols, rows) == (self.term.grid.cols(), self.term.grid.rows()) {
            return;
        }
        if let Some(s) = &self.session
            && let Err(e) = s.resize(cols, rows)
        {
            self.error = Some(e.to_string());
            return;
        }
        self.clear_selection();
        if cfg!(windows) {
            self.term.grid.resize_conpty(cols, rows);
        } else {
            self.term.resize(cols, rows);
        }
        self.offset = self.offset.min(self.term.grid.history_len());
        self.matches.get_mut().query.clear();
        self.links.take();
        self.cache.clear();
    }
    pub fn scroll(&mut self, n: isize) {
        self.clear_selection();
        self.offset = self
            .offset
            .saturating_add_signed(n)
            .min(self.term.grid.history_len());
        self.matches.get_mut().query.clear();
        self.links.take();
        self.cache.clear();
    }
}

fn branch(directory: &str) -> String {
    for ancestor in std::path::Path::new(directory).ancestors() {
        let head = ancestor.join(".git/HEAD");
        if let Ok(meta) = head.symlink_metadata()
            && meta.is_file()
            && meta.len() < 4096
            && let Ok(value) = std::fs::read_to_string(head)
        {
            return value
                .trim()
                .strip_prefix("ref: refs/heads/")
                .unwrap_or("")
                .chars()
                .take(40)
                .collect();
        }
    }
    String::new()
}
impl Screen {
    // Selection endpoints are exclusive cell offsets. Include the whole glyph
    // when either boundary cuts through a double-width character.
    pub fn selected_rows(&self) -> impl Iterator<Item = (usize, std::ops::Range<usize>)> + '_ {
        let g = &self.term.grid;
        let cols = g.cols();
        let limit = cols * g.rows();
        let (a, b) = self.selection.unwrap_or((0, limit));
        let start = a.min(b).min(limit);
        let end = a.max(b).min(limit);
        (start / cols..end.div_ceil(cols)).map(move |y| {
            let row = self.visible_row(y);
            let mut left = start.saturating_sub(y * cols).min(row.len());
            let mut right = (end - y * cols).min(cols).min(row.len());
            if left > 0 && left < row.len() && row[left].wide == weft_term::Wide::Trailing {
                left -= 1;
            }
            if right < row.len() && row[right].wide == weft_term::Wide::Trailing {
                right += 1;
            }
            (y, left..right)
        })
    }
    pub fn copy_text(&self) -> String {
        let g = &self.term.grid;
        let mut result = String::new();
        let mut line = String::new();
        for (y, range) in self.selected_rows() {
            line.clear();
            for c in &self.visible_row(y)[range] {
                if c.wide != weft_term::Wide::Trailing && !c.attrs.hidden {
                    line.push(c.ch)
                }
            }
            if self
                .frozen
                .as_ref()
                .map_or_else(|| g.view_row_wrap(y, self.offset), |view| view.wraps[y])
                == 0
            {
                result.push_str(line.trim_end());
                result.push('\n')
            } else {
                result.push_str(&line)
            }
        }
        result.truncate(result.trim_end_matches('\n').len());
        result
    }
}
pub fn encode(key: Key<&str>, mods: Modifiers, text: Option<&str>) -> Vec<u8> {
    let value = match key {
        Key::Named(n) => match n {
            Named::F1 => "\x1bOP",
            Named::F2 => "\x1bOQ",
            Named::F3 => "\x1bOR",
            Named::F4 => "\x1bOS",
            Named::F5 => "\x1b[15~",
            Named::F6 => "\x1b[17~",
            Named::F7 => "\x1b[18~",
            Named::F8 => "\x1b[19~",
            Named::F9 => "\x1b[20~",
            Named::F10 => "\x1b[21~",
            Named::F11 => "\x1b[23~",
            Named::F12 => "\x1b[24~",
            Named::Enter => "\r",
            Named::Backspace => "\x7f",
            Named::Escape => "\x1b",
            Named::Tab if mods.shift() => "\x1b[Z",
            Named::Tab => "\t",
            Named::ArrowLeft => "\x1b[D",
            Named::ArrowRight => "\x1b[C",
            Named::ArrowUp => "\x1b[A",
            Named::ArrowDown => "\x1b[B",
            Named::Home => "\x1b[H",
            Named::End => "\x1b[F",
            Named::Delete => "\x1b[3~",
            Named::Insert => "\x1b[2~",
            Named::PageUp => "\x1b[5~",
            Named::PageDown => "\x1b[6~",
            Named::Space if mods.control() => return vec![0],
            _ => text.unwrap_or_default(),
        },
        Key::Character(c) if mods.control() && c.len() == 1 => {
            let ch = c.as_bytes()[0].to_ascii_uppercase();
            if (64..=95).contains(&ch) {
                return vec![ch & 31];
            } else {
                return vec![];
            }
        }
        _ => text.unwrap_or_default(),
    };
    if mods.alt() && !value.is_empty() {
        format!("\x1b{value}").into_bytes()
    } else {
        value.as_bytes().to_vec()
    }
}

#[test]
fn highlight_matches_copy_for_either_half_of_a_wide_character() {
    let mut s = Screen::new();
    s.feed("a界b".as_bytes());
    for (a, b) in [(1, 2), (3, 2)] {
        s.select(a, b);
        assert_eq!(s.selected_rows().collect::<Vec<_>>(), vec![(0, 1..3)]);
        assert_eq!(s.copy_text(), "界");
    }
    let cols = s.term.grid.cols();
    s.select(cols + 2, cols);
    assert_eq!(s.selected_rows().collect::<Vec<_>>(), vec![(1, 0..2)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_updates_idle_panes_without_submitting_input() {
        use crate::workspace::{Layout, Tab};
        let mut app = crate::App::empty();
        app.tabs = vec![
            Tab::new(1, &Layout::initial(false)),
            Tab::new(2, &Layout::initial(true)),
        ];
        let mut readers = vec![];
        for tab in &mut app.tabs {
            for (_, pane) in tab.panes.iter_mut() {
                let (tx, rx) = sync_channel(4);
                pane.input = Some(std::sync::Arc::new(tx));
                let dir = tempfile::tempdir().unwrap();
                std::fs::write(dir.path().join("ready"), "").unwrap();
                pane.redraw = Some(dir);
                pane.prompt_ready = !readers.is_empty();
                readers.push(rx);
            }
        }
        app.prefs = app.saved.clone();
        app.prefs.desktop.prompt_user = !app.saved.desktop.prompt_user;
        app.apply_saved_preferences();
        assert!(readers[0].try_recv().is_err());
        for rx in &readers[1..] {
            assert_eq!(rx.try_recv().unwrap(), REDRAW);
        }
        assert!(!REDRAW.contains(&b'\r') && !REDRAW.contains(&b'\n'));
        app.prefs.font += 1;
        app.apply_saved_preferences();
        assert!(readers.iter().all(|rx| rx.try_recv().is_err()));
    }

    #[test]
    #[ignore = "requires an interactive shell and a PTY"]
    fn live_prompt_in_a_real_shell() {
        use std::time::{Duration, Instant};
        let shell = std::env::var("WEFT_TEST_SHELL").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().join("weft-live-settings");
        std::fs::create_dir(&cwd).unwrap();
        let path = dir.path().join("shell-options");
        let mut prefs = crate::workspace::Preferences {
            context: true,
            ..Default::default()
        };
        prefs.desktop.terminal_context = true;
        prefs.desktop.prompt_hide_directory = true;
        prefs.desktop.prompt_user = false;
        prefs.desktop.prompt_host = false;
        prefs.desktop.prompt_time = false;
        prefs.desktop.prompt_node = false;
        prefs.desktop.prompt_hide_git = true;
        prefs.desktop.prompt_symbol = weft_config::PromptSymbol::Chevron;
        crate::shell_settings::publish(&path, &prefs).unwrap();
        let hooks = crate::shell::ShellIntegration::new(dir.path().join("config.toml"));
        let mut init = hooks.startup(&shell, &prefs.desktop).unwrap();
        if shell.ends_with("/zsh") {
            // Isolate the PTY from interactive system-wide completion setup.
            init.args.insert(0, "-d".into());
        }
        if cfg!(windows) {
            init.args.insert(0, "-NoProfile".to_owned());
        }
        init.env.push(("HOME", dir.path().display().to_string()));
        init.env.push(("TERM", "xterm-256color".into()));
        let ready = dir.path().join("ready");
        init.env
            .push(("WEFT_REDRAW_READY", ready.display().to_string()));
        let args: Vec<_> = init.args.iter().map(String::as_str).collect();
        let mut session =
            Session::spawn_stamped_in(&shell, &args, 150, 24, &init.env, Some(&cwd)).unwrap();
        let mut reader = session.try_clone_master().unwrap();
        let (tx, rx) = sync_channel(256);
        thread::spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let mut screen = Screen::with_size(150, 24);
        screen.shell = std::path::Path::new(&shell)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        screen.redraw = Some(dir);
        let (input, keys) = sync_channel(1);
        screen.input = Some(std::sync::Arc::new(input));
        let wait = |screen: &mut Screen, changed, session: &mut Session| {
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                let output = screen.copy_text();
                if ready.is_file()
                    && screen.prompt_ready
                    && if changed {
                        if shell.ends_with("/fish") {
                            // Fish keeps context outside its input prompt; the
                            // changed symbol still proves the live redraw.
                            output.lines().last() == Some(":")
                        } else {
                            output.contains("weft-live-settings")
                        }
                    } else {
                        output.contains('>')
                    }
                {
                    break;
                }
                match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(bytes) => {
                        screen.feed(&bytes);
                        for reply in keys.try_iter() {
                            session.write(&reply).unwrap();
                        }
                    }
                    Err(_) => panic!(
                        "{shell} changed={changed} registered={} prompt_ready={} output={output:?}",
                        ready.is_file(),
                        screen.prompt_ready
                    ),
                }
            }
        };
        wait(&mut screen, false, &mut session);
        prefs.desktop.prompt_hide_directory = false;
        prefs.desktop.prompt_symbol = weft_config::PromptSymbol::Colon;
        crate::shell_settings::publish(&path, &prefs).unwrap();
        screen.refresh_prompt();
        session.write(&keys.try_recv().unwrap()).unwrap();
        wait(&mut screen, true, &mut session);
    }
    #[test]
    fn live_output_preserves_only_the_selected_view_until_cleared() {
        let mut s = Screen::new();
        s.feed(b"first");
        s.select(0, 5);
        s.feed(b"\rnext!");
        s.feed(b"\rlater");
        assert_eq!(s.copy_text(), "first");
        assert_eq!(s.visible_row(0)[0].ch, 'f');
        assert_eq!(s.term.grid.view_line(0, 0), "later");
        s.scroll(0);
        assert!(s.frozen.is_none());
        assert_eq!(s.visible_row(0)[0].ch, 'l');
        s.select(1, 1);
        s.feed(b"!");
        assert!(s.frozen.is_none());
    }

    #[test]
    fn conpty_repaint_after_drag_keeps_upper_pane_history() {
        let mut s = Screen::new();
        s.resize(20, 4);
        s.feed(b"first\r\nsecond\r\nthird\r\nlast");
        s.term.grid.resize_conpty(20, 2);
        s.term.grid.resize_conpty(20, 4);
        s.feed(b"\x1b[2J\x1b[Hthird\r\nlast");
        s.scroll(100);
        assert_eq!(s.term.grid.view_line(0, s.offset), "first");
        assert_eq!(s.term.grid.view_line(1, s.offset), "second");
        s.scroll(-100);
        assert_eq!(s.term.grid.view_line(1, s.offset), "last");
    }

    #[test]
    fn real_vt_history_and_resize() {
        let mut s = Screen::new();
        s.resize(10, 2);
        s.feed(b"one\r\ntwo\r\nthree");
        s.scroll(100);
        assert_eq!(s.term.grid.view_line(0, s.offset), "one");
        s.scroll(-100);
        assert_eq!(s.term.grid.view_line(1, s.offset), "three");
    }
    #[test]
    fn coalesces_ready_chunks_but_never_waits_or_loses_the_exit() {
        let (mut tx, rx) = mpsc::channel(8);
        tx.try_send(Ok(b"first".to_vec())).unwrap();
        tx.try_send(Ok(b"second".to_vec())).unwrap();
        tx.try_send(Err("exit".into())).unwrap();
        let mut stream = Box::pin(batches(rx));
        assert_eq!(block_on(stream.next()), Some(Ok(b"firstsecond".to_vec())));
        assert_eq!(block_on(stream.next()), Some(Err("exit".into())));
        tx.try_send(Ok(b"one".to_vec())).unwrap();
        assert_eq!(block_on(stream.next()), Some(Ok(b"one".to_vec())));
    }
    #[test]
    fn a_command_cannot_change_the_node_prompt_badge() {
        let mut screen = Screen::new();
        screen.feed(b"\x1b]133;A\x07Node v22.");
        screen.feed(b"1.0\r\n> ");
        assert_eq!(screen.node, "v22.1.0");
        screen.feed(b"\x1b]133;C\x07Node v11.0.0\r\n");
        assert_eq!(screen.node, "v22.1.0");
    }
    #[cfg(windows)]
    #[test]
    fn power_shell_file_uri_reports_an_absolute_directory() {
        let mut screen = Screen::new();
        screen.feed(b"\x1b]7;file:///C:/Users/Test%20Folder\x07");
        assert_eq!(screen.directory, "C:/Users/Test Folder");
        assert!(std::path::Path::new(&screen.directory).is_absolute());
    }

    #[test]
    fn session_metadata_is_isolated() {
        let mut left = Screen::new();
        let right = Screen::new();
        let (report, expected) = if cfg!(windows) {
            ("C:\\tmp\\test folder", "C:\\tmp\\test folder")
        } else {
            ("file://localhost/tmp/test%20folder", "/tmp/test folder")
        };
        left.feed(format!("\x1b]7;{report}\x07").as_bytes());
        assert_eq!(left.directory, expected);
        assert!(right.directory.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn keyboard_round_trip_through_a_pty() {
        let mut session = Session::spawn(
            "/bin/sh",
            &["-c", "read word; printf 'received:%s' \"$word\""],
            80,
            24,
        )
        .expect("PTY");
        let mut reader = session.try_clone_master().expect("reader");
        let (tx, rx) = sync_channel(1);
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = reader.read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let mut data = encode(Key::Character("a"), Modifiers::empty(), Some("a"));
        data.extend(encode(Key::Named(Named::Enter), Modifiers::empty(), None));
        session.write(&data).expect("write");
        let bytes = rx
            .recv_timeout(std::time::Duration::from_secs(4))
            .expect("shell output");
        let mut screen = Screen::new();
        screen.feed(&bytes);
        assert!((0..24).any(|y| screen.term.grid.view_line(y, 0).contains("received:a")));
    }

    #[cfg(unix)]
    #[test]
    fn listing_icons_reach_the_terminal_for_ls_and_ll() {
        let dir = tempfile::tempdir().unwrap();
        let hooks = crate::shell::ShellIntegration::new(dir.path().join("config.toml"));
        std::fs::write(dir.path().join("sample.txt"), "").unwrap();
        for shell in ["/bin/bash", "/bin/zsh"] {
            if !std::path::Path::new(shell).exists() {
                continue;
            }
            let mut init = hooks
                .startup(
                    shell,
                    &weft_config::Desktop {
                        listing_icons: true,
                        terminal_context: false,
                        ..Default::default()
                    },
                )
                .unwrap();
            init.env.push(("HOME", dir.path().display().to_string()));
            init.env.retain(|(key, _)| *key != "WEFT_USER_ZDOTDIR_SET");
            init.env.push(("WEFT_USER_ZDOTDIR_SET", "0".into()));
            let mut args: Vec<_> = init.args.iter().map(String::as_str).collect();
            if shell.ends_with("/zsh") {
                args.insert(0, "-d");
            }
            args.extend(["-c", "ls; ll; ls .; ls -lh .; ls | cat"]);
            let session =
                Session::spawn_stamped_in(shell, &args, 100, 24, &init.env, Some(dir.path()))
                    .unwrap();
            let mut reader = session.try_clone_master().unwrap();
            let mut bytes = Vec::new();
            let _ = reader.read_to_end(&mut bytes);
            let mut screen = Screen::new();
            screen.feed(&bytes);
            let text = screen.copy_text();
            assert!(
                text.matches("📁 shell-startup/").count() == 2
                    && text.matches("📄 sample.txt").count() == 2
                    && text.lines().any(|line| line == "sample.txt"),
                "{shell}: {text}"
            );
            assert!(
                text.matches("📁 d").count() >= 4 && text.matches("📄 -").count() == 2,
                "{shell}: {text}"
            );
        }
    }

    #[test]
    fn input() {
        assert_eq!(
            encode(Key::Named(Named::F1), Modifiers::empty(), None),
            b"\x1bOP"
        );
        assert_eq!(
            encode(Key::Named(Named::F10), Modifiers::empty(), None),
            b"\x1b[21~"
        );
        assert_eq!(encode(Key::Character("c"), Modifiers::CTRL, None), [3]);
        assert_eq!(
            encode(Key::Named(Named::ArrowLeft), Modifiers::empty(), None),
            b"\x1b[D"
        );
        assert_eq!(
            encode(Key::Character("ñ"), Modifiers::empty(), Some("ñ")),
            "ñ".as_bytes()
        );
    }
}

#[test]
fn committed_text_preserves_utf8_without_reconstructing_the_physical_key() {
    for text in ["canción", "información", "üñ", "a\u{301}", "東京", "🦀"] {
        assert_eq!(
            encode(Key::Character("a"), Modifiers::empty(), Some(text)),
            text.as_bytes()
        );
    }
    assert!(encode(Key::Character("a"), Modifiers::empty(), None).is_empty());
}

#[test]
fn direct_input_defers_state_changes_and_backpressure_to_normal_dispatch() {
    let mut s = Screen::new();
    let (tx, rx) = sync_channel(1);
    s.input = Some(std::sync::Arc::new(tx));
    s.offset = 1;
    assert!(!s.queue_live_text("x"));
    s.offset = 0;
    s.selection = Some((0, 1));
    assert!(!s.queue_live_text("x"));
    s.selection = None;
    s.prompt_ready = true;
    assert!(!s.queue_live_text("x"));
    s.prompt_ready = false;
    assert!(!s.awaiting_echo.get());
    assert!(s.queue_live_text("ñ"));
    assert!(s.awaiting_echo.take());
    assert!(!s.queue_live_text("b"));
    assert!(!s.awaiting_echo.get());
    assert_eq!(rx.try_recv().unwrap(), "ñ".as_bytes());
    assert!(rx.try_recv().is_err());
}
