//! Appearance preview with explicit save and cancel semantics.

use std::path::Path;

use crate::theme::{self, Theme};

pub struct Appearance {
    pub themes: Vec<&'static Theme>,
    pub selected: usize,
    pub font_size: u16,
    pub row: usize,
    pub original_theme: &'static Theme,
    pub original_size: f32,
}

impl Appearance {
    pub fn new(active: &'static Theme, size: f32) -> Self {
        let mut themes = theme::BUILTIN.to_vec();
        let selected = themes
            .iter()
            .position(|theme| theme.name == active.name)
            .unwrap_or_else(|| {
                themes.push(active);
                themes.len() - 1
            });
        Self {
            themes,
            selected,
            font_size: size.clamp(8.0, 48.0) as u16,
            row: 0,
            original_theme: active,
            original_size: size,
        }
    }

    pub fn adjust(&mut self, increase: bool) {
        if self.row == 0 {
            let count = self.themes.len();
            self.selected = (self.selected + if increase { 1 } else { count - 1 }) % count;
        } else {
            self.font_size = if increase {
                self.font_size.saturating_add(1).min(48)
            } else {
                self.font_size.saturating_sub(1).max(8)
            };
        }
    }

    pub fn theme(&self) -> &'static Theme {
        self.themes[self.selected]
    }

    pub fn save(&self, path: &Path) -> Result<(), weft_config::Error> {
        let mut config = weft_config::Config::load(path)?;
        config.terminal.theme = self.theme().name.to_owned();
        config.terminal.font_size = self.font_size;
        config.save(path)
    }

    pub fn lines(&self) -> Vec<String> {
        vec![
            " Appearance".to_owned(),
            String::new(),
            format!(
                " {} Theme       < {} >",
                if self.row == 0 { ">" } else { " " },
                self.theme().name
            ),
            format!(
                " {} Font size   < {} px >",
                if self.row == 1 { ">" } else { " " },
                self.font_size
            ),
            String::new(),
            "  Preview updates the whole window".to_owned(),
            "  $ cargo test --workspace".to_owned(),
            "  Tests passed. Ready to work.".to_owned(),
            String::new(),
            " Up/Down field | Left/Right change".to_owned(),
            " [ Save ] [ Cancel ]   Enter / Esc".to_owned(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_saves_appearance_and_preserves_other_settings() {
        let path =
            std::env::temp_dir().join(format!("weft-appearance-{}.toml", std::process::id()));
        let mut config = weft_config::Config::default();
        config.editor.history_limit = 1234;
        config.store.session_limit = 42;
        config.agent.model = Some("local-model".to_owned());
        config.workflows.push(weft_config::Workflow {
            name: "test".to_owned(),
            description: "run tests".to_owned(),
            command: "cargo test".to_owned(),
        });
        config.save(&path).expect("config");
        let mut preview = Appearance::new(&theme::DARK, 15.0);
        preview.adjust(true);
        preview.row = 1;
        preview.adjust(true);
        preview.save(&path).expect("save");
        let saved = weft_config::Config::load(&path).expect("read");
        assert_eq!(saved.terminal.theme, "weft-light");
        assert_eq!(saved.terminal.font_size, 16);
        assert_eq!(saved.editor.history_limit, 1234);
        assert_eq!(saved.store, config.store);
        assert_eq!(saved.agent, config.agent);
        assert_eq!(saved.workflows, config.workflows);
        assert_eq!(preview.original_theme.name, "weft-dark");
        assert_eq!(preview.original_size, 15.0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn font_size_adjustment_stops_at_supported_limits() {
        let mut preview = Appearance::new(&theme::DARK, 15.0);
        preview.row = 1;
        for _ in 0..100 {
            preview.adjust(false);
        }
        assert_eq!(preview.font_size, 8);
        for _ in 0..100 {
            preview.adjust(true);
        }
        assert_eq!(preview.font_size, 48);
    }

    #[test]
    fn discarding_a_preview_preserves_the_saved_configuration() {
        let path = std::env::temp_dir().join(format!(
            "weft-appearance-cancel-{}.toml",
            std::process::id()
        ));
        let config = weft_config::Config::default();
        config.save(&path).expect("config");
        let original = std::fs::read(&path).expect("config bytes");
        {
            let mut preview = Appearance::new(&theme::DARK, 15.0);
            preview.adjust(true);
            preview.row = 1;
            preview.adjust(true);
            assert_eq!(preview.original_theme.name, "weft-dark");
            assert_eq!(preview.original_size, 15.0);
        }
        assert_eq!(std::fs::read(&path).expect("unchanged bytes"), original);
        assert_eq!(weft_config::Config::load(&path).expect("config"), config);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn every_builtin_theme_can_be_previewed_and_navigation_wraps() {
        let mut preview = Appearance::new(&theme::DARK, 15.0);
        for theme in theme::BUILTIN {
            assert_eq!(preview.theme().name, theme.name);
            preview.adjust(true);
        }
        assert_eq!(preview.theme().name, "weft-dark");
        preview.adjust(false);
        assert_eq!(preview.theme().name, "weft-midnight");
    }
}
