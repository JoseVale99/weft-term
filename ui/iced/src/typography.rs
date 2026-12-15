use iced::{
    Font, Size,
    advanced::{
        graphics::text as graphics,
        text::{Paragraph, Text},
    },
};
use std::sync::OnceLock;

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
    measure("M", font(family), size).max(1.)
}
pub fn source_width(text: &str) -> f32 {
    measure(text, Font::MONOSPACE, 13)
}
fn measure(content: &str, font: Font, size: u16) -> f32 {
    let glyph = graphics::Paragraph::with_text(Text {
        content,
        bounds: Size::new(f32::INFINITY, f32::INFINITY),
        size: f32::from(size).into(),
        font,
        line_height: Default::default(),
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: Default::default(),
        wrapping: Default::default(),
    });
    glyph.min_width()
}
