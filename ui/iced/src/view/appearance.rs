use super::*;
use iced::widget::column;
use iced::widget::{Row, responsive};

#[derive(Clone, PartialEq)]
struct PhysicalKey(String);
impl std::fmt::Display for PhysicalKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(key_label(&self.0))
    }
}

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
        .height(131)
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
        3 => t.is_custom(),
        _ => true,
    }) && (t.label.to_lowercase().contains(query) || t.name.to_lowercase().contains(query))
}
impl App {
    fn segments(
        &self,
        title: &str,
        options: [&str; 3],
        selected: u8,
        choose: fn(u8) -> Message,
    ) -> El<'_> {
        let p = self.palette();
        let mut buttons = row![].spacing(3);
        for (i, name) in options.into_iter().enumerate() {
            buttons = buttons.push(tab(name, i == usize::from(selected), p, choose(i as u8)));
        }
        row![
            label(title, p.fg, 14),
            space().width(Fill),
            container(buttons.wrap())
                .padding(4)
                .style(surface(p.base, alpha(p.fg, 0.1), 8.))
        ]
        .align_y(Center)
        .into()
    }
    fn terminal_preview(&self) -> El<'_> {
        let p = self.palette();
        let prefs = &self.prefs;
        let d = &prefs.desktop;
        let font = crate::typography::font(&prefs.family);
        let (advance, height, pad) = crate::render::metrics(prefs);
        let span = |value: &str, color| {
            label(value, color, prefs.font.into())
                .font(font)
                .shaping(crate::typography::TERMINAL_SHAPING)
                .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(
                    height,
                )))
        };
        let mut sample = column![].width(Fill);
        let mut context = row![].spacing(12);
        let mut badges = row![].spacing(6);
        let mut show = false;
        for (enabled, value, color, badge) in [
            (
                d.prompt_user,
                if prefs.english { "user" } else { "usuario" },
                p.ansi[6],
                false,
            ),
            (
                d.prompt_host,
                if prefs.english { "host" } else { "equipo" },
                p.ansi[6],
                false,
            ),
            (!d.prompt_hide_directory, "▸ ~/projects", p.ansi[6], true),
            (!d.prompt_hide_git, "⑂ main", p.ansi[2], true),
            (d.prompt_time, "15:48", p.fg, false),
            (d.prompt_node, "Node v22.0.0", p.fg, true),
        ] {
            if enabled {
                context = context.push(span(value, color));
                show = true;
                if badge && prefs.context {
                    badges = badges.push(container(mono(value, color)).padding([3, 7]).style(
                        move |_| {
                            container::background(alpha(p.fg, 0.1)).border(iced::border::rounded(5))
                        },
                    ));
                }
            }
        }
        if show {
            sample = sample.push(context.wrap());
        }
        let marker = d.prompt_symbol.text();
        let cmd = if self.section == 2 {
            "ls"
        } else {
            "cargo test"
        };
        sample = sample.push(row![span(marker, p.accent), span(cmd, p.fg)].spacing(advance));
        if self.section == 2 {
            let (folder, file) = if d.listing_icons {
                ("📁 src/", "📄 Cargo.toml")
            } else {
                ("src", "Cargo.toml")
            };
            sample = sample.push(
                row![span(folder, p.ansi[4]), span(file, p.fg)]
                    .align_y(Center)
                    .spacing(18),
            );
        } else {
            sample = sample.push(span("test result: ok", p.ansi[2]));
            sample = sample.push(span(crate::typography::OPERATOR_SAMPLE, p.fg));
        }
        let (w, h) = match prefs.cursor {
            1 => (2., height),
            2 => (advance, height),
            _ => (advance, 2.),
        };
        sample = sample.push(
            row![
                span(marker, p.accent),
                container(space().width(w).height(h)).style(paint(alpha(
                    p.accent,
                    if prefs.cursor == 2 { 0.55 } else { 1. }
                )))
            ]
            .spacing(advance)
            .align_y(iced::Bottom),
        );
        if prefs.context && (!d.prompt_hide_directory || !d.prompt_hide_git || d.prompt_node) {
            sample = sample
                .push(space().height(10))
                .push(line(p.fg))
                .push(space().height(7))
                .push(badges.wrap());
        }
        container(sample)
            .padding(pad)
            .width(Fill)
            .style(surface(Color::TRANSPARENT, alpha(p.fg, 0.15), 9.))
            .into()
    }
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
                if p.is_custom() {
                    "Edit theme"
                } else {
                    "Create theme"
                },
                "Shell and prompt",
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
                if p.is_custom() {
                    "Editar tema"
                } else {
                    "Crear tema"
                },
                "Shell y prompt",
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
            .push(control(
                icon!("square-terminal"),
                sections[8],
                muted,
                Section(8),
            ))
            .push(control(icon!("keyboard"), sections[6], muted, Section(6)))
            .push(control(
                icon!("key-round"),
                tr("Proveedor de IA", "AI provider"),
                muted,
                Open(Panel::Provider),
            ));
        let nav = container(rail)
            .padding([24, 12])
            .width(222)
            .height(Fill)
            .style(paint(p.panel));
        let title = label(tr("Apariencia", "Appearance"), fg, 24).font(Font {
            weight: iced::font::Weight::Semibold,
            ..Default::default()
        });
        let dirty = self.appearance_dirty();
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
            if !dirty && self.outdated_shells() > 0 {
                control(
                    icon!("rotate-ccw"),
                    tr("Reiniciar terminales…", "Restart terminals…"),
                    accent,
                    AskRestart,
                )
            } else {
                space().into()
            },
            label(self.tr(&self.notice), accent, 12),
            save
        ]
        .spacing(12)
        .align_y(Center);
        let edge = alpha(fg, 0.035);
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
                .style(selector(p))
                .menu_style(choices(p))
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
                            .padding(iced::Padding::from([10, 6]))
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
                    .push(container(gallery).height(386).width(Fill));
            }
            1 => {
                content = content
                    .push(
                        iced::widget::combo_box(
                            &self.font_selector,
                            tr("Buscar fuente…", "Find font…"),
                            Some(&self.prefs.family),
                            Family,
                        )
                        .input_style(field(p))
                        .menu_style(choices(p))
                        .size(14)
                        .padding([9, 12])
                        .menu_height(iced::Length::Fixed(290.))
                        .width(Fill),
                    )
                    .push(label(format!("{} px", self.prefs.font), fg, 14))
                    .push(slider(9..=32, self.prefs.font, Font).style(range_style(p)))
                    .push(self.segments(
                        "Cursor",
                        if en {
                            ["Underline", "Bar", "Block"]
                        } else {
                            ["Subrayado", "Barra", "Bloque"]
                        },
                        self.prefs.cursor,
                        Cursor,
                    ));
            }
            8 => {
                let actual = crate::shell::default_shell();
                let actual_name = std::path::Path::new(&actual)
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or(&actual);
                let automatic = crate::shell::Choice {
                    label: format!("{} ({actual_name})", tr("Automática", "Automatic")),
                    value: None,
                };
                let mut available = vec![automatic.clone()];
                available.extend_from_slice(crate::shell::known());
                let selected = if let Some(path) = &self.prefs.shell {
                    available
                        .iter()
                        .find(|option| option.value.as_ref() == Some(path))
                        .cloned()
                        .unwrap_or_else(|| {
                            let custom = crate::shell::Choice {
                                label: tr("Personalizada", "Custom").into(),
                                value: Some(path.clone()),
                            };
                            available.push(custom.clone());
                            custom
                        })
                } else {
                    automatic
                };
                let modes = if en {
                    ["Native shell prompt", "Weft prompt"]
                } else {
                    ["Prompt nativo de la shell", "Prompt de Weft"]
                };
                content = content
                    .push(label(tr("Shell de inicio", "Startup shell"), fg, 14))
                    .push(pick_list(available, Some(selected), |choice| StartupShell(choice.value))
                        .style(selector(p))
                        .menu_style(choices(p))
                        .text_size(14)
                        .padding([9, 12]))
                    .push(text_input(
                        tr("Ruta del ejecutable (opcional)", "Executable path (optional)"),
                        self.prefs.shell.as_deref().unwrap_or_default(),
                    )
                        .on_input(|path| StartupShell(Some(path)))
                        .style(field(p))
                        .padding([9, 12])
                        .size(14))
                    .push(label(tr(
                        "Al guardar el cambio de shell se reinicia solo el panel activo. Termina los procesos en curso antes de guardar.",
                        "Saving a shell change restarts only the active pane. Finish any running commands before saving.",
                    ), muted, 12))
                    .push(label(tr("Carpeta de inicio", "Starting directory"), fg, 14))
                    .push(text_input(&crate::workspace::home_directory(), &self.prefs.startup_directory)
                        .on_input(StartupDirectory)
                        .style(field(p))
                        .padding([9, 12])
                        .size(14))
                    .push(label(tr(
                        "Usa una ruta completa o ~/ para el inicio y las pestañas nuevas. Si lo dejas vacío, Weft inicia en tu carpeta personal y las pestañas nuevas heredan la carpeta actual.",
                        "Use a full path or ~/ for startup and new tabs. Leave blank to start in your home folder and let new tabs inherit the current folder.",
                    ), muted, 12))
                    .push(label(tr("Estilo del prompt", "Prompt style"), fg, 14))
                    .push(pick_list(modes, Some(modes[usize::from(self.prefs.context)]), move |mode| {
                        Context(mode == modes[1])
                    })
                        .style(selector(p))
                        .menu_style(choices(p))
                        .text_size(14)
                        .padding([9, 12]))
                    .push(label(tr(
                        "El prompt nativo usa el perfil de tu shell, incluido Oh My Posh si ya lo configuraste.",
                        "Native uses your shell profile, including Oh My Posh if already configured.",
                    ), muted, 12));
            }
            2 => {
                use crate::OptionKey::*;
                let d = &self.prefs.desktop;
                let mut toggles = row![].spacing(10);
                toggles = toggles.push(
                    iced::widget::toggler(self.prefs.context)
                        .label(tr("Mostrar contexto", "Show context"))
                        .style(toggle_style(p))
                        .size(18)
                        .text_size(14)
                        .spacing(10)
                        .on_toggle(Context)
                        .width(172),
                );
                for (key, name, on) in [
                    (User, tr("Usuario", "User"), d.prompt_user),
                    (Host, tr("Equipo", "Host"), d.prompt_host),
                    (
                        Directory,
                        tr("Directorio", "Directory"),
                        !d.prompt_hide_directory,
                    ),
                    (Git, tr("Rama Git", "Git branch"), !d.prompt_hide_git),
                    (Node, "Node.js", d.prompt_node),
                    (Time, tr("Hora", "Time"), d.prompt_time),
                    (Icons, tr("Iconos", "Icons"), d.listing_icons),
                ] {
                    toggles = toggles.push(
                        iced::widget::toggler(on)
                            .width(172)
                            .label(name)
                            .style(toggle_style(p))
                            .size(18)
                            .text_size(14)
                            .spacing(12)
                            .on_toggle(move |v| OptionChanged(key, v)),
                    );
                }
                content = content
                    .push(toggles.wrap())
                    .push(
                        row![
                            label(tr("Símbolo de entrada", "Prompt symbol"), fg, 14),
                            space().width(Fill),
                            pick_list([">", "$", ":"], Some(d.prompt_symbol.text()), Marker)
                                .style(selector(p))
                                .menu_style(choices(p))
                                .text_size(14)
                                .padding([9, 12])
                        ]
                        .align_y(Center),
                    )
                    .push(label(
                        tr(
                            "Los cambios guardados se aplican en el siguiente prompt de las terminales abiertas, sin reiniciar la sesión.",
                            "Saved changes apply at the next prompt in open terminals, without restarting the session.",
                        ),
                        muted,
                        12,
                    ));
            }
            3 => {
                let d = &self.prefs.desktop;
                content = content
                    .push(
                        iced::widget::toggler(d.vertical_tabs)
                            .label(tr(
                                "Pestañas verticales en la barra lateral",
                                "Vertical tabs in sidebar",
                            ))
                            .style(toggle_style(p))
                            .size(18)
                            .text_size(14)
                            .spacing(12)
                            .on_toggle(|v| OptionChanged(crate::OptionKey::Vertical, v)),
                    )
                    .push(
                        iced::widget::toggler(d.tab_close_left)
                            .label(tr(
                                "Botón de cierre a la izquierda",
                                "Close button on the left",
                            ))
                            .style(toggle_style(p))
                            .size(18)
                            .text_size(14)
                            .spacing(12)
                            .on_toggle(|v| OptionChanged(crate::OptionKey::CloseLeft, v)),
                    )
                    .push(control(
                        icon!("ellipsis"),
                        tr("Gestionar pestañas", "Manage tabs"),
                        accent,
                        Manage,
                    ));
            }
            4 => {
                let pct = (self.prefs.opacity * 100.).round() as u16;
                content = content
                    .push(
                        row![
                            label(tr("Opacidad", "Opacity"), fg, 14),
                            space().width(Fill),
                            container(mono(format!("{pct} %"), accent))
                                .padding([5, 9])
                                .style(surface(p.base, edge, 6.))
                        ]
                        .align_y(Center),
                    )
                    .push(
                        row![
                            label("10 %", muted, 12),
                            slider(10..=100, pct, Opacity)
                                .on_release(OpacityReleased)
                                .style(range_style(p)),
                            label("100 %", muted, 12)
                        ]
                        .spacing(12)
                        .align_y(Center),
                    )
                    .push(line(fg))
                    .push(self.segments(
                        tr("Densidad", "Density"),
                        if en {
                            ["Compact", "Normal", "Spacious"]
                        } else {
                            ["Compacta", "Normal", "Amplia"]
                        },
                        self.prefs.density,
                        Density,
                    ));
            }
            5 => {
                content = content.push(
                    iced::widget::toggler(self.prefs.restore_session)
                        .label(tr("Recuperar pestañas y paneles al iniciar","Restore tabs and panes at startup"))
                        .style(toggle_style(p)).size(18).text_size(14).spacing(12).on_toggle(|v| OptionChanged(crate::OptionKey::RestoreSession,v)),
                ).push(label(tr("Abre nuevos shells en los directorios guardados. No ejecuta comandos anteriores.","Opens new shells in the saved directories. Previous commands are never replayed."),muted,12)).push(
                    iced::widget::toggler(self.prefs.desktop.show_explorer)
                        .label(tr(
                            "Mostrar el explorador al abrir Weft",
                            "Show explorer at startup",
                        ))
                        .style(toggle_style(p)).size(18).text_size(14).spacing(12).on_toggle(|v| OptionChanged(crate::OptionKey::Explorer, v)),
                );
            }
            6 => {
                let options: Vec<_> = ('A'..='Z')
                    .map(|c| format!("Key{c}"))
                    .chain(
                        [
                            "ArrowLeft",
                            "ArrowRight",
                            "ArrowUp",
                            "ArrowDown",
                            "PageUp",
                            "PageDown",
                            "Home",
                            "End",
                            "Comma",
                            "Escape",
                        ]
                        .into_iter()
                        .map(str::to_owned),
                    )
                    .map(PhysicalKey)
                    .collect();
                for (i, b) in crate::shortcuts::BINDINGS.iter().enumerate() {
                    let value = (b.get)(&self.prefs.desktop.shortcuts);
                    content = content.push(
                        row![
                            label(self.tr(b.label), fg, 14),
                            space().width(Fill),
                            mono(self.tr(b.group), muted),
                            pick_list(
                                options.clone(),
                                Some(PhysicalKey(value.clone())),
                                move |v| Bind(i, v.0)
                            )
                            .style(selector(p))
                            .menu_style(choices(p))
                            .text_size(14)
                            .padding([9, 12])
                            .menu_height(290)
                            .width(146)
                            .text_size(13)
                        ]
                        .align_y(Center)
                        .spacing(10),
                    );
                }
            }
            _ => {
                if let Ok(draft) = Colors::parse(&self.theme_data) {
                    let colors = draft.colors();
                    let names = [
                        tr("Fondo", "Background"),
                        tr("Texto", "Text"),
                        tr("Acento", "Accent"),
                        "Panel",
                        tr("Secundario", "Muted"),
                    ];
                    content = content.push(
                        row![
                            label(tr("Nombre", "Name"), fg, 14),
                            text_input("", &draft.label)
                                .style(field(p))
                                .padding(9)
                                .on_input(ThemeName)
                        ]
                        .spacing(14)
                        .align_y(Center),
                    );
                    for (title, range) in [
                        ("", 0..5),
                        ("ANSI normal", 5..13),
                        (tr("ANSI brillante", "Bright ANSI"), 13..21),
                    ] {
                        let mut line = row![label(title, muted, 12).width(105)]
                            .spacing(6)
                            .align_y(Center);
                        for i in range {
                            let color = colors[i];
                            let active = self.swatch == i;
                            let fill = container(space().width(Fill).height(25))
                                .style(surface(color, edge, 5.));
                            let mut item = column![fill].spacing(4);
                            if let Some(name) = names.get(i) {
                                item = item.push(label(*name, fg, 12));
                            }
                            line = line.push(
                                button(item)
                                    .width(Fill)
                                    .padding(4)
                                    .on_press(Swatch(i))
                                    .style(move |_, _| button::Style {
                                        border: iced::border::rounded(8)
                                            .width(1)
                                            .color(if active { accent } else { edge }),
                                        ..Default::default()
                                    }),
                            );
                        }
                        content = content.push(line);
                    }
                    let [r, g, b, _] = colors[self.swatch].into_rgba8();
                    let mut channels = row![mono(format!("#{r:02X}{g:02X}{b:02X}"), fg)]
                        .spacing(10)
                        .align_y(Center);
                    for (i, v) in [r, g, b].into_iter().enumerate() {
                        channels = channels
                            .push(label(["R", "G", "B"][i], muted, 12))
                            .push(slider(0..=255, v, move |n| Channel(i, n)).style(range_style(p)));
                    }
                    content = content.push(channels).push(
                        container(column![
                            row![
                                mono("~/weft ", draft.accent),
                                mono("$ git status", draft.fg)
                            ],
                            mono("working tree clean", draft.ansi[2])
                        ])
                        .width(Fill)
                        .padding(12)
                        .style(surface(draft.base, edge, 8.)),
                    );
                }
                content = content
                    .push(
                        text_input("JSON", &self.theme_data)
                            .style(field(p))
                            .padding(9)
                            .on_input(ThemeData),
                    )
                    .push(row![
                        control(
                            icon!("clipboard"),
                            tr("Copiar tema", "Copy theme"),
                            fg,
                            CopyString(self.theme_data.clone())
                        ),
                        control(
                            icon!("check"),
                            if p.is_custom() {
                                tr("Actualizar tema", "Update theme")
                            } else {
                                tr("Crear tema", "Create theme")
                            },
                            accent,
                            ApplyTheme(p.is_custom())
                        ),
                        if p.is_custom() {
                            control(
                                icon!("plus"),
                                tr("Crear copia", "Create copy"),
                                fg,
                                ApplyTheme(false),
                            )
                        } else {
                            space().into()
                        }
                    ])
            }
        }
        let has_preview = matches!(self.section, 1 | 2 | 4);
        if has_preview {
            content = content
                .push(
                    row![
                        label(tr("Vista previa", "Preview"), muted, 12),
                        space().width(Fill),
                        label(
                            format!(
                                "{} px  ·  {:.0} %",
                                self.prefs.font,
                                self.prefs.opacity * 100.
                            ),
                            muted,
                            12
                        )
                    ]
                    .align_y(Center),
                )
                .push(self.terminal_preview());
        }
        // The window already applies terminal opacity. Leave the layers behind the preview clear.
        let sheet_bg = if has_preview {
            Color::TRANSPARENT
        } else {
            p.panel
        };
        let page_bg = if has_preview {
            Color::TRANSPARENT
        } else {
            p.base
        };
        let sheet = container(content)
            .padding(iced::Padding::from([26, 27]).top(38))
            .width(Fill)
            .style(surface(sheet_bg, edge, 16.));
        let legend = container(label(sections[self.section], fg, 14).font(Font {
            weight: iced::font::Weight::Semibold,
            ..Default::default()
        }))
        .padding([0, 4])
        .style(paint(if has_preview { p.base } else { p.panel }));
        let body = iced::widget::stack![
            column![space().height(9), sheet],
            container(legend).padding(iced::Padding::default().left(24))
        ];
        let actions = row![
            tab(tr("Importar TOML", "Import TOML"), false, p, ImportToml),
            tab(tr("Exportar TOML", "Export TOML"), false, p, ExportToml)
        ]
        .spacing(15);
        use crate::updater::{State, VERSION};
        let (status, action) = match &self.updater {
            State::Idle => (
                tr(
                    "Búsqueda automática al iniciar",
                    "Automatic checks at startup",
                )
                .into(),
                None,
            ),
            State::Checking => (
                tr("Buscando actualizaciones…", "Checking for updates…").into(),
                None,
            ),
            State::Current => (tr("Estás al día", "Up to date").into(), None),
            #[cfg(target_os = "linux")]
            State::Available(r) if r.rpm_url.is_some() => (
                format!("{} {}", tr("Disponible", "Available"), r.tag_name),
                Some((tr("Descargar en Weft", "Download in Weft"), DownloadUpdate)),
            ),
            State::Available(r) => (
                format!("{} {}", tr("Disponible", "Available"), r.tag_name),
                Some((tr("Descargar", "Download"), DownloadUpdate)),
            ),
            State::Downloading => (
                tr("Descargando y verificando…", "Downloading and verifying…").into(),
                None,
            ),
            State::Ready(_) if self.update_blocked() => (
                tr(
                    "Guarda tus cambios y termina las transferencias para actualizar.",
                    "Save changes and finish transfers before updating.",
                )
                .into(),
                None,
            ),
            State::Ready(pkg) => (
                format!(
                    "{} · {}",
                    pkg.version,
                    tr(
                        "Guarda tu trabajo. Windows cerrará Weft. En otros sistemas, reinicia después de instalar.",
                        "Save your work. Windows will close Weft. On other systems, restart after installation."
                    )
                ),
                Some((tr("Instalar ahora", "Install now"), InstallUpdate)),
            ),
            State::Installing => (tr("Instalando…", "Installing…").into(), None),
            State::Installed => (
                tr(
                    "Actualización instalada. Cierra y vuelve a abrir Weft.",
                    "Update installed. Quit and reopen Weft.",
                )
                .into(),
                None,
            ),
            #[cfg(target_os = "linux")]
            State::RpmFallback(_, reason) => {
                use crate::updater::RpmFailure;
                let message = match reason {
                    RpmFailure::Download => tr(
                        "Weft no pudo descargar o verificar la actualización.",
                        "Weft could not download or verify the update.",
                    ),
                    RpmFailure::Verification => tr(
                        "No se pudo verificar el RPM descargado.",
                        "The downloaded RPM could not be verified.",
                    ),
                    RpmFailure::Cancelled => tr(
                        "Se canceló la autorización del sistema.",
                        "System authorization was cancelled.",
                    ),
                    RpmFailure::Authorization => tr(
                        "No se pudo obtener autorización del sistema.",
                        "System authorization was unavailable.",
                    ),
                    RpmFailure::Installation => tr(
                        "El gestor de paquetes no pudo instalar el RPM.",
                        "The package manager could not install the RPM.",
                    ),
                };
                (
                    format!(
                        "{message} {}",
                        tr(
                            "Puedes descargar el RPM oficial e instalarlo desde tu gestor de paquetes.",
                            "You can download the official RPM and install it with your package manager."
                        )
                    ),
                    None,
                )
            }
            State::Failed => (
                tr(
                    "No se pudo actualizar. Comprueba la conexión y los permisos.",
                    "Update failed. Check your connection and permissions.",
                )
                .into(),
                None,
            ),
        };
        let mut updates = row![
            label(format!("Weft {VERSION}"), fg, 14),
            label(status, muted, 12).width(Fill),
        ]
        .spacing(16)
        .align_y(Center);
        if let Some((caption, msg)) = action.or_else(|| {
            self.updater.can_check().then_some((
                tr("Buscar actualizaciones", "Check for updates"),
                CheckUpdates,
            ))
        }) {
            updates = updates.push(tab(caption, false, p, msg));
        }
        #[cfg(target_os = "linux")]
        if let Some(url) = match &self.updater {
            State::Available(release) => release.rpm_url.clone(),
            State::Ready(package) => package.rpm_url(),
            State::RpmFallback(url, _) => Some(url.clone()),
            _ => None,
        } {
            updates = updates.push(tab(
                tr("Descargar RPM", "Download RPM"),
                false,
                p,
                OpenUrl(url),
            ));
        }
        if matches!(self.updater, State::Failed) {
            updates = updates.push(tab(
                tr("Descarga manual", "Manual download"),
                false,
                p,
                OpenUrl(
                    url::Url::parse("https://github.com/JoseVale99/weft-term/releases/latest")
                        .unwrap(),
                ),
            ));
        }
        let updates = container(updates)
            .padding([10, 16])
            .width(Fill)
            .style(surface(p.panel, edge, 12.));
        let main = scrollable(
            container(
                container(
                    column![header, updates, language, body, space().height(2), actions]
                        .spacing(16),
                )
                .width(Fill)
                .max_width(1024)
                .padding([24, 40]),
            )
            .center_x(Fill),
        )
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(3).scroller_width(3),
        ))
        .height(Fill);
        row![
            container(main)
                .width(Fill)
                .height(Fill)
                .style(paint(page_bg)),
            container(space().height(Fill).width(1)).style(paint(edge)),
            nav
        ]
        .height(Fill)
        .width(Fill)
        .into()
    }
}
fn toggle_style(
    p: &Colors,
) -> impl Fn(&iced::Theme, iced::widget::toggler::Status) -> iced::widget::toggler::Style + '_ {
    use iced::widget::toggler::{self, Status};
    move |theme, state| {
        let mut look = toggler::default(theme, state);
        let active = matches!(
            state,
            Status::Active { is_toggled: true } | Status::Hovered { is_toggled: true }
        );
        look.background = if active { p.accent } else { alpha(p.fg, 0.16) }.into();
        look.foreground = if active { p.base } else { p.fg }.into();
        look.text_color = Some(p.fg);
        look
    }
}
pub(super) fn selector(
    p: &Colors,
) -> impl Fn(&iced::Theme, pick_list::Status) -> pick_list::Style + '_ {
    move |_, state| pick_list::Style {
        text_color: p.fg,
        placeholder_color: p.muted,
        handle_color: p.muted,
        background: p.base.into(),
        border: iced::border::rounded(9).width(1).color(match state {
            pick_list::Status::Active => alpha(p.fg, 0.14),
            pick_list::Status::Hovered => alpha(p.accent, 0.55),
            pick_list::Status::Opened { .. } => p.accent,
        }),
    }
}
pub(super) fn choices(
    p: &Colors,
) -> impl Fn(&iced::Theme) -> iced::widget::overlay::menu::Style + '_ {
    move |_| iced::widget::overlay::menu::Style {
        background: p.panel.into(),
        border: iced::border::rounded(9).width(1).color(alpha(p.fg, 0.14)),
        text_color: p.fg,
        selected_text_color: p.base,
        selected_background: p.accent.into(),
        shadow: iced::Shadow {
            color: alpha(Color::BLACK, 0.23),
            offset: iced::Vector::new(0., 6.),
            blur_radius: 16.,
        },
    }
}
fn range_style(p: &Colors) -> impl Fn(&iced::Theme, slider::Status) -> slider::Style + '_ {
    move |theme, state| {
        let mut look = slider::default(theme, state).with_circular_handle(
            if state == slider::Status::Active {
                6.
            } else {
                7.
            },
        );
        look.rail.backgrounds = (p.accent.into(), alpha(p.fg, 0.15).into());
        look.rail.width = 4.;
        look.rail.border = iced::border::rounded(3);
        look.handle.background = p.accent.into();
        look.handle.border_width = 1.;
        look.handle.border_color = p.panel;
        look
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
