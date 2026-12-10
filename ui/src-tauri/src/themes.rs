//! Shared desktop theme catalog, also consumed by the Svelte interface.

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Palette {
    pub name: String,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub ansi: [[u8; 3]; 16],
}

#[derive(Deserialize)]
struct Preset {
    name: String,
    text: String,
    surface: String,
    ansi: [String; 16],
}

fn rgb(value: &str) -> Result<[u8; 3], String> {
    let digits = value.strip_prefix('#').ok_or("missing color prefix")?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("invalid theme color {value}"));
    }
    let mut result = [0; 3];
    for (index, channel) in result.iter_mut().enumerate() {
        *channel = u8::from_str_radix(&digits[index * 2..index * 2 + 2], 16)
            .map_err(|error| error.to_string())?;
    }
    Ok(result)
}

fn catalog() -> &'static [Palette] {
    static THEMES: OnceLock<Vec<Palette>> = OnceLock::new();
    THEMES.get_or_init(|| {
        let presets: Vec<Preset> = serde_json::from_str(include_str!("../../src/lib/themes.json"))
            .expect("the bundled theme catalog is validated by tests");
        presets
            .into_iter()
            .map(|preset| {
                let mut ansi = [[0; 3]; 16];
                for (target, source) in ansi.iter_mut().zip(&preset.ansi) {
                    *target = rgb(source).expect("bundled ANSI colors are valid RGB");
                }
                Palette {
                    name: preset.name,
                    foreground: rgb(&preset.text).expect("bundled foreground is valid RGB"),
                    background: rgb(&preset.surface).expect("bundled background is valid RGB"),
                    ansi,
                }
            })
            .collect()
    })
}

pub fn resolve(name: &str) -> &'static Palette {
    let themes = catalog();
    themes
        .iter()
        .find(|theme| theme.name == name)
        .unwrap_or_else(|| {
            themes
                .iter()
                .find(|theme| theme.name == "weft-dark")
                .expect("the bundled catalog contains the default theme")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_names_and_valid_complete_palettes() {
        let themes = catalog();
        assert!(themes.len() >= 40);
        let names: std::collections::BTreeSet<_> = themes.iter().map(|theme| &theme.name).collect();
        assert_eq!(themes.len(), names.len());
        assert!(names.iter().any(|name| name.as_str() == "weft-dark"));
        assert_eq!(resolve("unknown").name, "weft-dark");
        assert_eq!(resolve("weft-light").background, [245, 246, 248]);
        let imported = resolve("heritage-mudhif-qir-dark");
        assert_eq!(imported.background, [23, 20, 14]);
        assert_eq!(imported.ansi[1], [240, 126, 110]);
    }

    #[test]
    fn invalid_colors_are_rejected() {
        for invalid in ["red", "#fff", "#gg0000", "#1234567", "#é0000"] {
            assert!(rgb(invalid).is_err());
        }
    }
}
