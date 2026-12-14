use crate::{Message, terminal::Screen};
use iced::{
    Color, Font, Point, Rectangle, Renderer, Size, Theme, mouse,
    widget::{
        canvas::{self, Frame},
        pane_grid::Pane,
    },
};
use weft_term::{Color as Ink, Wide};

pub const FG: Color = iced::color!(0xede3cf);
pub const MUTED: Color = iced::color!(0x9ba4bb);
pub const GOLD: Color = iced::color!(0xeab84a);
pub const BASE: Color = iced::color!(0x141c34);
pub const PANEL: Color = iced::color!(0x1b243f);
const WIDTH: f32 = 8.4;
const HEIGHT: f32 = 20.;
const PAD: f32 = 10.;

fn color(ink: Ink, fallback: Color) -> Color {
    match ink {
        Ink::Default => fallback,
        Ink::Rgb(r, g, b) => Color::from_rgb8(r, g, b),
        Ink::Indexed(i @ 0..=15) => {
            let v: [u32; 16] = [
                0x131a30, 0xf9846c, 0xa9c47f, 0xeac46a, 0x93aaeb, 0xde8fb0, 0x6ec6b6, 0xadaaa6,
                0x8d93a8, 0xf9846c, 0xa9c47f, 0xeac46a, 0x93aaeb, 0xde8fb0, 0x6ec6b6, 0xede3cf,
            ];
            let [_, r, g, b] = v[i as usize].to_be_bytes();
            Color::from_rgb8(r, g, b)
        }
        Ink::Indexed(i @ 16..=231) => {
            let n = i - 16;
            let l = [0, 95, 135, 175, 215, 255];
            let c = |v: u8| l[(v % 6) as usize];
            Color::from_rgb8(c(n / 36), c(n / 6), c(n))
        }
        Ink::Indexed(i) => {
            let gray = 8 + (i - 232) * 10;
            Color::from_rgb8(gray, gray, gray)
        }
    }
}
fn dimensions(size: Size) -> (usize, usize) {
    (
        ((size.width - PAD * 2.) / WIDTH) as usize,
        ((size.height - PAD * 2.) / HEIGHT) as usize,
    )
}
pub struct Surface<'a> {
    pub screen: &'a Screen,
    pub id: Pane,
    pub active: bool,
}
impl canvas::Program<Message> for Surface<'_> {
    type State = ();
    fn update(
        &self,
        _: &mut (),
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let grid = &self.screen.term.grid;
        let (cols, rows) = dimensions(bounds.size());
        let msg = match event {
            iced::Event::Window(iced::window::Event::RedrawRequested(_))
                if cols >= 2 && rows >= 1 && (cols, rows) != (grid.cols(), grid.rows()) =>
            {
                Message::Resize(self.id, cols, rows)
            }
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * 3.,
                    mouse::ScrollDelta::Pixels { y, .. } => y / HEIGHT,
                };
                Message::Scroll(self.id, (lines.abs().ceil() * lines.signum()) as isize)
            }
            _ => return None,
        };
        Some(canvas::Action::publish(msg))
    }
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let grid = &self.screen.term.grid;
        let mut layers = vec![self.screen.cache.draw(renderer, bounds.size(), |frame| {
            for y in 0..grid.rows() {
                let row = grid.view_row(y, self.screen.offset);
                let top = PAD + y as f32 * HEIGHT;
                let mut x = 0;
                while x < row.len() {
                    let cell = row[x];
                    let mut end = x + 1;
                    if cell.wide == Wide::No {
                        while end < row.len()
                            && row[end].wide == Wide::No
                            && row[end].attrs == cell.attrs
                            && cell.fg == row[end].fg
                            && cell.bg == row[end].bg
                        {
                            end += 1
                        }
                    }
                    let left = PAD + x as f32 * WIDTH;
                    let mut fg = color(cell.fg, FG);
                    let mut bg = color(cell.bg, BASE);
                    if cell.attrs.reverse {
                        std::mem::swap(&mut fg, &mut bg);
                    }
                    if cell.bg != Ink::Default || cell.attrs.reverse {
                        frame.fill_rectangle(
                            Point::new(left, top),
                            Size::new((end - x) as f32 * WIDTH, HEIGHT),
                            bg,
                        )
                    }
                    if cell.attrs.dim {
                        fg.a = 0.6
                    }
                    if !cell.attrs.hidden && cell.wide != Wide::Trailing {
                        let cells = &row[x..end];
                        if let Some(last) = cells.iter().rposition(|c| c.ch != ' ') {
                            let font = Font {
                                weight: if cell.attrs.bold {
                                    iced::font::Weight::Bold
                                } else {
                                    iced::font::Weight::Normal
                                },
                                style: if cell.attrs.italic {
                                    iced::font::Style::Italic
                                } else {
                                    iced::font::Style::Normal
                                },
                                ..Font::MONOSPACE
                            };
                            frame.fill_text(canvas::Text {
                                content: cells[..=last].iter().map(|c| c.ch).collect(),
                                position: Point::new(left, top),
                                color: fg,
                                font,
                                size: 14.into(),
                                ..Default::default()
                            });
                        }
                        if cell.attrs.underline {
                            frame.fill_rectangle(
                                Point::new(left, top + 18.),
                                Size::new((end - x) as f32 * WIDTH, 1.),
                                fg,
                            )
                        }
                    }
                    x = end;
                }
            }
        })];
        if self.active
            && grid.cursor_visible
            && self.screen.offset == 0
            && self.screen.error.is_none()
        {
            let mut frame = Frame::new(renderer, bounds.size());
            let c = grid.cursor();
            frame.fill_rectangle(
                Point::new(PAD + c.x as f32 * WIDTH, PAD + c.y as f32 * HEIGHT + 18.),
                Size::new(WIDTH, 2.),
                GOLD,
            );
            layers.push(frame.into_geometry());
        }
        layers
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ansi_colors_and_viewport() {
        assert_eq!(color(Ink::Indexed(196), FG), Color::from_rgb8(255, 0, 0));
        assert_eq!(
            color(Ink::Indexed(255), FG),
            Color::from_rgb8(238, 238, 238)
        );
        assert_eq!(dimensions(Size::new(692., 500.)), (80, 24));
    }
}
