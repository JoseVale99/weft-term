#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod chat;
mod chrome;
mod git_context;
mod links;
mod messages;
mod platform;
mod search;
mod shell_settings;
mod shortcuts;
struct SettingsPath(std::path::PathBuf);
mod session {
    use std::sync::{Mutex, mpsc::SyncSender};
    #[derive(Default)]
    pub struct DesktopSessions(pub Mutex<Option<std::sync::Weak<SyncSender<Vec<u8>>>>>);
    impl DesktopSessions {
        pub fn input(&self, id: u64, command: &str) -> Result<(), String> {
            let guard = self.0.lock().map_err(|_| "Terminal no disponible")?;
            let tx = guard
                .as_ref()
                .filter(|_| id == 1)
                .and_then(std::sync::Weak::upgrade)
                .ok_or("Terminal cerrada")?;
            tx.try_send(command.as_bytes().to_vec())
                .map_err(|e| e.to_string())
        }
    }
}
mod project;
mod prompt;
mod render;
#[path = "../support/shell.rs"]
mod shell;
mod terminal;
mod transfer;
mod typography;
mod updater;
mod usage;
mod view;
mod workspace;
use iced::{
    Color, Task, Theme, keyboard,
    widget::pane_grid::{self, Axis, Pane},
    window,
};
use std::path::{Path, PathBuf};
use workspace::{Layout, Palette, Preferences, Tab, Workspace, profile};
fn main() -> iced::Result {
    platform::run(desktop)
}

fn desktop() -> iced::Result {
    #[cfg(windows)]
    let _ = std::fs::remove_file(profile().join("updates/Weft-setup.exe"));
    let geometry = chrome::Geometry::load();
    iced::application(
        move || {
            let (mut app, task) = App::new();
            app.width = geometry.settings().size.width;
            app.geometry = geometry;
            app.controls = chrome::controls();
            let check = if app.capture || std::env::args().any(|arg| arg == "--three") {
                Task::none()
            } else {
                app.check_updates()
            };
            (app, Task::batch([task, check]))
        },
        App::handle,
        App::view,
    )
    .title("Weft")
    .window(geometry.settings())
    .theme(|app: &App| {
        if app.palette().base.r > 0.55 {
            Theme::Light
        } else {
            Theme::Dark
        }
    })
    .style(|app, _| iced::theme::Style {
        background_color: Color {
            a: app.prefs.opacity,
            ..app.palette().base
        },
        text_color: app.palette().fg,
    })
    .subscription(|app: &App| {
        let mut subs = vec![keyboard::listen().filter_map(|event| {
            matches!(event, keyboard::Event::KeyPressed { .. }).then_some(Message::Keyboard(event))
        })];
        if !app.capture {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(21600))
                    .map(|_| Message::AutoCheck),
            );
        }
        if app.panel == Some(Panel::Search) && app.search.pending.is_some() {
            subs.push(iced::time::every(search::DELAY).map(|_| Message::SearchDue));
        }
        if app.opacity_changed.is_some() && app.pending_leave.is_none() && app.transfer.is_none() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(400))
                    .map(|_| Message::OpacityDue),
            );
        }
        if app.menu_started.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(16)).map(|_| Message::MenuFrame),
            );
        }
        if app.capture {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(4)).map(|_| Message::Capture),
            )
        }
        let s = app.tab().current();
        if app.blinks_left > 0
            && app.focused
            && app.terminal_input_enabled()
            && s.error.is_none()
            && s.offset == 0
            && s.selection.is_none()
            && s.term.grid.cursor_visible
        {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(530)).map(|_| Message::Blink),
            )
        }
        // Text inputs consume their own keystrokes. Track focus changes too so
        // unhandled control keys never leak from file search into the shell.
        if app.panel == Some(Panel::Files) {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
                    iced::mouse::Button::Left,
                ))
                | iced::Event::Touch(iced::touch::Event::FingerPressed { .. })
                | iced::Event::Keyboard(keyboard::Event::KeyReleased {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::CheckFileFocus),
                _ => None,
            }));
        }
        if app.drag_tab.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Message::DropTab),
                _ => None,
            }));
        }
        if app.dragging_files {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::FileWidth(position.x))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_))
                | iced::Event::Window(window::Event::Unfocused) => Some(Message::FileDrag(false)),
                _ => None,
            }));
        }
        subs.push(iced::event::listen_with(|event, _, id| match event {
            iced::Event::Window(window::Event::FileDropped(path)) => {
                Some(Message::TransferDrop(path))
            }
            iced::Event::Window(window::Event::CloseRequested) => Some(Message::Window(Win::Exit)),
            iced::Event::Window(window::Event::Resized(size)) => {
                Some(Message::Bounds(id, Some(size), None))
            }
            iced::Event::Window(window::Event::Moved(pos)) => {
                Some(Message::Bounds(id, None, Some(pos)))
            }
            iced::Event::Window(window::Event::Focused) => Some(Message::Focused(true)),
            iced::Event::Window(window::Event::Unfocused) => Some(Message::Focused(false)),
            _ => None,
        }));
        iced::Subscription::batch(subs)
    })
    .run()
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Panel {
    Provider,
    Settings,
    Search,
    History,
    Assistant,
    Usage,
    Menu,
    Files,
    Changes,
    Split,
    ClipboardAt(Pane, iced::Point),
    Prompt(prompt::Kind),
    Rename,
    SaveSpace,
}
#[derive(Clone, Copy, Debug)]
enum Win {
    Exit,
    Min,
    Max,
    Move,
    Resize(window::Direction),
}
#[derive(Debug, Clone, Copy)]
enum OptionKey {
    Host,
    User,
    Node,
    Time,
    Directory,
    Git,
    Icons,
    Vertical,
    CloseLeft,
    Explorer,
    RestoreSession,
}
#[derive(Debug, Clone)]
enum Message {
    AutoCheck,
    CheckUpdates,
    DownloadUpdate,
    InstallUpdate,
    UpdateResult(updater::State),
    OpenUrl(url::Url),
    Output(u64, Pane, u64, Vec<u8>),
    Ended(u64, Pane, u64, String),
    Focus(Pane),
    Resize(Pane, usize, usize),
    Scroll(Pane, isize),
    Select(Pane, usize, usize),
    Mouse(Pane, Vec<u8>, bool),
    Split(Axis),
    Drag(pane_grid::ResizeEvent),
    Close(Pane),
    Keyboard(keyboard::Event),
    Paste(u64, Pane, Option<String>),
    Sidebar,
    Copy(Pane),
    Clipboard(Pane),
    Capture,
    Save(window::Screenshot),
    Blink,
    Focused(bool),
    Bounds(window::Id, Option<iced::Size>, Option<iced::Point>),
    Geometry(Option<iced::Size>, Option<iced::Point>, bool),
    Controls(chrome::Controls),
    Window(Win),
    Open(Panel),
    Dismiss,
    New,
    Switch(usize),
    PressTab(usize),
    HoverTab(usize),
    LeaveTab(usize),
    DropTab,
    DropOnTab(usize),
    CloseTab(usize),
    Reopen,
    SaveLayout,
    Restore,
    Query(String),
    SearchDue,
    ProjectHits(u64, search::Results),
    SelectProject(PathBuf, PathBuf),
    ExpandBlock((u64, Pane, weft_term::BlockId)),
    Jump(usize, Pane, usize),
    Font(u16),
    Family(String),
    Density(u8),
    Opacity(u16),
    OpacityReleased,
    OpacityDue,
    Cursor(u8),
    Palette(String),
    Context(bool),
    StartupShell(Option<String>),
    StartupDirectory(String),
    Bind(usize, String),
    OptionChanged(OptionKey, bool),
    Marker(&'static str),
    SaveSettings,
    ExitWithoutSession,
    AskRestart,
    RestartShells,
    ThemeSearch(String),
    Filter(usize),
    Section(usize),
    Language(&'static str),
    ImportToml,
    TransferEdit(iced::widget::text_editor::Action),
    TransferAccept,
    TransferDrop(PathBuf),
    PickToml,
    TomlPicked(u64, Option<Result<String, String>>),
    ExportToml,
    ChatInput(iced::widget::text_editor::Action),
    Connection(usize, String),
    SaveConnection(bool),
    Probe,
    ProbeResult(String),
    Title(String),
    Rename(usize),
    DraftTitle(String),
    AcceptTitle,
    Choices(u64, Result<Vec<prompt::Choice>, String>),
    RunChoice(usize),
    PromptQuery(String),
    FileDrag(bool),
    FileWidth(f32),
    BackToFiles,
    CopyFile,
    LoadSpace(String),
    ImportSpaces,
    ImportedSpaces(Result<usize, String>),
    MoveTab(isize),
    PinTab,
    Manage,
    MenuAction(Box<Message>),
    MenuFrame,
    EditorFocused(bool),
    EditorOffset(f32),
    EditorLeft(f32),
    EditorAction(iced::widget::text_editor::Action, iced::Size),
    SpaceName(String),
    Send,
    Agent(chat::AgentEvent),
    Decide(bool),
    Retry,
    UsageFilter(usage::Filter),
    ClearUsage,
    ToggleTools,
    Stop,
    ClearChat,
    File(PathBuf),
    CheckFileFocus,
    FileSearchFocused(bool),
    FileQuery(String),
    FindFiles,
    Found(u64, Result<(Vec<PathBuf>, bool), String>),
    ThemeData(String),
    ThemeName(String),
    Swatch(usize),
    Channel(usize, u8),
    ApplyTheme(bool),
    EditFile(iced::widget::text_editor::Action),
    SaveFile,
    DiscardFile,
    ResolveLeave(bool),
    GitContext(Option<git_context::Status>),
    ChangesReady(u64, Result<Vec<String>, String>),
    CopyString(String),
}
enum QuickSetting {
    Language,
    Opacity,
    Sidebar,
}

struct App {
    opacity_changed: Option<std::time::Instant>,
    tabs: Vec<Tab>,
    index: usize,
    next: u64,
    closed: Vec<(String, Layout, bool, workspace::Group)>,
    title_draft: String,
    choices: Vec<prompt::Choice>,
    prompt_query: String,
    target: Option<(u64, Pane, u64, String)>,
    drafts: std::collections::BTreeMap<PathBuf, project::Document>,
    folder: PathBuf,
    file_width: Option<f32>,
    dragging_files: bool,
    drag_tab: Option<u64>,
    drop_tab: Option<usize>,
    idle: std::cell::OnceCell<Tab>,
    prefs: Preferences,
    saved: Preferences,
    width: f32,
    geometry: chrome::Geometry,
    controls: chrome::Controls,
    themes: Vec<Palette>,
    panel: Option<Panel>,
    last_tool: Panel,
    menu: Option<Panel>,
    menu_started: Option<std::time::Instant>,
    editor_focused: bool,
    pending_leave: Option<Box<Message>>,
    confirm_restart: bool,
    session_error: Option<String>,
    transfer: Option<transfer::Transfer>,
    query: String,
    search: search::Search,
    space: String,
    spaces: Vec<String>,
    importing_spaces: bool,
    notice: String,
    chat: chat::Chat,
    files: Vec<(PathBuf, bool)>,
    file_root: PathBuf,
    file_cwd: Option<String>,
    file_search_focused: bool,
    file_query: String,
    theme_data: String,
    swatch: usize,
    theme_search: String,
    font_selector: iced::widget::combo_box::State<String>,
    custom_dirty: bool,
    filter: usize,
    section: usize,
    document: Option<project::Document>,
    git: git_context::Tracker,
    generation: u64,
    changes: Vec<String>,
    capture: bool,
    updater: updater::State,
    blink: bool,
    blinks_left: u8,
    focused: bool,
}
fn startup_layout(mut args: impl Iterator<Item = impl AsRef<str>>, prefs: &Preferences) -> Layout {
    Layout::initial_in(
        !args.any(|arg| arg.as_ref() == "--three"),
        prefs
            .startup_path()
            .unwrap_or_else(workspace::home_directory),
    )
}
impl App {
    fn new() -> (Self, Task<Message>) {
        let mut app = Self::empty();
        if let Err(e) = shell_settings::publish(&profile().join("shell-options"), &app.saved) {
            app.notice = e.to_string();
        }
        let session = if app.prefs.restore_session
            && !std::env::args().any(|s| matches!(s.as_str(), "--single" | "--three"))
        {
            Workspace::read(&profile().join("last-session.json")).ok()
        } else {
            None
        };
        let task = match session {
            Some(ws) => app.restore(ws, None),
            None => app.add(&startup_layout(std::env::args(), &app.saved)),
        };
        if std::env::args().any(|v| v == "--settings") {
            let _ = app.update(Message::Open(Panel::Settings));
        }
        if app.panel.is_none() && app.prefs.desktop.show_explorer {
            let _ = app.update(Message::Open(Panel::Files));
        }
        (app, task)
    }
    fn empty() -> Self {
        let prefs = Preferences::load();
        Self {
            opacity_changed: None,
            tabs: vec![],
            index: 0,
            next: 0,
            closed: vec![],
            title_draft: String::new(),
            choices: vec![],
            prompt_query: String::new(),
            target: None,
            drafts: Default::default(),
            folder: PathBuf::new(),
            file_width: None,
            dragging_files: false,
            drag_tab: None,
            drop_tab: None,
            idle: Default::default(),
            saved: prefs.clone(),
            prefs,
            width: 1440.,
            geometry: Default::default(),
            controls: Default::default(),
            themes: workspace::catalog(),
            panel: None,
            last_tool: Panel::Files,
            menu: None,
            menu_started: None,
            editor_focused: false,
            pending_leave: None,
            confirm_restart: false,
            session_error: None,
            transfer: None,
            query: String::new(),
            search: Default::default(),
            space: String::new(),
            spaces: workspace::names(),
            importing_spaces: false,
            notice: String::new(),
            chat: Default::default(),
            files: vec![],
            file_root: PathBuf::new(),
            file_cwd: None,
            file_search_focused: false,
            file_query: String::new(),
            theme_data: String::new(),
            swatch: 0,
            theme_search: String::new(),
            font_selector: iced::widget::combo_box::State::new(typography::families().to_vec()),
            custom_dirty: false,
            filter: 0,
            section: 0,
            document: None,
            git: Default::default(),
            generation: 0,
            changes: vec![],
            capture: std::env::args().any(|a| a == "--capture"),
            updater: updater::State::Idle,
            blink: true,
            blinks_left: 0,
            focused: true,
        }
    }
    fn palette(&self) -> &Palette {
        self.themes
            .iter()
            .find(|p| p.name == self.prefs.theme)
            .unwrap_or(&self.themes[0])
    }
    fn terminal_input_enabled(&self) -> bool {
        self.panel.is_none()
            || (self.panel == Some(Panel::Files)
                && !self.editor_focused
                && !self.file_search_focused)
    }
    fn tab(&self) -> &Tab {
        self.tabs.get(self.index).unwrap_or_else(|| {
            self.idle
                .get_or_init(|| Tab::new(0, &Layout::initial(true)))
        })
    }
    fn active(&mut self) -> &mut Tab {
        if self.tabs.is_empty() {
            self.idle
                .get_or_init(|| Tab::new(0, &Layout::initial(true)));
            self.idle.get_mut().expect("placeholder initialized above")
        } else {
            &mut self.tabs[self.index]
        }
    }
    fn snapshot(&self) -> Workspace {
        self.capture_tabs(self.tabs.iter())
    }
    fn workspace_snapshot(&self) -> Workspace {
        let group = self.tab().group.id;
        self.capture_tabs(self.tabs.iter().filter(|t| t.group.id == group))
    }
    fn capture_tabs<'a>(&self, tabs: impl Iterator<Item = &'a Tab>) -> Workspace {
        let mut ws = Workspace {
            active: 0,
            titles: vec![],
            pinned: vec![],
            tabs: vec![],
            groups: vec![],
        };
        for tab in tabs {
            if tab.id == self.tab().id {
                ws.active = ws.tabs.len();
            }
            ws.groups.push(tab.group.clone());
            ws.titles.push(tab.title.clone());
            ws.pinned.push(tab.pinned);
            ws.tabs.push(tab.layout());
        }
        ws
    }
    fn finish_exit(&mut self, path: &Path) -> Task<Message> {
        if self.saved.restore_session
            && let Err(error) = self.save_session(path)
        {
            self.session_error = Some(error.to_string());
            return Task::none();
        }
        iced::exit()
    }
    fn save_session(&self, path: &Path) -> std::io::Result<()> {
        if self.tabs.is_empty() {
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        self.snapshot().save(path)
    }
    fn restore(&mut self, ws: Workspace, name: Option<String>) -> Task<Message> {
        let index = self.restore_tabs(ws, name);
        self.choose(index)
    }
    fn restore_tabs(&mut self, ws: Workspace, name: Option<String>) -> usize {
        let first = self.tabs.len();
        for layout in &ws.tabs {
            self.next += 1;
            self.tabs.push(Tab::deferred(self.next, layout));
        }
        // Opening the same saved workspace twice creates independent groups.
        let mut ids = std::collections::HashMap::new();
        for (i, tab) in self.tabs[first..].iter_mut().enumerate() {
            let mut group = if let Some(name) = &name {
                workspace::Group {
                    id: 0,
                    name: name.clone(),
                }
            } else {
                ws.groups.get(i).cloned().unwrap_or_default()
            };
            group.id = *ids.entry(group.id).or_insert(tab.id);
            tab.group = group;
        }
        for (tab, title) in self.tabs[first..].iter_mut().zip(ws.titles) {
            tab.title = title;
        }
        let focused = self.tabs[first + ws.active].id;
        for (tab, pinned) in self.tabs[first..].iter_mut().zip(ws.pinned) {
            tab.pinned = pinned
        }
        self.tabs.sort_by_key(|t| !t.pinned);
        self.tabs
            .iter()
            .position(|t| t.id == focused)
            .expect("restored tab remains after sorting")
    }
    fn add(&mut self, layout: &Layout) -> Task<Message> {
        self.next += 1;
        let mut tab = Tab::new(self.next, layout);
        tab.group = self
            .tabs
            .get(self.index)
            .map(|t| t.group.clone())
            .unwrap_or_else(|| workspace::Group {
                id: self.next,
                name: String::new(),
            });
        self.index = self.tabs.len();
        self.tabs.push(tab);
        self.panel = None;
        self.start_tab()
    }
    fn start_tab(&mut self) -> Task<Message> {
        let tab = &mut self.tabs[self.index];
        let deferred = std::mem::take(&mut tab.deferred);
        Task::batch(tab.panes.iter_mut().map(|(&id, s)| {
            if deferred {
                s.term.resize(80, 24);
            }
            s.start(tab.id, id, &self.saved)
        }))
    }
    fn screen(&mut self, tab: u64, id: Pane) -> Option<&mut terminal::Screen> {
        self.tabs
            .iter_mut()
            .find(|t| t.id == tab)?
            .panes
            .get_mut(id)
    }
    fn split(&mut self, axis: Axis) -> Task<Message> {
        self.panel = None;
        if self.tab().panes.len() >= workspace::MAX_PANES {
            return Task::none();
        }
        let mut screen = terminal::Screen::new();
        screen.directory = self.tab().current().directory.clone();
        let prefs = self.saved.clone();
        let tab = self.active();
        if let Some((id, _)) = tab.panes.split(axis, tab.active, screen) {
            tab.active = id;
            return tab
                .panes
                .get_mut(id)
                .expect("new pane exists")
                .start(tab.id, id, &prefs);
        }
        Task::none()
    }
    fn choose(&mut self, index: usize) -> Task<Message> {
        if index < self.tabs.len() {
            self.index = index;
            self.panel = None;
            self.blink = true;
            if self.tab().deferred {
                return self.start_tab();
            }
        }
        Task::none()
    }
    fn close(&mut self, index: usize) -> Task<Message> {
        if index >= self.tabs.len() {
            return Task::none();
        }
        let tab = self.tabs.remove(index);
        self.closed
            .push((tab.title.clone(), tab.layout(), tab.pinned, tab.group));
        if self.closed.len() > 12 {
            self.closed.remove(0);
        }
        if self.tabs.is_empty() {
            self.index = 0;
            self.panel = None;
            self.blinks_left = 0;
            return Task::none();
        }
        self.choose(if self.index > index {
            self.index - 1
        } else {
            self.index.min(self.tabs.len() - 1)
        })
    }
    fn follow_directory(&mut self) {
        // Manual browsing changes folder, while only shell navigation changes cwd.
        let cwd = self.tab().current().directory.clone();
        let root = PathBuf::from(&cwd);
        self.file_cwd = Some(cwd);
        self.generation += 1;
        self.files.clear();
        self.file_query.clear();
        self.folder.clear();
        self.file_root = root.canonicalize().unwrap_or_default();
        if let Err(e) = self.open_file(&root) {
            self.notice = e.to_string();
        }
    }

    fn set_entries(&mut self, files: Vec<PathBuf>) {
        self.files = files
            .into_iter()
            .map(|path| {
                let dir = path.is_dir();
                (path, dir)
            })
            .collect()
    }
    fn stash(&mut self) {
        if let Some(doc) = self.document.take()
            && doc.dirty
        {
            self.drafts.insert(doc.path.clone(), doc);
        }
    }
    fn open_file(&mut self, path: &Path) -> std::io::Result<()> {
        // Recover the in-memory draft even if the file was removed externally.
        if let Some(doc) = self.drafts.remove(path) {
            self.stash();
            self.document = Some(doc);
            return Ok(());
        }
        if path.is_symlink() || !self.file_root.is_absolute() {
            return Err(std::io::Error::other("Ruta no válida"));
        }
        let path = path.canonicalize()?;
        if !path.starts_with(&self.file_root) {
            return Err(std::io::Error::other("Ruta fuera del proyecto"));
        }
        if path.is_dir() {
            let mut files: Vec<_> = path
                .read_dir()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    !p.is_symlink()
                        && !matches!(
                            p.file_name().and_then(|v| v.to_str()),
                            Some(".git" | "node_modules" | "target")
                        )
                })
                .take(500)
                .collect();
            files.sort_by_cached_key(|p| (!p.is_dir(), p.clone()));
            if path != self.file_root
                && let Some(parent) = path.parent()
            {
                files.insert(0, parent.to_path_buf());
            }
            self.set_entries(files);
            self.file_query.clear();
            self.folder = path;
        } else if path.is_file() {
            if self.document.as_ref().is_some_and(|d| d.path == path) {
                return Ok(());
            }
            let next = project::Document::open(&self.file_root, path)?;
            self.stash();
            self.document = Some(next);
            self.editor_focused = true;
        }
        Ok(())
    }
    fn restore_scroll(d: &project::Document) -> Task<Message> {
        use iced::widget::{operation::scroll_to, scrollable::AbsoluteOffset};
        Task::batch([
            scroll_to("source", AbsoluteOffset { x: 0., y: d.offset }),
            scroll_to("source-x", AbsoluteOffset { x: d.left, y: 0. }),
        ])
    }
    // Apply only the control the user touched. Other fields may be an unsaved TOML preview.
    fn save_quick_setting(&mut self, path: &Path, setting: QuickSetting) {
        let mut next = self.saved.clone();
        match setting {
            QuickSetting::Language => next.english = self.prefs.english,
            QuickSetting::Opacity => {
                self.opacity_changed = None;
                next.opacity = self.prefs.opacity;
            }
            QuickSetting::Sidebar => next.sidebar = self.prefs.sidebar,
        }
        if next != self.saved {
            match workspace::save(path, &next) {
                Ok(()) => {
                    self.saved = next;
                    self.notice.clear();
                }
                Err(error) => self.notice = error.to_string(),
            }
        }
    }
    fn save_appearance(&mut self) -> Result<bool, ()> {
        if self.prefs.startup_directory != self.saved.startup_directory
            && self.prefs.startup_path().is_none()
        {
            self.notice = if self.prefs.english {
                "Enter an existing folder with an absolute path or leave it blank."
            } else {
                "Escribe la ruta absoluta de una carpeta existente o deja el campo vacío."
            }
            .into();
            return Err(());
        }
        self.opacity_changed = None;
        if self
            .prefs
            .shell
            .as_deref()
            .is_some_and(|s| s.trim().is_empty())
        {
            self.prefs.shell = None;
        }
        let shell_changed = self.prefs.shell != self.saved.shell;
        if shell_changed
            && let Some(path) = &self.prefs.shell
            && shell::find_executable(path).is_none()
        {
            self.notice = if self.prefs.english {
                format!("Shell not found: {path}")
            } else {
                format!("No se encontró la shell: {path}")
            };
            return Err(());
        }
        let current_shell = workspace::configured_shell(&workspace::config(), &self.saved);
        let restart_active = shell_changed
            && shell::should_open_after_save(current_shell.as_deref(), self.prefs.shell.as_deref());
        if self.custom_dirty
            && let Err(e) = workspace::save_custom(&profile().join("custom.json"), &self.themes)
        {
            self.notice = e.to_string();
            return Err(());
        }
        if let Err(e) = workspace::save(&profile().join("settings.json"), &self.prefs) {
            self.notice = e.to_string();
            return Err(());
        }
        if let Err(e) = shell_settings::publish(&profile().join("shell-options"), &self.prefs) {
            self.notice = format!("No se actualizaron las terminales: {e}");
            return Err(());
        }
        let config_result = workspace::save_config(&self.prefs, shell_changed);
        if shell_changed && let Err(e) = &config_result {
            self.notice = format!("config.toml: {e}");
            return Err(());
        }
        self.custom_dirty = false;
        self.apply_saved_preferences();
        self.notice = match config_result {
            Ok(()) => "Ajustes guardados".into(),
            Err(e) => format!("Ajustes guardados (config.toml: {e})"),
        };
        Ok(restart_active)
    }
    fn apply_saved_preferences(&mut self) {
        let refresh = shell_settings::Options::from(&self.saved)
            != shell_settings::Options::from(&self.prefs);
        self.saved = self.prefs.clone();
        self.invalidate();
        if refresh {
            for tab in &self.tabs {
                for (_, screen) in tab.panes.iter() {
                    screen.refresh_prompt();
                }
            }
        }
    }
    fn refresh_active_shell(&mut self) -> Result<Task<Message>, ()> {
        let Some(tab) = self.tabs.get_mut(self.index) else {
            return Ok(Task::none());
        };
        let pane = tab.active;
        let screen = tab.panes.get_mut(pane).expect("active pane");
        screen.restart(tab.id, pane, &self.saved).map_err(|error| {
            self.notice = if self.saved.english {
                format!("Settings saved. Could not restart the shell: {error}")
            } else {
                format!("Ajustes guardados. No se pudo reiniciar la shell: {error}")
            };
        })
    }
    fn save_appearance_then(
        &mut self,
        next: Box<Message>,
        persist: impl FnOnce(&mut Self) -> Result<bool, ()>,
    ) -> Task<Message> {
        let refresh = match persist(self) {
            Err(()) => {
                self.pending_leave = Some(next);
                return Task::none();
            }
            Ok(true) if !matches!(*next, Message::Close(_) | Message::CloseTab(_)) => {
                match self.refresh_active_shell() {
                    Ok(task) => task,
                    Err(()) => return Task::none(),
                }
            }
            _ => Task::none(),
        };
        self.notice.clear();
        Task::batch([refresh, self.update(*next)])
    }
    fn appearance_dirty(&self) -> bool {
        self.prefs != self.saved || self.custom_dirty
    }
    fn toggle_tools(&self) -> Message {
        if matches!(
            self.panel,
            Some(Panel::Files | Panel::Search | Panel::History)
        ) {
            Message::Dismiss
        } else {
            Message::Open(self.last_tool)
        }
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        match msg {
            AutoCheck if self.updater.can_check() => return self.check_updates(),
            AutoCheck => return Task::none(),
            UpdateResult(state) => {
                self.updater = state;
                return Task::none();
            }
            Window(Win::Exit) if matches!(self.updater, updater::State::Installing) => {
                return Task::none();
            }
            _ => {}
        }
        if matches!(self.menu, Some(Panel::ClipboardAt(..)))
            && matches!(
                msg,
                Focused(false) | Switch(_) | CloseTab(_) | New | Close(_) | Resize(..) | Bounds(..)
            )
        {
            self.menu = None;
        }
        match msg {
            Bounds(id, size, position) => {
                if let Some(s) = size {
                    self.width = s.width;
                }
                return window::is_maximized(id).map(move |m| Geometry(size, position, m));
            }
            Geometry(size, position, maximized) => {
                self.geometry.record(size, position, maximized);
                return Task::none();
            }
            Controls(c) => {
                self.controls = c;
                return Task::none();
            }
            Focused(true) if !self.focused && std::env::consts::OS == "linux" => {
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(chrome::controls());
                });
                return Task::batch([
                    self.dispatch(msg),
                    Task::perform(async move { rx.await.unwrap_or_default() }, Controls),
                ]);
            }
            _ => {}
        }
        let previous_menu = self.menu;
        let task = self.dispatch(msg);
        if self.panel == Some(Panel::Files)
            && self.document.is_none()
            && self.drafts.is_empty()
            && !self.tabs.is_empty()
            && self.file_cwd.as_deref() != Some(self.tab().current().directory.as_str())
        {
            self.follow_directory();
        }
        if self.menu != previous_menu {
            self.menu_started = self.menu.map(|_| std::time::Instant::now());
        }
        if self.document.is_none() || self.panel != Some(Panel::Files) {
            self.editor_focused = false;
        }
        if self.panel != Some(Panel::Files) {
            self.file_search_focused = false;
        }
        if let Some(tool @ (Panel::Files | Panel::History | Panel::Search)) = self.panel {
            self.last_tool = tool;
        }
        if self.panel != Some(Panel::Provider) {
            self.chat.connection[3].clear();
        }
        task
    }
    fn dispatch(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        if let Some(task) = self.update_transfer(&msg) {
            return task;
        }
        if matches!(
            msg,
            Focused(false) | Rename(_) | CloseTab(_) | New | Switch(_)
        ) {
            self.drag_tab = None;
            self.drop_tab = None;
        }
        if self.tabs.is_empty()
            && matches!(
                msg,
                MoveTab(_)
                    | Split(_)
                    | Close(_)
                    | Drag(_)
                    | Title(_)
                    | SaveLayout
                    | Open(
                        Panel::Menu
                            | Panel::Split
                            | Panel::SaveSpace
                            | Panel::Prompt(_)
                            | Panel::ClipboardAt(..)
                    )
            )
        {
            return Task::none();
        }
        if self.session_error.is_some() {
            match &msg {
                Dismiss
                | Window(Win::Exit)
                | Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => {
                    self.session_error = None;
                    return Task::none();
                }
                ExitWithoutSession => return iced::exit(),
                Output(..) | Ended(..) | Resize(..) | Focused(_) | Blink | ProbeResult(_)
                | ImportedSpaces(_) | Agent(_) => {}
                _ => return Task::none(),
            }
        }
        if self.confirm_restart {
            match &msg {
                Dismiss
                | Window(Win::Exit)
                | Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => {
                    self.confirm_restart = false;
                    return Task::none();
                }
                RestartShells | Output(..) | Ended(..) | Resize(..) | Focused(_) | Blink
                | ProbeResult(_) | ImportedSpaces(_) | Agent(_) => {}
                _ => return Task::none(),
            }
        }
        if self.pending_leave.is_some() {
            match &msg {
                Dismiss
                | Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => {
                    self.pending_leave = None;
                    self.notice.clear();
                    return iced::widget::operation::focus("source-input");
                }
                Output(..) | Ended(..) | Resize(..) | Bounds(..) | Focused(_) | ResolveLeave(_)
                | Blink | ProbeResult(_) | ImportedSpaces(_) | Agent(_) => {}
                _ => return Task::none(),
            }
        } else if self.panel == Some(Panel::Settings)
            && self.appearance_dirty()
            && matches!(
                msg,
                Window(Win::Exit)
                    | Dismiss
                    | Open(_)
                    | Switch(_)
                    | CloseTab(_)
                    | Rename(_)
                    | New
                    | Reopen
                    | Manage
                    | LoadSpace(_)
                    | SaveLayout
                    | Restore
                    | Split(_)
                    | Close(_)
            )
        {
            self.pending_leave = Some(Box::new(msg));
            self.notice.clear();
            return Task::none();
        } else if let Some(doc) = &self.document
            && doc.dirty
        {
            let leaving = match &msg {
                Window(Win::Exit) | BackToFiles | DiscardFile | SelectProject(..) => true,
                File(path) => *path != doc.path && !path.is_dir(),
                Dismiss if self.menu.is_some() => false,
                Open(Panel::Menu | Panel::Split | Panel::ClipboardAt(..)) => false,
                Dismiss | Open(_) | Switch(_) | New | Rename(_) | Reopen | Manage | CloseTab(_)
                | LoadSpace(_) | Restore | SaveLayout => self.panel == Some(Panel::Files),
                _ => false,
            };
            if leaving {
                self.menu = None;
                self.panel = Some(Panel::Files);
                self.pending_leave = Some(Box::new(msg));
                self.notice.clear();
                return Task::none();
            }
        }
        match msg {
            Open(p @ Panel::ClipboardAt(id, _)) if self.tab().panes.get(id).is_some() => {
                self.active().active = id;
                self.menu = Some(p);
            }
            Open(Panel::ClipboardAt(..)) => {}
            Open(p @ (Panel::Split | Panel::Menu)) => {
                self.menu = if self.menu == Some(p) { None } else { Some(p) };
            }
            MenuFrame => {
                if self
                    .menu_started
                    .is_some_and(|t| t.elapsed().as_millis() >= 110)
                {
                    self.menu_started = None;
                }
            }
            MenuAction(action) => {
                self.menu = None;
                return self.update(*action);
            }
            Dismiss if self.menu.is_some() => self.menu = None,
            Manage => {
                self.space = self.tab().group.name.clone();
                self.spaces = workspace::names();
                self.panel = Some(Panel::Menu);
                self.notice.clear();
            }
            PinTab if !self.tabs.is_empty() => {
                let mut tab = self.tabs.remove(self.index);
                tab.pinned = !tab.pinned;
                self.index = self.tabs.partition_point(|t| t.pinned);
                self.tabs.insert(self.index, tab);
            }
            Message::Capture => {
                self.capture = false;
                return window::latest()
                    .and_then(window::screenshot)
                    .map(Message::Save);
            }
            Message::Save(shot) => {
                use std::io::Write;
                let result = (|| -> std::io::Result<()> {
                    let mut file = std::fs::File::create_new("weft-preview.ppm")?;
                    write!(file, "P6\n{} {}\n255\n", shot.size.width, shot.size.height)?;
                    let rgb: Vec<_> = shot
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| p[..3].iter().copied())
                        .collect();
                    file.write_all(&rgb)
                })();
                if let Err(e) = result {
                    eprintln!("Capture: {e}")
                }
            }
            OpenUrl(url) => {
                std::thread::spawn(move || {
                    if let Err(e) = links::open(&url) {
                        eprintln!("Browser: {e}")
                    }
                });
            }
            Output(tab, id, epoch, bytes) => {
                if let Some(s) = self.screen(tab, id)
                    && s.epoch == epoch
                {
                    s.feed(&bytes);
                    if s.awaiting_echo.take()
                        && self.focused
                        && self.terminal_input_enabled()
                        && self.tab().id == tab
                        && self.tab().active == id
                    {
                        self.blink = true;
                        self.blinks_left = 6;
                    }
                }
            }
            Ended(tab, id, epoch, err) => {
                if let Some(s) = self.screen(tab, id)
                    && s.epoch == epoch
                {
                    s.end(err)
                }
            }
            Resize(id, c, r) => {
                if let Some(s) = self.active().panes.get_mut(id) {
                    s.resize(c, r)
                }
            }
            Scroll(id, n) => {
                if let Some(s) = self.active().panes.get_mut(id) {
                    s.scroll(n)
                }
            }
            Focus(id) if self.tab().panes.get(id).is_some() => {
                if matches!(self.panel, Some(Panel::Prompt(_))) && self.tab().active != id {
                    self.panel = None;
                }
                self.active().active = id;
                self.editor_focused = false;
                self.file_search_focused = false;
                self.blink = true;
                self.blinks_left = 6;
            }
            Select(id, a, b) => {
                if let Some(s) = self.active().panes.get_mut(id) {
                    s.select(a, b);
                    self.active().active = id;
                    self.blink = true;
                    self.blinks_left = 6;
                }
            }
            Mouse(id, data, focus) => {
                if let Some(s) = self.active().panes.get_mut(id) {
                    s.write(data);
                    if focus {
                        self.active().active = id
                    }
                }
            }
            Drag(e) => self.active().panes.resize(e.split, e.ratio),
            Split(axis) => return self.split(axis),
            Close(id) => {
                if self.tab().panes.len() == 1 {
                    return self.close(self.index);
                }
                let t = self.active();
                if let Some((_, next)) = t.panes.close(id)
                    && t.active == id
                {
                    t.active = next
                }
            }
            CloseTab(i) => return self.close(i),
            PressTab(i) => {
                let task = self.update(Switch(i));
                if self.pending_leave.is_none() && self.index == i && i < self.tabs.len() {
                    self.drag_tab = Some(self.tab().id);
                }
                return task;
            }
            HoverTab(i) if self.drag_tab.is_some() => {
                self.drop_tab = Some(i).filter(|&n| {
                    self.tabs
                        .get(n)
                        .is_some_and(|target| target.pinned == self.tab().pinned)
                        && n != self.index
                });
            }
            LeaveTab(i) if self.drop_tab == Some(i) => self.drop_tab = None,
            HoverTab(_) | LeaveTab(_) => {}
            DropTab | DropOnTab(_) => {
                if let DropOnTab(i) = msg {
                    self.drop_tab = Some(i);
                }
                if let (Some(id), Some(i)) = (self.drag_tab.take(), self.drop_tab.take())
                    && self.tab().id == id
                    && self
                        .tabs
                        .get(i)
                        .is_some_and(|t| t.pinned == self.tab().pinned)
                {
                    let tab = self.tabs.remove(self.index);
                    self.tabs.insert(i, tab);
                    self.index = i;
                }
            }
            Switch(i) => return self.choose(i),
            New => {
                let path =
                    if self.tabs.is_empty() || !self.saved.startup_directory.trim().is_empty() {
                        self.saved
                            .startup_path()
                            .unwrap_or_else(workspace::home_directory)
                    } else {
                        self.tab().current().directory.clone()
                    };
                return self.add(&Layout::leaf(path));
            }
            Reopen => {
                if let Some((title, layout, pinned, group)) = self.closed.pop() {
                    let task = self.add(&layout);
                    self.active().group = group;
                    self.active().title = title;
                    if pinned {
                        let _ = self.update(PinTab);
                    }
                    return task;
                }
            }
            Sidebar => {
                self.prefs.sidebar = !self.prefs.sidebar;
                self.save_quick_setting(&profile().join("settings.json"), QuickSetting::Sidebar);
            }
            Copy(id) => {
                if let Some(s) = self.tab().panes.get(id) {
                    return iced::clipboard::write(s.copy_text());
                }
            }
            CopyString(v) => return iced::clipboard::write(v),
            Clipboard(id) => {
                let tab = self.tab().id;
                return iced::clipboard::read().map(move |v| Paste(tab, id, v));
            }
            Paste(tab, id, Some(value)) => {
                if let Some(s) = self.screen(tab, id) {
                    s.clear_selection();
                    s.prompt_ready = false;
                    let clean = value
                        .replace('\x1b', "")
                        .replace("\r\n", "\n")
                        .replace('\r', "\n");
                    if s.term.bracketed_paste() {
                        s.write(format!("\x1b[200~{clean}\x1b[201~").into_bytes())
                    } else {
                        s.write(clean.replace('\n', " ").into_bytes())
                    }
                }
            }
            Window(Win::Exit)
                if !self.drafts.is_empty() || self.document.as_ref().is_some_and(|d| d.dirty) =>
            {
                self.panel = Some(Panel::Files);
                self.notice = "Guarda o descarta el borrador antes de salir".into();
            }
            Window(Win::Exit) => {
                if let Err(e) = workspace::save(&profile().join("window.json"), &self.geometry) {
                    eprintln!("Cannot save window geometry: {e}");
                }
                return self.finish_exit(&profile().join("last-session.json"));
            }
            Window(w) => {
                return window::latest().and_then(move |id| match w {
                    Win::Min => window::minimize(id, true),
                    Win::Max => window::toggle_maximize(id),
                    Win::Move => window::drag(id),
                    Win::Exit => iced::exit(),
                    Win::Resize(dir) => window::drag_resize(id, dir),
                });
            }
            Blink => {
                self.blinks_left = self.blinks_left.saturating_sub(1);
                self.blink = self.blinks_left.is_multiple_of(2);
            }

            Focused(f) => {
                self.focused = f;
                self.blink = true;
                self.blinks_left = 0;
            }
            Choices(g, result)
                if g == self.generation && matches!(self.panel, Some(Panel::Prompt(_))) =>
            {
                self.notice = match result {
                    Ok(items) if items.is_empty() => "Sin opciones disponibles".into(),
                    Ok(items) => {
                        self.choices = items;
                        String::new()
                    }
                    Err(e) => e,
                }
            }
            PromptQuery(q) => self.prompt_query = q,
            RunChoice(i) if matches!(self.panel, Some(Panel::Prompt(_))) => {
                let Some(choice) = self.choices.get(i) else {
                    return Task::none();
                };
                let t = self.tab();
                let s = t.current();
                let insert = self.panel == Some(Panel::Prompt(prompt::Kind::Command));
                if s.term.grid.alt_active()
                    || (!insert && !s.prompt_ready)
                    || self.target.as_ref()
                        != Some(&(t.id, t.active, s.prompt_epoch, s.directory.clone()))
                {
                    self.notice = "Vuelve a abrir el menú con el prompt vacío".into();
                    return Task::none();
                }
                let bytes = if insert {
                    choice.command.as_bytes().to_vec()
                } else {
                    format!("{}\r", choice.command).into_bytes()
                };
                let id = t.active;
                if let Some(s) = self.active().panes.get_mut(id) {
                    s.clear_selection();
                    s.prompt_ready = false;
                    s.write(bytes)
                }
                self.panel = None;
                self.choices.clear();
            }
            Open(p) => {
                self.notice.clear();
                if self.panel == Some(p) {
                    self.panel = None;
                    return Task::none();
                }
                self.panel = Some(p);
                self.generation += 1;
                if p == Panel::SaveSpace {
                    self.space = self.tab().group.name.clone();
                    return iced::widget::operation::focus("workspace-name")
                        .chain(iced::widget::operation::select_all("workspace-name"));
                }
                if let Panel::Prompt(kind) = p {
                    self.choices.clear();
                    self.prompt_query.clear();
                    let t = self.tab();
                    let s = t.current();
                    if kind == prompt::Kind::Command && !s.term.grid.alt_active() {
                        let target = (t.id, t.active, s.prompt_epoch, s.directory.clone());
                        self.choices = prompt::commands(
                            s.term.blocks.iter().rev().map(|b| b.command.as_str()),
                        );
                        self.target = Some(target);
                        return iced::widget::operation::focus("prompt");
                    }
                    if s.term.grid.alt_active() || !s.prompt_ready {
                        self.notice = "Espera a que el prompt esté vacío".into();
                        return Task::none();
                    }
                    let cwd = s.directory.clone();
                    let shell = s.shell.clone();
                    self.target = Some((t.id, t.active, s.prompt_epoch, cwd.clone()));
                    self.notice = "Buscando…".into();
                    let g = self.generation;
                    let (tx, rx) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(prompt::choices(kind, Path::new(&cwd), &shell));
                    });
                    return Task::batch([
                        iced::widget::operation::focus("prompt"),
                        Task::perform(
                            async move {
                                rx.await
                                    .unwrap_or_else(|_| Err("Consulta interrumpida".into()))
                            },
                            move |r| Choices(g, r),
                        ),
                    ]);
                }
                if p == Panel::Settings {
                    self.section = 0;
                    self.theme_data = self.palette().export()
                }

                if p == Panel::Assistant {
                    self.chat.model = chat::Chat::provider().ok().map(|v| v.model);
                }
                if p == Panel::Provider {
                    self.chat.load_connection()
                }
                if p == Panel::Usage {
                    self.chat.refresh()
                }
                if p == Panel::Changes {
                    self.generation += 1;
                    let generation = self.generation;
                    self.changes.clear();
                    self.notice = "Consultando Git…".into();
                    let root = PathBuf::from(&self.tab().current().directory);
                    let (tx, rx) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(project::changes(&root).map_err(|e| e.to_string()));
                    });
                    return Task::perform(
                        async move {
                            rx.await
                                .unwrap_or_else(|_| Err("Consulta interrumpida".into()))
                        },
                        move |r| ChangesReady(generation, r),
                    );
                }
                if p == Panel::Files {
                    self.file_cwd = None;
                }
                if matches!(p, Panel::Search | Panel::History) {
                    self.queue_search();
                    return iced::widget::operation::focus("entry");
                }
                if p == Panel::Assistant {
                    return iced::widget::operation::focus("entry");
                }
            }
            ChangesReady(n, r) if self.panel == Some(Panel::Changes) && n == self.generation => {
                self.notice = match r {
                    Ok(rows) if rows.is_empty() => "Sin cambios".into(),
                    Ok(rows) => {
                        self.changes = rows;
                        String::new()
                    }
                    Err(e) => e,
                }
            }
            ChangesReady(..) => {}
            EditorOffset(offset) => {
                if let Some(d) = &mut self.document {
                    d.offset = offset
                }
            }
            EditorLeft(left) => {
                if let Some(d) = &mut self.document {
                    d.left = left
                }
            }
            EditorAction(action, size) => {
                if let Some(d) = &mut self.document {
                    if let iced::widget::text_editor::Action::Scroll { lines } = action {
                        return iced::widget::operation::scroll_by(
                            "source",
                            iced::widget::scrollable::AbsoluteOffset {
                                x: 0.,
                                y: lines as f32 * project::ROW,
                            },
                        );
                    }
                    d.edit(action);
                    self.notice.clear();
                    let top = d.follow_cursor(size.height);
                    let left = d.follow_column(size.width);
                    if top != d.offset || left != d.left {
                        d.offset = top;
                        d.left = left;
                        return Self::restore_scroll(d);
                    }
                }
            }
            EditFile(action) => {
                if let Some(d) = &mut self.document {
                    d.edit(action);
                    self.notice.clear()
                }
            }
            SaveFile => {
                if let Some(d) = &mut self.document {
                    self.notice = match d.save(&self.file_root) {
                        Ok(()) => "Guardado".into(),
                        Err(e) => e.to_string(),
                    }
                }
            }
            FileDrag(v) => self.dragging_files = v,
            FileWidth(x)
                if self.dragging_files
                    && matches!(
                        self.panel,
                        Some(Panel::Files | Panel::History | Panel::Search | Panel::Changes)
                    ) =>
            {
                self.file_width = Some(self.width - x)
            }
            BackToFiles => {
                self.stash();
                self.notice.clear()
            }
            ResolveLeave(save) if self.panel == Some(Panel::Settings) => {
                if let Some(next) = self.pending_leave.take() {
                    if save {
                        return self.save_appearance_then(next, Self::save_appearance);
                    }
                    self.opacity_changed = None;
                    self.prefs = self.saved.clone();
                    if self.custom_dirty {
                        self.themes = workspace::catalog();
                        self.custom_dirty = false;
                    }
                    self.theme_data = self.palette().export();
                    self.invalidate();
                    self.notice.clear();
                    return self.update(*next);
                }
            }
            ResolveLeave(save) => {
                if let Some(next) = self.pending_leave.take()
                    && let Some(doc) = &mut self.document
                {
                    if save {
                        if let Err(e) = doc.save(&self.file_root) {
                            self.notice = e.to_string();
                            self.pending_leave = Some(next);
                            return Task::none();
                        }
                    } else {
                        doc.discard();
                    }
                    self.notice.clear();
                    if matches!(*next, DiscardFile) {
                        return Self::restore_scroll(doc);
                    }
                    return self.update(*next);
                }
            }
            DiscardFile => {}
            CheckFileFocus => {
                let search =
                    iced::widget::operation::is_focused("file-search").map(FileSearchFocused);
                return if self.document.is_some() {
                    Task::batch([
                        search,
                        iced::widget::operation::is_focused("source-input").map(EditorFocused),
                    ])
                } else {
                    search
                };
            }
            EditorFocused(focused) => self.editor_focused = focused,
            FileSearchFocused(focused) => self.file_search_focused = focused,
            FileQuery(q) => self.file_query = q,
            FindFiles => {
                self.generation += 1;
                let generation = self.generation;
                let query = self.file_query.clone();
                let root = self.file_root.clone();
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(project::search(&root, &query));
                });
                return Task::perform(
                    async move {
                        rx.await
                            .unwrap_or_else(|_| Err("Búsqueda interrumpida".into()))
                    },
                    move |r| Found(generation, r),
                );
            }
            Found(n, result) if n == self.generation && self.panel == Some(Panel::Files) => {
                match result {
                    Ok((files, limited)) => {
                        self.set_entries(files);
                        self.notice = if limited {
                            "Resultados parciales".into()
                        } else {
                            String::new()
                        }
                    }
                    Err(e) => self.notice = e,
                }
            }
            ThemeData(s) => self.theme_data = s,
            Swatch(i) if i < 21 => self.swatch = i,
            ThemeName(name) => {
                if let Ok(mut draft) = workspace::Palette::parse(&self.theme_data) {
                    draft.label = name.chars().take(64).collect();
                    self.theme_data = draft.export();
                }
            }
            Channel(channel, value) => {
                if let Ok(mut draft) = workspace::Palette::parse(&self.theme_data) {
                    draft.set_channel(self.swatch, channel, value);
                    self.theme_data = draft.export();
                }
            }
            ApplyTheme(edit) => match workspace::apply_custom(
                &mut self.themes,
                &self.theme_data,
                edit.then_some(self.prefs.theme.as_str()),
            ) {
                Ok(id) => {
                    self.custom_dirty = true;
                    self.prefs.theme = id;
                    self.theme_data = self.palette().export();
                    self.notice = "Vista previa".into();
                    self.invalidate()
                }
                Err(e) => self.notice = e,
            },
            CopyFile => {
                if let Some(d) = &self.document {
                    return iced::clipboard::write(d.content.text());
                }
            }
            File(path) => {
                self.generation += 1;
                self.notice.clear();
                if let Err(e) = self.open_file(&path) {
                    self.notice = e.to_string()
                } else if let Some(d) = &self.document
                    && path == d.path
                {
                    return iced::widget::operation::focus("source-input")
                        .chain(Self::restore_scroll(d));
                }
            }
            Dismiss => self.panel = None,
            Query(q) => {
                self.query = q;
                self.queue_search();
            }
            SearchDue => return self.find_projects(),
            ProjectHits(generation, results)
                if self.panel == Some(Panel::Search) && generation == self.generation =>
            {
                self.search.results = results;
                self.search.running = false;
            }
            ProjectHits(..) => {}
            ExpandBlock(key) => {
                self.search.expanded = (self.search.expanded != Some(key)).then_some(key)
            }
            SelectProject(root, path) => {
                self.notice.clear();
                self.generation += 1;
                match self.select_project(root, path.clone()) {
                    Ok(()) if !path.is_dir() => return self.update(File(path)),
                    Ok(()) => {}
                    Err(e) => self.notice = e.to_string(),
                }
            }
            Jump(tab, id, offset) => {
                let task = self.choose(tab);
                if let Some(s) = self.active().panes.get_mut(id) {
                    s.scroll(-(s.offset as isize));
                    s.scroll(offset as isize);
                    self.active().active = id
                }
                return task;
            }
            Density(value) => {
                self.prefs.density = value.min(2);
                self.invalidate();
            }
            Family(name) => {
                self.prefs.family = name;
                self.prefs.advance = typography::advance(&self.prefs.family, self.prefs.font);
                self.invalidate();
            }
            Font(n) => {
                self.prefs.advance = typography::advance(&self.prefs.family, n);
                self.prefs.font = n;
                self.invalidate()
            }
            Opacity(n) => {
                self.prefs.opacity = f32::from(n) / 100.;
                self.opacity_changed = Some(std::time::Instant::now());
            }
            OpacityReleased | OpacityDue
                if self.opacity_changed.is_some_and(|at| {
                    matches!(msg, OpacityReleased)
                        || at.elapsed() >= std::time::Duration::from_millis(400)
                }) =>
            {
                self.save_quick_setting(&profile().join("settings.json"), QuickSetting::Opacity)
            }
            Bind(i, key) => {
                self.notice = shortcuts::change(&mut self.prefs.desktop.shortcuts, i, key)
                    .err()
                    .unwrap_or_default()
            }
            Context(on) => self.prefs.context = on,
            StartupDirectory(value) => {
                self.prefs.startup_directory = value;
                self.notice.clear();
            }
            StartupShell(value) => {
                self.prefs.shell = value;
                self.notice.clear();
            }
            OptionChanged(key, value) => {
                let d = &mut self.prefs.desktop;
                use OptionKey::*;
                match key {
                    Host => d.prompt_host = value,
                    User => d.prompt_user = value,
                    Node => d.prompt_node = value,
                    Time => d.prompt_time = value,
                    Directory => d.prompt_hide_directory = !value,
                    Git => d.prompt_hide_git = !value,
                    Icons => d.listing_icons = value,
                    Vertical => {
                        d.vertical_tabs = value;
                        if value {
                            self.prefs.sidebar = true;
                        }
                    }
                    CloseLeft => d.tab_close_left = value,
                    Explorer => d.show_explorer = value,
                    RestoreSession => self.prefs.restore_session = value,
                }
            }
            Marker(symbol) => {
                use weft_config::PromptSymbol::*;
                self.prefs.desktop.prompt_symbol = match symbol {
                    "$" => Dollar,
                    ":" => Colon,
                    _ => Chevron,
                }
            }
            Cursor(value) => self.prefs.cursor = value.min(2),
            Palette(name) => {
                self.prefs.theme = name;
                self.theme_data = self.palette().export();
                self.invalidate()
            }
            ThemeSearch(q) => self.theme_search = q,
            Filter(i) => self.filter = i,
            Section(i) => {
                self.section = i;
                self.notice.clear();
            }
            Language(s) => {
                self.prefs.english = s == "English";
                self.save_quick_setting(&profile().join("settings.json"), QuickSetting::Language);
            }
            ImportToml => return self.start_transfer(true),
            ExportToml => return self.start_transfer(false),
            TransferDrop(_) | TransferEdit(_) | TransferAccept | PickToml | TomlPicked(..) => {}
            AskRestart
                if self.panel == Some(Panel::Settings)
                    && !self.appearance_dirty()
                    && self.outdated_shells() > 0 =>
            {
                self.confirm_restart = true
            }
            RestartShells => return self.restart_shells(),
            AutoCheck | UpdateResult(_) => {}
            CheckUpdates if self.updater.can_check() => return self.check_updates(),
            CheckUpdates => {}
            DownloadUpdate => return self.download_update(),
            InstallUpdate => return self.install_update(),
            SaveSettings => {
                if let Ok(true) = self.save_appearance()
                    && let Ok(task) = self.refresh_active_shell()
                {
                    self.panel = None;
                    return task;
                }
            }
            SaveLayout => {
                if self.panel == Some(Panel::SaveSpace) && self.space.trim().is_empty() {
                    self.notice = "Escribe un nombre para el espacio".into();
                    return Task::none();
                }
                let ws = self.workspace_snapshot();
                self.notice = match ws.save(&workspace::workspace_file(&self.space)) {
                    Ok(()) => {
                        let group = self.tab().group.id;
                        for g in self
                            .tabs
                            .iter_mut()
                            .map(|t| &mut t.group)
                            .chain(self.closed.iter_mut().map(|c| &mut c.3))
                        {
                            if g.id == group {
                                g.name = self.space.trim().to_owned();
                            }
                        }
                        self.spaces = workspace::names();
                        if self.panel == Some(Panel::SaveSpace) {
                            self.panel = None;
                        }
                        "Espacio guardado".into()
                    }
                    Err(e) => e.to_string(),
                };
            }
            ImportSpaces if !self.importing_spaces => {
                self.importing_spaces = true;
                self.notice = "Importando espacios…".into();
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result =
                        workspace::legacy::import(&workspace::root().join("weft.redb"), &profile());
                    let _ = tx.send(result.map_err(|e| {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            "No se encontró el perfil anterior".to_owned()
                        } else {
                            e.to_string()
                        }
                    }));
                });
                return Task::perform(
                    async move {
                        rx.await
                            .unwrap_or_else(|_| Err("Consulta interrumpida".into()))
                    },
                    ImportedSpaces,
                );
            }
            ImportedSpaces(result) => {
                self.importing_spaces = false;
                self.spaces = workspace::names();
                if self.panel == Some(Panel::Menu) {
                    self.notice = match result {
                        Ok(0) => "No hay espacios nuevos".into(),
                        Ok(n) => format!("{} · {n}", self.tr("Espacios importados")),
                        Err(e) => e,
                    }
                }
            }
            LoadSpace(name) => {
                self.space = name;
                self.panel = Some(Panel::Menu);
                return self.update(Restore);
            }
            Restore => match Workspace::read(&workspace::workspace_file(&self.space)) {
                Ok(ws) => {
                    return self.restore(ws, Some(self.space.trim().to_owned()));
                }
                Err(e) => self.notice = e.to_string(),
            },
            Rename(index) if index < self.tabs.len() => {
                let task = self.choose(index);
                self.notice.clear();
                self.title_draft = self.tab().name();
                self.panel = Some(Panel::Rename);
                return Task::batch([
                    task,
                    iced::widget::operation::focus("rename")
                        .chain(iced::widget::operation::select_all("rename")),
                ]);
            }
            DraftTitle(t) => self.title_draft = t.chars().take(128).collect(),
            AcceptTitle if self.panel == Some(Panel::Rename) => {
                self.active().title = self.title_draft.trim().to_owned();
                self.panel = None;
            }
            Title(t) => self.active().title = t.chars().take(32).collect(),
            MoveTab(direction) => {
                let next = self
                    .index
                    .saturating_add_signed(direction)
                    .min(self.tabs.len() - 1);
                if self.tabs[next].pinned == self.tab().pinned {
                    self.tabs.swap(self.index, next);
                    self.index = next
                }
            }
            SpaceName(n) if n.len() <= 100 => self.space = n,
            Connection(i, v) => self.chat.edit_connection(i, v),
            SaveConnection(remove) => {
                self.notice = self
                    .chat
                    .save_connection(remove)
                    .map_or_else(|e| e, |_| "Proveedor guardado".into())
            }
            Probe => {
                self.notice = "Probando…".into();
                return self.chat.probe();
            }
            ProbeResult(s) if matches!(self.panel, Some(Panel::Provider | Panel::Assistant)) => {
                self.notice = s
            }
            ChatInput(action) => self.chat.input.perform(action),
            Send => {
                let Some(tab) = self.tabs.get(self.index) else {
                    self.notice = "Abre una terminal para iniciar el chat".into();
                    return Task::none();
                };
                let screen = tab.current();
                return self.chat.send(screen);
            }
            Agent(event) => self.chat.event(event),
            Decide(ok) => return self.chat.decide(ok),
            Retry => return self.chat.retry(),
            Stop => self.chat.stop(),
            ToggleTools if !self.chat.busy => self.chat.reset(!self.chat.tools),
            ClearChat if !self.chat.busy => self.chat.reset(self.chat.tools),
            UsageFilter(filter) => {
                self.chat.confirm_clear = false;
                self.chat.usage.filter(filter, &self.chat.records)
            }
            ClearUsage => self.chat.clear_usage(),
            Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                repeat,
                modifiers,
                text,
                ..
            }) => {
                let id = self.tab().active;
                if self.menu.is_some() {
                    self.menu = None;
                    return Task::none();
                }
                if let Some(action) = self.shortcut(physical_key, modifiers) {
                    if repeat && !matches!(action, Scroll(..)) {
                        return Task::none();
                    }
                    return self.update(action);
                }
                if modifiers.command()
                    && modifiers.shift()
                    && !modifiers.alt()
                    && let keyboard::Key::Character(ch) = key.as_ref()
                    && ch.eq_ignore_ascii_case("a")
                {
                    return self.update(Open(Panel::Assistant));
                }
                if key == keyboard::Key::Named(keyboard::key::Named::Escape) && self.panel.is_some()
                {
                    return self.update(Dismiss);
                }
                if !self.tabs.is_empty()
                    && modifiers.control()
                    && key == keyboard::Key::Named(keyboard::key::Named::Tab)
                {
                    return self.update(Switch((self.index + 1) % self.tabs.len()));
                }
                if self.tabs.is_empty() || !self.terminal_input_enabled() {
                    return Task::none();
                }
                let bytes = terminal::encode(key.as_ref(), modifiers, text.as_deref());
                self.blink = true;
                self.blinks_left = 6;
                if !bytes.is_empty()
                    && let Some(s) = self.active().panes.get_mut(id)
                {
                    if s.offset != 0 {
                        s.offset = 0;
                        s.cache.clear()
                    }
                    s.clear_selection();
                    s.prompt_ready = false;
                    s.write(bytes)
                }
            }
            _ => {}
        }
        Task::none()
    }
    fn invalidate(&mut self) {
        for t in &self.tabs {
            for (_, s) in t.panes.iter() {
                s.cache.clear()
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_tabs_move_with_their_terminals() {
        let mut app = App::empty();
        app.tabs = (1..=2)
            .map(|id| Tab::new(id, &Layout::initial(true)))
            .collect();
        let _ = app.update(Message::Title("Artisan".into()));
        let _ = app.update(Message::MoveTab(1));
        assert_eq!(app.tab().id, 1);
        assert_eq!(app.index, 1);
        assert_eq!(app.tab().name(), "Artisan");
        assert_eq!(
            workspace::workspace_file("../../secret").parent(),
            Some(profile().join("spaces").as_path())
        );
    }
    #[test]
    fn late_output_cannot_leak_into_a_sibling_tab() {
        let mut app = App::empty();
        app.tabs = (1..=2)
            .map(|n| Tab::new(n, &Layout::initial(true)))
            .collect();
        let pane = app.tabs[1].active;
        let _ = app.update(Message::Output(2, pane, 0, b"background".to_vec()));
        assert!(app.tabs[1].current().copy_text().contains("background"));
        assert!(!app.tab().current().copy_text().contains("background"));
        let _ = app.update(Message::CloseTab(1));
        let _ = app.update(Message::Ended(2, pane, 0, "late".into()));
        assert!(app.tab().current().error.is_none());
    }
    #[test]
    fn closed_drawer_keeps_edits_and_blocks_exit() {
        let mut app = App::empty();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("empty");
        std::fs::write(&path, "").unwrap();
        app.document = Some(project::Document::open(&root, path).unwrap());
        use iced::widget::text_editor::{Action, Edit};
        let _ = app.update(Message::EditFile(Action::Edit(Edit::Insert('z'))));
        let _ = app.update(Message::Dismiss);
        let _ = app.update(Message::Window(Win::Exit));
        assert_eq!(app.panel, Some(Panel::Files));
        assert_eq!(app.document.unwrap().content.text(), "z");
    }
}
#[test]
fn cursor_parks_visible_until_the_next_input() {
    let mut app = App::empty();
    app.blinks_left = 6;
    for tick in 1..=6 {
        let _ = app.update(Message::Blink);
        assert_eq!(app.blink, tick % 2 == 0);
    }
    assert_eq!(app.blinks_left, 0);
    let _ = app.update(Message::Blink);
    assert!(app.blink);
}

#[cfg(test)]
mod desktop_regressions {
    use super::*;
    use Message::*;
    fn fixture() -> App {
        let mut app = App::empty();
        app.tabs.push(Tab::new(1, &Layout::initial(true)));
        app.next = 1;
        app
    }
    #[test]
    fn last_tab_closes_without_exiting_and_retains_name() {
        let mut app = fixture();
        let _ = app.update(Title("Servidor".into()));
        let _ = app.update(CloseTab(0));
        assert!(app.tabs.is_empty());
        assert_eq!(app.closed[0].0, "Servidor");
        let _ = app.view();
    }
    #[test]
    fn renaming_can_be_cancelled() {
        let mut app = fixture();
        let _ = app.update(Rename(0));
        let _ = app.update(DraftTitle("API".into()));
        let _ = app.update(Dismiss);
        assert_eq!(app.tab().title, "");
        let _ = app.update(Rename(0));
        let _ = app.update(DraftTitle("API".into()));
        let _ = app.update(AcceptTitle);
        assert_eq!(app.tab().title, "API");
    }
    #[test]
    fn prompt_state_follows_shell_markers() {
        let mut s = terminal::Screen::new();
        s.feed(b"\x1b]133;A\x07");
        assert!(s.prompt_ready);
        s.feed(b"\x1b]133;C\x07");
        assert!(!s.prompt_ready);
    }
    #[test]
    fn navigating_keeps_unsaved_files() {
        let mut app = fixture();
        let dir = tempfile::tempdir().unwrap();
        app.file_root = dir.path().canonicalize().unwrap();
        let a = app.file_root.join("one");
        let b = app.file_root.join("two");
        std::fs::write(&a, "").unwrap();
        std::fs::write(&b, "").unwrap();
        app.open_file(&a).unwrap();
        use iced::widget::text_editor::{Action, Edit};
        let _ = app.update(EditFile(Action::Edit(Edit::Insert('x'))));
        app.open_file(&b).unwrap();
        app.open_file(&a).unwrap();
        assert_eq!(app.document.as_ref().unwrap().content.text(), "x");
        let _ = app.update(SaveFile);
        assert_eq!(std::fs::read_to_string(a).unwrap(), "x");
    }
}
#[test]
fn refreshing_the_shell_reuses_only_the_focused_pane() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.tabs.push(Tab::new(2, &Layout::initial(false)));
    app.index = 1;
    let pane = app.tab().active;
    let directory = app.tab().current().directory.clone();
    let _task = app.refresh_active_shell().expect("restart active shell");
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].current().epoch, 0);
    assert_eq!(app.tab().id, 2);
    assert_eq!(app.tab().active, pane);
    assert_eq!(app.tab().current().directory, directory);
    for (&id, screen) in app.tab().panes.iter() {
        assert_eq!(screen.epoch, u64::from(id == pane));
    }
}

#[test]
fn startup_and_missing_folders_use_home_but_valid_folders_survive() {
    let home = std::env::home_dir().unwrap();
    for single in [true, false] {
        let tab = Tab::new(1, &Layout::initial(single));
        for (_, screen) in tab.panes.iter() {
            assert_eq!(std::path::Path::new(&screen.directory), home);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let mut screen = terminal::Screen::new();
    screen.directory = dir.path().to_string_lossy().into_owned();
    screen.resolve_directory();
    assert_eq!(std::path::Path::new(&screen.directory), dir.path());
    dir.close().unwrap();
    screen.resolve_directory();
    assert!(screen.directory_fallback);
    assert_eq!(std::path::Path::new(&screen.directory), home);
}

#[test]
fn startup_folder_is_saved_and_falls_back_when_removed() {
    let dir = tempfile::tempdir().unwrap();
    let mut prefs = Preferences::default();
    assert_eq!(prefs.startup_path(), Some(workspace::home_directory()));
    prefs.startup_directory = "relative".into();
    assert!(prefs.startup_path().is_none());
    prefs.startup_directory = dir.path().to_string_lossy().into_owned();
    let saved: Preferences = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    let layout = || startup_layout(["weft-iced"].into_iter(), &saved);
    assert_eq!(
        Tab::new(1, &layout()).current().directory,
        prefs.startup_directory
    );
    dir.close().unwrap();
    assert_eq!(
        Tab::new(1, &layout()).current().directory,
        workspace::home_directory()
    );
}

#[test]
fn desktop_opens_one_shell_unless_the_three_pane_demo_is_requested() {
    let prefs = Preferences::default();
    assert_eq!(startup_layout(["weft-iced"].into_iter(), &prefs).count(), 1);
    assert_eq!(
        startup_layout(["weft-iced", "--three"].into_iter(), &prefs).count(),
        3
    );
}
#[test]
fn chat_draft_survives_navigation() {
    use iced::widget::text_editor::{Action, Edit};
    let mut app = App::empty();
    let _ = app.update(Message::Open(Panel::Assistant));
    for edit in [Edit::Insert('a'), Edit::Enter, Edit::Insert('b')] {
        let _ = app.update(Message::ChatInput(Action::Edit(edit)));
    }
    let _ = app.update(Message::Open(Panel::Provider));
    let _ = app.update(Message::Open(Panel::Assistant));
    assert_eq!(app.chat.input.text(), "a\nb");
}
#[test]
fn editor_focus_is_exclusive_and_terminal_click_restores_input() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("example.rs");
    std::fs::write(&file, "let a = 0;").unwrap();
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.panel = Some(Panel::Files);
    app.file_root = root;
    app.open_file(&file).unwrap();
    assert!(!app.terminal_input_enabled());
    let _ = app.update(Message::Focus(app.tab().active));
    assert!(app.terminal_input_enabled());
    assert!(app.document.is_some());
    let _ = app.update(Message::EditorFocused(true));
    assert!(!app.terminal_input_enabled());
}

#[test]
fn suggestions_insert_without_running_or_revealing_arguments() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    let id = app.tab().active;
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    app.active().panes.get_mut(id).unwrap().input = Some(std::sync::Arc::new(tx));
    let _ = app.update(Message::Open(Panel::Prompt(prompt::Kind::Command)));
    let index = app
        .choices
        .iter()
        .position(|c| c.command == "cargo test")
        .unwrap();
    let _ = app.update(Message::RunChoice(index));
    assert_eq!(rx.try_recv().unwrap(), b"cargo test");
    let names = prompt::commands(["tool --token abc", "tool arg", "malicious;cmd"].into_iter());
    assert_eq!(names[0].command, "tool");
    assert_eq!(names.iter().filter(|v| v.label == "tool").count(), 1);
    assert!(
        !names
            .iter()
            .any(|v| v.command.contains("abc") || v.command.contains(';'))
    );
}

#[test]
fn a_stale_choice_never_runs_in_a_new_prompt() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    let pane = app.tab().active;
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    let s = app.active().panes.get_mut(pane).unwrap();
    s.input = Some(std::sync::Arc::new(tx));
    s.feed(b"\x1b]133;A\x07");
    app.panel = Some(Panel::Prompt(prompt::Kind::Branch));
    app.choices = vec![prompt::Choice {
        label: "other".into(),
        command: "git switch other".into(),
    }];
    app.target = Some((1, pane, 1, app.tab().current().directory.clone()));
    let _ = app.update(Message::Output(
        1,
        pane,
        0,
        b"\x1b]133;C\x07\x1b]133;A\x07".to_vec(),
    ));
    let _ = app.update(Message::RunChoice(0));
    assert!(rx.try_recv().is_err());
    app.target = Some((1, pane, 2, app.tab().current().directory.clone()));
    let _ = app.update(Message::RunChoice(0));
    assert_eq!(rx.try_recv().unwrap(), b"git switch other\r");
}

#[test]
fn session_snapshot_preserves_titles_and_focus_without_commands() {
    let mut app = App::empty();
    app.tabs = vec![
        Tab::new(1, &Layout::initial(false)),
        Tab::new(2, &Layout::initial(true)),
    ];
    app.index = 1;
    app.active().title = "API".into();
    let pane = app.tab().active;
    let _ = app.update(Message::Output(2, pane, 0, b"private-output".to_vec()));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("last.json");
    app.save_session(&path).unwrap();
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("private-output")
    );
    let ws = Workspace::read(&path).unwrap();
    assert_eq!(ws.active, 1);
    assert_eq!(ws.titles[1], "API");
    assert_eq!(ws.tabs[0].count(), 3);
}
#[test]
fn desktop_labels_follow_the_current_language() {
    let mut app = App::empty();
    app.prefs.english = true;
    assert_eq!(app.tr("Cambios locales"), "Local changes");
    assert_eq!(app.tr("Guardar"), "Save");
    app.prefs.english = false;
    assert_eq!(app.tr("Guardar"), "Guardar");
}
#[test]
fn opening_the_workspace_menu_preserves_the_editor_panel() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.panel = Some(Panel::Files);
    let _ = app.update(Message::Open(Panel::Menu));
    assert_eq!(app.panel, Some(Panel::Files));
    assert_eq!(app.menu, Some(Panel::Menu));
    let _ = app.update(Message::Dismiss);
    assert_eq!(app.panel, Some(Panel::Files));
    assert_eq!(app.menu, None);
}
#[test]
fn discard_requires_confirmation_and_restores_the_original_file() {
    let mut app = App::empty();
    let dir = tempfile::tempdir().unwrap();
    app.file_root = dir.path().canonicalize().unwrap();
    let path = app.file_root.join("test.txt");
    std::fs::write(&path, "original").unwrap();
    app.open_file(&path).unwrap();
    use iced::widget::text_editor::{Action, Edit};
    let _ = app.update(Message::EditFile(Action::Edit(Edit::Insert('x'))));
    let _ = app.update(Message::DiscardFile);
    assert!(app.document.as_ref().unwrap().dirty);
    let _ = app.update(Message::ResolveLeave(false));
    let doc = app.document.as_ref().unwrap();
    assert!(!doc.dirty);
    assert_eq!(doc.content.text(), "original");
}

#[test]
fn pinning_keeps_the_active_terminal_and_groups_pinned_tabs_first() {
    let mut app = App::empty();
    app.tabs = (1..=3)
        .map(|id| Tab::new(id, &Layout::initial(true)))
        .collect();
    app.index = 2;
    let _ = app.update(Message::PinTab);
    assert!(app.tabs[0].pinned);
    assert_eq!(app.tab().id, 3);
    let _ = app.update(Message::MoveTab(1));
    assert_eq!(app.snapshot().pinned, vec![true, false, false]);
}

#[test]
fn changing_folders_keeps_the_file_but_closing_cancels_discard() {
    use iced::widget::text_editor::{Action, Edit};
    let mut app = App::empty();
    let dir = tempfile::tempdir().unwrap();
    app.file_root = dir.path().canonicalize().unwrap();
    let path = app.file_root.join("note");
    std::fs::write(&path, "first").unwrap();
    app.open_file(&path).unwrap();
    let _ = app.update(Message::EditFile(Action::Edit(Edit::Insert('x'))));
    app.open_file(&app.file_root.clone()).unwrap();
    assert!(app.document.as_ref().unwrap().dirty);
    let _ = app.update(Message::DiscardFile);
    let _ = app.update(Message::Dismiss);
    assert!(app.pending_leave.is_none());
    let _ = app.update(Message::BackToFiles);
    let _ = app.update(Message::Dismiss);
    app.open_file(&path).unwrap();
    let _ = app.update(Message::DiscardFile);
    assert!(app.document.as_ref().unwrap().dirty);
}

#[test]
fn gutter_counts_the_trailing_line_and_columns_count_characters() {
    use iced::widget::text_editor::{Action, Edit};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("note");
    std::fs::write(&path, "a\nb\n").unwrap();
    let mut doc = project::Document::open(&root, path).unwrap();
    assert_eq!(doc.line_numbers(), "1\n2\n3");
    doc.edit(Action::Edit(Edit::Insert('ñ')));
    assert_eq!(doc.cursor_column(), 1);
    doc.edit(Action::Edit(Edit::Enter));
    assert_eq!(doc.line_numbers(), "1\n2\n3\n4");
}

#[test]
fn dirty_navigation_waits_for_a_decision() {
    use Message::*;
    use iced::widget::text_editor::{Action, Edit};
    let mut app = App::empty();
    let dir = tempfile::tempdir().unwrap();
    app.file_root = dir.path().canonicalize().unwrap();
    let path = app.file_root.join("note");
    let next = app.file_root.join("second");
    std::fs::write(&path, "a").unwrap();
    std::fs::write(&next, "b").unwrap();
    app.panel = Some(Panel::Files);
    app.open_file(&path).unwrap();
    let _ = app.update(EditFile(Action::Edit(Edit::Insert('z'))));
    let _ = app.update(File(next.clone()));
    assert_eq!(app.document.as_ref().unwrap().path, path);
    let _ = app.update(Dismiss);
    assert!(app.document.as_ref().unwrap().dirty);
    let _ = app.update(BackToFiles);
    assert!(app.document.as_ref().is_some());
    let _ = app.update(ResolveLeave(true));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "za");
    assert!(app.document.is_none());
    app.open_file(&path).unwrap();
    let _ = app.update(EditFile(Action::Edit(Edit::Insert('b'))));
    std::fs::write(&path, "external").unwrap();
    let _ = app.update(Window(Win::Exit));
    let _ = app.update(ResolveLeave(true));
    assert!(app.pending_leave.is_some());
    assert!(app.document.as_ref().unwrap().dirty);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "external");
}

#[test]
fn preview_controls_select_the_requested_value_without_saving() {
    let mut app = App::empty();
    let original = app.saved.clone();
    let _ = app.update(Message::Density(0));
    let _ = app.update(Message::Cursor(2));
    let _ = app.update(Message::Opacity(62));
    assert_eq!(app.prefs.density, 0);
    assert_eq!(app.prefs.cursor, 2);
    assert_eq!(app.prefs.opacity, 0.62);
    assert_eq!(app.saved.density, original.density);
    assert_eq!(app.saved.cursor, original.cursor);
    assert_eq!(app.saved.opacity, original.opacity);
}

#[test]
fn marked_commands_retain_printable_output_in_native_panes() {
    let mut screen = terminal::Screen::new();
    screen.feed(b"\x1b]133;A\x07\x1b]133;C\x07\x1b[32mhola\x1b[0m\r\n\x1b]133;D;0\x07");
    let block = screen.term.blocks.iter().next().unwrap();
    assert_eq!(
        screen
            .term
            .block_output(block.id)
            .unwrap_or_default()
            .trim(),
        "hola"
    );
}

#[test]
fn saving_on_the_way_to_new_tab_only_opens_the_requested_tab() {
    use Message::*;
    let mut app = App::empty();
    app.next = 1;
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.panel = Some(Panel::Settings);
    app.prefs.context = !app.saved.context;
    let _ = app.update(New);
    assert!(matches!(app.pending_leave.as_deref(), Some(New)));
    let next = app.pending_leave.take().unwrap();
    let _ = app.save_appearance_then(next, |app| {
        app.saved = app.prefs.clone();
        Ok(false)
    });
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].id, 1);
    assert_eq!(app.tab().id, 2);
    assert!(app.pending_leave.is_none());
}

#[test]
fn failed_modal_save_does_not_run_the_pending_tab_action() {
    use Message::*;
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.panel = Some(Panel::Settings);
    let _ = app.save_appearance_then(Box::new(New), |_| Err(()));
    assert_eq!(app.tabs.len(), 1);
    assert!(matches!(app.pending_leave.as_deref(), Some(New)));
}

#[test]
fn leaving_settings_waits_for_a_choice() {
    use Message::*;
    let mut app = App::empty();
    let _ = app.update(Open(Panel::Settings));
    let _ = app.update(Opacity(if app.saved.opacity == 0.5 { 75 } else { 50 }));
    let _ = app.update(Open(Panel::Assistant));
    assert_eq!(app.panel, Some(Panel::Settings));
    assert!(app.pending_leave.is_some());
    let _ = app.update(Dismiss);
    assert!(app.appearance_dirty());
    let _ = app.update(Open(Panel::Usage));
    let _ = app.update(ResolveLeave(false));
    assert_eq!(app.panel, Some(Panel::Usage));
    assert_eq!(app.prefs, app.saved);
}
#[test]
fn moving_tabs_by_pointer_preserves_identity_and_pinned_groups() {
    use Message::*;
    let mut app = App::empty();
    app.tabs = (1..=3)
        .map(|id| Tab::new(id, &Layout::initial(true)))
        .collect();
    let _ = app.update(PinTab);
    let _ = app.update(PressTab(1));
    let _ = app.update(HoverTab(0));
    let _ = app.update(DropTab);
    assert_eq!(app.index, 1);
    let _ = app.update(PressTab(1));
    let _ = app.update(HoverTab(2));
    let _ = app.update(DropTab);
    assert_eq!(app.index, 2);
    assert_eq!(app.tab().id, 2);
    assert_eq!(app.tabs[1].id, 3);
    let _ = app.update(PressTab(2));
    let _ = app.update(HoverTab(1));
    let _ = app.update(LeaveTab(2));
    let _ = app.update(DropTab);
    assert_eq!(app.index, 1);
    assert_eq!(app.tabs[1].id, 2);
    let _ = app.update(PressTab(1));
    let _ = app.update(DropOnTab(2));
    let _ = app.update(DropTab);
    assert_eq!(app.tabs[2].id, 2);
    assert_eq!(app.index, 2);
}

#[test]
fn named_workspaces_keep_only_their_tabs_but_startup_keeps_all_groups() {
    let mut app = App::empty();
    for id in 1..=3 {
        let mut tab = Tab::new(id, &Layout::initial(true));
        tab.group.id = id % 2;
        tab.group.name = if id == 2 { "Other" } else { "API" }.into();
        app.tabs.push(tab);
    }
    app.index = 2;
    app.tabs[0].pinned = true;
    app.tabs[1].title = "Excluded".into();
    app.tabs[2].title = "Server".into();
    let ws = app.workspace_snapshot();
    assert_eq!(ws.active, 1);
    assert_eq!(ws.titles, ["", "Server"]);
    assert_eq!(ws.pinned, [true, false]);
    assert_eq!(app.tabs[0].name(), "API");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.json");
    app.save_session(&path).unwrap();
    let all = Workspace::read(&path).unwrap();
    assert_eq!(all.tabs.len(), 3);
    assert_eq!(all.groups[0], all.groups[2]);
    assert_ne!(all.groups[0], all.groups[1]);
    let _ = app.close(0);
    assert_eq!(app.closed[0].3.name, "API");
    let _ = app.update(Message::Manage);
    assert_eq!(app.space, "API");
}

#[test]
fn save_dialog_rejects_blank_names_and_uses_active_group() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.active().group.name = "Server".into();
    let _ = app.update(Message::Open(Panel::SaveSpace));
    assert_eq!(app.space, "Server");
    let _ = app.update(Message::SpaceName("  ".into()));
    let _ = app.update(Message::SaveLayout);
    assert_eq!(app.panel, Some(Panel::SaveSpace));
    assert!(!app.notice.is_empty());
    let _ = app.update(Message::Dismiss);
    assert_eq!(app.tab().name(), "Server");
}

#[test]
fn right_panel_defaults_to_files_and_remembers_the_last_tool() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    let _ = app.update(app.toggle_tools());
    assert_eq!(app.panel, Some(Panel::Files));
    let _ = app.update(Message::Open(Panel::Search));
    let _ = app.update(app.toggle_tools());
    assert_eq!(app.panel, None);
    let _ = app.update(app.toggle_tools());
    assert_eq!(app.panel, Some(Panel::Search));
    let _ = app.update(Message::Open(Panel::History));
    let _ = app.update(Message::Dismiss);
    let _ = app.update(app.toggle_tools());
    assert_eq!(app.panel, Some(Panel::History));
}

#[cfg(test)]
#[test]
fn failed_session_save_keeps_the_window_open_until_explicit_exit() {
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    app.saved.restore_session = true;
    let dir = tempfile::tempdir().unwrap();
    let _ = app.finish_exit(dir.path());
    assert!(app.session_error.is_some());
    let _ = app.update(Message::CloseTab(0));
    assert_eq!(app.tabs.len(), 1);
    let _ = app.update(Message::Dismiss);
    assert!(app.session_error.is_none());
    assert_eq!(app.update(Message::ExitWithoutSession).units(), 0);
    let file = dir.path().join("session.json");
    let _ = app.finish_exit(&file);
    assert_eq!(Workspace::read(&file).unwrap().tabs.len(), 1);
}

#[test]
fn full_sized_workspace_round_trips_without_launching_background_shells() {
    let mut app = App::empty();
    let mut layout = Layout::initial(true);
    for _ in 1..16 {
        layout = Layout::Split {
            vertical: true,
            ratio: 0.5,
            a: Box::new(layout),
            b: Box::new(Layout::Leaf {
                directory: "/example".into(),
                focus: false,
            }),
        };
    }
    for id in 1..=64 {
        app.tabs.push(Tab::deferred(id, &layout));
    }
    app.index = 60;
    app.tabs[60].title = "Active".into();
    app.tabs[1].pinned = true;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large.json");
    app.save_session(&path).unwrap();
    let ws = Workspace::read(&path).unwrap();
    let mut restored = App::empty();
    let index = restored.restore_tabs(ws, None);
    assert_eq!(restored.tabs[index].name(), "Active");
    assert!(restored.tabs[0].pinned);
    assert!(restored.tabs.iter().all(|t| {
        t.panes.len() == 16
            && t.panes
                .iter()
                .all(|(_, s)| s.input.is_none() && s.term.grid.cols() == 1)
    }));
    restored.index = index;
    restored.save_session(&path).unwrap();
    assert_eq!(Workspace::read(&path).unwrap().tabs.len(), 64);
    restored.tabs.push(Tab::deferred(65, &layout));
    assert!(restored.save_session(&path).is_err());
    assert_eq!(Workspace::read(&path).unwrap().tabs.len(), 64);
}

#[test]
fn quick_settings_persist_individually_without_saving_other_drafts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut app = App::empty();
    let before = app.saved.clone();
    app.prefs.font = if before.font == 14 { 16 } else { 14 };
    app.prefs.english = !before.english;
    app.prefs.opacity = if before.opacity == 0.45 { 0.75 } else { 0.45 };
    app.save_quick_setting(&path, QuickSetting::Language);
    assert_eq!(app.saved.opacity, before.opacity);
    assert_eq!(app.saved.english, app.prefs.english);
    app.save_quick_setting(&path, QuickSetting::Opacity);
    let stored: Preferences = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored.font, before.font);
    assert_eq!(stored.opacity, app.prefs.opacity);
    assert_eq!(stored.english, app.prefs.english);
    assert!(app.appearance_dirty());
    app.prefs.english = before.english;
    app.save_quick_setting(dir.path(), QuickSetting::Language);
    assert_ne!(app.saved.english, app.prefs.english);
    assert!(!app.notice.is_empty());
}

#[test]
fn vertical_tabs_preview_expands_sessions_and_discard_restores_sidebar() {
    use Message::*;
    let mut app = App::empty();
    app.prefs.sidebar = false;
    app.prefs.desktop.vertical_tabs = false;
    app.saved = app.prefs.clone();
    let _ = app.update(Open(Panel::Settings));
    let _ = app.update(OptionChanged(OptionKey::Vertical, true));
    assert!(app.prefs.sidebar && app.prefs.desktop.vertical_tabs);
    let _ = app.update(Open(Panel::Usage));
    let _ = app.update(ResolveLeave(false));
    assert!(!app.prefs.sidebar && !app.prefs.desktop.vertical_tabs);
}

#[test]
fn startup_explorer_keeps_terminal_input_and_modal_panels_block_it() {
    use iced::keyboard::{
        Key, Location, Modifiers,
        key::{Code, Physical},
    };
    let mut app = App::empty();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    let id = app.tab().active;
    let (tx, rx) = std::sync::mpsc::sync_channel(4);
    app.active().panes.get_mut(id).unwrap().input = Some(std::sync::Arc::new(tx));
    let key = Message::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character("a".into()),
        modified_key: Key::Character("a".into()),
        physical_key: Physical::Code(Code::KeyA),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("a".into()),
        repeat: false,
    });
    let _ = app.update(Message::Open(Panel::Files));
    let _ = app.update(key.clone());
    assert_eq!(rx.try_recv().unwrap(), b"a");
    assert_eq!(app.panel, Some(Panel::Files));
    let _ = app.update(Message::FileSearchFocused(true));
    let _ = app.update(key.clone());
    assert!(rx.try_recv().is_err());
    let _ = app.update(Message::FileSearchFocused(false));
    let _ = app.update(key.clone());
    assert_eq!(rx.try_recv().unwrap(), b"a");
    let _ = app.update(Message::Open(Panel::Settings));
    let _ = app.update(key);
    assert!(rx.try_recv().is_err());
}

#[test]
fn files_follow_shell_directory_and_ignore_stale_search_results() {
    let mut app = App::empty();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let child = root.join("project");
    std::fs::create_dir(&child).unwrap();
    let file = child.join("README.md");
    std::fs::write(&file, "").unwrap();
    app.tabs.push(Tab::new(1, &Layout::initial(true)));
    let id = app.tab().active;
    app.active().panes.get_mut(id).unwrap().directory = root.display().to_string();
    let _ = app.update(Message::Open(Panel::Files));
    let old = app.generation;
    app.active().panes.get_mut(id).unwrap().directory = child.display().to_string();
    let _ = app.update(Message::FileSearchFocused(false));
    assert_eq!(app.folder, child);
    let _ = app.update(Message::Found(old, Ok((vec![], false))));
    assert_eq!(app.files, vec![(file, false)]);
    app.active().panes.get_mut(id).unwrap().directory = root.display().to_string();
    let _ = app.update(Message::FileSearchFocused(false));
    assert_eq!(app.folder, root);
    app.open_file(&child).unwrap();
    let _ = app.update(Message::FileSearchFocused(false));
    assert_eq!(app.folder, child);
}
