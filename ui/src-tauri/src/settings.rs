//! Validated, portable appearance settings for the WebView.

use serde::{Deserialize, Serialize};
use weft_config::{Config, Desktop, Theme};

use crate::SettingsPath;

static CONFIG_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn config_write_lock() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    CONFIG_WRITE
        .lock()
        .map_err(|_| "No se pudo bloquear la configuración".into())
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    terminal: TerminalAppearance,
    desktop: Desktop,
    themes: Vec<weft_config::Theme>,
}

#[derive(Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct TerminalAppearance {
    theme: String,
    font_size: u16,
    opacity: u8,
}

impl Default for TerminalAppearance {
    fn default() -> Self {
        let terminal = weft_config::Terminal::default();
        Self {
            theme: terminal.theme,
            font_size: terminal.font_size,
            opacity: terminal.opacity,
        }
    }
}

impl Appearance {
    fn from_config(config: Config) -> Self {
        Self {
            terminal: TerminalAppearance {
                theme: config.terminal.theme,
                font_size: config.terminal.font_size,
                opacity: config.terminal.opacity,
            },
            desktop: config.desktop,
            themes: config.themes,
        }
    }

    fn apply(self, config: &mut Config) -> Result<(), String> {
        validate_theme(&self.terminal.theme, &self.themes)?;
        config.terminal.theme = self.terminal.theme;
        config.terminal.font_size = self.terminal.font_size;
        config.terminal.opacity = self.terminal.opacity.clamp(10, 100);
        config.desktop = self.desktop;
        config.themes = self.themes;
        config.validate().map_err(|error| error.to_string())
    }
}

fn validate_theme(name: &str, themes: &[Theme]) -> Result<(), String> {
    if crate::themes::resolve(name).name != name && !themes.iter().any(|theme| theme.name == name) {
        return Err(format!("Tema desconocido: {name}"));
    }
    Ok(())
}

fn apply_theme(
    config: &mut Config,
    name: String,
    custom: Option<Theme>,
    original: Option<&str>,
) -> Result<(), String> {
    if let Some(custom) = custom {
        if custom.name != name {
            return Err("El nombre del tema personalizado no coincide".into());
        }
        config
            .themes
            .retain(|theme| theme.name != name && Some(theme.name.as_str()) != original);
        config.themes.push(custom);
    }
    validate_theme(&name, &config.themes)?;
    config.terminal.theme = name;
    config.validate().map_err(|error| error.to_string())
}

// Disk commands run off the main thread: a slow read
// must not stall the first frame of the window.
#[tauri::command]
pub async fn settings_load(path: tauri::State<'_, SettingsPath>) -> Result<Appearance, String> {
    let path = path.0.clone();
    crate::background(move || {
        Config::load(&path)
            .map(Appearance::from_config)
            .map_err(|error| error.to_string())
    })
    .await
}

/// The system font database, loaded once per process.
fn font_database() -> &'static fontdb::Database {
    static DATABASE: std::sync::OnceLock<fontdb::Database> = std::sync::OnceLock::new();
    DATABASE.get_or_init(|| {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        database
    })
}

/// Every installed monospace family, sorted for the settings picker.
pub fn monospace_families(database: &fontdb::Database) -> Vec<String> {
    let mut families: Vec<String> = database
        .faces()
        .filter(|face| face.monospaced)
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
        .collect();
    families.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    families.dedup();
    families
}

/// The picker loads this on demand: scanning system fonts is too slow for the
/// first frame.
#[tauri::command]
pub async fn terminal_fonts() -> Result<Vec<String>, String> {
    crate::background(move || {
        let families = monospace_families(font_database());
        if families.is_empty() {
            Err("No se encontraron fuentes monoespaciadas instaladas.".into())
        } else {
            Ok(families)
        }
    })
    .await
}

#[tauri::command]
pub async fn settings_save(
    path: tauri::State<'_, SettingsPath>,
    appearance: Appearance,
) -> Result<(), String> {
    let path = path.0.clone();
    crate::background(move || {
        let _write = config_write_lock()?;
        let mut config = Config::load(&path).map_err(|error| error.to_string())?;
        appearance.apply(&mut config)?;
        config.save(&path).map_err(|error| error.to_string())
    })
    .await
}

#[tauri::command]
pub async fn settings_save_theme(
    path: tauri::State<'_, SettingsPath>,
    name: String,
    custom: Option<Theme>,
    original: Option<String>,
) -> Result<Vec<Theme>, String> {
    let path = path.0.clone();
    crate::background(move || {
        let _write = config_write_lock()?;
        let mut config = Config::load(&path).map_err(|error| error.to_string())?;
        apply_theme(&mut config, name, custom, original.as_deref())?;
        config.save(&path).map_err(|error| error.to_string())?;
        Ok(config.themes)
    })
    .await
}

#[tauri::command]
pub fn settings_import(text: String) -> Result<Appearance, String> {
    if text.len() > 64 * 1024 {
        return Err("La configuración supera los 64 KiB".into());
    }
    let imported: Config = toml::from_str(&text).map_err(|error| error.to_string())?;
    let mut config = Config::default();
    Appearance::from_config(imported).apply(&mut config)?;
    Ok(Appearance::from_config(config))
}

#[tauri::command]
pub fn settings_export(appearance: Appearance) -> Result<String, String> {
    let mut config = Config::default();
    appearance.apply(&mut config)?;
    toml::to_string_pretty(&Appearance::from_config(config)).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_picker_lists_sorted_monospace_families() {
        let database = font_database();
        let families = monospace_families(database);
        // Every CI runner and desktop ships at least one monospace family.
        assert!(!families.is_empty());
        let mut sorted = families.clone();
        sorted.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        assert_eq!(families, sorted);
        assert_eq!(
            families.len(),
            families
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        );
    }

    #[test]
    fn prompt_listing_and_tab_preferences_round_trip() {
        let old = settings_import(String::new()).expect("legacy settings");
        assert!(!old.desktop.terminal_context && !old.desktop.listing_icons);

        let settings = settings_import(
            "[desktop]\nterminal_context = true\nlisting_icons = true\nprompt_host = true\nprompt_hide_git = true\nprompt_user = true\nprompt_time = true\nprompt_hide_directory = true\nprompt_symbol = 'colon'\nvertical_tabs = true\ntab_close_left = true".into(),
        )
        .expect("terminal settings");
        let exported = settings_export(settings).expect("export");
        let restored = settings_import(exported).expect("reimport");
        assert!(restored.desktop.terminal_context && restored.desktop.listing_icons);
        assert!(restored.desktop.prompt_host && restored.desktop.prompt_hide_git);
        assert!(restored.desktop.prompt_user && restored.desktop.prompt_time);
        assert!(restored.desktop.prompt_hide_directory);
        assert_eq!(
            restored.desktop.prompt_symbol,
            weft_config::PromptSymbol::Colon
        );
        assert!(restored.desktop.vertical_tabs && restored.desktop.tab_close_left);
    }

    #[test]
    fn language_and_editor_close_shortcut_round_trip() {
        let portable = settings_import(
            "[desktop]\nlanguage = 'en'\n[desktop.shortcuts]\nclose_file = 'F2'".into(),
        )
        .expect("import");
        let config = settings_import(settings_export(portable).expect("export")).expect("reimport");
        assert_eq!(config.desktop.language, weft_config::DesktopLanguage::En);
        assert_eq!(config.desktop.shortcuts.close_file, "F2");
    }

    #[test]
    fn portable_appearance_round_trips_and_preserves_unrelated_config() {
        let mut config = Config::default();
        config.terminal.shell = Some("custom-shell".into());
        config.agent.provider = Some("custom-provider".into());
        let original = settings_import(
            "[terminal]\nfont_size = 21\n[desktop]\nfont_family = 'Cascadia Mono'\ncursor = 'bar'\ndensity = 'compact'\n[desktop.shortcuts]\nsearch = 'KeyS'\ncopy = 'KeyX'\nsave_file = 'F2'\n[agent]\nprovider = 'ignored'".into(),
        ).expect("portable appearance");
        let text = settings_export(original).expect("export");
        assert!(!text.contains("agent") && !text.contains("shell"));
        settings_import(text)
            .expect("import")
            .apply(&mut config)
            .expect("apply");
        assert_eq!(config.terminal.font_size, 21);
        assert_eq!(config.desktop.cursor, weft_config::Cursor::Bar);
        assert_eq!(config.desktop.shortcuts.search, "KeyS");
        assert_eq!(config.desktop.shortcuts.copy, "KeyX");
        assert_eq!(config.desktop.shortcuts.save_file, "F2");
        assert_eq!(config.desktop.shortcuts.reopen_tab, "KeyT");
        assert_eq!(config.terminal.shell.as_deref(), Some("custom-shell"));
        assert_eq!(config.agent.provider.as_deref(), Some("custom-provider"));
    }

    #[test]
    fn custom_theme_and_explorer_visibility_survive_export_and_reload() {
        let text = "[terminal]\ntheme = 'My theme'\n[desktop]\nshow_explorer = true\nfollow_system_theme = true\n[[themes]]\nname = 'My theme'\n[themes.terminal]\nbackground = '#23193f'\n[themes.normal]\nred = '#ff002c'";
        let appearance = settings_import(text.into()).expect("custom appearance");
        let portable = settings_export(appearance).expect("export custom theme");
        let config: Config = toml::from_str(&portable).expect("reload exported settings");
        assert_eq!(config.terminal.theme, "My theme");
        assert!(config.desktop.show_explorer);
        assert!(config.desktop.follow_system_theme);
        assert_eq!(config.themes[0].terminal.background, "#23193f");
        assert_eq!(config.themes[0].normal.red, "#ff002c");
        assert!(settings_import(portable.replace("#23193f", "#oops")).is_err());
        assert!(settings_import(portable.replace("My theme", "weft-dark")).is_err());
        assert!(settings_import(portable.replace("My theme", "weft-ocean")).is_ok());
    }

    #[test]
    fn legacy_appearance_keeps_its_terminal_palette_and_new_window_preferences_round_trip() {
        let old = "[terminal]\ntheme = 'weft-light'\n[desktop]\nfollow_system_theme = true";
        let appearance = settings_import(old.into()).expect("legacy settings");
        assert_eq!(appearance.terminal.theme, "weft-light");
        assert!(appearance.desktop.follow_system_theme);
        assert_eq!(
            appearance.desktop.window_palette,
            weft_config::WindowPalette::Dark
        );
        assert!(!appearance.desktop.use_terminal_accent);
        let new = format!("{old}\nwindow_palette = 'light'\nuse_terminal_accent = true");
        let exported =
            settings_export(settings_import(new).expect("new settings")).expect("export");
        let appearance = settings_import(exported).expect("reimport");
        assert_eq!(appearance.terminal.theme, "weft-light");
        assert_eq!(
            appearance.desktop.window_palette,
            weft_config::WindowPalette::Light
        );
        assert!(appearance.desktop.use_terminal_accent);
    }

    #[test]
    fn opacity_defaults_to_opaque_and_survives_export_and_import() {
        // Legacy settings without an opacity entry stay fully opaque.
        let appearance = settings_import(String::new()).expect("legacy appearance");
        assert_eq!(appearance.terminal.opacity, 100);
        let exported = settings_export(appearance).expect("export");
        let appearance = settings_import(exported).expect("reimport");
        assert_eq!(appearance.terminal.opacity, 100);
        let portable = settings_export(
            settings_import("[terminal]\ntheme = 'weft-dark'\nopacity = 55".into())
                .expect("custom opacity"),
        )
        .expect("export");
        let appearance = settings_import(portable).expect("reimport");
        assert_eq!(appearance.terminal.opacity, 55);
    }

    #[test]
    fn application_theme_scope_survives_export_and_import() {
        let appearance = settings_import(String::new()).expect("legacy appearance");
        assert_eq!(
            appearance.desktop.theme_scope,
            weft_config::ThemeScope::Terminal
        );
        let text = "[terminal]\ntheme = 'weft-light'\n[desktop]\ntheme_scope = 'application'\nfollow_system_theme = true";
        let appearance = settings_import(text.into()).expect("whole app theme");
        let exported = settings_export(appearance).expect("export");
        let restored = settings_import(exported).expect("reimport");
        assert_eq!(restored.terminal.theme, "weft-light");
        assert_eq!(
            restored.desktop.theme_scope,
            weft_config::ThemeScope::Application
        );
        assert!(restored.desktop.follow_system_theme);
    }

    #[test]
    fn selecting_a_theme_preserves_other_settings_and_custom_themes() {
        let mut config: Config = toml::from_str(
            "[terminal]\nfont_size = 21\n[desktop]\nshow_explorer = true\n[[themes]]\nname = 'Existing'",
        )
        .expect("existing settings");
        apply_theme(&mut config, "weft-light".into(), None, None).expect("built-in theme");
        assert_eq!(config.terminal.theme, "weft-light");
        assert_eq!(config.terminal.font_size, 21);
        assert!(config.desktop.show_explorer);
        assert_eq!(config.themes[0].name, "Existing");

        let custom = Theme {
            name: "New".into(),
            ..Theme::default()
        };
        apply_theme(&mut config, custom.name.clone(), Some(custom), None).expect("custom theme");
        assert_eq!(config.terminal.theme, "New");
        assert_eq!(config.themes.len(), 2);
        assert!(apply_theme(&mut config, "missing".into(), None, None).is_err());
        assert_eq!(config.terminal.theme, "New");
    }

    #[test]
    fn imports_report_invalid_options_and_conflicting_shortcuts() {
        for text in [
            "[terminal]\nfont_size = 99",
            "[terminal]\ntheme = 'missing'",
            "[desktop]\ncursor = 'missing'",
            "[desktop.shortcuts]\nsearch = 'KeyT'",
            "[desktop.shortcuts]\nsearch = 'KeyC'",
        ] {
            assert!(settings_import(text.into()).is_err(), "{text}");
        }
    }
}
