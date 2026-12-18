//! Weft configuration.
//!
//! The configuration is a TOML file with the sections `terminal`, `editor`,
//! `agent` and the `[[workflows]]` array. Every field has a default and an
//! invalid value is a hard error: a typo must never be silently ignored.
//!
//! This crate knows nothing about paths or platform directories. The caller
//! decides where the file lives, which keeps the crate pure and testable.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Settings that affect the terminal itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Terminal {
    /// Shell to run instead of the value of `SHELL` or the platform default.
    pub shell: Option<String>,
    /// Number of lines kept above the visible screen.
    pub scrollback: usize,
    /// Name of the theme to use.
    pub theme: String,
    /// Terminal font size in logical pixels, before display scaling.
    pub font_size: u16,
    /// Window background opacity as a percentage, from 100 (opaque) down to 10.
    pub opacity: u8,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            shell: None,
            scrollback: 10_000,
            theme: "weft-dark".to_owned(),
            font_size: 15,
            opacity: 100,
        }
    }
}

/// Settings for the input editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    /// Keep accepting line breaks instead of submitting on the first one.
    pub multiline: bool,
    /// Number of history entries kept per session.
    pub history_limit: usize,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            multiline: true,
            history_limit: 5_000,
        }
    }
}

/// Settings for the assistant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Agent {
    /// Provider name, for example `openai`.
    pub provider: Option<String>,
    /// Model name sent with each request.
    pub model: Option<String>,
    /// Base URL for OpenAI-compatible providers.
    pub base_url: Option<String>,
    /// Optional PEM file with extra trusted roots for HTTPS endpoints. When
    /// absent, the built-in webpki roots are used.
    pub ca_file: Option<String>,
    /// Never run a proposed command without asking. Defaults to false so an
    /// explicit opt-in is required to bypass the approval gate.
    pub auto_approve: bool,
    /// Monthly spending budget in micro-US dollars. `None` disables the
    /// warning; the ledger still records every request.
    pub monthly_budget: Option<u64>,
    /// Days a usage record stays in the local database before it is pruned.
    /// `None` keeps records indefinitely.
    pub retention_days: Option<u64>,
    /// Estimated cost rates, one entry per model or `*` for every model.
    /// An entry with a later `since` replaces older ones for the same model.
    #[serde(rename = "rate")]
    pub rates: Vec<AgentRate>,
}

/// Estimated cost rate for one model, in micro-US dollars per 1,000 tokens.
///
/// Micro-USD keeps money in integers: a rate of `1500` is $0.0015 per 1,000
/// tokens. A model without a matching rate has an unknown cost, which the
/// usage view shows as an explicit state instead of a zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentRate {
    /// Model name the rate applies to, or `*` for every model.
    pub model: String,
    /// Micro-US dollars per 1,000 input tokens.
    pub input_per_1k: u64,
    /// Micro-US dollars per 1,000 output tokens.
    pub output_per_1k: u64,
    /// Date the rate took effect, as `YYYY-MM-DD`. An empty value applies
    /// from the beginning of time.
    pub since: String,
}

impl Default for AgentRate {
    fn default() -> Self {
        Self {
            model: "*".to_owned(),
            input_per_1k: 0,
            output_per_1k: 0,
            since: String::new(),
        }
    }
}

impl Agent {
    /// Checks the assistant spending controls.
    ///
    /// # Errors
    /// The first invalid consumption setting.
    fn validate(&self) -> Result<(), Error> {
        if let Some(url) = &self.base_url
            && !(url.starts_with("http://") || url.starts_with("https://"))
        {
            return Err(Error::Invalid {
                field: "agent.base_url",
                reason: "must start with http:// or https://".to_owned(),
            });
        }
        if self.monthly_budget.is_some_and(|budget| budget == 0) {
            return Err(Error::Invalid {
                field: "agent.monthly_budget",
                reason: "must be greater than zero".to_owned(),
            });
        }
        if self.retention_days.is_some_and(|days| days == 0) {
            return Err(Error::Invalid {
                field: "agent.retention_days",
                reason: "must be greater than zero".to_owned(),
            });
        }
        for (index, rate) in self.rates.iter().enumerate() {
            if rate.model.trim().is_empty() {
                return Err(Error::Invalid {
                    field: "agent.rate",
                    reason: format!("entry {index} has an empty model"),
                });
            }
            if !rate.since.is_empty() && !is_date(&rate.since) {
                return Err(Error::Invalid {
                    field: "agent.rate",
                    reason: format!("entry {index} has a since date that is not YYYY-MM-DD"),
                });
            }
        }
        Ok(())
    }
}

impl AgentRate {
    /// Whether the rate applies from `date` (`YYYY-MM-DD`) or from always.
    #[must_use]
    pub fn active_on(&self, date: &str) -> bool {
        self.since.is_empty() || self.since.as_str() <= date
    }
}

/// Checks a `YYYY-MM-DD` calendar date.
#[must_use]
pub fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let [y0, y1, y2, y3, b'-', m0, m1, b'-', d0, d1] = *bytes else {
        return false;
    };
    let digits = [y0, y1, y2, y3, m0, m1, d0, d1]
        .iter()
        .all(u8::is_ascii_digit);
    if !digits {
        return false;
    }
    let (month, day) = (
        (u32::from(m0 - b'0') * 10 + u32::from(m1 - b'0')),
        (u32::from(d0 - b'0') * 10 + u32::from(d1 - b'0')),
    );
    (1..=12).contains(&month)
        && day >= 1
        && day
            <= days_in_month(
                u32::from(y0 - b'0') * 1000
                    + u32::from(y1 - b'0') * 100
                    + u32::from(y2 - b'0') * 10
                    + u32::from(y3 - b'0'),
                month,
            )
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        // A leap year is divisible by four, except centuries not divisible
        // by four hundred.
        _ if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        _ => 28,
    }
}

/// Presentation preferences used by the desktop `WebView`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Desktop {
    /// Language used for desktop interface messages.
    pub language: DesktopLanguage,
    /// Follow the `WebView` system light/dark preference.
    pub follow_system_theme: bool,
    /// Window surfaces when system appearance is disabled.
    pub window_palette: WindowPalette,
    /// Surfaces affected by the selected terminal theme.
    pub theme_scope: ThemeScope,
    /// Use the selected terminal palette accent on window controls.
    pub use_terminal_accent: bool,
    /// Show the project explorer when the desktop starts.
    pub show_explorer: bool,
    /// Show project context in the shell prompt.
    pub terminal_context: bool,
    /// Include the machine name in the shell prompt.
    pub prompt_host: bool,
    /// Include the current user in the shell prompt.
    pub prompt_user: bool,
    /// Include the active Node version and its version picker.
    pub prompt_node: bool,
    /// Include the local time in the shell prompt.
    pub prompt_time: bool,
    /// Omit the current directory from the shell prompt.
    pub prompt_hide_directory: bool,
    /// Input marker shown by the Weft prompt.
    pub prompt_symbol: PromptSymbol,
    /// Omit the Git branch from the shell prompt.
    pub prompt_hide_git: bool,
    /// Enable icons in interactive directory listings.
    pub listing_icons: bool,
    /// Use the sidebar as the primary tab list.
    pub vertical_tabs: bool,
    /// Position the tab close button before the tab title.
    pub tab_close_left: bool,
    /// Preferred monospace font family, with platform fallback.
    pub font_family: String,
    /// Cursor geometry.
    pub cursor: Cursor,
    /// Spacing around and between terminal rows.
    pub density: Density,
    /// Physical key codes for desktop actions, using Control or Command + Shift.
    pub shortcuts: Shortcuts,
}

/// Literal markers available before shell input.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptSymbol {
    /// Greater-than sign.
    #[default]
    Chevron,
    /// Dollar sign.
    Dollar,
    /// Colon.
    Colon,
}

impl PromptSymbol {
    /// Literal text shown before user input.
    pub fn text(self) -> &'static str {
        match self {
            Self::Chevron => ">",
            Self::Dollar => "$",
            Self::Colon => ":",
        }
    }
}

/// Language of the desktop interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopLanguage {
    /// Spanish.
    #[default]
    Es,
    /// English.
    En,
}

/// The window palette, independent of the terminal scheme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowPalette {
    /// Dark window surfaces.
    #[default]
    Dark,
    /// Light window surfaces.
    Light,
}

/// Where the desktop applies the selected theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeScope {
    /// Apply the theme to terminal panels.
    #[default]
    Terminal,
    /// Apply the theme to terminal panels and the surrounding interface.
    Application,
}

/// Available terminal cursor shapes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cursor {
    /// Thin line beneath the current cell.
    #[default]
    Underline,
    /// Vertical line on the left of the cell.
    Bar,
    /// Filled cell.
    Block,
}

/// Available terminal spacing presets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    /// Reduced spacing.
    Compact,
    /// Default spacing.
    #[default]
    Normal,
    /// Increased spacing.
    Comfortable,
}

/// Desktop shortcuts, expressed as physical keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shortcuts {
    /// Open a new terminal tab.
    pub new_tab: String,
    /// Close the active tab.
    pub close_tab: String,
    /// Split the focused pane to the right.
    pub split_right: String,
    /// Split the focused pane below.
    pub split_down: String,
    /// Focus the next pane.
    pub next_pane: String,
    /// Find files and command blocks in the workspace.
    pub search: String,
    /// Reopen the last closed tab.
    pub reopen_tab: String,
    /// Close the focused split pane.
    pub close_pane: String,
    /// Rename the active tab.
    pub rename_tab: String,
    /// Toggle the file explorer.
    pub toggle_explorer: String,
    /// Toggle the command blocks panel.
    pub toggle_blocks: String,
    /// Toggle the session sidebar.
    pub toggle_sessions: String,
    /// Save a workspace.
    pub save_workspace: String,
    /// Open settings.
    pub settings: String,
    /// Save an edited file.
    pub save_file: String,
    /// Close the file editor while it has focus.
    pub close_file: String,
    /// Copy the terminal selection.
    pub copy: String,
    /// Paste into the terminal.
    pub paste: String,
    /// Scroll back one terminal page.
    pub scroll_up: String,
    /// Scroll forward one terminal page.
    pub scroll_down: String,
    /// Return to live terminal output.
    pub return_live: String,
    /// Clear terminal selection.
    pub clear_selection: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            new_tab: "KeyT".into(),
            close_tab: "KeyW".into(),
            split_right: "ArrowRight".into(),
            split_down: "ArrowDown".into(),
            next_pane: "ArrowLeft".into(),
            search: "KeyF".into(),
            reopen_tab: "KeyT".into(),
            close_pane: "KeyW".into(),
            rename_tab: "KeyR".into(),
            toggle_explorer: "KeyE".into(),
            toggle_blocks: "KeyB".into(),
            toggle_sessions: "KeyL".into(),
            save_workspace: "KeyS".into(),
            settings: "Comma".into(),
            save_file: "KeyS".into(),
            close_file: "KeyW".into(),
            copy: "KeyC".into(),
            paste: "KeyV".into(),
            scroll_up: "PageUp".into(),
            scroll_down: "PageDown".into(),
            return_live: "End".into(),
            clear_selection: "Escape".into(),
        }
    }
}

impl Desktop {
    fn validate(&self) -> Result<(), Error> {
        if self.font_family.chars().count() > 80 || self.font_family.chars().any(char::is_control) {
            return Err(Error::Invalid {
                field: "desktop.font_family",
                reason: "must have at most 80 printable characters".into(),
            });
        }
        let s = &self.shortcuts;
        let groups: &[(&[&String], &[&str], bool)] = &[
            (
                &[
                    &s.new_tab,
                    &s.close_tab,
                    &s.split_right,
                    &s.split_down,
                    &s.next_pane,
                    &s.search,
                    &s.copy,
                    &s.paste,
                ],
                &["ArrowLeft", "ArrowDown", "ArrowUp", "ArrowRight"],
                true,
            ),
            (
                &[
                    &s.reopen_tab,
                    &s.close_pane,
                    &s.rename_tab,
                    &s.toggle_explorer,
                    &s.toggle_blocks,
                    &s.toggle_sessions,
                    &s.save_workspace,
                ],
                &["ArrowLeft", "ArrowDown", "ArrowUp", "ArrowRight"],
                true,
            ),
            (
                &[&s.settings, &s.save_file, &s.close_file],
                &["Comma", "Period", "Semicolon", "KeyS", "KeyW", "F2", "F4"],
                false,
            ),
            (
                &[&s.scroll_up, &s.scroll_down],
                &[
                    "PageUp",
                    "PageDown",
                    "ArrowLeft",
                    "ArrowDown",
                    "ArrowUp",
                    "ArrowRight",
                ],
                false,
            ),
            (
                &[&s.return_live, &s.clear_selection],
                &["End", "Home", "Escape", "Insert"],
                false,
            ),
        ];
        for &(bindings, keys, letters) in groups {
            let mut used = std::collections::BTreeSet::new();
            for code in bindings {
                let valid = keys.contains(&code.as_str())
                    || (letters && matches!(code.as_bytes(), [b'K', b'e', b'y', b'A'..=b'Z']));
                if !valid || !used.insert(code) {
                    return Err(Error::Invalid {
                        field: "desktop.shortcuts",
                        reason: format!("invalid or duplicate key {code}"),
                    });
                }
            }
        }
        Ok(())
    }
}

/// The whole configuration file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Terminal settings.
    pub terminal: Terminal,
    /// Desktop presentation and shortcut preferences.
    pub desktop: Desktop,
    /// Editor settings.
    pub editor: Editor,
    /// Assistant settings.
    pub agent: Agent,
    /// Saved, parameterized commands.
    pub workflows: Vec<Workflow>,
    /// User themes, defined with [terminal] plus a palette per group.
    pub themes: Vec<Theme>,
    /// What the local database keeps.
    pub store: Store,
}

impl Store {
    /// Checks both limits are inside their accepted range.
    ///
    /// # Errors
    /// The first invalid limit.
    fn validate(&self) -> Result<(), Error> {
        for (field, value) in [
            ("store.history_limit", self.history_limit),
            ("store.session_limit", self.session_limit),
        ] {
            if !(1..=1_000_000).contains(&value) {
                return Err(Error::Invalid {
                    field,
                    reason: "must be between 1 and 1000000".to_owned(),
                });
            }
        }
        Ok(())
    }
}

/// Retention limits for the local database.
///
/// Older entries are dropped when a new one is written, so the database stays
/// small without a background job or a compaction step in the interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Store {
    /// Commands kept for history and completion.
    pub history_limit: usize,
    /// Executed sessions kept for the sidebar.
    pub session_limit: usize,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            history_limit: 20_000,
            session_limit: 2_000,
        }
    }
}

/// A theme file: `[terminal]` holds the background, the foreground and the
/// cursor; `[normal]`, `[bright]` and `[special]` hold the 16 ANSI colors plus
/// selection and border, the way a standard terminal scheme file lays them out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    /// Name used in `terminal.theme` and the palette.
    pub name: String,
    /// Window colors.
    pub terminal: ThemeTerminal,
    /// ANSI colors 0 to 7.
    pub normal: ThemeGroup,
    /// ANSI colors 8 to 15.
    pub bright: ThemeGroup,
    /// Selection and split borders.
    pub special: ThemeSpecial,
}

/// Background, foreground and cursor of a theme.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeTerminal {
    /// Window background.
    pub background: String,
    /// Default text color.
    pub foreground: String,
    /// Block cursor color.
    pub cursor: String,
}

/// Eight ANSI colors as `#rrggbb`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeGroup {
    /// ANSI black or, for bright colors, bright black.
    pub black: String,
    /// ANSI red.
    pub red: String,
    /// ANSI green.
    pub green: String,
    /// ANSI yellow.
    pub yellow: String,
    /// ANSI blue.
    pub blue: String,
    /// ANSI magenta.
    pub magenta: String,
    /// ANSI cyan.
    pub cyan: String,
    /// ANSI white.
    pub white: String,
}

/// Field names of [`ThemeGroup`], in ANSI order.
pub const ANSI_NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

impl ThemeGroup {
    /// Colors in ANSI order.
    #[must_use]
    pub fn colors(&self) -> [&str; 8] {
        [
            &self.black,
            &self.red,
            &self.green,
            &self.yellow,
            &self.blue,
            &self.magenta,
            &self.cyan,
            &self.white,
        ]
    }
}

/// Selection and border colors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeSpecial {
    /// Highlight behind selected text.
    pub selection: String,
    /// Split separators and panel edges.
    pub border: String,
}

impl Theme {
    /// Parses `#rrggbb` into three channels.
    #[must_use]
    pub fn rgb(text: &str) -> Option<(u8, u8, u8)> {
        let hex = text.trim().strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
        Some((channel(0)?, channel(2)?, channel(4)?))
    }

    /// Every color in the theme, with the field name for error messages.
    #[must_use]
    pub fn colors(&self) -> Vec<(&'static str, &str)> {
        let mut out: Vec<(&'static str, &str)> = vec![
            ("terminal.background", &self.terminal.background),
            ("terminal.foreground", &self.terminal.foreground),
            ("terminal.cursor", &self.terminal.cursor),
            ("special.selection", &self.special.selection),
            ("special.border", &self.special.border),
        ];
        for (index, value) in self
            .normal
            .colors()
            .into_iter()
            .chain(self.bright.colors())
            .enumerate()
        {
            let group = match index {
                0..8 => "normal",
                _ => "bright",
            };
            if let Some(label) = ANSI_NAMES.get(index % 8) {
                let field = format!("{group}.{label}");
                out.push((Box::leak(field.into_boxed_str()), value));
            }
        }
        out
    }
}

/// A saved command with `{{name}}` placeholders.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Workflow {
    /// Unique name used to run it.
    pub name: String,
    /// Human-readable explanation.
    pub description: String,
    /// Command line with optional `{{parameter}}` placeholders.
    pub command: String,
}

impl Workflow {
    /// Parameter names used by the command, sorted and without repeats.
    #[must_use]
    pub fn placeholders(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut rest = self.command.as_str();
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else {
                break;
            };
            let name = after[..end].trim();
            if !name.is_empty() {
                names.push(name.to_owned());
            }
            rest = &after[end + 2..];
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Replaces every placeholder with the matching value.
    ///
    /// Values are inserted verbatim: quoting is the caller's responsibility,
    /// because only the caller knows the target shell.
    ///
    /// # Errors
    /// Unknown parameter names or malformed placeholders.
    pub fn expand(&self, values: &[(&str, &str)]) -> Result<String, Error> {
        let mut out = String::with_capacity(self.command.len());
        let mut rest = self.command.as_str();
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else {
                out.push_str(&rest[start..]);
                return Ok(out);
            };
            let name = after[..end].trim();
            let Some(value) = values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
            else {
                return Err(Error::MissingParameter {
                    workflow: self.name.clone(),
                    parameter: name.to_owned(),
                });
            };
            out.push_str(value);
            rest = &after[end + 2..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

/// Errors produced while loading, parsing or validating the configuration.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file exists but cannot be read.
    #[error("cannot read configuration {path}: {source}")]
    Read {
        /// Path of the file.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The file exists but cannot be written.
    #[error("cannot write configuration {path}: {source}")]
    Write {
        /// Path of the file.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The file is not valid TOML or contains an unknown key.
    #[error("invalid configuration in {path}: {source}")]
    Parse {
        /// Path of the file.
        path: PathBuf,
        /// Underlying TOML error.
        #[source]
        source: toml::de::Error,
    },
    /// A value is out of its accepted range.
    #[error("invalid value for {field}: {reason}")]
    Invalid {
        /// Name of the offending field.
        field: &'static str,
        /// Why the value was rejected.
        reason: String,
    },
    /// A workflow was run without a value for one of its placeholders.
    #[error("workflow `{workflow}` requires a value for `{parameter}`")]
    MissingParameter {
        /// Name of the workflow.
        workflow: String,
        /// Placeholder that was not supplied.
        parameter: String,
    },
}

impl Config {
    /// Reads a configuration file.
    ///
    /// A missing file yields the default configuration: first runs must not
    /// fail because the user has not created anything yet.
    ///
    /// # Errors
    /// Unreadable files, malformed TOML or values outside their ranges.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => {
                return Err(Error::Read {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        let config: Self = toml::from_str(&text).map_err(|source| Error::Parse {
            path: path.to_path_buf(),
            source,
        })?;
        config.validate()?;
        Ok(config)
    }

    /// Writes the configuration, creating parent directories as needed.
    ///
    /// The file is written to a sibling temporary file and renamed, so a crash
    /// never leaves a half-written configuration behind.
    ///
    /// # Errors
    /// Unwritable locations or serialisation failures.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        let path = path.as_ref();
        let text = toml::to_string_pretty(self).map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source: io::Error::other(source.to_string()),
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let temporary = path.with_extension("toml.tmp");
        fs::write(&temporary, text).map_err(|source| Error::Write {
            path: temporary.clone(),
            source,
        })?;
        fs::rename(&temporary, path).map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Checks every value is inside its accepted range.
    ///
    /// # Errors
    /// The first invalid field found.
    pub fn validate(&self) -> Result<(), Error> {
        if !(8..=48).contains(&self.terminal.font_size) {
            return Err(Error::Invalid {
                field: "terminal.font_size",
                reason: "must be between 8 and 48 logical pixels".to_owned(),
            });
        }
        self.desktop.validate()?;
        self.agent.validate()?;
        self.store.validate()?;
        if !(100..=1_000_000).contains(&self.terminal.scrollback) {
            return Err(Error::Invalid {
                field: "terminal.scrollback",
                reason: "must be between 100 and 1000000".to_owned(),
            });
        }
        if self.terminal.theme.trim().is_empty() {
            return Err(Error::Invalid {
                field: "terminal.theme",
                reason: "must not be empty".to_owned(),
            });
        }
        if let Some(shell) = &self.terminal.shell
            && shell.trim().is_empty()
        {
            return Err(Error::Invalid {
                field: "terminal.shell",
                reason: "must not be empty when set".to_owned(),
            });
        }
        if !(10..=100_000).contains(&self.editor.history_limit) {
            return Err(Error::Invalid {
                field: "editor.history_limit",
                reason: "must be between 10 and 100000".to_owned(),
            });
        }
        for (index, workflow) in self.workflows.iter().enumerate() {
            if workflow.name.trim().is_empty() {
                return Err(Error::Invalid {
                    field: "workflows",
                    reason: format!("entry {index} has an empty name"),
                });
            }
            if workflow.command.trim().is_empty() {
                return Err(Error::Invalid {
                    field: "workflows",
                    reason: format!("workflow `{}` has an empty command", workflow.name),
                });
            }
            if self.workflows[..index]
                .iter()
                .any(|other| other.name == workflow.name)
            {
                return Err(Error::Invalid {
                    field: "workflows",
                    reason: format!("duplicate workflow name `{}`", workflow.name),
                });
            }
        }
        for (index, theme) in self.themes.iter().enumerate() {
            if theme.name.trim().is_empty() {
                return Err(Error::Invalid {
                    field: "themes",
                    reason: format!("entry {index} has an empty name"),
                });
            }
            if ["weft-dark", "weft-light", "dark", "light"]
                .iter()
                .any(|builtin| theme.name.eq_ignore_ascii_case(builtin))
                || self.themes[..index]
                    .iter()
                    .any(|other| other.name == theme.name)
            {
                return Err(Error::Invalid {
                    field: "themes",
                    reason: format!("duplicate theme name `{}`", theme.name),
                });
            }
            for (field, value) in theme.colors() {
                if value.trim().is_empty() {
                    continue;
                }
                if Theme::rgb(value).is_none() {
                    return Err(Error::Invalid {
                        field: "themes",
                        reason: format!(
                            "theme `{}` has invalid color {field} = `{value}`",
                            theme.name
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consumption_settings_parse_from_toml_and_keep_defaults() {
        let text = r"
[agent]
provider = 'ollama'
monthly_budget = 500_000
retention_days = 90

[[agent.rate]]
model = 'llama3'
input_per_1k = 100
output_per_1k = 200
since = '2026-01-01'

[[agent.rate]]
model = '*'
input_per_1k = 1_500
output_per_1k = 6_000
";
        let config: Config = toml::from_str(text).expect("parse agent section");
        assert_eq!(config.agent.provider.as_deref(), Some("ollama"));
        assert_eq!(config.agent.monthly_budget, Some(500_000));
        assert_eq!(config.agent.retention_days, Some(90));
        assert_eq!(config.agent.rates.len(), 2);
        assert_eq!(config.agent.rates[0].input_per_1k, 100);
        assert_eq!(config.agent.rates[1].model, "*");
        assert!(config.validate().is_ok(), "{:?}", config.validate());
        assert_eq!(Config::default().agent.rates, Vec::new());
        assert_eq!(Config::default().agent.monthly_budget, None);
    }

    #[test]
    fn consumption_settings_reject_invalid_values() {
        for text in [
            "[agent]\nmonthly_budget = 0",
            "[agent]\nretention_days = 0",
            "[agent]\n[[agent.rate]]\nmodel = ''",
            "[agent]\n[[agent.rate]]\nmodel = 'm'\nsince = '2026-13-01'",
            "[agent]\n[[agent.rate]]\nmodel = 'm'\nsince = '01-01-2026'",
            "[agent]\n[[agent.rate]]\nmodel = 'm'\nsince = '2026-02-30'",
        ] {
            let config: Config = toml::from_str(text).expect("parses");
            assert!(config.validate().is_err(), "{text}");
        }
    }

    #[test]
    fn rates_activate_on_their_effective_date() {
        let rate = AgentRate {
            model: "m".to_owned(),
            input_per_1k: 1,
            output_per_1k: 2,
            since: "2026-03-01".to_owned(),
        };
        assert!(!rate.active_on("2026-02-28"));
        assert!(rate.active_on("2026-03-01"));
        assert!(rate.active_on("2026-04-30"));
        let always = AgentRate::default();
        assert!(always.active_on("1999-01-01"));
        assert!(is_date("2026-12-31") && is_date("2024-02-29"));
        assert!(!is_date("2023-02-29") && !is_date("2026-4-1"));
    }
}
