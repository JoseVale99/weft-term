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
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub family: String,
    pub density: u8,
    #[serde(skip)]
    pub advance: f32,
    pub theme: String,
    pub opacity: f32,
    pub font: u16,
    pub sidebar: bool,
    pub cursor: u8,
    pub context: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: "heritage-kalamkari-indigo-dark".into(),
            opacity: 0.93,
            font: 14,
            family: "Monospace".into(),
            density: 1,
            advance: 8.4,
            sidebar: true,
            cursor: 0,
            context: true,
        }
    }
}
impl Preferences {
    pub fn load() -> Self {
        let mut p: Self = fs::read(profile().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| {
                let mut prefs = Self::default();
                if config().is_file()
                    && let Ok(c) = weft_config::Config::load(config())
                {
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
                }
                prefs
            });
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
pub fn catalog() -> Vec<Palette> {
    #[derive(Deserialize)]
    struct Raw {
        name: String,
        label: String,
        surface: String,
        panel: String,
        text: String,
        muted: String,
        accent: String,
        ansi: [String; 16],
    }
    let color = |s: &str| {
        let [_, r, g, b] = u32::from_str_radix(s.trim_start_matches('#'), 16)
            .expect("valid shared theme color")
            .to_be_bytes();
        Color::from_rgb8(r, g, b)
    };
    serde_json::from_str::<Vec<Raw>>(include_str!("../../src/lib/themes.json"))
        .expect("shared theme catalog")
        .into_iter()
        .map(|t| Palette {
            name: t.name,
            label: t.label,
            base: color(&t.surface),
            panel: color(&t.panel),
            fg: color(&t.text),
            muted: color(&t.muted),
            accent: color(&t.accent),
            ansi: t.ansi.map(|v| color(&v)),
        })
        .collect()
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
        let path = std::env::current_dir()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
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
    fn build(&self) -> Configuration<Screen> {
        match self {
            Self::Leaf { directory, focus } => {
                let mut s = Screen::new();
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
                a: Box::new(a.build()),
                b: Box::new(b.build()),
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
pub struct Tab {
    pub id: u64,
    pub panes: pane_grid::State<Screen>,
    pub active: Pane,
}
impl Tab {
    pub fn new(id: u64, layout: &Layout) -> Self {
        let panes = pane_grid::State::with_configuration(layout.build());
        let active = *panes
            .iter()
            .find(|(_, s)| s.initial_focus)
            .or_else(|| panes.iter().next())
            .expect("a layout has a pane")
            .0;
        Self { id, panes, active }
    }
    pub fn current(&self) -> &Screen {
        self.panes
            .get(self.active)
            .expect("focus tracks an open pane")
    }
    pub fn name(&self) -> String {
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
    pub tabs: Vec<Layout>,
    pub active: usize,
}
impl Workspace {
    pub fn read(path: &Path) -> io::Result<Self> {
        let data = fs::read(path)?;
        let ws: Self = serde_json::from_slice(&data)?;
        if ws.active >= ws.tabs.len() || ws.tabs.iter().map(Layout::count).sum::<usize>() > 32 {
            return Err(io::Error::other("Distribución no válida"));
        }
        Ok(ws)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palettes_match_indigo() {
        let list = catalog();
        let p = list
            .iter()
            .find(|p| p.name == Preferences::default().theme)
            .expect("indigo");
        assert_eq!(p.accent, iced::color!(0xeab84a));
        assert!(list.len() > 10)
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
