#![forbid(unsafe_code)]
mod render;
mod terminal;

use iced::{
    Center, Color, Element, Fill, Task, Theme, keyboard,
    widget::{
        button, canvas, column, container,
        pane_grid::{self, Axis, Pane, PaneGrid},
        row, space, text,
    },
    window,
};
use render::{BASE, FG, GOLD, MUTED, PANEL, Surface};
use terminal::Screen;

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("Weft · Iced")
        .window_size((1440., 860.))
        .transparent(true)
        .theme(Theme::Dark)
        .style(|app, _| iced::theme::Style {
            background_color: Color {
                a: app.opacity,
                ..BASE
            },
            text_color: FG,
        })
        .subscription(|app: &App| {
            let keyboard = keyboard::listen().map(Message::Keyboard);
            if app.capture {
                iced::Subscription::batch([
                    keyboard,
                    iced::time::every(std::time::Duration::from_secs(4)).map(|_| Message::Capture),
                ])
            } else {
                keyboard
            }
        })
        .run()
}
#[derive(Debug, Clone)]
enum Message {
    Output(Pane, Vec<u8>),
    Ended(Pane, String),
    Focus(Pane),
    Resize(Pane, usize, usize),
    Scroll(Pane, isize),
    Split(Axis),
    Drag(pane_grid::ResizeEvent),
    Close(Pane),
    Keyboard(keyboard::Event),
    Paste(Pane, Option<String>),
    Sidebar,
    Opacity,
    Copy(Pane),
    Capture,
    Save(window::Screenshot),
}
struct App {
    panes: pane_grid::State<Screen>,
    active: Pane,
    sidebar: bool,
    opacity: f32,
    capture: bool,
}
impl App {
    fn new() -> (Self, Task<Message>) {
        let (panes, active) = pane_grid::State::new(Screen::new());
        let mut app = Self {
            panes,
            active,
            sidebar: true,
            opacity: 0.94,
            capture: std::env::args().any(|a| a == "--capture"),
        };
        let mut tasks = vec![
            app.panes
                .get_mut(active)
                .expect("initial pane exists")
                .start(active),
        ];
        if !std::env::args().any(|a| a == "--single") {
            tasks.push(app.split(Axis::Vertical));
            app.active = active;
            tasks.push(app.split(Axis::Horizontal));
            app.active = active;
        }
        (app, Task::batch(tasks))
    }
    fn split(&mut self, axis: Axis) -> Task<Message> {
        if let Some((id, _)) = self.panes.split(axis, self.active, Screen::new()) {
            self.active = id;
            return self.panes.get_mut(id).expect("new pane exists").start(id);
        }
        Task::none()
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Capture => {
                self.capture = false;
                return window::latest()
                    .and_then(window::screenshot)
                    .map(Message::Save);
            }
            Message::Save(shot) => {
                use std::io::Write;
                let result = (|| -> std::io::Result<()> {
                    let mut file = std::fs::File::create_new("weft-preview.ppm")?;
                    write!(file, "P6\n{} {}\n255\n", shot.size.width, shot.size.height)?;
                    let rgb: Vec<_> = shot
                        .rgba
                        .chunks_exact(4)
                        .flat_map(|p| p[..3].iter().copied())
                        .collect();
                    file.write_all(&rgb)
                })();
                if let Err(e) = result {
                    eprintln!("Capture: {e}")
                }
            }
            Message::Output(id, bytes) => {
                if let Some(s) = self.panes.get_mut(id) {
                    s.feed(&bytes)
                }
            }
            Message::Ended(id, error) => {
                if let Some(s) = self.panes.get_mut(id) {
                    s.end(error)
                }
            }
            Message::Resize(id, c, r) => {
                if let Some(s) = self.panes.get_mut(id) {
                    s.resize(c, r)
                }
            }
            Message::Scroll(id, n) => {
                if let Some(s) = self.panes.get_mut(id) {
                    s.scroll(n)
                }
            }
            Message::Focus(id) if self.panes.get(id).is_some() => self.active = id,
            Message::Drag(ev) => self.panes.resize(ev.split, ev.ratio),
            Message::Split(axis) => return self.split(axis),
            Message::Close(id) => {
                if self.panes.len() == 1 {
                    return iced::exit();
                }
                if let Some((_, next)) = self.panes.close(id)
                    && id == self.active
                {
                    self.active = next
                }
            }
            Message::Sidebar => self.sidebar = !self.sidebar,
            Message::Opacity => {
                self.opacity = if self.opacity > 0.96 {
                    0.86
                } else if self.opacity < 0.9 {
                    0.94
                } else {
                    1.
                }
            }
            Message::Copy(id) => {
                if let Some(s) = self.panes.get(id) {
                    let g = &s.term.grid;
                    return iced::clipboard::write(
                        (0..g.rows())
                            .map(|i| g.view_line(i, s.offset))
                            .collect::<Vec<_>>()
                            .join("\n")
                            .trim_end()
                            .to_owned(),
                    );
                }
            }
            Message::Paste(id, Some(value)) => {
                if let Some(s) = self.panes.get_mut(id) {
                    let clean = value
                        .replace('\x1b', "")
                        .replace("\r\n", "\n")
                        .replace('\r', "\n");
                    if s.term.bracketed_paste() {
                        s.write(format!("\x1b[200~{clean}\x1b[201~").into_bytes())
                    } else {
                        s.write(clean.replace('\n', " ").into_bytes())
                    }
                }
            }
            Message::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) => {
                let id = self.active;
                if modifiers.control()
                    && modifiers.shift()
                    && let keyboard::Key::Character(ch) = key.as_ref()
                {
                    match ch.to_ascii_lowercase().as_str() {
                        "v" => return iced::clipboard::read().map(move |v| Message::Paste(id, v)),
                        "c" => return self.update(Message::Copy(id)),
                        "d" => return self.split(Axis::Vertical),
                        "e" => return self.split(Axis::Horizontal),
                        "w" => return self.update(Message::Close(id)),
                        _ => {}
                    }
                }
                let bytes = terminal::encode(key.as_ref(), modifiers, text.as_deref());
                if !bytes.is_empty()
                    && let Some(s) = self.panes.get_mut(id)
                {
                    if s.offset != 0 {
                        s.offset = 0;
                        s.cache.clear()
                    }
                    s.write(bytes)
                }
            }
            _ => {}
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Message> {
        let current = self
            .panes
            .get(self.active)
            .expect("focus tracks an open pane");
        let title = current.term.grid.title.trim();
        let title = if title.is_empty() {
            current.directory.as_str()
        } else {
            title
        };
        let caption = title
            .chars()
            .filter(|ch| !ch.is_control())
            .take(56)
            .collect::<String>();
        let bar = container(
            row![
                action("☰", Message::Sidebar),
                container(text(">_").size(15).color(BASE))
                    .padding([3, 6])
                    .style(|_| container::background(GOLD).border(iced::border::rounded(6))),
                text("Weft").size(16).color(FG),
                text(caption).size(12).color(MUTED),
                space().width(Fill),
                action("Dividir  →", Message::Split(Axis::Vertical)),
                action("Dividir  ↓", Message::Split(Axis::Horizontal)),
                action(
                    &format!("Opacidad  {:.0}%", self.opacity * 100.),
                    Message::Opacity
                )
            ]
            .align_y(Center)
            .spacing(12),
        )
        .padding([8, 14])
        .style(|_| container::background(PANEL));
        let mut ids: Vec<_> = self.panes.iter().map(|(p, _)| *p).collect();
        ids.sort();
        let mut list =
            column![text("SESIONES").color(MUTED).size(11), space().height(8)].spacing(6);
        for (n, &id) in ids.iter().enumerate() {
            let active = id == self.active;
            list = list.push(
                button(
                    text(format!("  >_    Terminal  {}", n + 1))
                        .size(13)
                        .color(if active { GOLD } else { FG }),
                )
                .width(Fill)
                .padding(10)
                .on_press(Message::Focus(id))
                .style(move |_, status| {
                    let bg = if active {
                        iced::color!(0x33374a)
                    } else if status == button::Status::Hovered {
                        PANEL
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(bg.into()),
                        border: iced::border::rounded(6),
                        ..Default::default()
                    }
                }),
            );
        }
        let sidebar = container(
            list.push(space().height(Fill))
                .push(text("Ctrl Shift D    Dividir  →").size(12).color(MUTED))
                .push(text("Ctrl Shift E     Dividir  ↓").size(12).color(MUTED)),
        )
        .width(190)
        .padding([20, 12])
        .style(|_| container::background(Color { a: 0.65, ..PANEL }));
        let grid = PaneGrid::new(&self.panes, |id, s, _| {
            let active = id == self.active;
            let name = ids.iter().position(|p| *p == id).unwrap_or_default() + 1;
            let label = if let Some(reason) = &s.error {
                reason.clone()
            } else if s.offset > 0 {
                format!("Historial   +{}", s.offset)
            } else if active {
                "●  En foco".into()
            } else {
                String::new()
            };
            let head = container(
                row![
                    text(format!("Terminal  {name}")).size(13).color(MUTED),
                    space().width(Fill),
                    text(label).color(GOLD).size(12),
                    action("Copiar", Message::Copy(id)),
                    action("×", Message::Close(id))
                ]
                .align_y(Center)
                .spacing(8),
            )
            .padding([3, 10])
            .style(|_| container::background(PANEL));
            let line = container(space().height(2).width(Fill))
                .style(move |_| container::background(if active { GOLD } else { PANEL }));
            let surface = canvas(Surface {
                screen: s,
                id,
                active,
            })
            .width(Fill)
            .height(Fill);
            pane_grid::Content::new(column![line, head, surface]).style(move |_| container::Style {
                border: iced::Border {
                    width: 1.,
                    color: Color {
                        a: if active { 0.28 } else { 0.15 },
                        ..MUTED
                    },
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .on_click(Message::Focus)
        .on_resize(6, Message::Drag)
        .spacing(5)
        .min_size(105.);
        let mut body = row![];
        if self.sidebar {
            body = body.push(sidebar);
        }
        let footer = container(row![
            text("Terminal    /    Kalamkari Indigo (Dark)")
                .size(12)
                .color(MUTED),
            space().width(Fill),
            text(format!(
                "{} × {}     ·     {} {}",
                current.term.grid.cols(),
                current.term.grid.rows(),
                ids.len(),
                if ids.len() == 1 { "panel" } else { "paneles" }
            ))
            .size(12)
            .color(MUTED)
        ])
        .padding([6, 14])
        .style(|_| container::background(PANEL));
        column![bar, body.push(grid).height(Fill), footer].into()
    }
}
fn action(label: &str, msg: Message) -> Element<'static, Message> {
    button(text(label.to_owned()).size(13).color(FG))
        .padding([5, 8])
        .on_press(msg)
        .style(|_, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(iced::color!(0x323e5c).into()),
                button::Status::Pressed => Some(BASE.into()),
                _ => None,
            },
            border: iced::border::rounded(6),
            ..Default::default()
        })
        .into()
}
