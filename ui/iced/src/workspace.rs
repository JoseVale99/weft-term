pub mod legacy;
use crate::terminal::Screen;
use iced::{
    Color,
    widget::pane_grid::{self, Axis, Configuration, Node, Pane},
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn home_directory() -> String {
    std::env::home_dir()
        .filter(|path| path.is_absolute() && path.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub fn root() -> PathBuf {
    if let Some(path) = std::env::var_os("WEFT_DATA_DIR") {
        return path.into();
    }
    if let Some(path) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(path).join("weft");
    }
    if let Some(path) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(path).join("Weft");
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/share/weft"))
        .unwrap_or_else(|| "weft-data".into())
}
pub fn config() -> PathBuf {
    std::env::var_os("WEFT_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("config.toml"))
}
pub fn profile() -> PathBuf {
    root().join("iced")
}
pub fn save(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = serde_json::to_writer(&mut file, value)
        .map_err(io::Error::other)
        .and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub desktop: weft_config::Desktop,
    pub english: bool,
    pub family: String,
    pub density: u8,
    #[serde(skip)]
    pub advance: f32,
    pub theme: String,
    pub opacity: f32,
    pub font: u16,
    pub sidebar: bool,
    pub restore_session: bool,
    pub startup_directory: String,
    pub cursor: u8,
    pub context: bool,
    #[serde(skip)]
    pub shell: Option<String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            desktop: weft_config::Desktop::default(),
            theme: "weft-dark".into(),
            english: false,
            opacity: 1.,
            font: 15,
            family: "Monospace".into(),
            density: 1,
            advance: 9.,
            sidebar: false,
            restore_session: false,
            startup_directory: String::new(),
            cursor: 0,
            context: false,
            shell: None,
        }
    }
}
impl Preferences {
    pub fn startup_path(&self) -> Option<String> {
        let value = self.startup_directory.trim();
        if value.is_empty() || value == "~" {
            return Some(home_directory());
        }
        let path = match value.strip_prefix("~/") {
            Some(relative) => PathBuf::from(home_directory()).join(relative),
            None => PathBuf::from(value),
        };
        (path.is_absolute() && path.is_dir()).then(|| path.to_string_lossy().into_owned())
    }

    pub fn load() -> Self {
        let mut p: Self = fs::read(profile().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| {
                let mut prefs = Self::default();
                if config().is_file()
                    && let Ok(c) = weft_config::Config::load(config())
                {
                    prefs = from_config(c);
                }
                prefs
            });
        // The shared TOML is the single source of truth for [terminal].shell,
        // including paths configured before the desktop offered a picker.
        p.shell = weft_config::Config::load(config())
            .ok()
            .and_then(|c| c.terminal.shell);
        p.opacity = p.opacity.clamp(0.1, 1.);
        p.font = p.font.clamp(9, 32);
        if !crate::typography::families().contains(&p.family) {
            p.family = "Monospace".into();
        }
        p.advance = crate::typography::advance(&p.family, p.font);
        p
    }
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub name: String,
    pub label: String,
    pub base: Color,
    pub panel: Color,
    pub fg: Color,
    pub muted: Color,
    pub accent: Color,
    pub ansi: [Color; 16],
}
impl std::fmt::Display for Palette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
impl PartialEq for Palette {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

#[derive(Serialize, Deserialize)]
pub struct Custom {
    name: String,
    label: String,
    surface: String,
    panel: String,
    text: String,
    muted: String,
    accent: String,
    ansi: [String; 16],
}
impl Custom {
    fn palette(self) -> Result<Palette, String> {
        let raw = self;
        let color = |v: &str| {
            weft_config::Theme::rgb(v)
                .map(|(r, g, b)| Color::from_rgb8(r, g, b))
                .ok_or_else(|| format!("Color no válido: {v}"))
        };
        let mut ansi = [Color::BLACK; 16];
        for (out, v) in ansi.iter_mut().zip(raw.ansi) {
            *out = color(&v)?;
        }
        Ok(Palette {
            name: raw.name,
            label: raw.label,
            base: color(&raw.surface)?,
            panel: color(&raw.panel)?,
            fg: color(&raw.text)?,
            muted: color(&raw.muted)?,
            accent: color(&raw.accent)?,
            ansi,
        })
    }
}
impl Palette {
    pub fn parse(value: &str) -> Result<Self, String> {
        serde_json::from_str::<Custom>(value)
            .map_err(|e| e.to_string())?
            .palette()
    }
    pub fn colors(&self) -> [Color; 21] {
        let mut colors = [Color::BLACK; 21];
        colors[..5].copy_from_slice(&[self.base, self.fg, self.accent, self.panel, self.muted]);
        colors[5..].copy_from_slice(&self.ansi);
        colors
    }
    pub fn set_channel(&mut self, index: usize, channel: usize, value: u8) {
        let color = match index {
            0 => &mut self.base,
            1 => &mut self.fg,
            2 => &mut self.accent,
            3 => &mut self.panel,
            4 => &mut self.muted,
            5..=20 => &mut self.ansi[index - 5],
            _ => return,
        };
        let mut rgb = color.into_rgba8();
        if channel < 3 {
            rgb[channel] = value;
            *color = Color::from_rgb8(rgb[0], rgb[1], rgb[2]);
        }
    }

    pub fn is_custom(&self) -> bool {
        self.name == "user-custom" || self.name.starts_with("user-custom-")
    }
    pub fn export(&self) -> String {
        serde_json::to_string(&self.custom()).expect("serializable theme")
    }
    fn custom(&self) -> Custom {
        let hex = |c: Color| {
            let [r, g, b, _] = c.into_rgba8();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        Custom {
            name: self.name.clone(),
            label: self.label.clone(),
            surface: hex(self.base),
            panel: hex(self.panel),
            text: hex(self.fg),
            muted: hex(self.muted),
            accent: hex(self.accent),
            ansi: self.ansi.map(hex),
        }
    }
}
pub fn apply_custom(
    themes: &mut Vec<Palette>,
    value: &str,
    original: Option<&str>,
) -> Result<String, String> {
    let mut custom = Palette::parse(value)?;
    custom.label = custom.label.trim().to_owned();
    if custom.label.is_empty() || custom.label.chars().count() > 64 {
        return Err("El nombre debe tener entre 1 y 64 caracteres".into());
    }
    let existing = original.and_then(|id| {
        themes
            .iter()
            .position(|theme| theme.is_custom() && theme.name == id)
    });
    if original.is_some() && existing.is_none() {
        return Err("Tema no disponible".into());
    }
    if original.is_none()
        && themes
            .iter()
            .any(|t| t.name == custom.name && t.label == custom.label)
    {
        let base = custom.label.clone();
        let mut n = 2;
        while themes.iter().any(|t| t.label == custom.label) {
            let suffix = format!(" ({n})");
            custom.label = base.chars().take(64 - suffix.len()).collect::<String>() + &suffix;
            n += 1;
        }
    }
    if themes
        .iter()
        .enumerate()
        .any(|(i, t)| Some(i) != existing && t.label == custom.label)
    {
        return Err("Ya existe un tema con ese nombre".into());
    }
    if let Some(i) = existing {
        custom.name = themes[i].name.clone();
        themes[i] = custom;
        return Ok(themes[i].name.clone());
    }
    let mut id = "user-custom".to_owned();
    let mut n = 1;
    while themes.iter().any(|t| t.name == id) {
        n += 1;
        id = format!("user-custom-{n}");
    }
    custom.name = id.clone();
    themes.push(custom);
    Ok(id)
}

fn read_custom(path: &Path) -> io::Result<Vec<Palette>> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Library {
        Many(Vec<Custom>),
        Legacy(Box<Custom>),
    }
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let items = match serde_json::from_slice(&bytes).map_err(io::Error::other)? {
        Library::Many(v) => v,
        Library::Legacy(mut item) => {
            item.name = "user-custom".into();
            vec![*item]
        }
    };
    let mut themes = Vec::new();
    for item in items {
        let t = item.palette().map_err(io::Error::other)?;
        if !t.is_custom() || themes.iter().any(|v: &Palette| v.name == t.name) {
            return Err(io::Error::other("Identificador de tema no válido"));
        }
        themes.push(t);
    }
    Ok(themes)
}

pub fn save_custom(path: &Path, themes: &[Palette]) -> io::Result<()> {
    // Refuse to replace unreadable data or drop IDs absent from this window.
    let current = read_custom(path)?;
    if current
        .iter()
        .any(|old| !themes.iter().any(|t| t.name == old.name))
    {
        return Err(io::Error::other(
            "Reinicia Weft para cargar los temas nuevos",
        ));
    }
    let entries: Vec<_> = themes
        .iter()
        .filter(|t| t.is_custom())
        .map(Palette::custom)
        .collect();
    save(path, &entries)
}

fn builtins() -> Vec<Palette> {
    serde_json::from_str::<Vec<Custom>>(include_str!("../support/themes.json"))
        .expect("shared theme catalog")
        .into_iter()
        .map(|v| v.palette().expect("shared palette"))
        .collect()
}
pub fn catalog() -> Vec<Palette> {
    let mut themes = builtins();
    if let Ok(custom) = read_custom(&profile().join("custom.json")) {
        themes.extend(custom);
    }
    themes
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Layout {
    Leaf {
        directory: String,
        focus: bool,
    },
    Split {
        vertical: bool,
        ratio: f32,
        a: Box<Layout>,
        b: Box<Layout>,
    },
}
impl Layout {
    pub fn leaf(directory: String) -> Self {
        Self::Leaf {
            directory,
            focus: true,
        }
    }
    pub fn initial(single: bool) -> Self {
        Self::initial_in(single, home_directory())
    }
    pub fn initial_in(single: bool, path: String) -> Self {
        let leaf = Self::leaf(path.clone());
        if single {
            return leaf;
        }
        let other = Self::Leaf {
            directory: path,
            focus: false,
        };
        Self::Split {
            vertical: true,
            ratio: 0.5,
            a: Box::new(Self::Split {
                vertical: false,
                ratio: 0.5,
                a: Box::new(leaf),
                b: Box::new(other.clone()),
            }),
            b: Box::new(other),
        }
    }
    fn build(&self, deferred: bool) -> Configuration<Screen> {
        match self {
            Self::Leaf { directory, focus } => {
                let mut s = if deferred {
                    Screen::with_size(1, 1)
                } else {
                    Screen::new()
                };
                s.directory = directory.clone();
                s.initial_focus = *focus;
                Configuration::Pane(s)
            }
            Self::Split {
                vertical,
                ratio,
                a,
                b,
            } => Configuration::Split {
                axis: if *vertical {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                },
                ratio: ratio.clamp(0.05, 0.95),
                a: Box::new(a.build(deferred)),
                b: Box::new(b.build(deferred)),
            },
        }
    }
    pub fn count(&self) -> usize {
        match self {
            Self::Leaf { .. } => 1,
            Self::Split { a, b, .. } => a.count() + b.count(),
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: u64,
    pub name: String,
}
pub struct Tab {
    pub deferred: bool,
    pub group: Group,
    pub pinned: bool,
    pub title: String,
    pub id: u64,
    pub panes: pane_grid::State<Screen>,
    pub active: Pane,
}
impl Tab {
    pub fn new(id: u64, layout: &Layout) -> Self {
        Self::from_layout(id, layout, false)
    }
    // Retain every directory and split for search and snapshots, but allocate
    // full grids and PTYs only when the user first visits the restored tab.
    pub fn deferred(id: u64, layout: &Layout) -> Self {
        Self::from_layout(id, layout, true)
    }
    fn from_layout(id: u64, layout: &Layout, deferred: bool) -> Self {
        let panes = pane_grid::State::with_configuration(layout.build(deferred));
        let active = *panes
            .iter()
            .find(|(_, s)| s.initial_focus)
            .or_else(|| panes.iter().next())
            .expect("a layout has a pane")
            .0;
        Self {
            id,
            deferred,
            panes,
            active,
            title: String::new(),
            group: Group::default(),
            pinned: false,
        }
    }
    pub fn current(&self) -> &Screen {
        self.panes
            .get(self.active)
            .expect("focus tracks an open pane")
    }
    pub fn name(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if !self.group.name.is_empty() {
            return self.group.name.clone();
        }
        Path::new(&self.current().directory)
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("Terminal")
            .chars()
            .take(23)
            .collect()
    }
    pub fn layout(&self) -> Layout {
        fn visit(tab: &Tab, node: &Node) -> Layout {
            match node {
                Node::Pane(id) => Layout::Leaf {
                    directory: tab.panes.get(*id).expect("layout pane").directory.clone(),
                    focus: *id == tab.active,
                },
                Node::Split {
                    axis, ratio, a, b, ..
                } => Layout::Split {
                    vertical: *axis == Axis::Vertical,
                    ratio: *ratio,
                    a: Box::new(visit(tab, a)),
                    b: Box::new(visit(tab, b)),
                },
            }
        }
        visit(self, self.panes.layout())
    }
}
#[derive(Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub pinned: Vec<bool>,
    #[serde(default)]
    pub titles: Vec<String>,
    pub tabs: Vec<Layout>,
    pub active: usize,
}
pub const MAX_TABS: usize = 64;
// Older native files can have all 32 panes in a single tab.
pub const MAX_PANES: usize = 32;
impl Workspace {
    pub fn validate(&self) -> io::Result<()> {
        if self.active >= self.tabs.len() {
            return Err(io::Error::other("Distribución no válida"));
        }
        if self.tabs.len() > MAX_TABS {
            return Err(io::Error::other("Máximo 64 pestañas por distribución"));
        }
        if self.tabs.iter().any(|layout| layout.count() > MAX_PANES) {
            return Err(io::Error::other("Máximo 32 paneles por pestaña"));
        }
        Ok(())
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        self.validate()?;
        save(path, self)
    }
    pub fn read(path: &Path) -> io::Result<Self> {
        let data = fs::read(path)?;
        let ws: Self = serde_json::from_slice(&data)?;
        ws.validate()?;
        Ok(ws)
    }
}
pub fn workspace_file(name: &str) -> PathBuf {
    let name = name.trim();
    if name.is_empty() {
        return profile().join("workspace.json");
    }
    profile().join("spaces").join(space_filename(name))
}
fn space_filename(name: &str) -> String {
    let file: String = name.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
    format!("{file}.json")
}
pub fn names() -> Vec<String> {
    let mut names = vec![];
    if let Ok(entries) = profile().join("spaces").read_dir() {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|v| v != "json") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|v| v.to_str())
                && stem.is_ascii()
                && stem.len() <= 200
                && stem.len() % 2 == 0
            {
                let bytes = (0..stem.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&stem[i..i + 2], 16))
                    .collect::<Result<Vec<_>, _>>();
                if let Ok(bytes) = bytes
                    && let Ok(name) = String::from_utf8(bytes)
                {
                    names.push(name)
                }
            }
        }
    }
    names.sort();
    names
}

fn from_config(c: weft_config::Config) -> Preferences {
    let mut prefs = Preferences {
        english: c.desktop.language == weft_config::DesktopLanguage::En,
        sidebar: c.desktop.vertical_tabs,
        desktop: c.desktop.clone(),
        ..Default::default()
    };
    prefs.theme = c.terminal.theme;
    prefs.opacity = f32::from(c.terminal.opacity) / 100.;
    prefs.font = c.terminal.font_size;
    prefs.cursor = match c.desktop.cursor {
        weft_config::Cursor::Underline => 0,
        weft_config::Cursor::Bar => 1,
        weft_config::Cursor::Block => 2,
    };
    prefs.density = match c.desktop.density {
        weft_config::Density::Compact => 0,
        weft_config::Density::Normal => 1,
        weft_config::Density::Comfortable => 2,
    };
    prefs.family = c.desktop.font_family;
    prefs.context = c.desktop.terminal_context;

    prefs
}
pub fn import(value: &str, themes: &[Palette]) -> Result<Preferences, String> {
    if value.trim().is_empty() || value.len() > 65536 {
        return Err("TOML vacío o demasiado grande".into());
    }
    let c = toml::from_str::<weft_config::Config>(value).map_err(|e| e.to_string())?;
    let mut prefs = from_config(c);
    if !themes.iter().any(|p| p.name == prefs.theme) {
        return Err("Tema no disponible".into());
    }
    prefs.font = prefs.font.clamp(9, 32);
    prefs.opacity = prefs.opacity.clamp(0.1, 1.);
    prefs.advance = crate::typography::advance(&prefs.family, prefs.font);
    Ok(prefs)
}
fn desktop_config(p: &Preferences) -> weft_config::Desktop {
    use weft_config::{Cursor, Density, DesktopLanguage};
    weft_config::Desktop {
        font_family: p.family.clone(),
        vertical_tabs: p.desktop.vertical_tabs,
        terminal_context: p.context,
        language: if p.english {
            DesktopLanguage::En
        } else {
            DesktopLanguage::Es
        },
        cursor: match p.cursor {
            1 => Cursor::Bar,
            2 => Cursor::Block,
            _ => Cursor::Underline,
        },
        density: match p.density {
            0 => Density::Compact,
            2 => Density::Comfortable,
            _ => Density::Normal,
        },
        ..p.desktop.clone()
    }
}
/// Mirrors the appearance into the shared `config.toml` used by `weft` and other
/// clients, keeping its other sections (`agent`, `workflows`, themes, store).
/// Resolve the canonical shell on each launch, as before the desktop picker.
/// Use the last saved in-memory choice if the file cannot currently be read.
pub fn configured_shell(path: &Path, fallback: &Preferences) -> Option<String> {
    weft_config::Config::load(path)
        .map(|config| config.terminal.shell)
        .unwrap_or_else(|_| fallback.shell.clone())
}

pub fn save_config(p: &Preferences, shell_changed: bool) -> Result<(), String> {
    save_config_at(&config(), p, shell_changed)
}

fn save_config_at(path: &Path, p: &Preferences, shell_changed: bool) -> Result<(), String> {
    let mut c = weft_config::Config::load(path).map_err(|e| e.to_string())?;
    if shell_changed {
        c.terminal.shell.clone_from(&p.shell);
    }
    c.terminal.theme = p.theme.clone();
    c.terminal.font_size = p.font;
    c.terminal.opacity = (p.opacity * 100.).round() as u8;
    c.desktop = desktop_config(p);
    c.save(path).map_err(|e| e.to_string())
}
pub fn export(p: &Preferences) -> Result<String, String> {
    #[derive(Serialize)]
    struct Appearance<'a> {
        terminal: Terminal<'a>,
        desktop: weft_config::Desktop,
    }
    #[derive(Serialize)]
    struct Terminal<'a> {
        theme: &'a str,
        font_size: u16,
        opacity: u8,
    }
    toml::to_string_pretty(&Appearance {
        terminal: Terminal {
            theme: &p.theme,
            font_size: p.font,
            opacity: (p.opacity * 100.).round() as u8,
        },
        desktop: desktop_config(p),
    })
    .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_session_honors_external_shell_changes_and_parse_failure_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let fallback = Preferences {
            shell: Some("last-saved".into()),
            ..Preferences::default()
        };
        let mut external = weft_config::Config::default();
        external.terminal.shell = Some("edited-externally".into());
        external.save(&path).unwrap();
        assert_eq!(
            configured_shell(&path, &fallback).as_deref(),
            Some("edited-externally")
        );
        external.terminal.shell = None;
        external.save(&path).unwrap();
        assert_eq!(configured_shell(&path, &fallback), None);
        std::fs::write(&path, "broken TOML [").unwrap();
        assert_eq!(configured_shell(&path, &fallback), fallback.shell);
    }

    #[test]
    fn appearance_save_does_not_replace_the_explicit_shell_unless_requested() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut initial = weft_config::Config::default();
        let original = String::from("/custom/shell with spaces");
        initial.terminal.shell = Some(original.clone());
        initial.save(&path).unwrap();
        let mut prefs = Preferences::default();
        save_config_at(&path, &prefs, false).unwrap();
        assert_eq!(
            weft_config::Config::load(&path).unwrap().terminal.shell,
            Some(original)
        );
        prefs.shell = Some("pwsh.exe".into());
        save_config_at(&path, &prefs, true).unwrap();
        assert_eq!(
            weft_config::Config::load(&path).unwrap().terminal.shell,
            prefs.shell
        );
        prefs.shell = None;
        save_config_at(&path, &prefs, true).unwrap();
        assert_eq!(
            weft_config::Config::load(&path).unwrap().terminal.shell,
            None
        );
    }

    #[test]
    fn desktop_controls_round_trip_without_credentials() {
        let mut prefs = Preferences::default();
        prefs.desktop.prompt_symbol = weft_config::PromptSymbol::Dollar;
        prefs.desktop.prompt_host = true;
        prefs.desktop.tab_close_left = true;
        prefs.desktop.show_explorer = true;
        prefs.desktop.vertical_tabs = false;
        let portable = export(&prefs).unwrap();
        assert!(!portable.contains("agent"));
        let restored = import(&portable, &catalog()).unwrap();
        assert!(
            restored.desktop.show_explorer
                && restored.desktop.tab_close_left
                && restored.desktop.prompt_host
        );
        assert!(!restored.desktop.vertical_tabs);
        assert_eq!(restored.desktop.prompt_symbol.text(), "$");
    }
    #[test]
    fn legacy_custom_theme_survives_creation_rename_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("custom.json");
        let mut legacy = catalog()[0].clone();
        legacy.name = "user-custom".into();
        legacy.label = "Original".into();
        fs::write(&path, legacy.export()).unwrap();
        let mut themes = read_custom(&path).unwrap();
        let mut draft = legacy.clone();
        draft.label = "Second".into();
        let id = apply_custom(&mut themes, &draft.export(), None).unwrap();
        assert_ne!(id, legacy.name);
        assert!(apply_custom(&mut themes, &legacy.export(), Some(&id)).is_err());
        draft.label = "Renamed".into();
        assert_eq!(
            apply_custom(&mut themes, &draft.export(), Some(&id)).unwrap(),
            id
        );
        save_custom(&path, &themes).unwrap();
        let loaded = read_custom(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].export(), legacy.export());
        assert_eq!(loaded[1].label, "Renamed");
        assert_eq!(loaded[1].name, id);
        let copy = apply_custom(&mut themes, &legacy.export(), None).unwrap();
        assert_ne!(copy, id);
        assert_eq!(themes.last().unwrap().label, "Original (2)");
        fs::write(&path, "invalid").unwrap();
        assert!(save_custom(&path, &themes).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "invalid");
    }
    #[test]
    fn custom_theme_preserves_ansi_and_rejects_invalid_edits() {
        let mut themes = builtins();
        let first = themes[0].export();
        apply_custom(&mut themes, &first, None).unwrap();
        assert_eq!(themes.last().unwrap().ansi, themes[0].ansi);
        assert!(apply_custom(&mut themes, &first.replace("#", "invalid"), None).is_err());
    }
    #[test]
    fn visual_editor_round_trips_name_and_color_channels() {
        let mut themes = builtins();
        let mut draft = themes[0].clone();
        draft.label = "Mi noche".into();
        draft.set_channel(0, 0, 157);
        draft.set_channel(20, 2, 45);
        apply_custom(&mut themes, &draft.export(), None).unwrap();
        let edited = themes.last().unwrap();
        assert_eq!(edited.label, "Mi noche");
        assert_eq!(edited.base.into_rgba8()[0], 157);
        assert_eq!(edited.ansi[15].into_rgba8()[2], 45);
        assert_eq!(edited.ansi[0], themes[0].ansi[0]);
        assert_eq!(edited.name, "user-custom");
    }
    #[test]
    fn palettes_match_indigo() {
        let list = catalog();
        let p = list
            .iter()
            .find(|p| p.name == "heritage-kalamkari-indigo-dark")
            .expect("indigo");
        assert_eq!(p.accent, iced::color!(0xeab84a));
        assert!(list.len() > 10)
    }
    #[test]
    fn missing_directory_does_not_prevent_restoring_the_other_panes() {
        let dir = tempfile::tempdir().unwrap();
        let valid = dir.path().to_string_lossy().to_string();
        let layout = Layout::Split {
            vertical: false,
            ratio: 0.5,
            a: Box::new(Layout::leaf(format!("{valid}/missing"))),
            b: Box::new(Layout::Leaf {
                directory: valid.clone(),
                focus: false,
            }),
        };
        let mut tab = Tab::new(1, &layout);
        for (_, screen) in tab.panes.iter_mut() {
            screen.resolve_directory();
        }
        assert!(tab.current().directory_fallback);
        assert!(Path::new(&tab.current().directory).is_dir());
        assert!(
            tab.panes
                .iter()
                .any(|(_, s)| s.directory == valid && !s.directory_fallback)
        );
    }
    #[test]
    fn restores_nested_splits_and_focus() {
        let mut t = Tab::new(1, &Layout::initial(false));
        t.active = *t.panes.iter().last().unwrap().0;
        t.panes.get_mut(t.active).unwrap().directory = "/tmp/chosen".into();
        let saved = serde_json::to_string(&t.layout()).unwrap();
        let next = Tab::new(2, &serde_json::from_str(&saved).unwrap());
        assert_eq!(next.name(), "chosen");
        assert_eq!(next.panes.len(), 3);
        assert_eq!(serde_json::to_string(&next.layout()).unwrap(), saved);
    }
}

#[test]
fn fresh_desktop_uses_default_layout() {
    let prefs = Preferences::default();
    assert!(!prefs.desktop.vertical_tabs && !prefs.sidebar);
    assert_eq!(
        prefs.font,
        weft_config::Config::default().terminal.font_size
    );
    assert_eq!(
        crate::chrome::Geometry::default().settings().size,
        iced::Size::new(1440., 900.)
    );
}
