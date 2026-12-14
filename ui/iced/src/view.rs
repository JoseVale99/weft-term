use crate::{App, Message, Message::*, Panel, Win, render::Surface, workspace::Palette as Colors};
use iced::{
    Center, Color, Element, Fill, Font,
    widget::{
        button, canvas, column, container, mouse_area,
        pane_grid::{self, Axis, PaneGrid},
        pick_list, row, scrollable, slider, space, svg, text, text_input,
    },
    window,
};
type El<'a> = Element<'a, Message>;
type Icon = &'static [u8];
macro_rules! icon {
    ($file:literal) => {
        include_bytes!(concat!("../icons/", $file, ".svg")) as Icon
    };
}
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
        let p = self.palette();
        let fg = p.fg;
        let muted = p.muted;
        let accent = p.accent;
        let current = self.tab().current();
        let top = container(
            row![
                control(icon!("x"), "", muted, Window(Win::Exit)),
                button(label("−", muted, 16))
                    .padding([3, 9])
                    .style(style(fg, false))
                    .on_press(Window(Win::Min)),
                control(icon!("square"), "", muted, Window(Win::Max)),
                space().width(6),
                container(glyph(icon!("square-terminal"), p.base, 16))
                    .padding(5)
                    .style(move |_| container::background(accent).border(iced::border::rounded(6))),
                label(" Weft", fg, 14).font(Font {
                    weight: iced::font::Weight::Semibold,
                    ..Default::default()
                }),
                mouse_area(space().height(42).width(Fill))
                    .on_press(Window(Win::Move))
                    .on_double_click(Window(Win::Max)),
                control(icon!("search"), "Buscar", fg, Open(Panel::Search)),
                control(icon!("columns-2"), "Dividir", fg, Open(Panel::Split)),
                control(icon!("ellipsis"), "", fg, Open(Panel::Menu))
            ]
            .padding([2, 12])
            .spacing(4)
            .align_y(Center),
        )
        .style(paint(alpha(p.panel, 0.85)));
        let mut items = column![].spacing(3);
        for (i, t) in self.tabs.iter().enumerate() {
            let selected = self.index == i;
            let name = if self.prefs.sidebar {
                t.name()
            } else {
                (i + 1).to_string()
            };
            let tab = button(
                label(name, if selected { accent } else { fg }, 13)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(style(fg, selected))
            .width(Fill)
            .padding([9, 10])
            .on_press(Switch(i));
            let mut entry = row![tab].align_y(Center);
            if self.prefs.sidebar && self.tabs.len() > 1 {
                entry = entry.push(control(icon!("x"), "", muted, CloseTab(i)))
            }
            items = items.push(entry);
        }
        let mut tools = column![].spacing(7);
        for (ic, name, msg) in [
            (icon!("rotate-ccw"), "Reabrir pestaña", Reopen),
            (icon!("sparkles"), "Asistente", Open(Panel::Assistant)),
            (
                icon!("chart-no-axes-column"),
                "Consumo de IA",
                Open(Panel::Usage),
            ),
            (icon!("settings"), "Ajustes", Open(Panel::Settings)),
        ] {
            let c = if name == "Reabrir pestaña" && self.closed.is_empty() {
                alpha(muted, 0.45)
            } else {
                muted
            };
            tools = tools.push(control(
                ic,
                if self.prefs.sidebar { name } else { "" },
                c,
                msg,
            ));
        }
        let mut tabs = column![].spacing(9);
        if self.prefs.sidebar {
            tabs = tabs
                .push(
                    row![
                        label("  Sesiones", muted, 12),
                        space().width(Fill),
                        control(icon!("plus"), "", fg, New),
                        control(icon!("panel-left-close"), "", muted, Sidebar)
                    ]
                    .align_y(Center),
                )
                .push(label("  Abiertas", muted, 12))
        } else {
            tabs = tabs
                .push(control(icon!("panel-left"), "", fg, Sidebar))
                .push(control(icon!("plus"), "", fg, New))
        }
        let sidebar = container(
            tabs.push(scrollable(items).height(Fill))
                .push(line(fg))
                .push(tools),
        )
        .padding([10, 9])
        .width(if self.prefs.sidebar { 208 } else { 48 })
        .height(Fill)
        .style(paint(alpha(p.panel, 0.72)));
        let mut crumbs = row![
            container(mono(shorten(&current.directory, 60), muted))
                .clip(true)
                .width(Fill)
        ]
        .align_y(Center)
        .spacing(6);
        if !current.branch.is_empty() {
            crumbs = crumbs
                .push(glyph(icon!("git-branch"), accent, 14))
                .push(mono(&current.branch, accent))
        }
        crumbs = crumbs
            .push(control(
                icon!("folder-open"),
                "Cambios locales",
                muted,
                Open(Panel::Changes),
            ))
            .push(control(
                icon!("panel-right"),
                "Panel derecho",
                muted,
                Open(Panel::History),
            ));
        let context = container(crumbs)
            .padding([8, 12])
            .style(paint(alpha(p.panel, 0.38)));
        let grid = PaneGrid::new(&self.tab().panes, |id, s, _| {
            let active = id == self.tab().active;
            let mut header = row![
                mono(
                    if active {
                        "Terminal"
                    } else {
                        "Terminal dividida"
                    },
                    muted
                ),
                space().width(Fill)
            ]
            .align_y(Center)
            .spacing(6);
            if let Some(reason) = &s.error {
                header = header.push(label(reason, accent, 11))
            } else if s.offset > 0 {
                header = header.push(
                    button(label(format!("Historial · {}  ↓", s.offset), accent, 11))
                        .style(style(fg, false))
                        .on_press(Scroll(id, -(s.offset as isize))),
                )
            } else if active {
                header = header.push(label("●  En foco", accent, 11))
            }
            header = header.push(control(icon!("x"), "", muted, Close(id)));
            let head = container(header)
                .padding([2, 8])
                .style(paint(alpha(p.panel, 0.8)));
            let edge = container(space().height(2).width(Fill)).style(paint(if active {
                accent
            } else {
                alpha(muted, 0.13)
            }));
            let surface = canvas(Surface {
                screen: s,
                id,
                active,
                palette: p,
                prefs: &self.prefs,
                blink: self.blink || self.panel.is_some(),
            })
            .width(Fill)
            .height(Fill);
            let mut pane = column![edge, head, line(fg), surface];
            if self.prefs.context && active && !s.directory.is_empty() {
                let mut tags = row![chip(icon!("folder"), &shorten(&s.directory, 43), fg, fg)]
                    .spacing(6)
                    .align_y(Center);
                if !s.branch.is_empty() {
                    tags = tags.push(chip(icon!("git-branch"), &s.branch, p.ansi[2], fg))
                }
                if !s.node.is_empty() {
                    tags = tags.push(chip(icon!("hexagon"), &s.node, p.ansi[2], fg))
                }
                pane = pane.push(line(fg)).push(
                    container(tags)
                        .width(Fill)
                        .clip(true)
                        .padding([6, 8])
                        .style(paint(alpha(p.panel, 0.63))),
                );
            }
            pane_grid::Content::new(pane).style(move |_| container::Style {
                border: iced::Border {
                    width: 1.,
                    color: alpha(fg, 0.052),
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .on_click(Focus)
        .on_resize(7, Drag)
        .spacing(5)
        .min_size(124.);
        let count = self.tab().panes.len();
        let footer = container(
            row![
                label(format!("Terminal  ·  {}", p.label), muted, 12),
                space().width(Fill),
                label(
                    format!("{count} {}", if count == 1 { "panel" } else { "paneles" }),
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
        .style(paint(alpha(p.panel, 0.58)));
        let content = column![context, line(fg), grid, line(fg), footer].width(Fill);
        let mut body = row![
            sidebar,
            container(space().width(1).height(Fill)).style(paint(alpha(fg, 0.06))),
            content
        ]
        .height(Fill);
        if let Some(panel) = self.panel {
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
            Panel::Provider => "Proveedor de IA",
            Panel::Settings => "Ajustes",
            Panel::History => "Bloques",
            Panel::Assistant => "Asistente",
            Panel::Usage => "Consumo de IA",
            Panel::Search => "Buscar en el espacio",
            Panel::Menu => "Espacio de trabajo",
            Panel::Files => "Archivos",
            Panel::Changes => "Cambios locales",
            Panel::Split => "Dividir terminal",
        };
        let head = row![
            label(title, fg, 16),
            space().width(Fill),
            control(icon!("x"), "", muted, Dismiss)
        ]
        .align_y(Center);
        let mut list = column![].spacing(12).width(Fill);
        let mut foot = column![].spacing(8);
        let s = self.tab().current();
        match panel {
            Panel::Split => {
                list = list
                    .push(control(
                        icon!("columns-2"),
                        "A la derecha       Ctrl Shift D",
                        fg,
                        Split(Axis::Vertical),
                    ))
                    .push(control(
                        icon!("rows-2"),
                        "Hacia abajo        Ctrl Shift E",
                        fg,
                        Split(Axis::Horizontal),
                    ));
            }
            Panel::Menu => {
                list = list
                    .push(
                        text_input("Nombre de pestaña", &self.tab().title)
                            .on_input(Title)
                            .padding(7),
                    )
                    .push(row![
                        control(icon!("panel-left"), "Anterior", fg, MoveTab(-1)),
                        control(icon!("panel-right"), "Siguiente", fg, MoveTab(1))
                    ])
                    .push(
                        text_input("Espacio predeterminado", &self.space)
                            .on_input(SpaceName)
                            .padding(7),
                    );
                if !self.spaces.is_empty() {
                    list = list.push(
                        pick_list(self.spaces.as_slice(), Some(&self.space), SpaceName).width(Fill),
                    );
                }
                for (ic, name, msg) in [
                    (icon!("plus"), "Nueva pestaña", New),
                    (icon!("rotate-ccw"), "Reabrir pestaña", Reopen),
                    (
                        icon!("clipboard"),
                        "Copiar terminal",
                        Copy(self.tab().active),
                    ),
                    (icon!("folder"), "Guardar espacio", SaveLayout),
                    (icon!("folder-open"), "Abrir espacio guardado", Restore),
                    (icon!("settings"), "Ajustes", Open(Panel::Settings)),
                ] {
                    list = list.push(control(ic, name, fg, msg))
                }
                list=list.push(label("Se guardan directorios, pestañas y divisiones. Al abrir se crean shells nuevos.",muted,12));
            }
            Panel::Provider => {
                for (index, label_text) in [
                    "Proveedor",
                    "Modelo",
                    "URL base opcional",
                    "Clave de sesión",
                ]
                .iter()
                .enumerate()
                {
                    list = list.push(label(*label_text, muted, 12)).push(
                        text_input("", &self.chat.connection[index])
                            .secure(index == 3)
                            .padding(7)
                            .on_input(move |v| Connection(index, v)),
                    );
                }
                list=list.push(label("Guardar cambia la configuración compartida y reinicia el chat. Una clave vacía quita la clave de sesión para esa URL.",muted,12)).push(control(icon!("check"),"Guardar proveedor",accent,SaveConnection)).push(control(icon!("hexagon"),"Probar configuración guardada",fg,Probe));
            }
            Panel::Settings => {
                list = list.push(control(
                    icon!("sparkles"),
                    "Proveedor de IA",
                    accent,
                    Open(Panel::Provider),
                ));
                list = list
                    .push(label("Tipografía", muted, 13))
                    .push(
                        pick_list(
                            crate::typography::families(),
                            Some(&self.prefs.family),
                            Family,
                        )
                        .width(Fill)
                        .text_size(13),
                    )
                    .push(control(
                        icon!("rows-2"),
                        &format!(
                            "Densidad   ·   {}",
                            match self.prefs.density {
                                0 => "Compacta",
                                2 => "Amplia",
                                _ => "Normal",
                            }
                        ),
                        fg,
                        Density,
                    ))
                    .push(label("Tema de terminal", muted, 13))
                    .push(
                        text_input("Tema JSON", &self.theme_data)
                            .on_input(ThemeData)
                            .padding(6)
                            .size(12),
                    )
                    .push(row![
                        control(
                            icon!("clipboard"),
                            "Copiar tema",
                            fg,
                            CopyString(p.export())
                        ),
                        control(icon!("check"), "Aplicar JSON", accent, ApplyTheme)
                    ])
                    .push(
                        pick_list(self.themes.as_slice(), Some(p), |t: Colors| Palette(t.name))
                            .width(Fill)
                            .text_size(13),
                    )
                    .push(
                        iced::widget::Row::with_children(p.ansi.iter().take(8).map(|&c| {
                            container(space().height(21).width(Fill))
                                .style(paint(c))
                                .into()
                        }))
                        .spacing(4),
                    )
                    .push(label(
                        format!("Tamaño de letra   {} px", self.prefs.font),
                        fg,
                        13,
                    ))
                    .push(slider(9..=32, self.prefs.font, Font))
                    .push(label(
                        format!("Opacidad   {:.0} %", self.prefs.opacity * 100.),
                        fg,
                        13,
                    ))
                    .push(slider(
                        10..=100,
                        (self.prefs.opacity * 100.).round() as u16,
                        Opacity,
                    ))
                    .push(control(
                        icon!("square-terminal"),
                        &format!(
                            "Cursor   ·   {}",
                            match self.prefs.cursor {
                                1 => "Barra",
                                2 => "Bloque",
                                _ => "Subrayado",
                            }
                        ),
                        fg,
                        Cursor,
                    ))
                    .push(control(
                        icon!("folder"),
                        if self.prefs.context {
                            "Ocultar contexto"
                        } else {
                            "Mostrar contexto"
                        },
                        fg,
                        Context(!self.prefs.context),
                    ))
                    .push(label(
                        "El prompt del shell se actualiza al abrir una terminal nueva.",
                        muted,
                        12,
                    ))
                    .push(control(
                        icon!("check"),
                        "Guardar ajustes",
                        accent,
                        SaveSettings,
                    ));
            }
            Panel::Changes => {
                list = list.push(control(
                    icon!("folder"),
                    "Archivos",
                    accent,
                    Open(Panel::Files),
                ));
                for change in self.changes.iter().take(300) {
                    list = list.push(label(change, fg, 12).font(Font::MONOSPACE))
                }
                if self.changes.len() > 300 {
                    list = list.push(label("Se muestran los primeros 300 cambios", muted, 12))
                }
            }
            Panel::History => {
                list = list.push(control(
                    icon!("folder"),
                    "Archivos",
                    accent,
                    Open(Panel::Files),
                ));
                for block in s
                    .term
                    .blocks
                    .iter()
                    .rev()
                    .filter(|b| !b.command.is_empty())
                    .take(80)
                {
                    list = list
                        .push(label(
                            format!("{}  ·  {}", block.status_label(), block.cwd),
                            muted,
                            11,
                        ))
                        .push(
                            button(label(&block.command, fg, 13).font(Font::MONOSPACE))
                                .style(style(fg, false))
                                .on_press(CopyString(block.command.clone())),
                        )
                        .push(line(fg));
                }
                list = list.push(label(
                    "Pulsa un comando para copiarlo. Los bloques requieren integración del shell.",
                    muted,
                    12,
                ));
            }
            Panel::Files => {
                list = list.push(label(
                    shorten(&self.file_root.to_string_lossy(), 44),
                    muted,
                    12,
                ));
                if let Some(doc) = &self.document {
                    list = list
                        .push(label(doc.path.display().to_string(), fg, 12))
                        .push(row![
                            control(icon!("check"), "Guardar", accent, SaveFile),
                            control(
                                icon!("rotate-ccw"),
                                if doc.dirty { "Descartar" } else { "Volver" },
                                muted,
                                DiscardFile
                            )
                        ])
                        .push(
                            iced::widget::text_editor(&doc.content)
                                .font(Font::MONOSPACE)
                                .size(13)
                                .height(380)
                                .on_action(EditFile),
                        )
                } else {
                    list = list.push(
                        text_input("Buscar archivos y pulsar Intro", &self.file_query)
                            .padding(8)
                            .on_input(FileQuery)
                            .on_submit(FindFiles),
                    );
                    for path in &self.files {
                        let name = path
                            .strip_prefix(&self.file_root)
                            .unwrap_or(path)
                            .to_string_lossy();
                        list = list.push(control(
                            if path.is_dir() {
                                icon!("folder")
                            } else {
                                icon!("clipboard")
                            },
                            &shorten(&name, 38),
                            fg,
                            File(path.clone()),
                        ));
                    }
                }
            }
            Panel::Search => {
                list = list.push(
                    text_input("Texto en las terminales…", &self.query)
                        .size(14)
                        .padding(9)
                        .id("entry")
                        .on_input(Query),
                );
                if !self.query.is_empty() {
                    let mut count = 0;
                    let needle = self.query.to_lowercase();
                    'outer: for (i, t) in self.tabs.iter().enumerate() {
                        for (&id, s) in t.panes.iter() {
                            let g = &s.term.grid;
                            for n in (0..g.history_len() + g.rows()).rev() {
                                let offset = g.history_len().saturating_sub(n);
                                let value = g.view_line(n.saturating_sub(g.history_len()), offset);
                                if value.to_lowercase().contains(&needle) {
                                    list = list.push(
                                        button(label(
                                            format!("{}   ·   {}", t.name(), value),
                                            fg,
                                            12,
                                        ))
                                        .style(style(accent, false))
                                        .on_press(Jump(i, id, offset)),
                                    );
                                    count += 1;
                                    if count == 60 {
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    }
                    if count == 0 {
                        list = list.push(label("Sin coincidencias", muted, 13))
                    }
                }
            }
            Panel::Assistant => {
                list = list.push(control(
                    icon!("settings"),
                    "Proveedor de IA",
                    accent,
                    Open(Panel::Provider),
                ));
                let ready = crate::chat::Chat::provider();
                match ready {
                    Ok(provider) => {
                        list = list.push(label(
                            format!("{}  ·  {}", provider.model, provider.base_url),
                            muted,
                            12,
                        ))
                    }
                    Err(e) => {
                        list = list.push(label(e, accent, 13)).push(label(
                            crate::workspace::config().display().to_string(),
                            muted,
                            12,
                        ))
                    }
                };
                list=list.push(control(icon!("folder"),if self.chat.tools{"Desactivar herramientas"}else{"Activar herramientas"},accent,ToggleTools))
.push(label(if self.chat.tools{"Las herramientas pueden compartir archivos, comandos y salida con el proveedor. Cada orden requiere aprobación."}else{"Solo chat. Cambiar de modo inicia otra conversación."},muted,12));
                for (q, a) in &self.chat.turns {
                    list = list
                        .push(label(q, accent, 14))
                        .push(label(a, fg, 14))
                        .push(line(fg))
                }
                if let Some(e) = &self.chat.error {
                    list = list.push(label(e, accent, 12))
                }
                foot = foot.push(
                    text_input("Escribe un mensaje…", &self.chat.input)
                        .size(14)
                        .padding(9)
                        .id("entry")
                        .on_input(ChatInput)
                        .on_submit(Send),
                );
                if let Some((command, reason)) = &self.chat.pending {
                    foot = foot
                        .push(label(reason, muted, 12))
                        .push(label(command, fg, 14).font(Font::MONOSPACE))
                        .push(row![
                            control(icon!("x"), "Rechazar", fg, Decide(false)),
                            control(icon!("check"), "Ejecutar", accent, Decide(true))
                        ])
                } else if self.chat.busy {
                    foot = foot.push(control(icon!("x"), "Cancelar", fg, Stop))
                } else {
                    if self.chat.error.is_some() && !self.chat.turns.is_empty() {
                        foot = foot.push(control(icon!("rotate-ccw"), "Reintentar", accent, Retry))
                    }
                    foot = foot.push(row![
                        control(icon!("plus"), "Nuevo chat", muted, ClearChat),
                        space().width(Fill),
                        control(icon!("send-horizontal"), "Enviar", accent, Send)
                    ])
                }
            }
            Panel::Usage => {
                list = list
                    .push(label(
                        format!("{} solicitudes registradas", self.chat.records.len()),
                        fg,
                        15,
                    ))
                    .push(label(
                        format!("Este mes · USD {:.5}", self.chat.monthly as f64 / 1e6),
                        accent,
                        21,
                    ))
                    .push(label(
                        "Estimación solo para modelos con tarifa. Hasta 5.000 registros.",
                        muted,
                        12,
                    ));
                if let Some(e) = &self.chat.error {
                    list = list.push(label(e, accent, 12))
                }
                for record in self.chat.records.iter().take(100) {
                    list = list
                        .push(line(fg))
                        .push(label(
                            format!("{} · {}", record.model, record.status),
                            fg,
                            14,
                        ))
                        .push(label(
                            format!(
                                "{} entrada · {} salida · {} ms",
                                record
                                    .input_tokens
                                    .map_or("—".to_owned(), |x| x.to_string()),
                                record
                                    .output_tokens
                                    .map_or("—".to_owned(), |x| x.to_string()),
                                record.latency_ms
                            ),
                            muted,
                            12,
                        ));
                }
                foot = foot.push(control(
                    icon!("x"),
                    if self.chat.confirm_clear {
                        "Confirmar borrado"
                    } else {
                        "Borrar historial de consumo"
                    },
                    muted,
                    ClearUsage,
                ));
            }
        }
        if !self.notice.is_empty() {
            foot = foot.push(label(&self.notice, accent, 13))
        }
        container(column![head, line(fg), scrollable(list).height(Fill), foot].spacing(15))
            .padding(15)
            .width(332)
            .height(Fill)
            .style(paint(p.panel))
            .into()
    }
}
