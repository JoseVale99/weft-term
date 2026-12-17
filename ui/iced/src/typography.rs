use iced::{
    Font, Size,
    advanced::{
        graphics::text as graphics,
        text::{Paragraph, Shaping, Text},
    },
};
use std::sync::OnceLock;

// Auto skips OpenType substitutions for ASCII, including programming operators.
pub const TERMINAL_SHAPING: Shaping = Shaping::Advanced;
pub const OPERATOR_SAMPLE: &str = "->  =>  !=  !==  ===  <=  >=";

// Iced font handles borrow their family for the process lifetime. Keep the
// installed family list once instead of leaking a string on every change.
pub fn families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut names = vec!["Monospace".to_owned()];
        if let Ok(mut system) = graphics::font_system().write() {
            for face in system.raw().db().faces().filter(|f| f.monospaced) {
                if let Some((name, _)) = face.families.first() {
                    names.push(name.clone())
                }
            }
        }
        names.sort();
        names.dedup();
        names
    })
}
pub fn font(family: &str) -> Font {
    families()
        .iter()
        .find(|name| name.as_str() == family && family != "Monospace")
        .map_or(Font::MONOSPACE, |name| Font::with_name(name))
}
pub fn advance(family: &str, size: u16) -> f32 {
    measure("M", font(family), size, TERMINAL_SHAPING)
        .min_width()
        .max(1.)
}
pub fn source_width(text: &str) -> f32 {
    measure(text, Font::MONOSPACE, 13, Shaping::default()).min_width()
}
fn measure(content: &str, font: Font, size: u16, shaping: Shaping) -> graphics::Paragraph {
    graphics::Paragraph::with_text(Text {
        content,
        bounds: Size::new(f32::INFINITY, f32::INFINITY),
        size: f32::from(size).into(),
        font,
        line_height: Default::default(),
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping,
        wrapping: Default::default(),
    })
}

#[test]
fn programming_operators_use_contextual_glyphs_without_moving_cells() {
    assert_eq!(TERMINAL_SHAPING, Shaping::Advanced);
    let Some(family) = families()
        .iter()
        .find(|name| matches!(name.as_str(), "FiraCode Nerd Font Mono" | "Fira Code"))
    else {
        // The optional system font is not installed on every build host.
        return;
    };
    let face = font(family);
    let ids = |p: &graphics::Paragraph| {
        p.buffer()
            .layout_runs()
            .flat_map(|run| run.glyphs.iter().map(|g| g.glyph_id))
            .collect::<Vec<_>>()
    };
    for size in [12, 15, 24] {
        let cell = advance(family, size);
        for op in OPERATOR_SAMPLE.split_whitespace() {
            let shaped = measure(op, face, size, TERMINAL_SHAPING);
            let plain = measure(op, face, size, Shaping::Basic);
            assert_ne!(ids(&shaped), ids(&plain), "{family} {op} at {size}px");
            assert!(
                (shaped.min_width() - cell * op.len() as f32).abs() < 0.01,
                "{op}"
            );
        }
    }
}
