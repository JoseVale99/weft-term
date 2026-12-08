//! Built-in color themes.
//!
//! A theme maps the terminal's default colors and the 16 ANSI indexes to RGB.
//! 256-index colors and direct RGB values pass through untouched, because the
//! program that emitted them already chose a color.
//!
//! Themes are defined here instead of in the configuration file so a missing or
//! misspelled name falls back to a known palette and never renders unreadable
//! text.

/// An RGB color.
pub type Rgb = (u8, u8, u8);

/// A palette plus the default foreground and background.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Stable name written in the configuration file.
    pub name: &'static str,
    /// Default text color.
    pub foreground: Rgb,
    /// Default background color.
    pub background: Rgb,
    /// ANSI colors 0 through 15.
    pub palette: [Rgb; 16],
}

/// Default dark theme.
pub const DARK: Theme = Theme {
    name: "weft-dark",
    foreground: (0xd6, 0xd9, 0xe0),
    background: (0x12, 0x15, 0x1a),
    palette: [
        (0x2a, 0x2f, 0x38),
        (0xe0, 0x6c, 0x75),
        (0x98, 0xc3, 0x79),
        (0xe5, 0xc0, 0x7b),
        (0x61, 0xaf, 0xef),
        (0xc6, 0x78, 0xdd),
        (0x56, 0xb6, 0xc2),
        (0xdf, 0xe6, 0xee),
        (0x5c, 0x63, 0x70),
        (0xef, 0x7d, 0x87),
        (0xb3, 0xd8, 0x9c),
        (0xf0, 0xd1, 0x97),
        (0x82, 0xc3, 0xf5),
        (0xd9, 0x9a, 0xe9),
        (0x7f, 0xd1, 0xdb),
        (0xff, 0xff, 0xff),
    ],
};

/// Light theme for bright rooms and projectors.
pub const LIGHT: Theme = Theme {
    name: "weft-light",
    foreground: (0x30, 0x34, 0x3b),
    background: (0xfa, 0xfa, 0xfa),
    palette: [
        (0x30, 0x34, 0x3b),
        (0xc1, 0x3a, 0x44),
        (0x3f, 0x7d, 0x32),
        (0x8a, 0x63, 0x00),
        (0x1f, 0x5f, 0xa8),
        (0x8a, 0x3f, 0xa8),
        (0x0f, 0x76, 0x7d),
        (0xe8, 0xe8, 0xe8),
        (0x6b, 0x70, 0x78),
        (0xdb, 0x50, 0x5a),
        (0x5c, 0x9a, 0x4f),
        (0xa8, 0x7d, 0x00),
        (0x36, 0x7d, 0xc8),
        (0xa8, 0x5a, 0xc6),
        (0x2a, 0x98, 0xa0),
        (0x00, 0x00, 0x00),
    ],
};

/// Deep green workspace with warm text and restrained blue highlights.
pub const FOREST: Theme = Theme {
    name: "weft-forest",
    foreground: (0xda, 0xe7, 0xdf),
    background: (0x10, 0x1c, 0x19),
    palette: [
        (0x20, 0x32, 0x2b),
        (0xee, 0x91, 0x88),
        (0x98, 0xcc, 0x9e),
        (0xde, 0xc2, 0x87),
        (0x89, 0xbc, 0xe3),
        (0xc8, 0xa4, 0xd9),
        (0x82, 0xcf, 0xbc),
        (0xda, 0xe7, 0xdf),
        (0x85, 0xa3, 0x93),
        (0xff, 0xaf, 0xa5),
        (0xb8, 0xe5, 0xb6),
        (0xf3, 0xdc, 0xa7),
        (0xac, 0xd8, 0xf3),
        (0xe0, 0xc3, 0xec),
        (0xa4, 0xe8, 0xd7),
        (0xf2, 0xf7, 0xef),
    ],
};

/// Dark navy workspace with high-contrast text and cool accents.
pub const MIDNIGHT: Theme = Theme {
    name: "weft-midnight",
    foreground: (0xe7, 0xed, 0xf9),
    background: (0x0b, 0x0f, 0x1e),
    palette: [
        (0x19, 0x24, 0x3b),
        (0xf0, 0x98, 0xa3),
        (0x9a, 0xd3, 0xae),
        (0xec, 0xcd, 0x91),
        (0x93, 0xb9, 0xf8),
        (0xc3, 0xaa, 0xf1),
        (0x85, 0xd4, 0xdf),
        (0xd5, 0xdf, 0xf2),
        (0x88, 0x9b, 0xbe),
        (0xff, 0xb2, 0xbc),
        (0xb9, 0xed, 0xca),
        (0xff, 0xe3, 0xb0),
        (0xb8, 0xd4, 0xff),
        (0xdf, 0xcc, 0xff),
        (0xac, 0xed, 0xf1),
        (0xff, 0xff, 0xff),
    ],
};

/// Every theme the binary knows, in the order shown to the user.
pub const BUILTIN: [&Theme; 4] = [&DARK, &LIGHT, &FOREST, &MIDNIGHT];

/// Resolves the active theme, preferring a user-defined one with that name.
///
/// The binary is the only place that knows the configuration, so the engine
/// types stay free of it; the returned reference is leaked once per reload.
pub fn resolve_config(config: &weft_config::Config) -> &'static Theme {
    if let Some(source) = config
        .themes
        .iter()
        .find(|theme| theme.name == config.terminal.theme)
        && let Some(theme) = custom(source)
    {
        return theme;
    }
    resolve(&config.terminal.theme)
}

/// Builds a theme from the configuration, or `None` when a color is invalid.
fn custom(source: &weft_config::Theme) -> Option<&'static Theme> {
    // Empty fields inherit the default dark scheme, so a theme file may
    // override only the colors its author cares about.
    let color = |value: &str| {
        if value.trim().is_empty() {
            None
        } else {
            weft_config::Theme::rgb(value)
        }
    };
    let mut palette = DARK.palette;
    for (slot, value) in palette.iter_mut().zip(
        source
            .normal
            .colors()
            .into_iter()
            .chain(source.bright.colors()),
    ) {
        if let Some(color) = color(value) {
            *slot = color;
        }
    }
    let foreground = color(&source.terminal.foreground).unwrap_or(DARK.foreground);
    let background = color(&source.terminal.background).unwrap_or(DARK.background);
    let theme = Theme {
        name: Box::leak(source.name.clone().into_boxed_str()),
        foreground,
        background,
        palette,
    };
    Some(Box::leak(Box::new(theme)))
}

/// Resolves a configured theme name, falling back to [`DARK`].
///
/// `dark` and `light` are accepted as aliases so a hand-written configuration
/// does not need to know the exact product name.
pub fn resolve(name: &str) -> &'static Theme {
    match name.trim().to_ascii_lowercase().as_str() {
        "weft-light" | "light" => &LIGHT,
        "weft-forest" | "forest" => &FOREST,
        "weft-midnight" | "midnight" => &MIDNIGHT,
        _ => &DARK,
    }
}

/// Names of the built-in themes.
pub fn names() -> Vec<&'static str> {
    BUILTIN.iter().map(|theme| theme.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_aliases_resolve() {
        assert_eq!(resolve("weft-light").name, "weft-light");
        assert_eq!(resolve(" Light ").name, "weft-light");
        assert_eq!(resolve("weft-dark").name, "weft-dark");
        assert_eq!(resolve(" Forest ").name, "weft-forest");
        assert_eq!(resolve("weft-midnight").name, "weft-midnight");
        assert_eq!(resolve("MIDNIGHT").name, "weft-midnight");
        assert_eq!(resolve("nope").name, "weft-dark");
    }

    #[test]
    fn every_palette_has_sixteen_colors() {
        for theme in BUILTIN {
            assert_eq!(theme.palette.len(), 16);
            assert!(names().contains(&theme.name));
        }
    }

    #[test]
    fn dark_and_light_are_readable() {
        let contrast = |a: Rgb, b: Rgb| {
            let luma = |c: Rgb| {
                0.2126 * f64::from(c.0) + 0.7152 * f64::from(c.1) + 0.0722 * f64::from(c.2)
            };
            (luma(a) - luma(b)).abs()
        };
        assert!(contrast(DARK.foreground, DARK.background) > 100.0);
        assert!(contrast(LIGHT.foreground, LIGHT.background) > 100.0);
    }

    #[test]
    fn workspace_themes_keep_text_and_active_tabs_readable() {
        let luminance = |color: Rgb| {
            let channel = |value: u8| {
                let value = f64::from(value) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(color.0) + 0.7152 * channel(color.1) + 0.0722 * channel(color.2)
        };
        let contrast = |foreground: Rgb, background: Rgb| {
            let first = luminance(foreground);
            let second = luminance(background);
            (first.max(second) + 0.05) / (first.min(second) + 0.05)
        };
        for theme in [&FOREST, &MIDNIGHT] {
            assert!(
                contrast(theme.foreground, theme.background) >= 7.0,
                "{}",
                theme.name
            );
            assert!(
                contrast(theme.palette[4], theme.palette[0]) >= 4.5,
                "{}",
                theme.name
            );
            assert!(
                contrast(theme.palette[8], theme.background) >= 4.5,
                "{}",
                theme.name
            );
            assert_eq!(resolve(theme.name).name, theme.name);
        }
    }
}

#[cfg(test)]
mod custom_tests {
    use super::*;

    fn config(theme: &str) -> weft_config::Config {
        let mut config = weft_config::Config::default();
        config.terminal.theme = theme.to_owned();
        config
    }

    fn sample() -> weft_config::Theme {
        weft_config::Theme {
            name: "solar".to_owned(),
            terminal: weft_config::ThemeTerminal {
                background: "#101010".to_owned(),
                foreground: "#e0e0e0".to_owned(),
                cursor: "#e0e0e0".to_owned(),
            },
            normal: weft_config::ThemeGroup {
                black: "#111111".to_owned(),
                red: "#ff0000".to_owned(),
                green: "#00ff00".to_owned(),
                yellow: "#ffff00".to_owned(),
                blue: "#0000ff".to_owned(),
                magenta: "#ff00ff".to_owned(),
                cyan: "#00ffff".to_owned(),
                white: "#ffffff".to_owned(),
            },
            bright: weft_config::ThemeGroup::default(),
            special: weft_config::ThemeSpecial::default(),
        }
    }

    #[test]
    fn a_custom_theme_wins_over_the_builtin_fallback() {
        let mut config = config("solar");
        config.themes.push(sample());
        let theme = resolve_config(&config);
        assert_eq!(theme.name, "solar");
        assert_eq!(theme.foreground, (0xe0, 0xe0, 0xe0));
        assert_eq!(theme.palette[1], (0xff, 0x00, 0x00));
    }

    #[test]
    fn an_unknown_theme_falls_back_to_dark() {
        let theme = resolve_config(&config("missing"));
        assert_eq!(theme.name, DARK.name);
    }
}
