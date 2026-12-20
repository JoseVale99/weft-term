use crate::{App, Message, Message::*, Panel, Win, render::Surface, workspace::Palette as Colors};
use iced::{
    Center, Color, Element, Fill, Font,
    widget::{
        button, canvas, column, container, mouse_area,
        pane_grid::{self, Axis, PaneGrid},
        pick_list, row, scrollable, slider, space, svg, text, text_input, tooltip,
    },
    window,
};
type El<'a> = Element<'a, Message>;
fn title_bar<'a, R: iced::advanced::Renderer + 'a>(
    content: impl Into<Element<'a, Message, iced::Theme, R>>,
) -> Element<'a, Message, iced::Theme, R> {
    mouse_area(content)
        .on_press(Window(Win::Move))
        .on_double_click(Window(Win::Max))
        .into()
}
type Icon = &'static [u8];
macro_rules! icon {
    ($file:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/icons/",
            $file,
            ".svg"
        )) as Icon
    };
}
mod appearance;
mod assistant;
mod menus;
mod search;
mod tools;
mod usage;
use tools::field;
fn alpha(color: Color, a: f32) -> Color {
    Color { a, ..color }
}
fn glyph<'a>(bytes: Icon, color: Color, size: u32) -> El<'a> {
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}
fn label<'a>(value: impl Into<String>, color: Color, size: u32) -> iced::widget::Text<'a> {
    text(value.into()).size(size).color(color)
}
fn mono<'a>(value: impl Into<String>, color: Color) -> El<'a> {
    label(value, color, 12)
        .font(Font::MONOSPACE)
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}
fn paint(c: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::background(c)
}
fn line<'a>(c: Color) -> El<'a> {
    container(space().width(Fill).height(1))
        .style(paint(alpha(c, 0.055)))
        .into()
}
fn style(c: Color, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let a = match status {
            button::Status::Hovered => 0.12,
            button::Status::Pressed => 0.19,
            _ if active => 0.042,
            _ => 0.,
        };
        button::Style {
            background: Some(alpha(c, a).into()),
            text_color: c,
            border: iced::border::rounded(6),
            ..Default::default()
        }
    }
}
fn control<'a>(icon: Icon, name: &str, c: Color, msg: Message) -> El<'a> {
    let mut inner = row![glyph(icon, c, 15)].align_y(Center).spacing(7);
    if !name.is_empty() {
        inner = inner.push(label(name, c, 13))
    }
    button(inner)
        .padding([6, 7])
        .style(style(c, false))
        .on_press(msg)
        .into()
}
fn chip<'a>(icon: Icon, value: &str, c: Color, bg: Color) -> El<'a> {
    container(
        row![glyph(icon, c, 13), mono(value, c)]
            .spacing(6)
            .align_y(Center),
    )
    .padding([4, 8])
    .style(move |_| container::background(alpha(bg, 0.038)).border(iced::border::rounded(5)))
    .into()
}
// Align the left edge of a branch menu and the right edge of a Node menu.
fn prompt_offset(
    kind: crate::prompt::Kind,
    directory: &str,
    branch: &str,
    node: &str,
    d: &weft_config::Desktop,
) -> f32 {
    let width = |value: &str, limit| {
        if value.is_empty() {
            0.
        } else {
            40. + 7.3 * value.chars().count().min(limit) as f32
        }
    };
    let folder = if d.prompt_hide_directory {
        0.
    } else {
        width(directory, 44)
    };
    let git = if d.prompt_hide_git {
        0.
    } else {
        width(branch, 26)
    };
    match kind {
        crate::prompt::Kind::Command | crate::prompt::Kind::Directory => 0.,
        crate::prompt::Kind::Branch => folder,
        crate::prompt::Kind::Node => (folder + git + width(node, 24) - 318.).max(0.),
    }
}

fn session_numbers(names: &[String], ids: &[u64]) -> Vec<Option<usize>> {
    let mut counts = std::collections::HashMap::new();
    let mut numbers = vec![None; names.len()];
    let mut order: Vec<_> = (0..names.len()).collect();
    order.sort_unstable_by_key(|&i| ids[i]);
    for i in order {
        let name = &names[i];
        let (first, count) = counts.entry(name).or_insert((i, 0));
        *count += 1;
        if *count > 1 {
            numbers[*first] = Some(1);
            numbers[i] = Some(*count);
        }
    }
    numbers
}
fn tip<'a>(
    widget: impl Into<El<'a>>,
    title: impl Into<String>,
    p: &'a Colors,
    position: tooltip::Position,
) -> El<'a> {
    tooltip(widget, label(title, p.fg, 12), position)
        .delay(std::time::Duration::from_millis(550))
        .padding(8)
        .gap(5)
        .style(move |_| menus::popup_style(p))
        .into()
}
fn key_label(code: &str) -> &str {
    match code {
        "ArrowRight" => "→",
        "ArrowDown" => "↓",
        "ArrowUp" => "↑",
        "ArrowLeft" => "←",
        "Comma" => ",",
        "Escape" => "Esc",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        other => other
            .strip_prefix("Key")
            .or_else(|| other.strip_prefix("Digit"))
            .unwrap_or(other),
    }
}
fn split_hint(code: &str, group: &str) -> String {
    format!("{group} {}", key_label(code))
}
fn shorten(s: &str, limit: usize) -> String {
    let safe = s.chars().filter(|c| !c.is_control()).collect::<String>();
    if safe.chars().count() <= limit {
        return safe;
    }
    format!(
        "…{}",
        safe.chars()
            .rev()
            .take(limit.saturating_sub(1))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>()
    )
}
impl App {
    pub fn view(&self) -> El<'_> {
        use iced::mouse::Interaction::*;
        use window::Direction::*;
        let grip = |dir, interaction, w: iced::Length, h: iced::Length| {
            mouse_area(space().width(w).height(h))
                .interaction(interaction)
                .on_press(Window(Win::Resize(dir)))
        };
        let corner = iced::Length::Fixed(11.);
        let edge = iced::Length::Fixed(5.);
        let handles = column![
            row![
                grip(NorthWest, ResizingDiagonallyDown, corner, corner),
                grip(North, ResizingVertically, Fill, edge),
                grip(NorthEast, ResizingDiagonallyUp, corner, corner)
            ],
            row![
                grip(West, ResizingHorizontally, edge, Fill),
                space().width(Fill),
                grip(East, ResizingHorizontally, edge, Fill)
            ]
            .height(Fill),
            row![
                grip(SouthWest, ResizingDiagonallyUp, corner, corner),
                grip(South, ResizingVertically, Fill, edge),
                grip(SouthEast, ResizingDiagonallyDown, corner, corner)
            ]
            .align_y(iced::Bottom)
        ];
        let mut layers = iced::widget::stack![self.workbench()];
        if let Some(kind) = self.menu {
            layers = layers
                .push(
                    mouse_area(space().width(Fill).height(Fill))
                        .on_press(Dismiss)
                        .on_right_press(Dismiss),
                )
                .push(self.action_menu(kind));
        }
        layers = layers.push(handles);
        if let Some(t) = &self.transfer {
            layers = layers.push(self.transfer_dialog(t));
        }
        if self.confirm_restart || self.session_error.is_some() {
            layers = layers.push(self.confirmation_dialog());
        }
        if self.pending_leave.is_some() {
            layers = layers.push(self.unsaved());
        }
        layers.width(Fill).height(Fill).into()
    }
    fn workbench(&self) -> El<'_> {
        let p = self.palette();
        let fg = p.fg;
        let muted = p.muted;
        let accent = p.accent;
        let current = self.tab().current();
        let settings = matches!(
            self.panel,
            Some(Panel::Settings | Panel::Assistant | Panel::Usage | Panel::Provider)
        );
        let vertical = self.prefs.desktop.vertical_tabs;
        let mut items = column![].spacing(3);
        let mut strip = row![].spacing(4).align_y(Center).height(42);
        let names: Vec<_> = self.tabs.iter().map(|t| t.name()).collect();
        let ids: Vec<_> = self.tabs.iter().map(|tab| tab.id).collect();
        let numbers = session_numbers(&names, &ids);
        // Horizontal tabs also appear in the expanded sessions list.
        for vertical in
            std::iter::once(vertical).chain((!vertical && self.prefs.sidebar).then_some(true))
        {
            for (i, name) in names.iter().enumerate() {
                if vertical
                    && self.prefs.sidebar
                    && (i == 0 || self.tabs[i].pinned != self.tabs[i - 1].pinned)
                {
                    items = items.push(
                        container(label(
                            self.tr(if self.tabs[i].pinned {
                                "  Fijadas"
                            } else {
                                "  Abiertas"
                            }),
                            muted,
                            12,
                        ))
                        .padding([3, 0]),
                    );
                }
                let selected = !settings && self.index == i;
                let expanded = !vertical || self.prefs.sidebar;
                let title = if expanded {
                    shorten(name, if numbers[i].is_some() { 15 } else { 20 })
                } else {
                    (i + 1).to_string()
                };
                let mut caption = row![
                    label(title, if selected { accent } else { fg }, 13)
                        .font(Font {
                            weight: iced::font::Weight::Semibold,
                            ..Default::default()
                        })
                        .wrapping(iced::widget::text::Wrapping::None)
                ]
                .align_y(Center)
                .spacing(5);
                if expanded && let Some(n) = numbers[i] {
                    caption = caption.push(label(format!("#{n}"), muted, 11));
                }
                let mut entry = row![].align_y(Center);
                if self.tabs[i].pinned && expanded {
                    entry = entry.push(label(" ◆", accent, 10));
                }
                let position = if vertical {
                    tooltip::Position::Right
                } else {
                    tooltip::Position::Bottom
                };
                let close = || {
                    tip(
                        control(icon!("x"), "", muted, CloseTab(i)),
                        self.tr("Cerrar sesión"),
                        p,
                        position,
                    )
                };
                if expanded && self.prefs.desktop.tab_close_left {
                    entry = entry.push(close())
                }
                let tab = mouse_area(
                    container(caption)
                        .clip(true)
                        .width(Fill)
                        .padding([if vertical { 9 } else { 7 }, 8]),
                )
                .interaction(if self.drag_tab.is_some() {
                    iced::mouse::Interaction::Grabbing
                } else {
                    iced::mouse::Interaction::Grab
                })
                .on_press(PressTab(i))
                .on_double_click(Rename(i))
                .on_right_press(Rename(i))
                .on_middle_press(CloseTab(i));
                let directory = &self.tabs[i].current().directory;
                let hint = if directory.is_empty() {
                    name.clone()
                } else {
                    format!("{name}\n{directory}")
                };
                entry = entry.push(tip(tab, hint, p, position));
                if expanded && !self.prefs.desktop.tab_close_left {
                    entry = entry.push(close())
                }
                let target = self.drop_tab == Some(i);
                let entry = container(entry).style(move |_| {
                    container::background(if selected {
                        alpha(accent, 0.055)
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        iced::border::rounded(7)
                            .width(if target { 1. } else { 0. })
                            .color(accent),
                    )
                });
                let entry = mouse_area(entry.width(if vertical {
                    Fill
                } else {
                    iced::Length::Fixed(
                        (name.chars().take(20).count() as f32 * 8.
                            + 48.
                            + if numbers[i].is_some() { 24. } else { 0. })
                        .min(220.),
                    )
                }))
                .on_enter(HoverTab(i))
                .on_release(DropOnTab(i))
                .on_exit(LeaveTab(i));
                if vertical {
                    items = items.push(entry)
                } else {
                    strip = strip.push(entry)
                }
            }
        }
        let controls = |buttons: &[crate::chrome::Control]| {
            use crate::chrome::Control;
            let mut strip = row![].align_y(Center).spacing(4);
            for item in buttons {
                let widget = match item {
                    Control::Close => control(icon!("x"), "", muted, Window(Win::Exit)),
                    Control::Minimize => button(label("−", muted, 16))
                        .padding([3, 9])
                        .style(style(fg, false))
                        .on_press(Window(Win::Min))
                        .into(),
                    Control::Maximize => control(icon!("square"), "", muted, Window(Win::Max)),
                };
                strip = strip.push(widget);
            }
            strip
        };
        let top = container(
            row![
                controls(&self.controls.left),
                if self.controls.left.is_empty() {
                    space().width(0).into()
                } else {
                    El::from(container(space().width(1).height(32)).style(paint(alpha(fg, 0.09))))
                },
                container(glyph(icon!("square-terminal"), p.base, 16))
                    .padding(5)
                    .style(move |_| container::background(accent).border(iced::border::rounded(6))),
                label(" Weft", fg, 14).font(Font {
                    weight: iced::font::Weight::Semibold,
                    ..Default::default()
                }),
                if vertical {
                    space().width(0).into()
                } else {
                    El::from(scrollable(strip).horizontal().height(42).width(Fill))
                },
                space().height(47).width(if vertical {
                    Fill
                } else {
                    iced::Length::Fixed(35.)
                }),
                control(icon!("plus"), "", muted, New),
                control(icon!("panel-left"), "", muted, Sidebar),
                if settings || self.tabs.is_empty() {
                    row![]
                } else {
                    row![
                        control(
                            icon!("search"),
                            self.tr("Buscar"),
                            muted,
                            Open(Panel::Search)
                        ),
                        control(
                            icon!("columns-2"),
                            self.tr("Dividir"),
                            muted,
                            Open(Panel::Split)
                        ),
                        control(icon!("ellipsis"), "", muted, Open(Panel::Menu))
                    ]
                    .spacing(12)
                },
                if self.controls.right.is_empty() {
                    space().width(0).into()
                } else {
                    El::from(container(space().width(1).height(32)).style(paint(alpha(fg, 0.06))))
                },
                controls(&self.controls.right)
            ]
            .padding([2, 8])
            .spacing(6)
            .align_y(Center),
        )
        .style(paint(alpha(p.panel, 0.85)));
        let top = column![title_bar(top)];
        let mut tools = column![].spacing(12);
        for (ic, name, msg) in [
            (icon!("rotate-ccw"), "Reabrir pestaña", Reopen),
            (icon!("bot"), "Asistente", Open(Panel::Assistant)),
            (icon!("chart-pie"), "Consumo de IA", Open(Panel::Usage)),
            (
                icon!("sliders-horizontal"),
                "Ajustes",
                Open(Panel::Settings),
            ),
        ] {
            if name == "Reabrir pestaña" && self.closed.is_empty() {
                continue;
            }
            if matches!(
                (self.panel, name),
                (Some(Panel::Settings), "Ajustes")
                    | (Some(Panel::Assistant), "Asistente")
                    | (Some(Panel::Usage), "Consumo de IA")
            ) {
                tools = tools.push(
                    button(
                        row![
                            glyph(ic, accent, 16),
                            label(
                                if self.prefs.sidebar {
                                    self.tr(name)
                                } else {
                                    ""
                                },
                                accent,
                                13
                            )
                        ]
                        .spacing(if self.prefs.sidebar { 8 } else { 0 })
                        .align_y(Center),
                    )
                    .width(Fill)
                    .padding(10)
                    .on_press(Dismiss)
                    .style(move |_, _| button::Style {
                        background: Some(alpha(accent, 0.12).into()),
                        border: iced::border::rounded(7),
                        ..Default::default()
                    }),
                );
                continue;
            }
            let action = control(
                ic,
                if self.prefs.sidebar {
                    self.tr(name)
                } else {
                    ""
                },
                muted,
                msg,
            );
            tools = tools.push(if self.prefs.sidebar {
                action
            } else {
                tip(action, self.tr(name), p, tooltip::Position::Right)
            });
        }
        let mut tabs = column![].spacing(9);
        if self.prefs.sidebar {
            tabs = tabs.push(
                row![
                    label(self.tr("  Sesiones"), muted, 12),
                    space().width(Fill),
                    control(icon!("plus"), "", fg, New),
                    control(icon!("panel-left-close"), "", muted, Sidebar)
                ]
                .align_y(Center),
            )
        } else {
            tabs = tabs
                .push(control(icon!("panel-left"), "", fg, Sidebar))
                .push(control(icon!("plus"), "", fg, New))
        }
        let side_scroll = || {
            scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4)
                    .spacing(2),
            )
        };
        tabs = tabs.push(scrollable(items).direction(side_scroll()).height(Fill));
        if self.prefs.sidebar && !self.spaces.is_empty() {
            let mut saved = column![].spacing(2);
            for name in &self.spaces {
                saved = saved.push(tip(
                    control(
                        icon!("folder-open"),
                        &shorten(name, 18),
                        muted,
                        LoadSpace(name.clone()),
                    ),
                    name,
                    p,
                    tooltip::Position::Right,
                ));
            }
            tabs = tabs
                .push(line(fg))
                .push(label(self.tr("  Espacios guardados"), muted, 12))
                .push(
                    scrollable(saved)
                        .direction(side_scroll())
                        .height((self.spaces.len().min(4) * 31) as f32),
                );
        } else if !self.prefs.sidebar {
            let folder = tip(
                control(icon!("folder-open"), "", muted, Sidebar),
                self.tr("Espacios guardados"),
                p,
                tooltip::Position::Right,
            );
            tabs = if vertical {
                tabs.push(folder)
            } else {
                column![folder, space().height(Fill)]
            };
        }
        let sidebar = container(tabs.push(line(fg)).push(tools))
            .padding([10, 6])
            .width(if self.prefs.sidebar { 202 } else { 48 })
            .height(Fill)
            .style(paint(alpha(p.panel, 0.72)));
        if settings {
            return column![
                top,
                line(fg),
                row![
                    sidebar,
                    container(space().width(1).height(Fill)).style(paint(alpha(fg, 0.1))),
                    self.drawer(self.panel.expect("central page"))
                ]
                .height(Fill)
            ]
            .into();
        }
        if self.tabs.is_empty() {
            let empty = container(
                column![
                    label(self.tr("Sin sesiones abiertas"), fg, 19),
                    control(icon!("plus"), self.tr("Nueva pestaña"), accent, New),
                    control(
                        icon!("rotate-ccw"),
                        self.tr("Reabrir pestaña"),
                        muted,
                        Reopen
                    )
                ]
                .spacing(12),
            )
            .center(Fill);
            let mut body = row![sidebar, empty].height(Fill);
            if self.panel == Some(Panel::Files) {
                body = body.push(self.drawer(Panel::Files))
            }
            return column![top, line(fg), body].into();
        }
        use crate::prompt::Kind;
        let compact = self.width < 1050.
            || self.panel.is_some_and(|v| {
                matches!(
                    v,
                    Panel::Files | Panel::Search | Panel::History | Panel::Changes | Panel::Menu
                )
            });
        let mut crumbs = row![
            button(
                container(mono(shorten(&current.directory, 46), muted))
                    .clip(true)
                    .width(Fill)
            )
            .padding(0)
            .style(style(fg, false))
            .on_press(Open(Panel::Files))
        ]
        .align_y(Center)
        .spacing(6);
        let status = self.git.status.as_ref();
        let branch = status.map_or(current.branch.as_str(), |s| s.branch.as_str());
        if !branch.is_empty() {
            crumbs = crumbs.push(tip(
                control(
                    icon!("git-branch"),
                    &shorten(branch, 26),
                    accent,
                    Open(Panel::Prompt(Kind::Branch)),
                ),
                branch,
                p,
                tooltip::Position::Bottom,
            ))
        }
        let changes = self.tr(match status {
            Some(s) if s.dirty => "Cambios locales",
            Some(_) => "Árbol limpio",
            None => "Estado de Git",
        });
        if status.is_some() || !branch.is_empty() {
            crumbs = crumbs.push(tip(
                control(
                    icon!("folder-open"),
                    if compact { "" } else { changes },
                    muted,
                    Open(Panel::Changes),
                ),
                changes,
                p,
                tooltip::Position::Bottom,
            ));
        }
        let open = self.panel == Some(self.last_tool);
        let toggle: El<'_> = if compact {
            control(
                icon!("panel-right"),
                "",
                if open { accent } else { muted },
                self.toggle_tools(),
            )
        } else {
            button(label(
                self.tr("Panel derecho"),
                if open { accent } else { muted },
                13,
            ))
            .padding([6, 10])
            .style(style(accent, open))
            .on_press(self.toggle_tools())
            .into()
        };
        crumbs = crumbs.push(toggle);
        let context = container(crumbs)
            .height(46)
            .align_y(Center)
            .padding([0, 12])
            .style(paint(p.base));
        let mut root = self.tab().panes.layout();
        while let pane_grid::Node::Split { a, .. } = root {
            root = a;
        }
        let primary = match root {
            pane_grid::Node::Pane(id) => Some(*id),
            _ => None,
        };
        let grid = PaneGrid::new(&self.tab().panes, |id, s, _| {
            let active = id == self.tab().active;
            let mut header = row![
                mono(
                    if Some(id) == primary {
                        "Terminal"
                    } else {
                        self.tr("Terminal dividida")
                    },
                    muted
                ),
                space().width(Fill)
            ]
            .align_y(Center)
            .spacing(8);
            if let Some(reason) = &s.error {
                header = header.push(label(self.tr(reason), accent, 11))
            } else if s.directory_fallback {
                header = header.push(label(
                    self.tr("Carpeta no disponible. Se abrió la carpeta de inicio."),
                    accent,
                    11,
                ));
            } else if active && self.terminal_input_enabled() {
                header = header.push(label(self.tr("●  En foco"), accent, 12))
            }
            if self.tab().panes.len() > 1 {
                header = header.push(
                    button(glyph(icon!("x"), muted, 14))
                        .padding(4)
                        .style(style(fg, false))
                        .on_press(Close(id)),
                );
            }
            let head = container(header).padding([3, 8]).style(paint(p.base));
            let edge = container(space().height(2).width(Fill)).style(paint(if active {
                accent
            } else {
                p.base
            }));
            let surface = canvas(Surface {
                screen: s,
                id,
                active: active && self.focused && self.terminal_input_enabled(),
                palette: p,
                prefs: &self.prefs,
                blink: self.blink,
                direct_input: (self.panel.is_none()
                    && self.menu.is_none()
                    && self.transfer.is_none()
                    && self.session_error.is_none()
                    && !self.confirm_restart
                    && self.pending_leave.is_none())
                .then(|| true.into()),
            })
            .width(Fill)
            .height(Fill);
            let mut surface = iced::widget::stack![surface];
            if s.selection.is_some() || s.offset > 0 {
                let mut hints = row![].spacing(12).align_y(Center);
                if s.selection.is_some() {
                    hints = hints.push(label(self.selection_hint(), Color::WHITE, 12));
                }
                if s.offset > 0 {
                    hints = hints.push(
                        button(label(self.history_hint(s.offset), Color::WHITE, 12))
                            .padding(0)
                            .style(style(Color::WHITE, false))
                            .on_press(Scroll(id, -(s.offset as isize))),
                    );
                }
                let badge = container(hints.wrap()).padding([6, 12]).style(|_| {
                    container::background(alpha(Color::BLACK, 0.7)).border(iced::border::rounded(6))
                });
                surface = surface.push(
                    container(badge)
                        .align_right(Fill)
                        .align_bottom(Fill)
                        .padding(12),
                );
            }
            let mut pane = column![edge, head, line(fg)];
            if active && let Some(Panel::Prompt(kind)) = self.panel {
                let offset =
                    prompt_offset(kind, &s.directory, &s.branch, &s.node, &self.prefs.desktop);
                pane = pane.push(iced::widget::stack![
                    surface,
                    mouse_area(space().width(Fill).height(Fill)).on_press(Dismiss),
                    container(self.prompt_menu(kind))
                        .align_bottom(Fill)
                        .align_right(Fill)
                        .max_width(328. + offset)
                        .padding([6, 8])
                ]);
            } else {
                pane = pane.push(surface)
            }
            if self.prefs.context && active && !s.directory.is_empty() {
                let dir = !self.prefs.desktop.prompt_hide_directory;
                let git = !s.branch.is_empty() && !self.prefs.desktop.prompt_hide_git;
                let node = !s.node.is_empty() && self.prefs.desktop.prompt_node;
                if dir || git || node {
                    let tags = iced::widget::responsive(move |size| {
                        let count = usize::from(dir) + usize::from(git) + usize::from(node);
                        let budget = (size.width as usize).saturating_sub(count * 40) / 8;
                        let node_chars = if node {
                            budget.min(s.node.len()).min(budget / count + 3)
                        } else {
                            0
                        };
                        let git_chars = if git {
                            (budget - node_chars)
                                .min(s.branch.len())
                                .min(if dir {
                                    (budget - node_chars) / 2
                                } else {
                                    budget - node_chars
                                })
                                .min(26)
                        } else {
                            0
                        };
                        let dir_chars = (budget - git_chars - node_chars).min(44);
                        let mut tags = row![].spacing(6).align_y(Center);
                        for (show, kind, icon, title, color, limit) in [
                            (
                                dir,
                                Kind::Directory,
                                icon!("folder"),
                                &s.directory,
                                fg,
                                dir_chars,
                            ),
                            (
                                git,
                                Kind::Branch,
                                icon!("git-branch"),
                                &s.branch,
                                p.ansi[2],
                                git_chars,
                            ),
                            (
                                node,
                                Kind::Node,
                                icon!("hexagon"),
                                &s.node,
                                p.ansi[2],
                                node_chars,
                            ),
                        ] {
                            if show {
                                let value = if limit < 3 {
                                    String::new()
                                } else {
                                    shorten(title, limit)
                                };
                                tags = tags.push(
                                    button(chip(icon, &value, color, fg))
                                        .padding(0)
                                        .style(style(accent, false))
                                        .on_press(Open(Panel::Prompt(kind))),
                                );
                            }
                        }
                        tags.into()
                    });
                    pane = pane.push(line(fg)).push(
                        container(tags)
                            .width(Fill)
                            .height(37)
                            .clip(true)
                            .padding([6, 8])
                            .style(paint(alpha(p.panel, 0.63))),
                    );
                }
            }
            pane_grid::Content::new(pane)
        })
        .style(move |theme| {
            let mut g = pane_grid::default(theme);
            g.picked_split = pane_grid::Line {
                color: accent,
                width: 5.,
            };
            g.hovered_split = pane_grid::Line {
                color: alpha(accent, 0.58),
                width: 5.,
            };
            g
        })
        .on_click(Focus)
        .on_resize(7, Drag)
        .spacing(6)
        .min_size(124.);
        let count = self.tab().panes.len();
        let mut footer_items = row![mono(format!("Terminal · {}", p.label), muted)].spacing(12);
        if let crate::updater::State::Ready(_) | crate::updater::State::Installed = &self.updater {
            let title = match (&self.updater, self.prefs.english) {
                (crate::updater::State::Installed, true) => "Restart Weft",
                (crate::updater::State::Installed, false) => "Reinicia Weft",
                (_, true) => "Update available",
                _ => "Actualización disponible",
            };
            footer_items = footer_items.push(
                button(label(title, accent, 12))
                    .padding([0, 4])
                    .style(style(accent, false))
                    .on_press(Open(Panel::Settings)),
            );
        }
        if self.width > 1050. && self.panel.is_none() && !current.links().is_empty() {
            let key = if std::env::consts::OS == "macos" {
                "⌘"
            } else {
                "Ctrl"
            };
            let hint = if self.prefs.english {
                "click to open link"
            } else {
                "clic para abrir enlace"
            };
            footer_items = footer_items.push(label(format!("{key} + {hint}"), accent, 12));
        }
        let footer = container(
            row![
                footer_items,
                space().width(Fill),
                label(
                    format!(
                        "{count} {}",
                        if count == 1 {
                            self.tr("panel")
                        } else {
                            self.tr("paneles")
                        }
                    ),
                    muted,
                    12
                ),
                mouse_area(space().width(12).height(18))
                    .interaction(iced::mouse::Interaction::ResizingDiagonallyDown)
                    .on_press(Window(Win::Resize(window::Direction::SouthEast)))
            ]
            .align_y(Center),
        )
        .padding([4, 9])
        .style(paint(p.base));
        let mut content = column![context, line(fg)].width(Fill);
        if let crate::updater::State::Available(release) = &self.updater {
            let title = if self.prefs.english {
                format!(
                    "Weft {} is available. Open Settings to update",
                    release.tag_name
                )
            } else {
                format!(
                    "Weft {} disponible. Abre Ajustes para actualizar",
                    release.tag_name
                )
            };
            content = content.push(
                button(label(title, p.base, 13))
                    .width(Fill)
                    .padding([7, 12])
                    .style(move |_, _| button::Style {
                        background: Some(accent.into()),
                        ..Default::default()
                    })
                    .on_press(Open(Panel::Settings)),
            );
        }
        let content = content.push(grid).push(line(fg)).push(footer);
        let mut body = row![
            sidebar,
            container(space().width(1).height(Fill)).style(paint(alpha(fg, 0.06))),
            content
        ]
        .height(Fill);
        if let Some(Panel::Prompt(_)) = self.panel {
            return column![top, line(fg), body].into();
        }
        if matches!(self.panel, Some(Panel::Rename | Panel::SaveSpace)) {
            let saving = self.panel == Some(Panel::SaveSpace);
            let (title, hint, input, accept) = if saving {
                (
                    "Guardar espacio",
                    "Guarda las pestañas de este espacio, sus divisiones y directorios. Un nombre existente actualiza ese espacio.",
                    text_input(self.tr("Nombre"), &self.space)
                        .id("workspace-name")
                        .on_input(SpaceName),
                    SaveLayout,
                )
            } else {
                (
                    "Nombre de pestaña",
                    "Un nombre vacío recupera el título del shell.",
                    text_input(self.tr("Nombre"), &self.title_draft)
                        .id("rename")
                        .on_input(DraftTitle),
                    AcceptTitle,
                )
            };
            let mut form = column![
                label(self.tr(title), fg, 19).font(Font {
                    weight: iced::font::Weight::Semibold,
                    ..Default::default()
                }),
                input.on_submit(accept.clone()).padding(10).style(field(p)),
                label(self.tr(hint), muted, 12)
            ]
            .spacing(14);
            if !self.notice.is_empty() {
                form = form.push(label(self.tr(&self.notice), p.ansi[1], 12));
            }
            let actions = row![
                space().width(Fill),
                button(label(self.tr("Cancelar"), fg, 13))
                    .padding([9, 14])
                    .style(style(accent, false))
                    .on_press(Dismiss),
                button(label(self.tr("Guardar"), p.base, 13))
                    .padding([9, 16])
                    .on_press(accept)
                    .style(move |_, state| button::Style {
                        background: Some(
                            alpha(
                                accent,
                                if state == button::Status::Hovered {
                                    0.85
                                } else {
                                    1.
                                }
                            )
                            .into()
                        ),
                        border: iced::border::rounded(8),
                        ..Default::default()
                    })
            ]
            .spacing(10);
            let modal = container(form.push(space().height(2)).push(actions))
                .width(448)
                .padding(24)
                .style(move |_| menus::popup_style(p));
            return iced::widget::stack![
                column![top, line(fg), body],
                iced::widget::opaque(
                    container(modal)
                        .center(Fill)
                        .style(paint(alpha(Color::BLACK, 0.42)))
                )
            ]
            .into();
        }
        if let Some(panel) = self.panel {
            if matches!(
                panel,
                Panel::Files | Panel::Search | Panel::History | Panel::Changes
            ) {
                body = body.push(
                    mouse_area(
                        container(space().width(6).height(Fill)).style(paint(alpha(fg, 0.09))),
                    )
                    .on_press(FileDrag(true))
                    .interaction(iced::mouse::Interaction::ResizingColumn),
                )
            }
            body = body.push(self.drawer(panel))
        }
        column![top, line(fg), body].into()
    }

    fn drawer(&self, panel: Panel) -> El<'_> {
        let p = self.palette();
        let fg = p.fg;
        let muted = p.muted;
        let accent = p.accent;
        let title = match panel {
            Panel::Rename | Panel::SaveSpace | Panel::Prompt(_) | Panel::ClipboardAt(..) => {
                unreachable!("inline panels")
            }
            Panel::Provider => self.tr("Proveedor de IA"),
            Panel::Settings => self.tr("Ajustes"),
            Panel::History => self.tr("Bloques"),
            Panel::Assistant => self.tr("Asistente"),
            Panel::Usage => self.tr("Consumo de IA"),
            Panel::Search => self.tr("Buscar en el espacio"),
            Panel::Menu => self.tr("Espacio de trabajo"),
            Panel::Files => self.tr("Archivos"),
            Panel::Changes => self.tr("Cambios locales"),
            Panel::Split => self.tr("Dividir terminal"),
        };
        let head = row![
            label(title, fg, 16),
            space().width(Fill),
            control(icon!("x"), "", muted, Dismiss)
        ]
        .align_y(Center);
        let mut list = column![].spacing(12).width(Fill);
        let mut foot = column![].spacing(8);
        let width = self.file_width.unwrap_or(332.).clamp(
            308.,
            (self.width - if self.prefs.sidebar { 202. } else { 48. } - 170.).max(308.),
        );
        match panel {
            Panel::Rename | Panel::SaveSpace | Panel::Prompt(_) | Panel::ClipboardAt(..) => {
                unreachable!("inline panels")
            }
            Panel::Split => unreachable!("split is a popup"),
            Panel::Menu => {
                list = list
                    .push(
                        text_input(self.tr("Nombre de pestaña"), &self.tab().title)
                            .on_input(Title)
                            .style(field(p))
                            .padding(7),
                    )
                    .push(row![
                        control(icon!("panel-left"), self.tr("Anterior"), fg, MoveTab(-1)),
                        control(icon!("panel-right"), self.tr("Siguiente"), fg, MoveTab(1))
                    ])
                    .push(
                        text_input(self.tr("Espacio predeterminado"), &self.space)
                            .on_input(SpaceName)
                            .style(field(p))
                            .padding(7),
                    );
                if !self.spaces.is_empty() {
                    list = list.push(
                        pick_list(self.spaces.as_slice(), Some(&self.space), SpaceName)
                            .width(Fill)
                            .style(appearance::selector(p))
                            .menu_style(appearance::choices(p))
                            .text_size(14)
                            .padding(9),
                    );
                }
                for (ic, name, msg) in [
                    (icon!("plus"), self.tr("Nueva pestaña"), New),
                    (icon!("rotate-ccw"), self.tr("Reabrir pestaña"), Reopen),
                    (
                        icon!("clipboard"),
                        self.tr("Copiar terminal"),
                        Copy(self.tab().active),
                    ),
                    (icon!("folder"), self.tr("Archivos"), Open(Panel::Files)),
                    (icon!("folder"), self.tr("Guardar espacio"), SaveLayout),
                    (
                        icon!("folder-open"),
                        self.tr("Abrir espacio guardado"),
                        Restore,
                    ),
                    (
                        icon!("sliders-horizontal"),
                        self.tr("Ajustes"),
                        Open(Panel::Settings),
                    ),
                ] {
                    list = list.push(control(ic, name, fg, msg))
                }
                list=list.push(label(self.tr("Se guardan directorios, pestañas y divisiones. Cada pestaña inicia sus procesos al seleccionarla."),muted,12))
                    .push(line(fg))
                    .push(button(label(self.tr("Importar espacios de Weft 0.1.x"),accent,13)).style(style(accent,false)).on_press_maybe((!self.importing_spaces).then_some(ImportSpaces)))
                    .push(label(self.tr("Conserva los espacios existentes. Cierra la versión anterior antes de importar."),muted,12));
            }
            Panel::Provider => {
                list = list.push(control(
                    icon!("bot"),
                    self.tr("Volver al asistente"),
                    accent,
                    Open(Panel::Assistant),
                ));
                let provider = self.chat.connection[0].as_str();
                let mut options = vec![
                    "openai",
                    "opencode",
                    "openrouter",
                    "groq",
                    "ollama",
                    "custom",
                ];
                if !options.contains(&provider) {
                    options.push(provider);
                }
                list = list.push(label(self.tr("Proveedor"), muted, 12)).push(
                    pick_list(options, Some(provider), |name| {
                        Connection(0, name.to_owned())
                    })
                    .padding(9)
                    .width(Fill)
                    .text_size(14)
                    .style(appearance::selector(p))
                    .menu_style(appearance::choices(p)),
                );
                for (index, label_text) in [
                    self.tr("Modelo"),
                    self.tr("URL base opcional"),
                    self.tr("Clave de sesión"),
                ]
                .iter()
                .enumerate()
                {
                    let index = index + 1;
                    list = list.push(label(*label_text, muted, 12)).push(
                        text_input("", &self.chat.connection[index])
                            .secure(index == 3)
                            .padding(7)
                            .on_input(move |v| Connection(index, v))
                            .style(field(p)),
                    );
                }
                let help = if self.prefs.english {
                    "Saving restarts the chat. Leave the key blank to keep the session key for this URL."
                } else {
                    "Guardar reinicia el chat. Deja la clave en blanco para conservar la clave de sesión de esta URL."
                };
                list = list.push(label(help, muted, 12));
                if self.chat.key_present {
                    list = list.push(control(
                        icon!("x"),
                        if self.prefs.english {
                            "Remove session key and save"
                        } else {
                            "Eliminar clave de sesión y guardar"
                        },
                        accent,
                        SaveConnection(true),
                    ));
                }
                list = list
                    .push(control(
                        icon!("check"),
                        self.tr("Guardar proveedor"),
                        accent,
                        SaveConnection(false),
                    ))
                    .push(control(
                        icon!("hexagon"),
                        self.tr("Probar configuración guardada"),
                        fg,
                        Probe,
                    ));
            }
            Panel::Settings => return self.appearance(),
            Panel::Changes => {
                list = list.push(control(
                    icon!("folder"),
                    self.tr("Archivos"),
                    accent,
                    Open(Panel::Files),
                ));
                for change in self.changes.iter().take(300) {
                    list = list.push(label(change, fg, 12).font(Font::MONOSPACE))
                }
                if self.changes.len() > 300 {
                    list = list.push(label(
                        self.tr("Se muestran los primeros 300 cambios"),
                        muted,
                        12,
                    ))
                }
            }
            Panel::Files => return self.explorer(),
            Panel::History | Panel::Search => {
                return container(
                    column![
                        head,
                        line(fg),
                        self.search_panel(panel),
                        label(self.tr(&self.notice), accent, 12)
                    ]
                    .spacing(10),
                )
                .padding(12)
                .width(width)
                .height(Fill)
                .style(paint(p.panel))
                .into();
            }
            Panel::Assistant => return self.assistant(),
            Panel::Usage => {
                list = list.push(self.usage_report());
                if !self.chat.records.is_empty() {
                    foot = foot.push(control(
                        icon!("x"),
                        if self.chat.confirm_clear {
                            self.tr("Confirmar borrado")
                        } else {
                            self.tr("Borrar historial de consumo")
                        },
                        muted,
                        ClearUsage,
                    ));
                }
            }
        }
        if !self.notice.is_empty() {
            foot = foot.push(label(self.tr(&self.notice), accent, 13))
        }
        if matches!(panel, Panel::Usage | Panel::Provider) {
            let page =
                container(column![head, line(fg), scrollable(list).height(Fill), foot].spacing(20))
                    .padding([26, 34])
                    .max_width(960)
                    .height(Fill);
            return container(page)
                .center_x(Fill)
                .height(Fill)
                .style(paint(p.base))
                .into();
        }
        container(column![head, line(fg), scrollable(list).height(Fill), foot].spacing(15))
            .padding(15)
            .width(if panel == Panel::Changes { width } else { 332. })
            .height(Fill)
            .style(paint(p.panel))
            .into()
    }
}

#[test]
fn split_hints_track_configured_shortcuts() {
    let mut keys = weft_config::Shortcuts::default();
    assert_eq!(split_hint(&keys.split_right, "Ctrl Shift"), "Ctrl Shift →");
    assert_eq!(split_hint(&keys.split_down, "Ctrl Shift"), "Ctrl Shift ↓");
    keys.split_right = "KeyD".into();
    assert_eq!(split_hint(&keys.split_right, "Ctrl Shift"), "Ctrl Shift D");
}

#[test]
fn prompt_menu_anchors_follow_visible_controls() {
    use crate::prompt::Kind;
    let mut desktop = weft_config::Desktop::default();
    let x = prompt_offset(Kind::Branch, "/workspace", "topic", "v20.1.0", &desktop);
    assert!(x > 0.);
    desktop.prompt_hide_directory = true;
    assert_eq!(
        prompt_offset(Kind::Branch, "/workspace", "topic", "v20.1.0", &desktop),
        0.
    );
    assert_eq!(
        prompt_offset(Kind::Node, "/workspace", "topic", "v20.1.0", &desktop),
        0.
    );
}

#[test]
fn session_badges_follow_creation_order_and_only_number_duplicates() {
    let names = ["API", "Tests", "API", "API", "api"].map(String::from);
    assert_eq!(
        session_numbers(&names, &[4, 2, 1, 3, 5]),
        [Some(3), None, Some(1), Some(2), None]
    );
}

#[test]
fn shortcut_labels_are_localized_without_changing_physical_codes() {
    let mut app = App::empty();
    app.prefs.english = false;
    assert_eq!(app.tr("Ctrl Alt Shift"), "Ctrl Alt Mayús");
    assert_eq!(app.tr("Shift"), "Mayús");
    assert_eq!(key_label("KeyD"), "D");
    assert_eq!(key_label("Digit5"), "5");
    assert_eq!(key_label("ArrowRight"), "→");
    assert_eq!(key_label("F10"), "F10");
    app.prefs.english = true;
    assert_eq!(app.tr("Ctrl Alt Shift"), "Ctrl Alt Shift");
    assert_eq!(app.tr("Cerrar sesión"), "Close session");
}

impl App {
    fn selection_hint(&self) -> String {
        format!(
            "{} · {} {} {}",
            self.tr("Selección"),
            self.tr("Clic derecho o"),
            split_hint(&self.prefs.desktop.shortcuts.copy, self.tr("Ctrl Shift")),
            self.tr("para copiar")
        )
    }
    fn history_hint(&self, offset: usize) -> String {
        format!(
            "{} · {offset} {} · {} {} ↓",
            self.tr("Historial"),
            self.tr("líneas"),
            key_label(&self.prefs.desktop.shortcuts.return_live),
            self.tr("volver")
        )
    }
}

#[test]
fn terminal_hints_follow_language_and_remapped_keys() {
    let mut app = App::empty();
    app.prefs.desktop.shortcuts.copy = "KeyY".into();
    app.prefs.desktop.shortcuts.return_live = "Escape".into();
    app.prefs.english = false;
    assert_eq!(
        app.selection_hint(),
        "Selección · Clic derecho o Ctrl Mayús Y para copiar"
    );
    app.prefs.english = true;
    assert_eq!(app.history_hint(12), "History · 12 lines · Esc return ↓");
}

#[cfg(all(test, debug_assertions))]
#[test]
fn title_bar_drags_empty_tab_strip_but_preserves_tab_presses() {
    use iced::advanced::{Layout, Shell, clipboard, layout, widget::Tree};
    use iced::{Event, Point, Rectangle, Size, mouse};
    let tab = mouse_area(space().width(100).height(42)).on_press(PressTab(0));
    let mut bar: Element<'_, Message, iced::Theme, ()> =
        title_bar(scrollable(row![tab]).horizontal().width(Fill).height(42));
    let mut tree = Tree::new(bar.as_widget());
    let size = Size::new(800., 42.);
    let node = bar
        .as_widget_mut()
        .layout(&mut tree, &(), &layout::Limits::new(Size::ZERO, size));
    let mut messages = Vec::new();
    for x in [400., 50.] {
        bar.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Layout::new(&node),
            mouse::Cursor::Available(Point::new(x, 20.)),
            &(),
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &Rectangle::with_size(size),
        );
    }
    assert!(matches!(
        messages.as_slice(),
        [Window(Win::Move), PressTab(0)]
    ));
}
