//! Shared interactive state: tabs, panes, splits and the command palette.
//!
//! The TUI and the GPU window differ only in how they draw and how they read
//! events. Everything that decides *what* happens — spawning shells, routing
//! keys, laying out panes, applying commands — lives here, so the two
//! front-ends cannot drift apart.

use std::io::{self, Read};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use weft_term::layout::{
    Layout, LayoutPane, Orientation, Rect, SplitTree, WindowLayout as SavedLayout,
};
use weft_term::{BlockState, Session, Terminal};

use crate::keys::{Decoder, Key};
use crate::panel::Panel;
use crate::search::Search;
use crate::theme::{self, Theme};

/// A saved command offered by the workflow picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub name: String,
    pub description: String,
    pub command: String,
    pub placeholders: Vec<String>,
}

impl Flow {
    /// Builds a flow from a configured workflow.
    #[must_use]
    pub fn new(workflow: &weft_config::Workflow) -> Self {
        Self {
            name: workflow.name.clone(),
            description: workflow.description.clone(),
            command: workflow.command.clone(),
            placeholders: workflow.placeholders(),
        }
    }
}

/// A generic list overlay: workflows today, search or themes tomorrow.
#[derive(Debug)]
pub struct Picker {
    items: Vec<String>,
    selected: usize,
    purpose: PickerPurpose,
}

#[derive(Debug)]
enum PickerPurpose {
    Workflow,
    Workspace,
}

impl Picker {
    pub fn new(items: Vec<String>) -> Self {
        Self {
            items,
            selected: 0,
            purpose: PickerPurpose::Workflow,
        }
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn down(&mut self) {
        if self.selected + 1 < self.items.len() {
            self.selected += 1;
        }
    }

    pub fn choose(&self) -> Option<&str> {
        self.items.get(self.selected).map(String::as_str)
    }
}

/// Values being typed for the placeholders of one workflow.
#[derive(Debug)]
pub struct FlowInput {
    flow: Flow,
    values: Vec<String>,
    field: usize,
    purpose: InputPurpose,
}

#[derive(Debug)]
enum InputPurpose {
    Workflow,
    RenameTab { tab_id: usize },
    SaveWorkspace,
}

impl FlowInput {
    fn new(flow: Flow) -> Self {
        let values = vec![String::new(); flow.placeholders.len()];
        Self {
            flow,
            values,
            field: 0,
            purpose: InputPurpose::Workflow,
        }
    }

    pub fn name(&self) -> &str {
        &self.flow.name
    }

    pub fn field(&self) -> usize {
        self.field
    }

    pub fn placeholders(&self) -> &[String] {
        &self.flow.placeholders
    }

    pub fn values(&self) -> &[String] {
        &self.values
    }

    fn push(&mut self, text: &str) {
        if matches!(self.purpose, InputPurpose::RenameTab { .. }) {
            if let Some(value) = self.values.get_mut(0) {
                let remaining = 64usize.saturating_sub(value.chars().count());
                value.extend(text.chars().filter(|ch| !ch.is_control()).take(remaining));
            }
            return;
        }
        if let Some(value) = self.values.get_mut(self.field) {
            value.push_str(text);
        }
    }

    fn backspace(&mut self) {
        if let Some(value) = self.values.get_mut(self.field) {
            value.pop();
        }
    }

    /// Advances to the next placeholder; returns true when the last is done.
    fn next(&mut self) -> bool {
        if self.field + 1 < self.values.len() {
            self.field += 1;
            false
        } else {
            true
        }
    }

    /// The command with every placeholder replaced, or an error message.
    fn expand(&self) -> Result<String, String> {
        let pairs: Vec<(&str, &str)> = self
            .flow
            .placeholders
            .iter()
            .zip(self.values.iter())
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let workflow = weft_config::Workflow {
            name: self.flow.name.clone(),
            description: self.flow.description.clone(),
            command: self.flow.command.clone(),
        };
        workflow.expand(&pairs).map_err(|error| error.to_string())
    }
}

/// Buffer size of the per-pane reader threads.
pub const READ_BUFFER: usize = 16 * 1024;

/// Columns reserved for the session sidebar.
pub const SIDEBAR_WIDTH: usize = 28;

/// One stored session as the sidebar shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionItem {
    pub when: String,
    pub command: String,
    pub exit_code: Option<i32>,
}

/// Sidebar state: the entries and which one the user is on.
#[derive(Debug)]
pub struct Sidebar {
    items: Vec<SessionItem>,
    selected: usize,
}

impl Sidebar {
    pub fn new(items: Vec<SessionItem>) -> Self {
        Self { items, selected: 0 }
    }

    pub fn items(&self) -> &[SessionItem] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn down(&mut self) {
        if self.selected + 1 < self.items.len() {
            self.selected += 1;
        }
    }

    /// The entry the user would insert, if any.
    pub fn choose(&self) -> Option<&SessionItem> {
        self.items.get(self.selected)
    }
}

/// A viewport move requested by the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    /// Show older output, `lines` rows at a time.
    Up(usize),
    /// Show newer output, back towards the live screen.
    Down(usize),
    /// Return to live output.
    Live,
}

/// Events sent from the reader threads to the event loop.
#[derive(Debug)]
pub enum Message {
    /// Bytes typed by the user.
    Input(Vec<u8>),
    /// Standard input closed: the application is over.
    InputClosed,
    /// Bytes produced by one pane's shell.
    Output {
        tab: usize,
        pane: usize,
        bytes: Vec<u8>,
    },
    /// One pane's shell closed.
    Closed { tab: usize, pane: usize },
}

/// One PTY and its screen state.
#[derive(Debug)]
pub struct Pane {
    pub id: usize,
    pub session: Session,
    pub terminal: Terminal,
    /// Initial directory used when the shell has not reported OSC 7 yet.
    pub directory: Option<String>,
    /// Lines scrolled above the live screen; zero follows the output.
    pub scroll: usize,
}

/// A tab with one or more panes.
#[derive(Debug)]
pub struct Tab {
    pub id: usize,
    pub title: String,
    pub custom_title: Option<String>,
    pub pinned: bool,
    pub panes: Vec<Pane>,
    pub focus: usize,
    pub tree: SplitTree,
    /// Focused pane filling the whole tab instead of sharing it.
    pub zoomed: bool,
}

impl Tab {
    fn pane(&self, id: usize) -> Option<&Pane> {
        self.panes.iter().find(|pane| pane.id == id)
    }

    fn pane_mut(&mut self, id: usize) -> Option<&mut Pane> {
        self.panes.iter_mut().find(|pane| pane.id == id)
    }

    /// Position of the focused pane among the leaves, zero-based.
    pub fn focus_position(&self) -> usize {
        self.tree
            .leaves()
            .iter()
            .position(|id| *id == self.focus)
            .unwrap_or(0)
    }
}

/// One entry in the command palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewTab,
    NextTab,
    TogglePinTab,
    RenameTab,
    MoveTabLeft,
    MoveTabRight,
    SaveWorkspace,
    OpenWorkspace,
    CloseTab,
    SplitDown,
    SplitRight,
    NextPane,
    ClosePane,
    GrowPane,
    ShrinkPane,
    CycleTheme,
    ClearScreen,
    ResetTerminal,
    ToggleZoom,
    ToggleSessions,
    Workflows,
    Find,
    Agent,
    Quit,
}

/// Palette entries, in display order.
pub const PALETTE: [(&str, Command); 24] = [
    ("New tab (Ctrl-Shift-T)", Command::NewTab),
    ("Next tab", Command::NextTab),
    ("Close tab (Ctrl-Shift-X)", Command::CloseTab),
    ("Split down (Ctrl-Shift-D)", Command::SplitDown),
    ("Split right (Ctrl-Shift-E)", Command::SplitRight),
    ("Next pane (Ctrl-Shift-N)", Command::NextPane),
    ("Close pane (Ctrl-Shift-W)", Command::ClosePane),
    ("Grow pane", Command::GrowPane),
    ("Shrink pane", Command::ShrinkPane),
    ("Cycle theme (Ctrl-Shift-R)", Command::CycleTheme),
    ("Clear screen (Ctrl-Shift-L)", Command::ClearScreen),
    ("Reset terminal", Command::ResetTerminal),
    ("Toggle zoom (Ctrl-Shift-Z)", Command::ToggleZoom),
    ("Toggle sessions (Ctrl-Shift-S)", Command::ToggleSessions),
    ("Workflows", Command::Workflows),
    ("Find in scrollback (Ctrl-Shift-F)", Command::Find),
    ("Assistant (Ctrl-Shift-A)", Command::Agent),
    ("Pin / unpin tab", Command::TogglePinTab),
    ("Rename tab", Command::RenameTab),
    ("Move tab left", Command::MoveTabLeft),
    ("Move tab right", Command::MoveTabRight),
    ("Save workspace", Command::SaveWorkspace),
    ("Open workspace", Command::OpenWorkspace),
    ("Quit weft (Ctrl-Shift-Q)", Command::Quit),
];

/// Palette keys in order, for the TUI, which reads raw bytes.
#[derive(Debug)]
pub struct Palette {
    selected: usize,
    decoder: Decoder,
}

/// What one palette keystroke asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteEvent {
    Moved,
    Close,
    Choose(Command),
}

impl Palette {
    pub fn new() -> Self {
        Self {
            selected: 0,
            decoder: Decoder::new(),
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Moves the cursor to one entry, used by a mouse click.
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(PALETTE.len() - 1);
    }

    pub fn down(&mut self) {
        self.selected = (self.selected + 1).min(PALETTE.len() - 1);
    }

    /// The command under the cursor.
    pub fn choose(&self) -> Command {
        PALETTE[self.selected].1
    }

    /// Decodes palette keys in order; a chunk may contain several of them.
    pub fn feed(&mut self, bytes: &[u8]) -> Option<PaletteEvent> {
        self.decoder.push(bytes);
        let mut event = None;
        while let Some(key) = self.decoder.next() {
            match key {
                Key::Up | Key::CtrlP => {
                    self.up();
                    event = Some(PaletteEvent::Moved);
                }
                Key::Down | Key::CtrlN => {
                    self.down();
                    event = Some(PaletteEvent::Moved);
                }
                Key::Enter => return Some(PaletteEvent::Choose(self.choose())),
                Key::Esc | Key::CtrlC => return Some(PaletteEvent::Close),
                _ => {}
            }
        }
        event
    }
}

/// Whether a chunk is the F1 key, the palette shortcut in both front-ends.
/// Whether a chunk is F2, the assistant panel shortcut.
pub fn is_agent_key(bytes: &[u8]) -> bool {
    bytes == b"\x1bOQ" || bytes == b"\x1b[12~"
}

pub fn is_palette_key(bytes: &[u8]) -> bool {
    // F1 is unambiguous in raw mode and shells do not need it to edit a line.
    bytes == b"\x1bOP" || bytes == b"\x1b[11~"
}

/// The whole interactive state of one window.
#[derive(Debug)]
pub struct App {
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub dimensions: (usize, usize),
    pub theme: &'static Theme,
    pub palette: Option<Palette>,
    pub notice: String,
    pub quit: bool,
    /// Last sessions loaded from the store, shown on demand.
    pub sessions: Vec<SessionItem>,
    pub sidebar: Option<Sidebar>,
    /// Workflows configured by the user.
    pub flows: Vec<Flow>,
    /// Workflow list overlay.
    pub picker: Option<Picker>,
    /// Assistant side panel.
    pub agent: Option<Panel>,
    /// In-screen search over the focused pane.
    pub search: Option<Search>,
    /// Leading bytes of a scroll key that arrived split across reads.
    pending: Vec<u8>,
    /// Local database shared with the session history.
    pub store: Option<weft_store::Store>,
    /// Placeholder form for the chosen workflow.
    pub flow_input: Option<FlowInput>,
    shell: String,
    next_tab: usize,
    next_pane: usize,
    sender: Sender<Message>,
}

impl App {
    /// Starts the application with one shell in one tab.
    pub fn new(
        shell: &str,
        dimensions: (usize, usize),
        theme: &'static Theme,
    ) -> io::Result<(Self, Receiver<Message>)> {
        Self::new_with_layout(shell, dimensions, theme, None)
    }

    /// Opens the terminal with the layout of the previous run, or with a
    /// single tab when there is none.
    pub fn new_with_layout(
        shell: &str,
        dimensions: (usize, usize),
        theme: &'static Theme,
        layout: Option<SavedLayout>,
    ) -> io::Result<(Self, Receiver<Message>)> {
        let (sender, receiver) = mpsc::channel();
        let missing_directories = layout.as_ref().is_some_and(layout_has_missing_directories);
        let tabs = match layout {
            Some(layout) => spawn_layout(shell, dimensions, &sender, layout, 0)?,
            None => vec![Tab {
                id: 0,
                title: shell_title(shell),
                custom_title: None,
                pinned: false,
                panes: vec![spawn_pane(
                    0,
                    0,
                    shell,
                    dimensions.0,
                    dimensions.1,
                    &sender,
                )?],
                focus: 0,
                tree: SplitTree::new(0),
                zoomed: false,
            }],
        };
        let next_tab = tabs.iter().map(|tab| tab.id + 1).max().unwrap_or(1);
        let next_pane = tabs
            .iter()
            .flat_map(|tab| tab.panes.iter())
            .map(|pane| pane.id + 1)
            .max()
            .unwrap_or(1);
        let app = Self {
            tabs,
            active_tab: 0,
            dimensions,
            theme,
            palette: None,
            notice: if missing_directories {
                "saved directories are unavailable; using the current directory".to_owned()
            } else {
                String::new()
            },
            quit: false,
            sessions: Vec::new(),
            sidebar: None,
            flows: Vec::new(),
            picker: None,
            flow_input: None,
            agent: None,
            search: None,
            store: None,
            pending: Vec::new(),
            shell: shell.to_owned(),
            next_tab,
            next_pane,
            sender,
        };
        Ok((app, receiver))
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active_tab]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_tab]
    }

    pub fn focused(&self) -> Option<&Pane> {
        let tab = self.tab();
        tab.pane(tab.focus)
    }

    pub fn focused_mut(&mut self) -> Option<&mut Pane> {
        let tab = self.tab_mut();
        let focus = tab.focus;
        tab.pane_mut(focus)
    }

    /// Sends held key bytes to the shell when they never completed a sequence.
    pub fn flush_pending(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.pending);
        self.write(&bytes)
    }

    /// The scroll key `data` starts with, plus how many bytes it takes.
    fn scroll_prefix(&self, data: &[u8]) -> Option<(Scroll, usize)> {
        let page = self.dimensions.1.max(1);
        let scrolled = self.scrolled() > 0;
        let candidates: [(Scroll, &[u8]); 5] = [
            (Scroll::Up(page), b"\x1b[5;2~"),
            (Scroll::Down(page), b"\x1b[6;2~"),
            (Scroll::Live, b"\x1b[F"),
            (Scroll::Up(page), b"\x1b[5~"),
            (Scroll::Down(page), b"\x1b[6~"),
        ];
        for (request, sequence) in candidates {
            let conditional =
                sequence == b"\x1b[5~" || sequence == b"\x1b[6~" || sequence == b"\x1b[F";
            if conditional && !scrolled {
                continue;
            }
            if data.starts_with(sequence) {
                return Some((request, sequence.len()));
            }
        }
        None
    }

    /// Whether `data` is the beginning of a scroll key that is still arriving.
    ///
    /// A lone escape is not held: the user pressing Escape needs it now. The
    /// pending bytes are flushed by the front-end when no more arrive.
    fn is_scroll_prefix(data: &[u8]) -> bool {
        let sequences: [&[u8]; 5] = [
            b"\x1b[5;2~",
            b"\x1b[6;2~",
            b"\x1b[F",
            b"\x1b[5~",
            b"\x1b[6~",
        ];
        data.len() >= 2
            && sequences
                .iter()
                .any(|sequence| sequence.len() > data.len() && sequence.starts_with(data))
    }

    /// Scrolls the focused pane `lines` up (positive) or down (negative).
    ///
    /// The viewport is clamped to the history the pane keeps; the front-end
    /// drops its selection because its rows no longer mean the same lines.
    pub fn scroll_view(&mut self, lines: isize) {
        let Some(pane) = self.focused_mut() else {
            return;
        };
        let limit = pane.terminal.grid.history_len();
        let next = pane.scroll.saturating_add_signed(lines).min(limit);
        if next != pane.scroll {
            pane.scroll = next;
        }
    }

    /// Returns the focused pane to the live output.
    pub fn scroll_live(&mut self) {
        if let Some(pane) = self.focused_mut() {
            pane.scroll = 0;
        }
    }

    /// Whether the focused pane is showing history instead of live output.
    pub fn scrolled(&self) -> usize {
        self.focused().map_or(0, |pane| pane.scroll)
    }

    /// Pane rectangles and separators of the active tab.
    ///
    /// A zoomed tab gives the focused pane every cell: the other panes keep
    /// their shell state and their split-tree slot, and unzooming restores them.
    pub fn layout(&self) -> Layout {
        tab_layout(self.tab(), self.area())
    }

    pub fn area(&self) -> Rect {
        let sidebar = self.sidebar_width();
        Rect {
            x: 0,
            y: 0,
            width: self.dimensions.0.saturating_sub(sidebar),
            height: self.dimensions.1,
        }
    }

    /// Tab labels as `1:shell` for the status line and window title.
    pub fn tab_labels(&self) -> Vec<String> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                format!(
                    "{}:{}{}",
                    index + 1,
                    if tab.pinned { "[pin] " } else { "" },
                    tab.title
                )
            })
            .collect()
    }

    /// Copies the terminal title reported by the focused shell into the tab.
    pub fn sync_titles(&mut self) {
        for tab in &mut self.tabs {
            if tab.custom_title.is_some() {
                continue;
            }
            let Some(pane) = tab.pane(tab.focus) else {
                continue;
            };
            let title = pane.terminal.grid.title.clone();
            if !title.is_empty() && title != tab.title {
                tab.title = title;
            }
        }
    }

    /// Sender the keyboard thread uses to wake the event loop.
    pub fn input_sender(&self) -> Sender<Message> {
        self.sender.clone()
    }

    /// Handles one chunk of user input: palette keys or the focused shell.
    pub fn handle_input(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(open) = self.palette.as_mut() {
            match open.feed(bytes) {
                Some(PaletteEvent::Choose(command)) => {
                    self.palette = None;
                    self.apply(command)?;
                }
                Some(PaletteEvent::Close) => self.palette = None,
                Some(PaletteEvent::Moved) | None => {}
            }
            return Ok(());
        }
        // The search overlay is a modal: its keys never reach the shell.
        if self.search.is_some() && self.search_keys(bytes) {
            return Ok(());
        }
        if let Some(picker) = self.picker.as_mut() {
            match bytes {
                b"\x1b[A" => picker.up(),
                b"\x1b[B" => picker.down(),
                b"\r" => self.confirm_picker()?,
                b"\x1b" | b"\x03" => self.picker = None,
                _ => {}
            }
            return Ok(());
        }
        if let Some(input) = self.flow_input.as_mut() {
            match bytes {
                b"\x1b" | b"\x03" => self.flow_input = None,
                b"\x7f" => input.backspace(),
                b"\t" => {
                    if input.next() {
                        self.submit_flow()?;
                    }
                }
                b"\r" => self.submit_flow()?,
                _ => {
                    if let Ok(text) = std::str::from_utf8(bytes)
                        && !text.is_empty()
                        && text.chars().all(|ch| !ch.is_control())
                    {
                        input.push(text);
                    }
                }
            }
            return Ok(());
        }
        if self.agent.is_some() {
            let busy = self.agent.as_ref().is_some_and(Panel::is_busy);
            let proposal = self.agent.as_ref().and_then(Panel::proposal).is_some();
            if proposal {
                let run = match bytes {
                    b"y" | b"Y" => Some(true),
                    b"n" | b"N" | b"\x1b" | b"\x03" => Some(false),
                    _ => None,
                };
                if let Some(run) = run {
                    if let Some(panel) = self.agent.as_mut() {
                        panel.approve(run);
                    }
                    if matches!(bytes, b"\x1b" | b"\x03") {
                        self.agent = None;
                    }
                }
                return Ok(());
            }
            match bytes {
                b"\x1b" if busy => {
                    if let Some(panel) = self.agent.as_mut() {
                        panel.cancel();
                    }
                    return Ok(());
                }
                b"\x1b" | b"\x03" => {
                    self.toggle_agent();
                    return Ok(());
                }
                b"\r" | b"\x12" => {
                    let recent = self.recent_commands();
                    let scrollback = self.scrollback_text();
                    let Some(panel) = self.agent.as_mut() else {
                        return Ok(());
                    };
                    if bytes == b"\r" {
                        panel.submit(recent, scrollback)?;
                    } else {
                        panel.retry(recent, scrollback)?;
                    }
                    return Ok(());
                }
                b"\x7f" => {
                    if let Some(panel) = self.agent.as_mut()
                        && !busy
                    {
                        panel.backspace();
                    }
                    return Ok(());
                }
                _ => {}
            }
            if !busy
                && let Ok(text) = std::str::from_utf8(bytes)
                && !text.is_empty()
                && text.chars().all(|ch| !ch.is_control())
            {
                if let Some(panel) = self.agent.as_mut() {
                    panel.push(text);
                }
                return Ok(());
            }
        }
        if is_agent_key(bytes) {
            self.toggle_agent();
            return Ok(());
        }
        if is_palette_key(bytes) {
            self.palette = Some(Palette::new());
            return Ok(());
        }
        if self.sidebar.is_some() {
            let consumed = match bytes {
                b"\x1b[A" => {
                    self.sidebar_up();
                    true
                }
                b"\x1b[B" => {
                    self.sidebar_down();
                    true
                }
                b"\r" => {
                    if let Some(item) = self.sidebar_chosen() {
                        self.write(item.command.as_bytes())?;
                    }
                    self.sidebar = None;
                    self.relayout();
                    true
                }
                b"\x1b" | b"\x03" => {
                    self.sidebar = None;
                    self.relayout();
                    true
                }
                _ => false,
            };
            if consumed {
                return Ok(());
            }
        }
        // A scroll key may arrive with typing before it, split across reads, or
        // twice in one read; walk the chunk instead of matching it whole.
        let mut data = std::mem::take(&mut self.pending);
        data.extend_from_slice(bytes);
        loop {
            if let Some((request, length)) = self.scroll_prefix(&data) {
                match request {
                    Scroll::Up(lines) => self.scroll_view(isize::try_from(lines).unwrap_or(0)),
                    Scroll::Down(lines) => {
                        self.scroll_view(-isize::try_from(lines).unwrap_or(0));
                    }
                    Scroll::Live => self.scroll_live(),
                }
                data.drain(..length);
                continue;
            }
            if Self::is_scroll_prefix(&data) {
                self.pending = data;
                return Ok(());
            }
            break;
        }
        if !data.is_empty() {
            self.write(&data)?;
        }
        Ok(())
    }

    /// Writes bytes to the focused shell.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(pane) = self.focused_mut() {
            pane.session.write(bytes)?;
        }
        Ok(())
    }

    /// Feeds shell output into the pane that owns it.
    pub fn handle_output(&mut self, tab: usize, pane: usize, bytes: &[u8]) -> io::Result<()> {
        if let Some(target) = self.tabs.iter_mut().find(|target| target.id == tab)
            && let Some(target) = target.pane_mut(pane)
        {
            let before = target.terminal.grid.history_len();
            let responses = target.terminal.feed(bytes);
            if !responses.is_empty() {
                target.session.write(&responses)?;
            }
            // New lines move the old ones up; growing the offset by the same
            // amount keeps a scrolled view anchored to the text it was reading.
            if target.scroll > 0 {
                let grown = target.terminal.grid.history_len().saturating_sub(before);
                target.scroll = target
                    .scroll
                    .saturating_add(grown)
                    .min(target.terminal.grid.history_len());
            }
        }
        Ok(())
    }

    /// Removes a pane whose shell closed. Returns true when the app should end.
    pub fn handle_closed(&mut self, tab: usize, pane: usize) -> bool {
        let area = self.area();
        let quit = remove_pane(&mut self.tabs, tab, pane, &mut self.active_tab, area);
        self.quit |= quit;
        self.quit
    }

    /// Reaps panes whose shell exited without closing the master first.
    /// Returns whether anything changed.
    pub fn poll_children(&mut self) -> bool {
        let mut exited = Vec::new();
        for tab in &mut self.tabs {
            for pane in &mut tab.panes {
                if let Ok(Some(_)) = pane.session.try_wait() {
                    exited.push((tab.id, pane.id));
                }
            }
        }
        let mut dirty = !exited.is_empty();
        for (tab, pane) in exited {
            self.handle_closed(tab, pane);
        }
        dirty &= !self.quit;
        dirty
    }

    /// Sizes every pane to the current area without a window resize.
    ///
    /// Toggling overlays such as the sidebar changes the usable cells while the
    /// window stays the same, so the PTYs must be told the new rectangle.
    pub fn relayout(&mut self) {
        let area = self.area();
        for tab in &mut self.tabs {
            resize_tab(tab, area);
            for pane in &mut tab.panes {
                pane.scroll = pane.scroll.min(pane.terminal.grid.history_len());
            }
        }
    }

    /// Applies a new window size in cells to every tab and its PTYs.
    pub fn resize(&mut self, dimensions: (usize, usize)) {
        if dimensions == self.dimensions {
            return;
        }
        self.dimensions = dimensions;
        let area = self.area();
        for tab in &mut self.tabs {
            resize_tab(tab, area);
        }
    }

    /// Moves the focus to the pane under a cell, if there is one.
    pub fn focus_at(&mut self, x: usize, y: usize) -> bool {
        let layout = self.layout();
        let Some((id, _)) = layout.panes.iter().find(|(_, rect)| {
            x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
        }) else {
            return false;
        };
        let tab = self.tab_mut();
        if tab.focus == *id {
            return false;
        }
        tab.focus = *id;
        true
    }

    /// Records the workflows the picker can run.
    /// Recent commands the assistant may read.
    pub fn recent_commands(&self) -> Vec<String> {
        self.store
            .as_ref()
            .and_then(|store| store.load_history(20).ok())
            .unwrap_or_default()
    }

    /// Shares the local database that the history view reads.
    pub fn set_store(&mut self, store: Option<weft_store::Store>) {
        self.store = store;
    }

    /// Focuses a tab the saved layout named, if it still exists.
    pub fn focus_saved_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_tab = index;
        }
    }

    /// The tab the saved layout says was focused, when this window is still the
    /// one it was saved for.
    pub fn saved_focus(&self) -> Option<usize> {
        self.store
            .as_ref()
            .and_then(|store| store.layout().ok())
            .flatten()
            .and_then(|record| SavedLayout::decode(&record))
            .map(|layout| layout.focus)
    }

    /// Reopens the sessions sidebar when the previous run left it open and
    /// there is something to show there.
    pub fn restore_sidebar(&mut self) {
        let open = self
            .store
            .as_ref()
            .and_then(|store| store.layout().ok())
            .flatten()
            .and_then(|record| SavedLayout::decode(&record))
            .is_some_and(|layout| layout.sidebar);
        if open && self.sidebar.is_none() && !self.sessions.is_empty() {
            self.sidebar = Some(Sidebar::new(self.sessions.clone()));
            let area = self.area();
            for tab in &mut self.tabs {
                resize_tab(tab, area);
            }
        }
    }

    /// Everything the next start needs to rebuild the window: one entry per
    /// tab with its split tree and its directory, plus what was focused.
    fn capture_layout(&self) -> SavedLayout {
        // The directory is only worth saving when it is not the one the next
        // start gets anyway.
        let current = std::env::current_dir().ok();
        let here = current.as_deref().and_then(Path::to_str);
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                let directory = tab
                    .panes
                    .first()
                    .and_then(|pane| shell_directory(&pane.terminal));
                LayoutPane {
                    pane_cwds: tab
                        .panes
                        .iter()
                        .filter_map(|pane| {
                            shell_directory(&pane.terminal)
                                .or_else(|| pane.directory.clone())
                                .map(|directory| (pane.id, directory))
                        })
                        .collect(),
                    focused_pane: Some(tab.focus),
                    custom_title: tab.custom_title.clone(),
                    cwd: directory.filter(|directory| Some(directory.as_str()) != here),
                    layout: match tab.tree.leaves().len() {
                        1 => None,
                        _ => Some(tab.tree.encode()),
                    },
                    pinned: tab.pinned,
                    zoomed: tab.zoomed,
                }
            })
            .collect();
        SavedLayout {
            tabs,
            focus: self.active_tab,
            sidebar: self.sidebar.is_some(),
        }
    }

    /// Saves the window layout. A store that cannot write it is not worth
    /// interrupting the user: the layout is a convenience, not their output.
    pub fn save_layout(&self) {
        if let Some(store) = &self.store {
            let _ = store.save_layout(&self.capture_layout().encode());
        }
    }

    /// Visible scrollback of the focused pane, as plain text.
    pub fn scrollback_text(&self) -> String {
        let Some(pane) = self.focused() else {
            return String::new();
        };
        let mut lines: Vec<String> = pane
            .terminal
            .grid
            .scrollback()
            .rev()
            .take(200)
            .map(|row| {
                let mut text: String = row.iter().map(|cell| cell.ch).collect();
                let trimmed = text.trim_end().len();
                text.truncate(trimmed);
                text
            })
            .collect();
        lines.reverse();
        for y in 0..pane.terminal.grid.rows() {
            let row = pane.terminal.grid.row(y);
            let mut text: String = row.iter().map(|cell| cell.ch).collect();
            let trimmed = text.trim_end().len();
            text.truncate(trimmed);
            lines.push(text);
        }
        lines.join(
            "
",
        )
    }

    /// Opens or closes the assistant panel.
    pub fn toggle_agent(&mut self) {
        if let Some(panel) = self.agent.as_mut() {
            panel.cancel();
            self.agent = None;
        } else {
            self.agent = Some(Panel::new());
        }
    }

    /// Drains assistant events.
    pub fn poll_agent(&mut self) {
        if let Some(panel) = self.agent.as_mut() {
            panel.poll();
        }
    }

    /// Lines painted by the assistant panel.
    pub fn agent_lines(&self) -> Vec<String> {
        self.agent.as_ref().map(Panel::lines).unwrap_or_default()
    }

    pub fn set_flows(&mut self, flows: Vec<Flow>) {
        self.flows = flows;
    }

    /// Labels shown by the workflow picker.
    #[must_use]
    pub fn picker_labels(&self) -> Vec<String> {
        let Some(picker) = &self.picker else {
            return Vec::new();
        };
        if matches!(picker.purpose, PickerPurpose::Workspace) {
            return picker.items().to_vec();
        }
        picker
            .items()
            .iter()
            .map(
                |name| match self.flows.iter().find(|flow| flow.name == *name) {
                    Some(flow) if !flow.description.is_empty() => {
                        format!("{} - {}", flow.name, flow.description)
                    }
                    _ => name.clone(),
                },
            )
            .collect()
    }

    pub fn picker_selected(&self) -> usize {
        self.picker.as_ref().map_or(0, Picker::selected)
    }

    pub fn picker_title(&self) -> &'static str {
        if self
            .picker
            .as_ref()
            .is_some_and(|picker| matches!(picker.purpose, PickerPurpose::Workspace))
        {
            "Open workspace"
        } else {
            "Workflows"
        }
    }

    pub fn picker_up(&mut self) {
        if let Some(picker) = self.picker.as_mut() {
            picker.up();
        }
    }

    pub fn picker_down(&mut self) {
        if let Some(picker) = self.picker.as_mut() {
            picker.down();
        }
    }

    /// Confirms the highlighted workflow, opening its form when needed.
    pub fn confirm_picker(&mut self) -> io::Result<()> {
        let Some(picker) = self.picker.take() else {
            return Ok(());
        };
        let Some(name) = picker.choose().map(str::to_owned) else {
            return Ok(());
        };
        if matches!(picker.purpose, PickerPurpose::Workspace) {
            if let Err(error) = self.open_workspace(&name) {
                self.notice = format!("workspace: {error}");
                self.picker = Some(picker);
            }
            return Ok(());
        }
        let Some(flow) = self.flows.iter().find(|flow| flow.name == name).cloned() else {
            self.notice = format!("workflow `{name}` disappeared");
            return Ok(());
        };
        if flow.placeholders.is_empty() {
            self.run_flow(&flow, &[])?;
        } else {
            self.flow_input = Some(FlowInput::new(flow));
        }
        Ok(())
    }

    /// Cancels the workflow form.
    pub fn flow_cancel(&mut self) {
        self.flow_input = None;
    }

    /// Opens saved tabs alongside the running tabs, using fresh PTY routing ids.
    fn open_workspace(&mut self, name: &str) -> io::Result<()> {
        let store = self
            .store
            .as_ref()
            .ok_or_else(|| io::Error::other("storage is unavailable"))?;
        let record = store
            .workspaces()?
            .into_iter()
            .find(|(saved, _)| saved == name)
            .map(|(_, record)| record)
            .ok_or_else(|| io::Error::other("workspace disappeared"))?;
        let saved = SavedLayout::decode(&record)
            .ok_or_else(|| io::Error::other("workspace layout is unreadable"))?;
        let first_tab = self.next_tab;
        // Reserve ids even if starting a shell fails: queued events still own them.
        self.next_tab += saved.tabs.len();
        let focused_id = first_tab.checked_add(saved.focus);
        let sidebar = saved.sidebar;
        let missing_directories = layout_has_missing_directories(&saved);
        let tabs = spawn_layout(&self.shell, self.dimensions, &self.sender, saved, first_tab)?;
        let focused_id = tabs
            .iter()
            .find(|tab| Some(tab.id) == focused_id)
            .unwrap_or(&tabs[0])
            .id;
        self.next_pane = tabs
            .iter()
            .flat_map(|tab| &tab.panes)
            .map(|pane| pane.id + 1)
            .max()
            .unwrap_or(self.next_pane)
            .max(self.next_pane);
        self.tabs.extend(tabs);
        self.tabs.sort_by_key(|tab| !tab.pinned);
        self.active_tab = self
            .tabs
            .iter()
            .position(|tab| tab.id == focused_id)
            .expect("opened tab remains after sorting");
        self.sidebar = if sidebar && !self.sessions.is_empty() {
            Some(Sidebar::new(self.sessions.clone()))
        } else {
            None
        };
        self.search = None;
        self.pending.clear();
        let area = self.area();
        for tab in &mut self.tabs {
            resize_tab(tab, area);
        }
        self.save_layout();
        self.notice = if missing_directories {
            format!("workspace `{name}` opened; unavailable directories use the current directory")
        } else {
            format!("workspace `{name}` opened in new tabs")
        };
        Ok(())
    }

    /// Drops one character from the active placeholder.
    pub fn flow_backspace(&mut self) {
        if let Some(input) = self.flow_input.as_mut() {
            input.backspace();
        }
    }

    /// Appends text to the active placeholder.
    pub fn flow_push(&mut self, text: &str) {
        if let Some(input) = self.flow_input.as_mut() {
            input.push(text);
        }
    }

    /// Moves to the next placeholder without submitting.
    pub fn flow_advance(&mut self) {
        if let Some(input) = self.flow_input.as_mut() {
            input.next();
        }
    }

    /// Title and prompt lines of the workflow form.
    #[must_use]
    pub fn flow_lines(&self) -> Vec<String> {
        let Some(input) = &self.flow_input else {
            return Vec::new();
        };
        let mut lines = vec![match input.purpose {
            InputPurpose::RenameTab { .. } => " Rename tab (empty restores shell title)".to_owned(),
            InputPurpose::SaveWorkspace => {
                " Save workspace (existing name replaces its layout)".to_owned()
            }
            InputPurpose::Workflow => format!(" workflow: {}", input.name()),
        }];
        for (index, name) in input.placeholders().iter().enumerate() {
            let mark = if index == input.field() { ">" } else { " " };
            let value = input.values().get(index).map_or("", String::as_str);
            lines.push(format!("{mark} {name}: {value}"));
        }
        lines.push(if !matches!(input.purpose, InputPurpose::Workflow) {
            " Enter save | Esc cancel".to_owned()
        } else {
            " Tab next | Enter run | Esc cancel".to_owned()
        });
        lines
    }

    /// Expands the form and submits it, reporting validation errors in place.
    pub fn submit_flow(&mut self) -> io::Result<()> {
        let Some(input) = self.flow_input.take() else {
            return Ok(());
        };
        if matches!(input.purpose, InputPurpose::SaveWorkspace) {
            let name = input.values[0].trim();
            let result = if name.is_empty()
                || name.chars().count() > 64
                || input.values[0].chars().any(char::is_control)
            {
                Err("use a name of 1 to 64 characters without control characters".to_owned())
            } else {
                self.store
                    .as_ref()
                    .ok_or_else(|| "storage is unavailable".to_owned())
                    .and_then(|store| {
                        store
                            .save_workspace(name, &self.capture_layout().encode())
                            .map_err(|error| error.to_string())
                    })
            };
            match result {
                Ok(()) => self.notice = format!("workspace `{name}` saved"),
                Err(error) => {
                    self.notice = format!("workspace: {error}");
                    self.flow_input = Some(input);
                }
            }
            return Ok(());
        }
        if let InputPurpose::RenameTab { tab_id } = input.purpose {
            let title = clean_tab_title(&input.values[0]);
            if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
                tab.custom_title = (!title.is_empty()).then_some(title);
                tab.title = tab.custom_title.clone().unwrap_or_else(|| {
                    tab.pane(tab.focus)
                        .map(|pane| pane.terminal.grid.title.clone())
                        .filter(|title| !title.is_empty())
                        .unwrap_or_else(|| shell_title(&self.shell))
                });
                self.save_layout();
            }
            return Ok(());
        }
        match input.expand() {
            Ok(command) => {
                let mut bytes = command.into_bytes();
                bytes.push(b'\r');
                self.write(&bytes)?;
            }
            Err(reason) => {
                self.notice = format!("workflow: {reason}");
                self.flow_input = Some(input);
            }
        }
        Ok(())
    }

    /// Runs a workflow without placeholders directly.
    fn run_flow(&mut self, flow: &Flow, values: &[(&str, &str)]) -> io::Result<()> {
        let workflow = weft_config::Workflow {
            name: flow.name.clone(),
            description: flow.description.clone(),
            command: flow.command.clone(),
        };
        match workflow.expand(values) {
            Ok(command) => {
                let mut bytes = command.into_bytes();
                bytes.push(b'\r');
                self.write(&bytes)?;
            }
            Err(error) => self.notice = format!("workflow: {error}"),
        }
        Ok(())
    }

    /// Records the sessions the sidebar may show, newest first.
    pub fn set_sessions(&mut self, sessions: Vec<SessionItem>) {
        self.sessions = sessions;
    }

    /// Columns taken by the sidebar, zero when there is room for none.
    pub fn sidebar_width(&self) -> usize {
        if self.sidebar.is_none() || self.dimensions.0 < SIDEBAR_WIDTH + 20 {
            0
        } else {
            SIDEBAR_WIDTH + 1
        }
    }

    pub fn sidebar_labels(&self) -> Vec<String> {
        let Some(sidebar) = &self.sidebar else {
            return Vec::new();
        };
        sidebar
            .items()
            .iter()
            .map(|item| {
                let code = item
                    .exit_code
                    .map_or(String::new(), |code| format!(" [{code}]"));
                format!("{} {}{code}", item.when, item.command)
            })
            .collect()
    }

    pub fn sidebar_up(&mut self) {
        if let Some(sidebar) = self.sidebar.as_mut() {
            sidebar.up();
        }
    }

    pub fn sidebar_down(&mut self) {
        if let Some(sidebar) = self.sidebar.as_mut() {
            sidebar.down();
        }
    }

    pub fn sidebar_chosen(&self) -> Option<SessionItem> {
        self.sidebar.as_ref()?.choose().cloned()
    }

    /// Renders block state, tab list and pane position into one status line.
    pub fn status_line(&self) -> String {
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        let focused = self.focused();
        let cwd = focused
            .and_then(|pane| pane.terminal.blocks.current())
            .map(|block| block.cwd.as_str())
            .filter(|cwd| !cwd.is_empty())
            .unwrap_or("~");
        let state = match focused.and_then(|pane| pane.terminal.blocks.current()) {
            Some(block) => match (block.state, block.exit_code) {
                (BlockState::Running, _) => "running".to_owned(),
                (BlockState::Done, Some(code)) => format!("exit {code}"),
                _ => "ready".to_owned(),
            },
            None => "ready".to_owned(),
        };
        let tab = self.tab();
        let labels: Vec<String> = self
            .tab_labels()
            .iter()
            .enumerate()
            .map(|(index, name)| {
                if index == self.active_tab {
                    format!("[{name}*]")
                } else {
                    format!("[{name}]")
                }
            })
            .collect();
        let blocks = focused.map_or(0, |pane| pane.terminal.blocks.len());
        let scroll = focused.map_or(0, |pane| pane.scroll);
        // While the viewport is in history the status says where, so the user
        // can tell live output from an old screen.
        let place = if scroll == 0 {
            String::new()
        } else {
            format!(" | history {scroll}/{} (End)", self.scroll_limit())
        };
        format!(
            " {} | pane {}/{} | {cwd} | {state} | blocks {blocks}{place} | F1",
            labels.join(" "),
            tab.focus_position() + 1,
            tab.tree.leaves().len(),
        )
    }

    /// Opens the in-screen search on the focused pane.
    pub fn open_search(&mut self) {
        let Some(pane) = self.focused() else {
            return;
        };
        if pane.terminal.grid.history_len() == 0 {
            self.notice = "nothing to search: the screen has not scrolled yet".to_owned();
            return;
        }
        self.search = Some(Search::new());
    }

    /// The keys the search overlay owns, taken before anything reaches the
    /// shell so the query never runs as a command.
    ///
    /// Returns true when the keys belonged to the search.
    fn search_keys(&mut self, bytes: &[u8]) -> bool {
        let Some(search) = self.search.as_mut() else {
            return false;
        };
        match bytes {
            b"\x1b" | b"\x03" => self.search = None,
            // Enter steps when there is something to step; with no match at
            // all the overlay has nothing to say, so the key keeps going.
            b"\r" if search.hits().is_empty() => return false,
            b"\r" => search.next(),
            b"\x1b[A" => search.previous(),
            b"\x1b[B" => search.next(),
            b"\x7f" => {
                search.backspace();
            }
            _ => {
                let Ok(text) = std::str::from_utf8(bytes) else {
                    return true;
                };
                if text.is_empty() || text.chars().any(char::is_control) {
                    return true;
                }
                search.push(text);
            }
        }
        self.refresh_search();
        true
    }

    /// Rescans the focused pane and brings the current match on screen.
    pub fn refresh_search(&mut self) {
        let Some(query) = self.search.as_ref().map(|search| search.query().to_owned()) else {
            return;
        };
        let (rows, history) = self
            .focused()
            .map(|pane| (pane.terminal.grid.rows(), pane.terminal.grid.history_len()))
            .unwrap_or_default();
        let mut hits = Vec::new();
        if !query.is_empty()
            && let Some(pane) = self.focused()
        {
            for row in 0..rows {
                let line = pane.terminal.grid.view_line(row, 0);
                let mut at = 0;
                while let Some(found) = line[at..].find(query.as_str()) {
                    let start = at + found;
                    hits.push(crate::search::Hit {
                        row,
                        column: line[..start].chars().count(),
                    });
                    at = start + 1;
                }
            }
        }
        let height = self.dimensions.1;
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.set_hits(query, hits);
        let Some(index) = search.current() else {
            return;
        };
        // The match is a row of the live viewport; move it to the middle of the
        // pane so the lines around it stay visible.
        let row = search.hits()[index].row;
        let above = rows.saturating_sub(row).min(history);
        if above > 0
            && let Some(pane) = self.focused_mut()
        {
            pane.scroll = above.saturating_sub(height / 2).max(1).min(above);
        }
    }

    /// Oldest line the focused viewport can reach.
    pub fn scroll_limit(&self) -> usize {
        self.focused()
            .map_or(0, |pane| pane.terminal.grid.history_len())
    }

    /// Applies one palette command.
    #[expect(clippy::too_many_lines)]
    pub fn apply(&mut self, command: Command) -> io::Result<()> {
        match command {
            Command::NewTab => {
                match spawn_pane(
                    self.next_pane,
                    self.next_tab,
                    &self.shell,
                    self.dimensions.0,
                    self.dimensions.1,
                    &self.sender,
                ) {
                    Ok(pane) => {
                        let pane_id = pane.id;
                        self.tabs.push(Tab {
                            id: self.next_tab,
                            title: shell_title(&self.shell),
                            custom_title: None,
                            pinned: false,
                            panes: vec![pane],
                            focus: pane_id,
                            tree: SplitTree::new(pane_id),
                            zoomed: false,
                        });
                        self.active_tab = self.tabs.len() - 1;
                        self.next_tab += 1;
                        self.next_pane += 1;
                        self.save_layout();
                    }
                    Err(error) => self.notice = format!("could not open tab: {error}"),
                }
            }
            Command::SaveWorkspace => {
                let mut input = FlowInput::new(Flow {
                    name: "Save workspace".to_owned(),
                    description: String::new(),
                    command: String::new(),
                    placeholders: vec!["Name".to_owned()],
                });
                input.purpose = InputPurpose::SaveWorkspace;
                self.flow_input = Some(input);
            }
            Command::OpenWorkspace => match self.store.as_ref().map(|store| store.workspaces()) {
                Some(Ok(items)) if !items.is_empty() => {
                    let mut picker = Picker::new(items.into_iter().map(|(name, _)| name).collect());
                    picker.purpose = PickerPurpose::Workspace;
                    self.picker = Some(picker);
                }
                Some(Ok(_)) => self.notice = "no saved workspaces".to_owned(),
                Some(Err(error)) => self.notice = format!("workspace: {error}"),
                None => self.notice = "workspace: storage is unavailable".to_owned(),
            },
            Command::RenameTab => {
                let mut input = FlowInput::new(Flow {
                    name: "Rename tab".to_owned(),
                    description: String::new(),
                    command: String::new(),
                    placeholders: vec!["Name".to_owned()],
                });
                input.values[0] = clean_tab_title(&self.tab().title);
                input.purpose = InputPurpose::RenameTab {
                    tab_id: self.tab().id,
                };
                self.flow_input = Some(input);
            }
            Command::MoveTabLeft | Command::MoveTabRight => {
                let from = self.active_tab;
                let to = if command == Command::MoveTabLeft {
                    from.checked_sub(1)
                } else {
                    from.checked_add(1).filter(|to| *to < self.tabs.len())
                };
                if let Some(to) = to
                    && self.tabs[from].pinned == self.tabs[to].pinned
                {
                    self.tabs.swap(from, to);
                    self.active_tab = to;
                    self.save_layout();
                }
            }
            Command::TogglePinTab => {
                let id = self.tab().id;
                self.tab_mut().pinned = !self.tab().pinned;
                self.tabs.sort_by_key(|tab| !tab.pinned);
                self.active_tab = self
                    .tabs
                    .iter()
                    .position(|tab| tab.id == id)
                    .expect("the focused tab survives reordering");
                self.save_layout();
            }
            Command::NextTab => {
                if !self.tabs.is_empty() {
                    self.active_tab = (self.active_tab + 1) % self.tabs.len();
                }
                self.save_layout();
            }
            Command::CloseTab => {
                let id = self.tabs[self.active_tab].id;
                if remove_tab(&mut self.tabs, id, &mut self.active_tab) {
                    self.quit = true;
                    return Ok(());
                }
                self.save_layout();
            }
            Command::SplitDown | Command::SplitRight => {
                let orientation = if matches!(command, Command::SplitDown) {
                    Orientation::Stacked
                } else {
                    Orientation::SideBySide
                };
                self.split(orientation)?;
            }
            Command::NextPane => {
                let tab = self.tab_mut();
                let leaves = tab.tree.leaves();
                if leaves.len() > 1
                    && let Some(position) = leaves.iter().position(|id| *id == tab.focus)
                {
                    tab.focus = leaves[(position + 1) % leaves.len()];
                }
            }
            Command::ClosePane => {
                let tab_id = self.tab().id;
                let pane = self.tab().focus;
                if self.tab().panes.len() == 1 {
                    if remove_tab(&mut self.tabs, tab_id, &mut self.active_tab) {
                        self.quit = true;
                    }
                    self.save_layout();
                    return Ok(());
                }
                let area = self.area();
                let tab = self.tab_mut();
                let Some(next) = tab.tree.remove(pane) else {
                    return Ok(());
                };
                tab.panes.retain(|found| found.id != pane);
                tab.focus = next;
                resize_tab(tab, area);
                self.save_layout();
            }
            Command::GrowPane | Command::ShrinkPane => {
                let delta = if matches!(command, Command::GrowPane) {
                    5
                } else {
                    -5
                };
                let area = self.area();
                let tab = self.tab_mut();
                if tab.tree.resize(tab.focus, delta) {
                    resize_tab(tab, area);
                    self.save_layout();
                } else {
                    self.notice = "no split to resize".to_owned();
                }
            }
            Command::CycleTheme => {
                let current = theme::BUILTIN
                    .iter()
                    .position(|theme| theme.name == self.theme.name);
                let next = current.map_or(0, |index| (index + 1) % theme::BUILTIN.len());
                self.theme = theme::BUILTIN[next];
            }
            Command::ClearScreen => {
                if let Some(pane) = self.focused_mut() {
                    let _ = pane.terminal.feed(b"\x1b[2J\x1b[H");
                }
            }
            Command::ResetTerminal => {
                if let Some(pane) = self.focused_mut() {
                    let _ = pane.terminal.feed(b"\x1bc");
                }
            }
            Command::ToggleSessions => {
                if self.sidebar.is_some() {
                    self.sidebar = None;
                } else if self.sessions.is_empty() {
                    self.notice = "no sessions recorded yet".to_owned();
                } else {
                    self.sidebar = Some(Sidebar::new(self.sessions.clone()));
                }
                self.save_layout();
                let area = self.area();
                for tab in &mut self.tabs {
                    resize_tab(tab, area);
                }
            }
            Command::ToggleZoom => {
                self.tab_mut().zoomed = !self.tab().zoomed;
                let area = self.area();
                resize_tab(self.tab_mut(), area);
                self.save_layout();
            }
            Command::Agent => self.toggle_agent(),
            Command::Workflows => {
                if self.flows.is_empty() {
                    self.notice = "no workflows configured".to_owned();
                } else {
                    let items = self.flows.iter().map(|flow| flow.name.clone()).collect();
                    self.picker = Some(Picker::new(items));
                }
            }
            Command::Find => self.open_search(),
            Command::Quit => self.quit = true,
        }
        Ok(())
    }

    /// Splits the focused pane, creating its shell only once the layout fits.
    pub fn split(&mut self, orientation: Orientation) -> io::Result<()> {
        // Splitting while zoomed would hide the new pane behind the zoom, so
        // the split first returns to the tiled layout.
        self.tab_mut().zoomed = false;
        let area = self.area();
        let tab = self.tab();
        if !split_fits(&tab.tree, tab.focus, self.next_pane, orientation, area) {
            self.notice = format!(
                "not enough room for another pane to the {}",
                orientation.label()
            );
            return Ok(());
        }
        let tab_id = tab.id;
        let (cols, rows) = tab.pane(tab.focus).map_or(self.dimensions, |pane| {
            (pane.terminal.grid.cols(), pane.terminal.grid.rows())
        });
        let pane = match spawn_pane(
            self.next_pane,
            tab_id,
            &self.shell,
            cols,
            rows,
            &self.sender,
        ) {
            Ok(pane) => pane,
            Err(error) => {
                self.notice = format!("could not split pane: {error}");
                return Ok(());
            }
        };
        let id = pane.id;
        let tab = self.tab_mut();
        if !tab.tree.split(tab.focus, id, orientation) {
            self.notice = "could not place the new pane".to_owned();
            return Ok(());
        }
        tab.focus = id;
        tab.panes.push(pane);
        self.next_pane += 1;
        let area = self.area();
        resize_tab(self.tab_mut(), area);
        self.save_layout();
        Ok(())
    }

    /// Window title of the active tab.
    pub fn title(&self) -> String {
        let tab = self.tab();
        if tab.title.is_empty() {
            "weft".to_owned()
        } else {
            format!("{} - weft", tab.title)
        }
    }
}

/// Whether a new pane of the given orientation fits in the focused area.
pub fn split_fits(
    tree: &SplitTree,
    focus: usize,
    id: usize,
    orientation: Orientation,
    area: Rect,
) -> bool {
    let mut preview = tree.clone();
    if !preview.split(focus, id, orientation) {
        return false;
    }
    preview.layout(area).panes.iter().any(|(pane, rect)| {
        *pane == id
            && match orientation {
                Orientation::Stacked => rect.height >= 3,
                Orientation::SideBySide => rect.width >= 20,
            }
    })
}

/// Name of the running session, shared with the shell integration.
fn session_stamp() -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    format!("{}-{stamp}", std::process::id())
}

/// Spawns the shells of a saved layout, one per pane of its split trees.
///
/// Panes whose shell will not start are dropped from the tree instead of the
/// whole layout failing: a terminal that opens is worth more than a perfect
/// one. Returns a single tab when nothing at all could be restored.
fn layout_has_missing_directories(layout: &SavedLayout) -> bool {
    layout.tabs.iter().any(|tab| {
        if tab.pane_cwds.is_empty() {
            tab.cwd
                .as_ref()
                .is_some_and(|directory| !Path::new(directory).is_dir())
        } else {
            tab.pane_cwds
                .values()
                .any(|directory| !Path::new(directory).is_dir())
        }
    })
}

fn spawn_layout(
    shell: &str,
    dimensions: (usize, usize),
    sender: &Sender<Message>,
    saved: SavedLayout,
    first_tab: usize,
) -> io::Result<Vec<Tab>> {
    let mut tabs = Vec::new();
    for (index, entry) in saved.tabs.iter().enumerate() {
        let tab_id = first_tab + index;
        let tree = entry.layout.as_deref().and_then(SplitTree::decode);
        let leaves = tree.as_ref().map(SplitTree::leaves).unwrap_or_default();
        let ids = if leaves.is_empty() { vec![0] } else { leaves };
        let mut panes = Vec::new();
        for id in ids {
            let directory = entry
                .pane_cwds
                .get(&id)
                .or(entry.cwd.as_ref())
                .map(Path::new)
                .filter(|directory| directory.is_dir());
            let Ok(pane) = spawn_pane_in(
                id,
                tab_id,
                shell,
                dimensions.0,
                dimensions.1,
                sender,
                directory,
            ) else {
                continue;
            };
            panes.push(pane);
        }
        let Some(first) = panes.first() else {
            continue;
        };
        let focus = entry
            .focused_pane
            .filter(|id| panes.iter().any(|pane| pane.id == *id))
            .unwrap_or(first.id);
        let tree = match tree {
            Some(tree) => {
                let mut kept = tree.clone();
                for id in tree.leaves() {
                    if !panes.iter().any(|pane| pane.id == id) {
                        kept.remove(id);
                    }
                }
                if !kept.contains(focus) {
                    kept = SplitTree::new(focus);
                }
                kept
            }
            None => SplitTree::new(focus),
        };
        let custom_title = entry
            .custom_title
            .as_deref()
            .map(clean_tab_title)
            .filter(|title| !title.is_empty());
        tabs.push(Tab {
            id: tab_id,
            title: custom_title.clone().unwrap_or_else(|| shell_title(shell)),
            custom_title,
            pinned: entry.pinned,
            panes,
            focus,
            tree,
            zoomed: entry.zoomed,
        });
    }
    if tabs.is_empty() {
        return Err(io::Error::other(
            "no shell could be started for the saved layout",
        ));
    }
    Ok(tabs)
}

fn spawn_pane(
    pane: usize,
    tab: usize,
    shell: &str,
    cols: usize,
    rows: usize,
    sender: &Sender<Message>,
) -> io::Result<Pane> {
    spawn_pane_in(pane, tab, shell, cols, rows, sender, None)
}

fn spawn_pane_in(
    pane: usize,
    tab: usize,
    shell: &str,
    cols: usize,
    rows: usize,
    sender: &Sender<Message>,
    directory: Option<&Path>,
) -> io::Result<Pane> {
    let stamp = [("WEFT_SESSION", session_stamp())];
    let session = Session::spawn_stamped_in(shell, &[], cols, rows, &stamp, directory)?;
    let mut master = session.try_clone_master()?;
    let output_sender = sender.clone();
    thread::spawn(move || {
        let mut buffer = [0u8; READ_BUFFER];
        loop {
            match master.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    let message = Message::Output {
                        tab,
                        pane,
                        bytes: buffer[..count].to_vec(),
                    };
                    if output_sender.send(message).is_err() {
                        return;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = output_sender.send(Message::Closed { tab, pane });
    });
    Ok(Pane {
        id: pane,
        session,
        terminal: Terminal::new(cols, rows),
        directory: directory
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .map(|path| path.to_string_lossy().into_owned()),
        scroll: 0,
    })
}

/// Pane rectangles for a tab: the focused pane alone when zoomed.
fn tab_layout(tab: &Tab, area: Rect) -> Layout {
    if tab.zoomed {
        return Layout {
            panes: vec![(tab.focus, area)],
            separators: Vec::new(),
        };
    }
    tab.tree.layout(area)
}

fn resize_tab(tab: &mut Tab, area: Rect) {
    let layout = tab_layout(tab, area);
    if layout.panes.len() != tab.panes.len() {
        return;
    }
    for (id, rect) in layout.panes {
        if let Some(pane) = tab.pane_mut(id) {
            pane.terminal.resize(rect.width, rect.height);
            let _ = pane.session.resize(rect.width, rect.height);
        }
    }
}

/// Removes a whole tab. Returns true when none are left.
fn remove_tab(tabs: &mut Vec<Tab>, id: usize, active: &mut usize) -> bool {
    let Some(position) = tabs.iter().position(|tab| tab.id == id) else {
        return tabs.is_empty();
    };
    tabs.remove(position);
    if tabs.is_empty() {
        return true;
    }
    if *active > position {
        *active -= 1;
    }
    *active = (*active).min(tabs.len() - 1);
    false
}

/// Removes one pane, and its tab when it was the last one. Returns true when
/// no tabs remain.
fn remove_pane(
    tabs: &mut Vec<Tab>,
    tab_id: usize,
    pane_id: usize,
    active: &mut usize,
    area: Rect,
) -> bool {
    let Some(position) = tabs.iter().position(|tab| tab.id == tab_id) else {
        return tabs.is_empty();
    };
    let tab = &mut tabs[position];
    let Some(pane) = tab.panes.iter().position(|pane| pane.id == pane_id) else {
        return false;
    };
    if tab.panes.len() == 1 {
        tab.panes.remove(pane);
        tabs.remove(position);
        if tabs.is_empty() {
            return true;
        }
        if *active > position {
            *active -= 1;
        }
        *active = (*active).min(tabs.len() - 1);
        return false;
    }
    let was_focused = tab.focus == pane_id;
    let next = tab.tree.remove(pane_id);
    tab.panes.remove(pane);
    if was_focused {
        tab.focus = next
            .or_else(|| tab.tree.leaves().first().copied())
            .unwrap_or(0);
    } else if !tab.tree.contains(tab.focus) {
        tab.focus = tab.tree.leaves().first().copied().unwrap_or(0);
    }
    resize_tab(tab, area);
    false
}

/// The directory the shell reported with OSC 7, if it reported one.
fn shell_directory(terminal: &Terminal) -> Option<String> {
    let cwd = terminal.blocks.current().map(|block| &block.cwd);
    cwd.filter(|cwd| !cwd.is_empty()).cloned()
}

fn clean_tab_title(title: &str) -> String {
    title
        .chars()
        .filter(|ch| !ch.is_control())
        .take(64)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn shell_title(shell: &str) -> String {
    Path::new(shell)
        .file_name()
        .and_then(|name| name.to_str())
        .map_or_else(|| shell.to_owned(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_starts_on_the_first_entry_and_clamps() {
        let mut palette = Palette::new();
        assert_eq!(palette.selected(), 0);
        assert_eq!(palette.choose(), Command::NewTab);
        palette.up();
        assert_eq!(palette.selected(), 0);
        for _ in 0..PALETTE.len() * 2 {
            palette.down();
        }
        assert_eq!(palette.selected(), PALETTE.len() - 1);
        assert_eq!(palette.choose(), Command::Quit);
    }

    #[test]
    fn palette_decodes_moves_and_choose_from_one_chunk() {
        let mut palette = Palette::new();
        assert_eq!(palette.feed(b"\x1b[B"), Some(PaletteEvent::Moved));
        assert_eq!(palette.selected(), 1);
        assert_eq!(
            palette.feed(b"\r"),
            Some(PaletteEvent::Choose(Command::NextTab))
        );
        assert_eq!(palette.feed(b"\x03"), Some(PaletteEvent::Close));
    }

    #[test]
    fn f1_opens_the_palette_in_both_encodings() {
        assert!(is_palette_key(b"\x1bOP"));
        assert!(is_palette_key(b"\x1b[11~"));
        assert!(!is_palette_key(b"\x1b[A"));
    }

    #[test]
    fn a_split_is_rejected_when_the_pane_would_be_too_small() {
        let tree = SplitTree::new(0);
        let narrow = Rect {
            x: 0,
            y: 0,
            width: 30,
            height: 10,
        };
        assert!(!split_fits(&tree, 0, 1, Orientation::SideBySide, narrow));
        assert!(split_fits(&tree, 0, 1, Orientation::Stacked, narrow));
        let short = Rect {
            x: 0,
            y: 0,
            width: 80,
            height: 4,
        };
        assert!(!split_fits(&tree, 0, 1, Orientation::Stacked, short));
        assert!(split_fits(&tree, 0, 1, Orientation::SideBySide, short));
    }

    #[test]
    fn a_zoomed_tab_gives_the_focused_pane_every_cell() {
        let area = Rect {
            x: 0,
            y: 0,
            width: 80,
            height: 24,
        };
        let tree = SplitTree::new(3);
        let tab = Tab {
            id: 0,
            title: "zsh".to_owned(),
            custom_title: None,
            pinned: false,
            panes: Vec::new(),
            focus: 3,
            tree,
            zoomed: true,
        };
        let layout = tab_layout(&tab, area);
        assert_eq!(layout.panes, [(3, area)]);
        assert!(layout.separators.is_empty());
    }

    /// Feeds the pane output the way the PTY reader does.
    /// A store under the temporary directory, removed every time so two runs
    /// never see each other's layouts.
    fn store(name: &str) -> (weft_store::Store, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("weft-layout-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        (weft_store::Store::open(&root).expect("store"), root)
    }

    #[test]
    fn the_saved_layout_opens_the_same_tabs_on_the_next_run() {
        let theme = crate::theme::resolve("weft-dark");
        let (saved, root) = store("roundtrip");
        let mut tree = SplitTree::new(1);
        tree.split(1, 2, Orientation::SideBySide);
        let layout = SavedLayout {
            tabs: vec![
                LayoutPane {
                    pane_cwds: Default::default(),
                    focused_pane: None,
                    custom_title: None,
                    pinned: false,
                    cwd: Some(std::env::temp_dir().to_string_lossy().into_owned()),
                    layout: Some(tree.encode()),
                    zoomed: false,
                },
                LayoutPane {
                    pane_cwds: Default::default(),
                    focused_pane: None,
                    custom_title: None,
                    pinned: false,
                    cwd: None,
                    layout: None,
                    zoomed: true,
                },
            ],
            focus: 1,
            sidebar: false,
        };
        saved.save_layout(&layout.encode()).expect("save");
        drop(saved);

        let reopened = weft_store::Store::open(&root).expect("reopen");
        let read = reopened
            .layout()
            .expect("read")
            .and_then(|record| SavedLayout::decode(&record));
        let (mut app, _receiver) =
            App::new_with_layout(&crate::platform::default_shell(), (80, 24), theme, read)
                .expect("shell");
        app.set_store(Some(reopened));
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.saved_focus(), Some(1));
        app.focus_saved_tab(1);
        assert_eq!(app.active_tab, 1);
        assert_eq!(app.tabs[0].tree.leaves(), [1, 2]);
        assert!(app.tabs[0].tree.contains(app.tabs[0].focus));
        assert!(app.tabs[1].zoomed);
        // The split survived, so the next save keeps the same shape.
        let recaptured = app.capture_layout();
        assert_eq!(recaptured.tabs.len(), 2);
        assert_eq!(recaptured.focus, 1);
        assert!(recaptured.tabs[0].layout.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pinning_moves_the_tab_without_changing_focus_and_survives_restart() {
        let (mut app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            None,
        )
        .expect("shell");
        app.apply(Command::NewTab).expect("new tab");
        let focused = app.tab().id;
        app.apply(Command::TogglePinTab).expect("pin");
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tab().id, focused);
        assert!(app.tab_labels()[0].contains("[pin]"));
        let saved = app.capture_layout();
        let decoded = SavedLayout::decode(&saved.encode()).expect("decode");
        let (mut restored, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            Some(decoded),
        )
        .expect("restore");
        assert!(restored.tabs[0].pinned);
        restored.apply(Command::TogglePinTab).expect("unpin");
        assert!(!restored.tab().pinned);
        assert!(!restored.capture_layout().tabs[0].pinned);
    }

    #[test]
    fn layouts_from_before_pinning_still_open() {
        let layout = SavedLayout::decode(
            r#"{"tabs":[{"cwd":null,"layout":null,"zoomed":false}],"focus":0,"sidebar":false}"#,
        )
        .expect("legacy layout");
        assert!(!layout.tabs[0].pinned);
        assert_eq!(layout.tabs[0].custom_title, None);
        assert_eq!(layout.tabs[0].focused_pane, None);
        assert!(layout.tabs[0].pane_cwds.is_empty());
    }

    fn rename_tab(app: &mut App, title: &str) {
        app.apply(Command::RenameTab).expect("rename");
        let length = app.flow_input.as_ref().expect("form").values()[0]
            .chars()
            .count();
        for _ in 0..length {
            app.flow_backspace();
        }
        app.flow_push(title);
        app.submit_flow().expect("save title");
    }

    #[test]
    fn a_manual_tab_name_survives_shell_titles_and_restart() {
        let shell = crate::platform::default_shell();
        let (mut app, _receiver) =
            App::new_with_layout(&shell, (80, 24), crate::theme::resolve("weft-dark"), None)
                .expect("shell");
        rename_tab(&mut app, "Backend 日本語");
        feed_output(&mut app, "\x1b]0;new shell title\x07");
        app.sync_titles();
        assert_eq!(app.tab().title, "Backend 日本語");
        let layout = SavedLayout::decode(&app.capture_layout().encode()).expect("decode");
        let (restored, _receiver) = App::new_with_layout(
            &shell,
            (80, 24),
            crate::theme::resolve("weft-dark"),
            Some(layout),
        )
        .expect("restore");
        assert_eq!(restored.tab().title, "Backend 日本語");
        assert_eq!(
            restored.tab().custom_title.as_deref(),
            Some("Backend 日本語")
        );
        rename_tab(&mut app, "");
        assert_eq!(app.tab().custom_title, None);
        assert_eq!(app.tab().title, "new shell title");
        feed_output(&mut app, "\x1b]0;next title\x07");
        app.sync_titles();
        assert_eq!(app.tab().title, "next title");
    }

    #[test]
    fn renaming_can_be_cancelled_and_bounds_unicode_input() {
        let (mut app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            None,
        )
        .expect("shell");
        let original = app.tab().title.clone();
        app.apply(Command::RenameTab).expect("rename");
        app.flow_push(" changed");
        app.handle_input(b"\x1b").expect("cancel");
        assert_eq!(app.tab().title, original);
        assert!(app.flow_input.is_none());
        rename_tab(&mut app, &format!("\n{}\x1b", "界".repeat(100)));
        assert_eq!(app.tab().title, "界".repeat(64));
        assert_eq!(app.tab().title.chars().count(), 64);
    }

    #[test]
    fn moving_tabs_preserves_focus_and_pinned_group_boundaries() {
        let (mut app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            None,
        )
        .expect("shell");
        app.apply(Command::TogglePinTab).expect("pin first");
        app.apply(Command::NewTab).expect("second");
        app.apply(Command::NewTab).expect("third");
        let third = app.tab().id;
        app.apply(Command::MoveTabLeft).expect("move left");
        assert_eq!(app.active_tab, 1);
        assert_eq!(app.tab().id, third);
        app.apply(Command::MoveTabLeft).expect("pinned boundary");
        assert_eq!(app.active_tab, 1);
        app.apply(Command::MoveTabRight).expect("move right");
        assert_eq!(app.active_tab, 2);
        assert_eq!(app.tab().id, third);
        app.apply(Command::MoveTabRight).expect("right boundary");
        assert_eq!(app.active_tab, 2);
        let saved = app.capture_layout();
        assert_eq!(saved.focus, 2);
        assert!(saved.tabs[0].pinned);
        assert!(saved.tabs[1..].iter().all(|tab| !tab.pinned));
    }

    #[test]
    fn a_named_workspace_reopens_its_tabs_without_reusing_running_session_ids() {
        let (store, root) = store("workspace-roundtrip");
        let shell = crate::platform::default_shell();
        let (mut app, _receiver) =
            App::new_with_layout(&shell, (80, 24), crate::theme::resolve("weft-dark"), None)
                .expect("shell");
        app.set_store(Some(store));
        rename_tab(&mut app, "API");
        app.apply(Command::TogglePinTab).expect("pin");
        app.apply(Command::NewTab).expect("new");
        rename_tab(&mut app, "Tests");
        app.apply(Command::SplitRight).expect("split");
        app.apply(Command::SaveWorkspace).expect("save form");
        app.flow_push("Backend");
        app.submit_flow().expect("save");
        assert!(app.notice.contains("saved"));
        drop(app);
        let (mut app, _receiver) =
            App::new_with_layout(&shell, (80, 24), crate::theme::resolve("weft-dark"), None)
                .expect("shell");
        app.set_store(Some(weft_store::Store::open(&root).expect("reopen store")));
        let original_id = app.tab().id;
        app.apply(Command::OpenWorkspace).expect("open picker");
        assert_eq!(app.picker_title(), "Open workspace");
        assert_eq!(app.picker_labels(), ["Backend"]);
        app.confirm_picker().expect("open");
        assert_eq!(app.tabs.len(), 3);
        assert_eq!(app.tab().title, "Tests");
        assert_eq!(app.tab().tree.leaves().len(), 2);
        assert!(app.tabs[0].pinned);
        assert_eq!(app.tabs[0].title, "API");
        assert_ne!(app.tab().id, original_id);
        assert!(app.tabs.iter().any(|tab| tab.id == original_id));
        let focused = app.tab().id;
        app.open_workspace("Backend").expect("open again");
        assert_eq!(app.tabs.len(), 5);
        assert_ne!(app.tab().id, focused);
        assert_eq!(
            app.tabs
                .iter()
                .map(|tab| tab.id)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            5
        );
        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn invalid_workspace_names_and_storage_errors_keep_the_form_open() {
        let (mut app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            None,
        )
        .expect("shell");
        app.apply(Command::SaveWorkspace).expect("save form");
        app.submit_flow().expect("empty name");
        assert!(app.flow_input.is_some());
        assert!(app.notice.contains("1 to 64"));
        app.flow_push("Backend\n");
        app.submit_flow().expect("invalid name");
        assert!(app.flow_input.is_some());
        assert!(app.notice.contains("control"));
        app.flow_backspace();
        app.submit_flow().expect("storage missing");
        assert_eq!(app.flow_input.as_ref().expect("form").values(), ["Backend"]);
        assert!(app.notice.contains("storage is unavailable"));
        app.flow_cancel();
        app.apply(Command::OpenWorkspace)
            .expect("open without store");
        assert!(app.picker.is_none());
    }

    #[test]
    fn each_restored_pane_keeps_its_directory_and_focused_leaf() {
        let directory = std::env::temp_dir().join(format!("weft pane dirs {}", std::process::id()));
        let first = directory.join("API ' 日本語");
        let second = directory.join("Tests");
        std::fs::create_dir_all(&first).expect("first directory");
        std::fs::create_dir_all(&second).expect("second directory");
        let mut tree = SplitTree::new(10);
        tree.split(10, 20, Orientation::SideBySide);
        let layout = SavedLayout {
            tabs: vec![LayoutPane {
                pane_cwds: [
                    (10, first.to_string_lossy().into_owned()),
                    (20, second.to_string_lossy().into_owned()),
                ]
                .into(),
                focused_pane: Some(20),
                custom_title: None,
                pinned: false,
                cwd: None,
                layout: Some(tree.encode()),
                zoomed: false,
            }],
            focus: 0,
            sidebar: false,
        };
        let encoded = layout.encode();
        let (app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            SavedLayout::decode(&encoded),
        )
        .expect("restore");
        assert_eq!(app.tab().focus, 20);
        assert_eq!(app.tab().panes[0].directory.as_deref(), first.to_str());
        assert_eq!(app.tab().panes[1].directory.as_deref(), second.to_str());
        let captured = app.capture_layout();
        assert_eq!(captured.tabs[0].pane_cwds, layout.tabs[0].pane_cwds);
        assert_eq!(captured.tabs[0].focused_pane, Some(20));
        drop(app);
        std::fs::remove_dir_all(directory).expect("cleanup");
    }

    #[test]
    fn an_unavailable_saved_directory_falls_back_with_a_notice() {
        let layout = SavedLayout {
            tabs: vec![LayoutPane {
                pane_cwds: Default::default(),
                focused_pane: Some(999),
                custom_title: None,
                pinned: false,
                cwd: Some(
                    std::env::temp_dir()
                        .join("weft missing directory for restore")
                        .to_string_lossy()
                        .into_owned(),
                ),
                layout: None,
                zoomed: false,
            }],
            focus: 0,
            sidebar: false,
        };
        let (app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            crate::theme::resolve("weft-dark"),
            Some(layout),
        )
        .expect("fallback");
        assert!(app.notice.contains("unavailable"));
        assert!(app.tab().tree.contains(app.tab().focus));
        assert_eq!(
            app.tab().panes[0].directory,
            std::env::current_dir()
                .ok()
                .map(|path| path.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn a_saved_layout_without_panes_falls_back_to_one_tab() {
        let theme = crate::theme::resolve("weft-dark");
        let saved = SavedLayout {
            tabs: vec![LayoutPane {
                pane_cwds: Default::default(),
                focused_pane: None,
                custom_title: None,
                pinned: false,
                cwd: None,
                layout: Some("not a layout".to_owned()),
                zoomed: false,
            }],
            focus: 0,
            sidebar: false,
        };
        let (app, _receiver) = App::new_with_layout(
            &crate::platform::default_shell(),
            (80, 24),
            theme,
            Some(saved),
        )
        .expect("shell");
        // Unreadable data is not allowed to lose the terminal: one tab at least.
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].tree.leaves().len(), 1);
    }

    fn feed_output(app: &mut App, text: &str) {
        let (tab, pane) = (app.active_tab, app.tab().focus);
        app.handle_output(tab, pane, text.as_bytes())
            .expect("output");
    }

    #[test]
    fn the_search_owns_its_keys_and_finds_the_scrolled_lines() {
        let theme = crate::theme::resolve("weft-dark");
        let (mut app, _receiver) =
            App::new(&crate::platform::default_shell(), (40, 6), theme).expect("shell");
        // Without history there is nothing to search.
        app.apply(Command::Find).expect("find");
        assert!(app.search.is_none());
        assert!(app.notice.contains("nothing to search"));

        let lines: String = (0..40).map(|line| format!("line {line}\r\n")).collect();
        feed_output(&mut app, &lines);
        assert!(app.scroll_limit() > 0);

        app.apply(Command::Find).expect("find");
        assert!(app.search.is_some());
        // The query is modal: typing never reaches the shell, and closing it
        // gives the keys back.
        for byte in b"line 7" {
            app.handle_input(&[*byte]).expect("type");
        }
        let search = app.search.as_ref().expect("open");
        assert_eq!(search.query(), "line 7");
        // Type the rest of the line, leaving the closing entry of the list
        // out of the way so the first match is unambiguous.
        for byte in b"-done" {
            app.handle_input(&[*byte]).expect("type");
        }
        feed_output(&mut app, "line 7-done\r\n");
        app.refresh_search();
        let search = app.search.as_ref().expect("open");
        assert!(!search.hits().is_empty());
        // The match is on screen: the pane scrolled into the history for it.
        assert!(app.scrolled() > 0);
        app.handle_input(b"\x1b[B").expect("next");
        app.handle_input(b"\x1b").expect("escape");
        assert!(app.search.is_none());

        // Escape after typing left the query behind, not a command.
        feed_output(&mut app, "ready\r\n");
        assert!(app.search.is_none());
    }

    #[test]
    fn the_workflow_picker_opens_the_parameter_form() {
        let theme = crate::theme::resolve("weft-dark");
        let (mut app, _receiver) =
            App::new(&crate::platform::default_shell(), (80, 24), theme).expect("shell");
        app.set_flows(vec![
            Flow {
                name: "deploy".to_owned(),
                description: "deploy the app".to_owned(),
                command: "cargo deploy {{env}}".to_owned(),
                placeholders: vec!["env".to_owned()],
            },
            Flow {
                name: "status".to_owned(),
                description: String::new(),
                command: "git status".to_owned(),
                placeholders: Vec::new(),
            },
        ]);

        app.apply(Command::Workflows).expect("open picker");
        assert_eq!(app.picker_labels(), ["deploy - deploy the app", "status"]);
        app.picker_down();
        app.picker_up();
        app.confirm_picker().expect("confirm");
        assert_eq!(app.flow_input.as_ref().map(FlowInput::name), Some("deploy"));
        assert!(app.flow_lines()[1].contains("env: "));

        app.flow_push("staging");
        assert!(app.flow_lines()[1].contains("env: staging"));
        app.flow_advance();
        assert!(
            app.flow_lines()
                .iter()
                .any(|line| line.contains("Esc cancel"))
        );

        app.flow_cancel();
        assert!(app.flow_input.is_none());

        app.apply(Command::Workflows).expect("open picker");
        app.picker_down();
        app.confirm_picker().expect("confirm");
        assert!(app.flow_input.is_none());
        assert!(app.picker.is_none());
    }
    #[test]
    fn the_sidebar_lists_sessions_and_narrows_the_area() {
        let theme = crate::theme::resolve("weft-dark");
        let (mut app, _receiver) =
            App::new(&crate::platform::default_shell(), (80, 24), theme).expect("shell");
        let full = app.area().width;
        app.set_sessions(vec![
            SessionItem {
                when: "01-01 10:00".to_owned(),
                command: "cargo test".to_owned(),
                exit_code: Some(0),
            },
            SessionItem {
                when: "01-01 09:00".to_owned(),
                command: "git status".to_owned(),
                exit_code: Some(1),
            },
        ]);

        app.apply(Command::ToggleSessions).expect("toggle");
        assert_eq!(app.sidebar_width(), SIDEBAR_WIDTH + 1);
        assert_eq!(app.area().width, full - SIDEBAR_WIDTH - 1);
        assert_eq!(app.sidebar_labels().len(), 2);
        assert!(app.sidebar_labels()[0].contains("cargo test"));

        app.sidebar_down();
        assert_eq!(
            app.sidebar_chosen().map(|item| item.command),
            Some("git status".to_owned())
        );
        app.sidebar_up();
        assert_eq!(
            app.sidebar_chosen().map(|item| item.command),
            Some("cargo test".to_owned())
        );

        app.apply(Command::ToggleSessions).expect("toggle");
        assert!(app.sidebar.is_none());
        assert_eq!(app.area().width, full);
    }

    #[test]
    fn f2_is_the_assistant_shortcut() {
        assert!(is_agent_key(b"\x1bOQ"));
        assert!(is_agent_key(b"\x1b[12~"));
        assert!(!is_agent_key(b"\x1bOP"));
    }

    #[test]
    fn split_fits_rejects_an_unknown_focus() {
        let tree = SplitTree::new(0);
        let area = Rect {
            x: 0,
            y: 0,
            width: 80,
            height: 24,
        };
        assert!(!split_fits(&tree, 7, 1, Orientation::Stacked, area));
    }
}
