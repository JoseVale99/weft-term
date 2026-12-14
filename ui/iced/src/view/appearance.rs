use super::*;
use iced::widget::column;
use iced::widget::{Row, responsive};

fn surface(c: Color, edge: Color, r: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::background(c).border(iced::border::rounded(r).width(1).color(edge))
}
fn tab<'a>(title: &str, selected: bool, p: &Colors, msg: Message) -> El<'a> {
    let c = p.accent;
    button(label(title, if selected { c } else { p.muted }, 12))
        .padding([6, 10])
        .style(move |_, state| button::Style {
            background: Some(
                alpha(
                    c,
                    if selected {
                        0.05
                    } else if state == button::Status::Hovered {
                        0.08
                    } else {
                        0.
                    },
                )
                .into(),
            ),
            border: iced::border::rounded(6),
            ..Default::default()
        })
        .on_press(msg)
        .into()
}
fn card<'a>(t: &Colors, p: &Colors) -> El<'a> {
    let selected = t.name == p.name;
    let accent = p.accent;
    let base = p.base;
    let edge = alpha(p.fg, 0.018);
    let colors = Row::with_children(t.ansi[1..7].iter().map(|&color| {
        container(space().height(6).width(Fill))
            .style(move |_| container::background(color).border(iced::border::rounded(4)))
            .into()
    }))
    .spacing(4);
    let preview = container(
        column![
            row![mono("~/weft ", t.accent), mono("$ git status", t.fg)],
            mono("working tree clean", t.ansi[2]),
            space().height(5),
            colors
        ]
        .spacing(3),
    )
    .padding(12)
    .height(76)
    .width(Fill)
    .style(surface(t.base, Color::TRANSPARENT, 7.));
    let mut caption = row![
        label(&t.label, p.fg, 12).wrapping(iced::widget::text::Wrapping::None),
        space().width(Fill)
    ]
    .align_y(Center);
    if selected {
        caption = caption.push(glyph(icon!("check"), accent, 14))
    }
    button(column![preview, caption].spacing(11))
        .padding(12)
        .height(128)
        .width(Fill)
        .on_press(Palette(t.name.clone()))
        .style(move |_, state| button::Style {
            background: Some(base.into()),
            border: iced::border::rounded(13)
                .width(if selected { 2 } else { 1 })
                .color(if selected {
                    accent
                } else if state == button::Status::Hovered {
                    alpha(accent, 0.6)
                } else {
                    edge
                }),
            ..Default::default()
        })
        .into()
}
fn visible(t: &Colors, query: &str, filter: usize) -> bool {
    let light = t.base.r * 0.213 + t.base.g * 0.715 + t.base.b * 0.072 > 0.5;
    (match filter {
        1 => !light,
        2 => light,
        3 => t.name == "user-custom",
        _ => true,
    }) && (t.label.to_lowercase().contains(query) || t.name.to_lowercase().contains(query))
}
impl App {
    pub(super) fn appearance(&self) -> El<'_> {
        let p = self.palette();
        let (fg, muted, accent) = (p.fg, p.muted, p.accent);
        let en = self.prefs.english;
        let tr = move |es: &'static str, eng: &'static str| if en { eng } else { es };
        let sections = if en {
            [
                "Themes",
                "Text and cursor",
                "Customize terminal",
                "Tabs",
                "Window",
                "Panes",
                "Keyboard shortcuts",
                "Create theme",
            ]
        } else {
            [
                "Temas",
                "Texto y cursor",
                "Personalizar terminal",
                "Pestañas",
                "Ventana",
                "Paneles",
                "Atajos de teclado",
                "Crear tema",
            ]
        };
        let mut rail = column![
            label(tr("  Ajustes", "  Settings"), muted, 12),
            button(
                row![
                    glyph(icon!("palette"), accent, 16),
                    label(tr("Apariencia", "Appearance"), accent, 13)
                ]
                .align_y(Center)
                .spacing(7)
            )
            .width(Fill)
            .padding(11)
            .on_press(Section(0))
            .style(move |_, _| button::Style {
                background: Some(alpha(accent, 0.046).into()),
                border: iced::border::rounded(6),
                ..Default::default()
            })
        ]
        .spacing(8);
        let mut links = column![].spacing(1);
        for (i, name) in sections.iter().take(6).enumerate() {
            let selected = i == self.section;
            links = links.push(
                button(label(*name, if selected { fg } else { muted }, 12))
                    .padding([5, 8])
                    .width(Fill)
                    .on_press(Section(i))
                    .style(move |_, s| button::Style {
                        background: Some(
                            alpha(
                                accent,
                                if selected {
                                    0.062
                                } else if s == button::Status::Hovered {
                                    0.08
                                } else {
                                    0.
                                },
                            )
                            .into(),
                        ),
                        border: iced::border::rounded(4),
                        ..Default::default()
                    }),
            );
        }
        rail = rail
            .push(container(links).padding(iced::Padding::default().left(26)))
            .push(space().height(4))
            .push(control(icon!("keyboard"), sections[6], muted, Section(6)))
            .push(control(
                icon!("key-round"),
                tr("Proveedor de IA", "AI provider"),
                muted,
                Open(Panel::Provider),
            ));
        let nav = container(rail)
            .padding([20, 12])
            .width(222)
            .height(Fill)
            .style(paint(p.panel));
        let title = label(tr("Apariencia", "Appearance"), fg, 24).font(Font {
            weight: iced::font::Weight::Semibold,
            ..Default::default()
        });
        let dirty = self.prefs != self.saved || p.name == "user-custom";
        let save = button(label(tr("Guardar cambios", "Save changes"), p.base, 12))
            .padding([9, 12])
            .style(move |_, _| button::Style {
                background: Some(alpha(accent, if dirty { 1. } else { 0.17 }).into()),
                border: iced::border::rounded(6),
                ..Default::default()
            })
            .on_press_maybe(dirty.then_some(SaveSettings));
        let header = row![
            title,
            space().width(Fill),
            label(&self.notice, accent, 12),
            save
        ]
        .spacing(12)
        .align_y(Center);
        let edge = alpha(fg, 0.032);
        let language = container(
            row![
                label(tr("Idioma", "Language"), fg, 14),
                space().width(Fill),
                pick_list(
                    ["Español", "English"],
                    Some(tr("Español", "English")),
                    Language
                )
                .width(160)
                .style(move |_, _| pick_list::Style {
                    text_color: fg,
                    placeholder_color: muted,
                    handle_color: muted,
                    background: p.base.into(),
                    border: iced::border::rounded(10).width(1).color(edge)
                })
                .text_size(14)
                .padding([8, 12])
            ]
            .align_y(Center),
        )
        .padding([12, 16])
        .width(Fill)
        .style(surface(p.panel, edge, 12.));
        let mut content = column![].spacing(16).width(Fill);
        match self.section {
            0 => {
                let current = row![
                    label(
                        format!("{} {}", tr("Tema activo:", "Active theme:"), p.label),
                        fg,
                        14
                    ),
                    space().width(Fill),
                    button(label(sections[7], fg, 12))
                        .style(move |_, _| button::Style {
                            border: iced::border::rounded(7).color(edge).width(1),
                            ..Default::default()
                        })
                        .padding([8, 10])
                        .on_press(Section(7))
                ]
                .align_y(Center);
                let mut filters = row![].spacing(2);
                for (i, name) in (if en {
                    ["All", "Dark", "Light", "Custom"]
                } else {
                    ["Todos", "Oscuros", "Claros", "Personalizados"]
                })
                .iter()
                .enumerate()
                {
                    filters = filters.push(tab(name, self.filter == i, p, Filter(i)))
                }
                let search = container(
                    row![
                        glyph(icon!("search"), muted, 16),
                        text_input(tr("Buscar un tema…", "Find a theme…"), &self.theme_search)
                            .on_input(ThemeSearch)
                            .size(14)
                            .style(move |_, _| text_input::Style {
                                background: Color::TRANSPARENT.into(),
                                border: Default::default(),
                                icon: muted,
                                placeholder: muted,
                                value: fg,
                                selection: alpha(accent, 0.3)
                            })
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .width(Fill)
                .padding([6, 10])
                .style(surface(p.panel, edge, 10.));
                let filters = container(filters)
                    .padding(4)
                    .style(surface(p.panel, edge, 9.));
                let bar: El<'_> = if self.width > 1090. {
                    row![search, filters].spacing(12).align_y(Center).into()
                } else {
                    column![search, scrollable(filters).horizontal()]
                        .spacing(8)
                        .into()
                };
                let query = self.theme_search.trim().to_lowercase();
                let gallery = responsive(move |size| {
                    let cols = if size.width >= 700. {
                        3
                    } else if size.width >= 455. {
                        2
                    } else {
                        1
                    };
                    let found = self
                        .themes
                        .iter()
                        .filter(|t| visible(t, &query, self.filter))
                        .collect::<Vec<_>>();
                    let mut cards = column![].spacing(12);
                    if found.is_empty() {
                        cards = cards.push(label(tr("Sin coincidencias", "No matches"), muted, 14))
                    }
                    for group in found.chunks(cols) {
                        let mut row = row![].spacing(12);
                        for t in group {
                            row = row.push(card(t, p))
                        }
                        for _ in group.len()..cols {
                            row = row.push(space().width(Fill))
                        }
                        cards = cards.push(row);
                    }
                    scrollable(
                        container(cards)
                            .padding(iced::Padding::from([4, 6]))
                            .width(Fill),
                    )
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(3).scroller_width(3),
                    ))
                    .height(Fill)
                    .into()
                });
                content = content
                    .push(current)
                    .push(bar)
                    .push(container(gallery).height(380).width(Fill));
            }
            1 => {
                content = content
                    .push(
                        pick_list(
                            crate::typography::families(),
                            Some(&self.prefs.family),
                            Family,
                        )
                        .width(Fill),
                    )
                    .push(label(format!("{} px", self.prefs.font), fg, 14))
                    .push(slider(9..=32, self.prefs.font, Font))
                    .push(control(
                        icon!("square-terminal"),
                        &format!(
                            "Cursor · {}",
                            ["▁", "▏", "█"][usize::from(self.prefs.cursor.min(2))]
                        ),
                        accent,
                        Cursor,
                    ))
            }
            2 => {
                content = content.push(control(
                    icon!("folder"),
                    if self.prefs.context {
                        tr("Ocultar contexto", "Hide context")
                    } else {
                        tr("Mostrar contexto", "Show context")
                    },
                    accent,
                    Context(!self.prefs.context),
                ))
            }
            3 => {
                content = content
                    .push(control(
                        icon!("panel-left"),
                        tr("Alternar barra lateral", "Toggle sidebar"),
                        accent,
                        Sidebar,
                    ))
                    .push(control(
                        icon!("ellipsis"),
                        tr("Gestionar pestañas", "Manage tabs"),
                        fg,
                        Open(Panel::Menu),
                    ))
            }
            4 => {
                content = content
                    .push(label(
                        format!(
                            "{} · {:.0} %",
                            tr("Opacidad", "Opacity"),
                            self.prefs.opacity * 100.
                        ),
                        fg,
                        14,
                    ))
                    .push(slider(
                        10..=100,
                        (self.prefs.opacity * 100.).round() as u16,
                        Opacity,
                    ))
            }
            5 => {
                content = content
                    .push(control(
                        icon!("rows-2"),
                        &format!("{} · {}", tr("Densidad", "Density"), self.prefs.density + 1),
                        accent,
                        Density,
                    ))
                    .push(control(
                        icon!("columns-2"),
                        tr("Dividir panel", "Split pane"),
                        fg,
                        Open(Panel::Split),
                    ))
            }
            6 => {
                for (shortcut, action) in [
                    ("Ctrl Shift T", tr("Nueva pestaña", "New tab")),
                    ("Ctrl Shift D / E", tr("Dividir panel", "Split pane")),
                    ("Ctrl Shift F", tr("Buscar", "Search")),
                    ("Ctrl Shift B", sections[3]),
                    ("Ctrl Shift S", tr("Guardar espacio", "Save workspace")),
                    ("Esc", tr("Volver a la terminal", "Return to terminal")),
                ] {
                    content = content.push(row![
                        label(action, fg, 14),
                        space().width(Fill),
                        mono(shortcut, accent)
                    ])
                }
            }
            _ => {
                content = content
                    .push(text_input("JSON", &self.theme_data).on_input(ThemeData))
                    .push(row![
                        control(
                            icon!("clipboard"),
                            tr("Copiar tema", "Copy theme"),
                            fg,
                            CopyString(p.export())
                        ),
                        control(
                            icon!("check"),
                            tr("Aplicar JSON", "Apply JSON"),
                            accent,
                            ApplyTheme
                        )
                    ])
            }
        }
        let sheet = container(content)
            .padding(iced::Padding::from([26, 27]).top(38))
            .width(Fill)
            .style(surface(p.panel, edge, 16.));
        let legend = container(label(sections[self.section], fg, 14).font(Font {
            weight: iced::font::Weight::Semibold,
            ..Default::default()
        }))
        .padding([0, 4])
        .style(paint(p.panel));
        let body = iced::widget::stack![
            column![space().height(9), sheet],
            container(legend).padding(iced::Padding::default().left(24))
        ];
        let actions = row![
            tab(tr("Importar TOML", "Import TOML"), false, p, ImportToml),
            tab(tr("Exportar TOML", "Export TOML"), false, p, ExportToml)
        ]
        .spacing(15);
        let main = scrollable(
            container(column![header, language, body, space().height(2), actions].spacing(15))
                .width(Fill)
                .padding([24, 40]),
        )
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(3).scroller_width(3),
        ))
        .height(Fill);
        row![
            container(main)
                .width(Fill)
                .height(Fill)
                .style(paint(p.base)),
            container(space().height(Fill).width(1)).style(paint(edge)),
            nav
        ]
        .height(Fill)
        .width(Fill)
        .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_matches_reference_and_filters() {
        let themes = crate::workspace::catalog();
        assert_eq!(themes[0].label, "Carbon");
        assert!(visible(&themes[0], "carb", 1));
        assert!(!visible(&themes[0], "", 2));
        assert!(visible(&themes[3], "paper", 2));
        assert!(!visible(&themes[0], "", 3));
        let p = crate::workspace::Preferences::default();
        let data = crate::workspace::export(&p).unwrap();
        assert_eq!(
            crate::workspace::import(&data, &themes).unwrap().theme,
            p.theme
        );
    }
}
