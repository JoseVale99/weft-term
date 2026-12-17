use crate::{Message, terminal::Screen};
use iced::{
    Color, Font, Point, Rectangle, Renderer, Size, Theme, mouse,
    widget::{
        canvas::{self, Frame},
        pane_grid::Pane,
    },
};
use weft_term::{Color as Ink, Wide};

use crate::workspace::{Palette, Preferences};
pub(crate) fn metrics(p: &Preferences) -> (f32, f32, f32) {
    let (padding, scale) = match p.density {
        0 => (8., 1.25),
        2 => (16., 1.7),
        _ => (12., 1.45),
    };
    (p.advance, (f32::from(p.font) * scale).ceil(), padding)
}
fn color(ink: Ink, fallback: Color, p: &Palette) -> Color {
    match ink {
        Ink::Default => fallback,
        Ink::Rgb(r, g, b) => Color::from_rgb8(r, g, b),
        Ink::Indexed(i @ 0..=15) => p.ansi[i as usize],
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
fn dimensions(size: Size, font: &Preferences) -> (usize, usize) {
    let (width, height, padding) = metrics(font);
    (
        ((size.width - padding * 2.) / width + 0.0001) as usize,
        ((size.height - padding * 2.) / height) as usize,
    )
}
pub struct Surface<'a> {
    pub screen: &'a Screen,
    pub id: Pane,
    pub active: bool,
    pub palette: &'a Palette,
    pub prefs: &'a Preferences,
    pub blink: bool,
    pub direct_input: Option<std::cell::Cell<bool>>,
}
#[derive(Default)]
pub struct Pointer {
    start: Option<usize>,
    command: bool,
    shift: bool,
    forwarded: Option<mouse::Button>,
    scroll_pixels: f32,
}
impl Surface<'_> {
    fn link(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<&crate::links::Link> {
        let pos = cursor.position_in(bounds)?;
        let (width, height, padding) = metrics(self.prefs);
        if pos.x < padding || pos.y < padding {
            return None;
        }
        let x = ((pos.x - padding) / width) as usize;
        let y = ((pos.y - padding) / height) as usize;
        let cols = self.screen.term.grid.cols();
        if x >= cols {
            return None;
        }
        self.screen
            .links()
            .iter()
            .find(|l| l.cells.contains(&(y * cols + x)))
    }
}
impl canvas::Program<Message> for Surface<'_> {
    type State = Pointer;
    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.command && self.link(bounds, cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        // A normal key at the live edge doesn't change any visible state
        // until the PTY responds. Let that output drive the next frame.
        if self.active
            && let Some(direct) = &self.direct_input
        {
            match event {
                iced::Event::Keyboard(key @ iced::keyboard::Event::KeyPressed { .. }) => {
                    if direct.get()
                        && let iced::keyboard::Event::KeyPressed {
                            key: iced::keyboard::Key::Character(_),
                            modifiers,
                            text: Some(text),
                            ..
                        } = key
                        && modifiers.is_empty()
                        && self.screen.queue_live_text(text)
                    {
                        return Some(canvas::Action::capture());
                    }
                    // Queue remaining keys in this view synchronously. Falling back
                    // to the asynchronous subscription here can reorder keystrokes.
                    direct.set(false);
                    return Some(
                        canvas::Action::publish(Message::Keyboard(key.clone())).and_capture(),
                    );
                }
                iced::Event::Mouse(
                    mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. },
                )
                | iced::Event::Touch(iced::touch::Event::FingerPressed { .. })
                | iced::Event::Window(
                    iced::window::Event::Unfocused | iced::window::Event::FileDropped(_),
                ) => direct.set(false),
                _ => {}
            }
        }
        let grid = &self.screen.term.grid;
        let (width, height, padding) = metrics(self.prefs);
        match event {
            iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                state.shift = m.shift();
                state.command = m.command() && !m.alt() && !m.shift()
            }
            iced::Event::Window(iced::window::Event::Unfocused) => *state = Pointer::default(),
            _ => {}
        }
        let drag = &mut state.start;
        let (cols, rows) = dimensions(bounds.size(), self.prefs);
        if let iced::Event::Mouse(event) = event {
            if let Some(pos) = cursor.position_from(bounds.position()) {
                let y = (((pos.y - padding) / height) as usize).min(grid.rows() - 1);
                let x = (((pos.x - padding) / width).round() as usize).min(grid.cols());
                let cell = y * grid.cols() + x;
                let inside = cursor.is_over(bounds);
                let mode = self.screen.term.mouse();
                if state.command
                    && matches!(event, mouse::Event::ButtonPressed(mouse::Button::Left))
                    && let Some(link) = self.link(bounds, cursor)
                {
                    *drag = None;
                    return Some(
                        canvas::Action::publish(Message::OpenUrl(link.url.clone())).and_capture(),
                    );
                }
                // Finish a press on its original target even when Shift changes mid-drag.
                let releasing =
                    matches!(event,mouse::Event::ButtonReleased(b) if Some(*b)==state.forwarded);
                let live = mode.active() && self.screen.offset == 0;
                if releasing
                    || (live
                        && inside
                        && drag.is_none()
                        && !state.shift
                        && !matches!(event, mouse::Event::ButtonReleased(_)))
                {
                    let (code, release) = match event {
                        mouse::Event::ButtonPressed(mouse::Button::Left) => {
                            state.forwarded = Some(mouse::Button::Left);
                            (0, false)
                        }
                        mouse::Event::ButtonReleased(mouse::Button::Left) => {
                            state.forwarded = None;
                            (0, true)
                        }
                        mouse::Event::ButtonPressed(mouse::Button::Right) => {
                            state.forwarded = Some(mouse::Button::Right);
                            (2, false)
                        }
                        mouse::Event::ButtonReleased(mouse::Button::Right) => {
                            state.forwarded = None;
                            (2, true)
                        }
                        mouse::Event::CursorMoved { .. }
                            if mode.any || (mode.drag && state.forwarded.is_some()) =>
                        {
                            (
                                if state.forwarded == Some(mouse::Button::Right) {
                                    34
                                } else if state.forwarded.is_some() {
                                    32
                                } else {
                                    35
                                },
                                false,
                            )
                        }
                        mouse::Event::WheelScrolled { delta } => {
                            state.scroll_pixels = 0.;
                            let dy = match delta {
                                mouse::ScrollDelta::Lines { y, .. }
                                | mouse::ScrollDelta::Pixels { y, .. } => *y,
                            };
                            (if dy > 0. { 64 } else { 65 }, false)
                        }
                        _ => return None,
                    };
                    let col = (((pos.x - padding) / width) as usize).min(grid.cols() - 1) + 1;
                    let data = if mode.sgr {
                        format!(
                            "\x1b[<{code};{col};{}{}",
                            y + 1,
                            if release { 'm' } else { 'M' }
                        )
                        .into_bytes()
                    } else {
                        vec![
                            27,
                            91,
                            77,
                            if release { 35 } else { code + 32 },
                            (col + 32).min(255) as u8,
                            (y + 33).min(255) as u8,
                        ]
                    };
                    return Some(canvas::Action::publish(Message::Mouse(
                        self.id,
                        data,
                        !matches!(event, mouse::Event::CursorMoved { .. }),
                    )));
                }
                let msg = match event {
                    mouse::Event::ButtonPressed(mouse::Button::Left) if inside => {
                        *drag = Some(cell);
                        Some(Message::Select(self.id, cell, cell))
                    }
                    mouse::Event::CursorMoved { .. } if drag.is_some() => {
                        drag.map(|a| Message::Select(self.id, a, cell))
                    }
                    mouse::Event::ButtonReleased(mouse::Button::Left) => {
                        *drag = None;
                        None
                    }
                    mouse::Event::ButtonPressed(mouse::Button::Right) if inside => Some(
                        Message::Open(crate::Panel::ClipboardAt(self.id, cursor.position()?)),
                    ),
                    _ => None,
                };
                if let Some(msg) = msg {
                    return Some(canvas::Action::publish(msg));
                }
            }
            if matches!(event, mouse::Event::ButtonReleased(_)) {
                state.forwarded = None;
                *drag = None;
            }
        }

        let msg = match event {
            iced::Event::Window(iced::window::Event::RedrawRequested(_))
                if cols >= 2 && rows >= 1 && (cols, rows) != (grid.cols(), grid.rows()) =>
            {
                Message::Resize(self.id, cols, rows)
            }
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let rows = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => {
                        state.scroll_pixels = 0.;
                        ((y.abs() * 3.).ceil() * y.signum()) as isize
                    }
                    mouse::ScrollDelta::Pixels { y, .. } => {
                        if state.scroll_pixels * y < 0. {
                            state.scroll_pixels = 0.;
                        }
                        state.scroll_pixels += y;
                        let rows = (state.scroll_pixels / height) as isize;
                        state.scroll_pixels -= rows as f32 * height;
                        rows
                    }
                };
                if rows == 0 {
                    return None;
                }
                Message::Scroll(self.id, rows)
            }
            _ => return None,
        };
        Some(canvas::Action::publish(msg))
    }
    fn draw(
        &self,
        _: &Self::State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let grid = &self.screen.term.grid;
        let (width, height, padding) = metrics(self.prefs);
        let p = self.palette;
        let family = crate::typography::font(&self.prefs.family);
        let mut layers = vec![self.screen.cache.draw(renderer, bounds.size(), |frame| {
            for y in 0..grid.rows() {
                let row = self.screen.visible_row(y);
                let top = padding + y as f32 * height;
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
                    let left = padding + x as f32 * width;
                    let mut fg = color(cell.fg, p.fg, p);
                    let mut bg = color(cell.bg, p.base, p);
                    if cell.attrs.reverse {
                        std::mem::swap(&mut fg, &mut bg);
                    }
                    if cell.bg != Ink::Default || cell.attrs.reverse {
                        frame.fill_rectangle(
                            Point::new(left, top),
                            Size::new((end - x) as f32 * width, height),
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
                                ..family
                            };
                            frame.fill_text(canvas::Text {
                                content: cells[..=last].iter().map(|c| c.ch).collect(),
                                position: Point::new(left, top),
                                color: fg,
                                font,
                                size: f32::from(self.prefs.font).into(),
                                shaping: crate::typography::TERMINAL_SHAPING,
                                ..Default::default()
                            });
                        }
                        if cell.attrs.underline {
                            frame.fill_rectangle(
                                Point::new(left, top + height - 2.),
                                Size::new((end - x) as f32 * width, 1.),
                                fg,
                            )
                        }
                    }
                    x = end;
                }
            }
            for link in self.screen.links() {
                for y in link.cells.start / grid.cols()..=(link.cells.end - 1) / grid.cols() {
                    let start = link.cells.start.saturating_sub(y * grid.cols());
                    let end = (link.cells.end - y * grid.cols()).min(grid.cols());
                    frame.fill_rectangle(
                        Point::new(
                            padding + start as f32 * width,
                            padding + (y + 1) as f32 * height - 2.,
                        ),
                        Size::new((end - start) as f32 * width, 1.),
                        p.accent,
                    );
                }
            }
        })];
        if self.screen.selection.is_some() {
            let mut frame = Frame::new(renderer, bounds.size());
            for (y, range) in self.screen.selected_rows() {
                frame.fill_rectangle(
                    Point::new(
                        padding + range.start as f32 * width,
                        padding + y as f32 * height,
                    ),
                    Size::new(range.len() as f32 * width, height),
                    Color { a: 0.25, ..p.fg },
                );
            }
            layers.push(frame.into_geometry());
        }
        let alpha = cursor_alpha(self.active, self.prefs.cursor == 2);
        if alpha > 0.0
            && self.blink
            && self.screen.selection.is_none()
            && grid.cursor_visible
            && self.screen.offset == 0
            && self.screen.error.is_none()
        {
            let mut frame = Frame::new(renderer, bounds.size());
            let c = grid.cursor();
            let (w, h) = match self.prefs.cursor {
                1 => (2., height),
                2 => (width, height),
                _ => (width, 2.),
            };
            let cursor = Rectangle {
                x: padding + c.x as f32 * width,
                y: padding + (c.y + 1) as f32 * height - h,
                width: w,
                height: h,
            };
            // The PTY can still report the old grid size during a split.
            if let Some(rect) = cursor.intersection(&Rectangle::with_size(bounds.size())) {
                frame.fill_rectangle(
                    rect.position(),
                    rect.size(),
                    Color {
                        a: alpha,
                        ..p.accent
                    },
                );
            }
            layers.push(frame.into_geometry());
        }
        layers
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shift_and_scrollback_keep_mouse_tracking_local() {
        use canvas::Program;
        use iced::keyboard::{Event, Modifiers};
        let (_, id) = iced::widget::pane_grid::State::new(());
        let mut screen = Screen::new();
        screen.feed(b"\x1b[?1002h\x1b[?1006h");
        let p = &crate::workspace::catalog()[0];
        let prefs = Preferences::default();
        let dispatch = |screen: &Screen, state: &mut Pointer, event: iced::Event| {
            Surface {
                screen,
                id,
                active: true,
                palette: p,
                prefs: &prefs,
                blink: true,
                direct_input: None,
            }
            .update(
                state,
                &event,
                Rectangle::with_size(Size::new(696., 528.)),
                mouse::Cursor::Available(Point::new(40., 40.)),
            )
            .and_then(|a| a.into_inner().0)
        };
        let mut state = Pointer::default();
        let shift = iced::Event::Keyboard(Event::ModifiersChanged(Modifiers::SHIFT));
        let plain = iced::Event::Keyboard(Event::ModifiersChanged(Modifiers::empty()));
        let down = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let up = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert!(matches!(
            dispatch(&screen, &mut state, down.clone()),
            Some(Message::Mouse(..))
        ));
        dispatch(&screen, &mut state, shift.clone());
        assert!(matches!(
            dispatch(&screen, &mut state, up.clone()),
            Some(Message::Mouse(..))
        ));
        assert!(matches!(
            dispatch(&screen, &mut state, down.clone()),
            Some(Message::Select(..))
        ));
        dispatch(&screen, &mut state, plain);
        assert!(dispatch(&screen, &mut state, up).is_none());
        screen.offset = 1;
        assert!(matches!(
            dispatch(&screen, &mut state, down),
            Some(Message::Select(..))
        ));
    }
    #[test]
    fn right_click_opens_a_menu_without_pasting() {
        use canvas::Program;
        let (_, id) = iced::widget::pane_grid::State::new(());
        let screen = Screen::new();
        let surface = Surface {
            screen: &screen,
            id,
            active: true,
            palette: &crate::workspace::catalog()[0],
            prefs: &Preferences::default(),
            blink: true,
            direct_input: None,
        };
        let pos = Point::new(240., 140.);
        let msg = surface
            .update(
                &mut Pointer::default(),
                &iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
                Rectangle::new(Point::new(200., 100.), Size::new(696., 528.)),
                mouse::Cursor::Available(pos),
            )
            .unwrap()
            .into_inner()
            .0;
        assert!(
            matches!(msg,Some(Message::Open(crate::Panel::ClipboardAt(target,at))) if target==id && at==pos)
        );
    }

    #[test]
    fn ansi_colors_and_viewport() {
        let p = &crate::workspace::catalog()[0];
        assert_eq!(
            color(Ink::Indexed(196), p.fg, p),
            Color::from_rgb8(255, 0, 0)
        );
        assert_eq!(
            color(Ink::Indexed(255), p.fg, p),
            Color::from_rgb8(238, 238, 238)
        );
        assert_eq!(
            dimensions(
                Size::new(696., 528.),
                &Preferences {
                    font: 14,
                    advance: 8.4,
                    ..Default::default()
                }
            ),
            (80, 24)
        );
        assert_eq!(
            dimensions(Size::new(744., 552.), &Preferences::default()),
            (80, 24)
        );
    }
}

fn cursor_alpha(active: bool, block: bool) -> f32 {
    let opacity = if active { 0.8 } else { 0.0 };
    if block { opacity * 0.48 } else { opacity }
}

#[test]
fn inactive_cursor_is_hidden_and_block_keeps_text_visible() {
    assert_eq!(cursor_alpha(false, false), 0.0);
    assert_eq!(cursor_alpha(false, true), 0.0);
    assert_eq!(cursor_alpha(true, false), 0.8);
    assert!((cursor_alpha(true, true) - 0.384).abs() < 0.001);
}

#[test]
fn trackpad_accumulates_fractional_rows_before_scrolling() {
    use canvas::Program;
    let (_, id) = iced::widget::pane_grid::State::new(());
    let mut screen = Screen::new();
    screen.feed(&[b'\n'; 200]);
    let prefs = Preferences::default();
    let surface = Surface {
        screen: &screen,
        id,
        active: true,
        palette: &crate::workspace::catalog()[0],
        prefs: &prefs,
        blink: true,
        direct_input: None,
    };
    let mut state = Pointer::default();
    let mut wheel = |y| {
        surface
            .update(
                &mut state,
                &iced::Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Pixels { x: 0., y },
                }),
                Rectangle::with_size(Size::new(700., 500.)),
                mouse::Cursor::Available(Point::new(50., 50.)),
            )
            .and_then(|a| a.into_inner().0)
    };
    let half = metrics(&prefs).1 / 2.;
    assert!(wheel(half).is_none());
    assert!(matches!(wheel(half), Some(Message::Scroll(_, 1))));
    assert!(wheel(-half).is_none());
    assert!(matches!(wheel(-half * 3.), Some(Message::Scroll(_, -2))));
}

#[test]
fn focused_text_queues_once_without_requesting_an_extra_frame() {
    use canvas::Program;
    use iced::keyboard::{Event, Key, Modifiers, key};
    let (_, id) = iced::widget::pane_grid::State::new(());
    let mut screen = Screen::new();
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    screen.input = Some(std::sync::Arc::new(tx));
    let mut surface = Surface {
        screen: &screen,
        id,
        active: true,
        palette: &crate::workspace::catalog()[0],
        prefs: &Preferences::default(),
        blink: true,
        direct_input: Some(true.into()),
    };
    let event = iced::Event::Keyboard(Event::KeyPressed {
        key: Key::Character("e".into()),
        modified_key: Key::Character("é".into()),
        physical_key: key::Physical::Code(key::Code::KeyE),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("é".into()),
        repeat: false,
    });
    let dispatch = |surface: &Surface<'_>| {
        surface.update(
            &mut Pointer::default(),
            &event,
            Rectangle::with_size(Size::new(700., 500.)),
            mouse::Cursor::Unavailable,
        )
    };
    let (msg, _, status) = dispatch(&surface).expect("key captured").into_inner();
    assert!(msg.is_none());
    assert_eq!(status, iced::event::Status::Captured);
    assert_eq!(rx.try_recv().unwrap(), "é".as_bytes());
    surface.active = false;
    assert!(dispatch(&surface).is_none());
    surface.active = true;
    let mut shortcut = event.clone();
    if let iced::Event::Keyboard(Event::KeyPressed { modifiers, .. }) = &mut shortcut {
        *modifiers = Modifiers::CTRL;
    }
    let first = surface.update(
        &mut Pointer::default(),
        &shortcut,
        Rectangle::with_size(Size::new(700., 500.)),
        mouse::Cursor::Unavailable,
    );
    // A queued control key and the following text must use the same FIFO,
    // even when both events arrive before the next application update.
    for action in [first, dispatch(&surface)] {
        let (message, _, status) = action.expect("queued key").into_inner();
        assert!(matches!(message, Some(Message::Keyboard(_))));
        assert_eq!(status, iced::event::Status::Captured);
    }
    assert!(rx.try_recv().is_err());
}
