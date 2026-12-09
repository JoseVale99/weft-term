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
    /// Shell to run instead of the value of `SHELL` or `COMSPEC`.
    pub shell: Option<String>,
    /// Number of lines kept above the visible screen.
    pub scrollback: usize,
    /// Name of the theme to use.
    pub theme: String,
    /// Terminal font size in logical pixels, before display scaling.
    pub font_size: u16,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            shell: None,
            scrollback: 10_000,
            theme: "weft-dark".to_owned(),
            font_size: 15,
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
}

/// Presentation preferences used by the desktop `WebView`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Desktop {
    /// Preferred monospace font family, with platform fallback.
    pub font_family: String,
    /// Cursor geometry.
    pub cursor: Cursor,
    /// Spacing around and between terminal rows.
    pub density: Density,
    /// Physical key codes for desktop actions, using Control or Command + Shift.
    pub shortcuts: Shortcuts,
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
        let mut used = std::collections::BTreeSet::new();
        for code in [
            &self.shortcuts.new_tab,
            &self.shortcuts.close_tab,
            &self.shortcuts.split_right,
            &self.shortcuts.split_down,
            &self.shortcuts.next_pane,
            &self.shortcuts.search,
        ] {
            let valid = matches!(code.as_bytes(), [b'K', b'e', b'y', b'A'..=b'Z'])
                || matches!(
                    code.as_str(),
                    "ArrowLeft" | "ArrowRight" | "ArrowDown" | "ArrowUp"
                );
            if !valid || matches!(code.as_str(), "KeyC" | "KeyV") || !used.insert(code) {
                return Err(Error::Invalid {
                    field: "desktop.shortcuts",
                    reason: format!("invalid, reserved or duplicate key {code}"),
                });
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
        if let Some(url) = &self.agent.base_url
            && !(url.starts_with("http://") || url.starts_with("https://"))
        {
            return Err(Error::Invalid {
                field: "agent.base_url",
                reason: "must start with http:// or https://".to_owned(),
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
