use super::*;
use crate::prompt::Kind;
use iced::widget::column;
use iced::widget::{opaque, text_editor, text_input};
pub(super) fn field(
    p: &Colors,
) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style + '_ {
    move |_, state| text_input::Style {
        background: p.base.into(),
        value: p.fg,
        placeholder: p.muted,
        icon: p.muted,
        selection: alpha(p.accent, 0.35),
        border: iced::border::rounded(9).width(1).color(match state {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => alpha(p.accent, 0.55),
            _ => alpha(p.fg, 0.14),
        }),
    }
}
impl App {
    pub(super) fn transfer_dialog<'a>(&'a self, t: &'a crate::transfer::Transfer) -> El<'a> {
        let p = self.palette();
        let title = self.tr(if t.import {
            "Importar apariencia"
        } else {
            "Exportar apariencia"
        });
        let hint = self.tr(if t.import {
            "Pega el TOML o arrastra un archivo de hasta 64 KiB."
        } else {
            "Solo se incluyen los ajustes de apariencia y atajos."
        });
        let editor = text_editor(&t.content)
            .font(Font::MONOSPACE)
            .id("transfer")
            .on_action(TransferEdit)
            .size(13)
            .height(186)
            .padding(10)
            .style(move |_, _| text_editor::Style {
                background: p.base.into(),
                border: iced::border::rounded(8).width(1).color(alpha(p.fg, 0.15)),
                placeholder: p.muted,
                value: p.fg,
                selection: alpha(p.accent, 0.3),
            });
        let mut body =
            column![label(title, p.fg, 18), label(hint, p.muted, 13), editor].spacing(12);
        if t.import {
            body = body.push(
                button(
                    row![
                        glyph(icon!("folder-open"), p.accent, 15),
                        label(
                            self.tr(if t.picking {
                                "Seleccionando archivo…"
                            } else {
                                "Seleccionar archivo TOML"
                            }),
                            p.accent,
                            13
                        )
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .padding([8, 10])
                .style(style(p.accent, true))
                .on_press_maybe((!t.picking).then_some(PickToml)),
            );
        }
        if !t.error.is_empty() {
            body = body.push(label(shorten(self.tr(&t.error), 140), p.ansi[1], 12));
        }
        let accept = button(label(
            self.tr(if t.import {
                "Cargar vista previa"
            } else {
                "Copiar TOML"
            }),
            p.base,
            13,
        ))
        .padding([9, 14])
        .style(move |_, _| button::Style {
            background: Some(p.accent.into()),
            border: iced::border::rounded(7),
            ..Default::default()
        })
        .on_press_maybe((!t.picking).then_some(TransferAccept));
        body = body.push(
            row![
                space().width(Fill),
                button(label(self.tr("Cancelar"), p.fg, 13))
                    .padding([9, 12])
                    .style(style(p.accent, false))
                    .on_press(Dismiss),
                accept
            ]
            .spacing(9),
        );
        opaque(
            container(
                container(body)
                    .width(556)
                    .padding(22)
                    .style(move |_| menus::popup_style(p)),
            )
            .center(Fill)
            .style(paint(alpha(Color::BLACK, 0.48))),
        )
    }

    pub(super) fn confirmation_dialog(&self) -> El<'_> {
        let p = self.palette();
        let (title, detail, hint, action, glyph, message) = if let Some(error) = &self.session_error
        {
            let (title, hint, action) = if self.prefs.english {
                (
                    "Could not save the session",
                    "If you quit now, the current layout will not be restored. Cancel to keep working and try again.",
                    "Quit without saving",
                )
            } else {
                (
                    "No se pudo guardar la sesión",
                    "Si sales ahora, se perderá la distribución actual. Cancela para seguir trabajando y volver a intentarlo.",
                    "Salir sin guardar",
                )
            };
            (
                title,
                self.tr(error).to_owned(),
                hint,
                action,
                icon!("x"),
                ExitWithoutSession,
            )
        } else {
            let count = self.outdated_shells();
            let (title, hint, action) = if self.prefs.english {
                (
                    "Restart terminals?",
                    "This stops running processes and clears scrollback in the affected panes. Other panes stay open.",
                    "Restart",
                )
            } else {
                (
                    "¿Reiniciar terminales?",
                    "Se detendrán los procesos en ejecución y se borrará el historial visible de los paneles afectados. Los demás seguirán abiertos.",
                    "Reiniciar",
                )
            };
            (
                title,
                format!(
                    "{count} {}",
                    self.tr(if count == 1 { "panel" } else { "paneles" })
                ),
                hint,
                action,
                icon!("rotate-ccw"),
                RestartShells,
            )
        };
        let body = column![
            label(title, p.fg, 19),
            label(detail, p.accent, 14),
            label(hint, p.muted, 14),
            row![
                space().width(Fill),
                control(icon!("x"), self.tr("Cancelar"), p.fg, Dismiss),
                control(glyph, action, p.ansi[1], message)
            ]
            .spacing(10)
        ]
        .spacing(16);
        let card = container(body)
            .padding(24)
            .width(448)
            .style(move |_| menus::popup_style(p));
        opaque(
            container(card)
                .center(Fill)
                .style(paint(alpha(Color::BLACK, 0.48))),
        )
    }
    pub(super) fn unsaved(&self) -> El<'_> {
        let p = self.palette();
        let en = self.prefs.english;
        let settings = self.panel == Some(Panel::Settings);
        let name = self
            .document
            .as_ref()
            .map(|d| d.path.file_name().unwrap_or_default().to_string_lossy())
            .unwrap_or_default();
        let mut body = column![
            label(
                if en {
                    "Save changes?"
                } else {
                    "¿Guardar cambios?"
                },
                p.fg,
                19
            ),
            label(
                if settings {
                    self.tr("Ajustes").to_owned()
                } else {
                    shorten(&name, 52)
                },
                p.accent,
                14
            ),
            label(
                if settings {
                    if en {
                        "Save your appearance and shortcut changes before leaving?"
                    } else {
                        "¿Quieres conservar los cambios de apariencia y atajos antes de salir?"
                    }
                } else if en {
                    "Discarding will lose the edits to this file."
                } else {
                    "Si descartas los cambios, perderás las ediciones de este archivo."
                },
                p.muted,
                14
            )
        ]
        .spacing(14);
        if !self.notice.is_empty() {
            body = body.push(label(self.tr(&self.notice), p.ansi[1], 13));
        }
        let actions = row![
            button(label(self.tr("Descartar"), p.ansi[1], 13))
                .style(style(p.ansi[1], false))
                .padding([9, 12])
                .on_press(ResolveLeave(false)),
            space().width(Fill),
            button(label(self.tr("Cancelar"), p.fg, 13))
                .style(style(p.accent, false))
                .padding([9, 12])
                .on_press(Dismiss),
            button(label(self.tr("Guardar"), p.base, 13))
                .style(move |_, state| button::Style {
                    background: Some(
                        alpha(
                            p.accent,
                            if state == button::Status::Hovered {
                                0.85
                            } else {
                                1.
                            }
                        )
                        .into()
                    ),
                    border: iced::border::rounded(7),
                    ..Default::default()
                })
                .padding([9, 16])
                .on_press(ResolveLeave(true))
        ]
        .spacing(7)
        .align_y(Center);
        let card = container(body.push(space().height(2)).push(actions))
            .width(430)
            .padding(22)
            .style(move |_| menus::popup_style(p));
        opaque(
            container(card)
                .center(Fill)
                .style(paint(alpha(Color::BLACK, 0.48))),
        )
    }

    pub(super) fn prompt_menu(&self, kind: Kind) -> El<'_> {
        let p = self.palette();
        let s = self.tab().current();
        let (title, current) = match kind {
            Kind::Command => (self.tr("Completar comando"), ""),
            Kind::Directory => (self.tr("Buscar carpetas"), ""),
            Kind::Branch => (self.tr("Buscar ramas locales"), s.branch.as_str()),
            Kind::Node => (self.tr("Versión de Node"), s.node.as_str()),
        };
        let query = self.prompt_query.trim().to_lowercase();
        let mut list = column![].spacing(2);
        let mut first = None;
        for (i, item) in self
            .choices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.label.to_lowercase().contains(&query))
            .take(250)
        {
            first.get_or_insert(i);
            let selected = current == item.label;
            let entry = row![
                if selected {
                    glyph(icon!("check"), p.accent, 14)
                } else {
                    space().width(14).height(14).into()
                },
                label(&item.label, if selected { p.accent } else { p.fg }, 12)
            ]
            .spacing(8)
            .align_y(Center);
            list = list.push(
                button(entry)
                    .style(style(p.accent, selected))
                    .padding([6, 9])
                    .width(Fill)
                    .on_press(RunChoice(i)),
            );
        }
        if !self.notice.is_empty() || first.is_none() {
            list = list.push(label(
                if self.notice.is_empty() {
                    self.tr("Sin coincidencias")
                } else {
                    self.tr(&self.notice)
                },
                p.muted,
                12,
            ))
        }
        let search = text_input(title, &self.prompt_query)
            .id("prompt")
            .on_input(PromptQuery)
            .on_submit_maybe(first.map(RunChoice))
            .style(field(p))
            .padding(8)
            .size(13);
        opaque(
            container(
                column![
                    row![search, control(icon!("x"), "", p.muted, Dismiss)].align_y(Center),
                    label(
                        self.tr(match kind {
                            Kind::Command => "Insertar sin ejecutar",
                            Kind::Node => "Instaladas",
                            Kind::Directory => "Carpetas",
                            Kind::Branch => "Ramas",
                        }),
                        p.muted,
                        11
                    ),
                    scrollable(list).height(iced::Shrink)
                ]
                .spacing(7),
            )
            .padding(10)
            .width(312)
            .max_height(230)
            .style(move |_| menus::popup_style(p)),
        )
    }
    pub(super) fn explorer(&self) -> El<'_> {
        let p = self.palette();
        let available = (self.width - if self.prefs.sidebar { 202. } else { 48. } - 170.).max(308.);
        let width = self
            .file_width
            .unwrap_or(if self.document.is_some() {
                self.width * 0.56
            } else {
                318.
            })
            .clamp(308., available);
        let mut panes = row![];
        if self.document.is_none() || width >= 540. {
            let list_width = if self.document.is_some() {
                (width * 0.32).clamp(216., 274.)
            } else {
                width
            };
            panes = panes.push(self.file_list(list_width));
            if self.document.is_some() {
                panes = panes
                    .push(container(space().width(1).height(Fill)).style(paint(alpha(p.fg, 0.12))));
            }
        }
        if let Some(doc) = &self.document {
            panes = panes.push(self.source(doc));
        }
        let mut body = column![panes.height(Fill)];
        if !self.notice.is_empty() && self.notice != "Guardado" {
            body = body.push(container(label(self.tr(&self.notice), p.accent, 12)).padding(9));
        }
        container(body)
            .width(width)
            .height(Fill)
            .style(paint(p.panel))
            .into()
    }
    fn file_list(&self, width: f32) -> El<'_> {
        let p = self.palette();
        let mut head = row![
            glyph(icon!("folder-open"), p.muted, 15),
            label(self.tr("Archivos"), p.fg, 14),
            space().width(Fill),
            control(icon!("rotate-ccw"), "", p.muted, File(self.folder.clone()))
        ]
        .align_y(Center)
        .spacing(6)
        .height(40);
        if self.document.is_none() {
            head = head.push(control(icon!("x"), "", p.muted, Dismiss));
        }
        let limit = (width / 7.) as usize - 8;
        let mut body = column![
            head,
            self.tool_tabs(Panel::Files),
            row![
                text_input(self.tr("Buscar archivos…"), &self.file_query)
                    .id("file-search")
                    .on_input(FileQuery)
                    .on_submit(FindFiles)
                    .style(field(p))
                    .size(12)
                    .padding(8),
                control(icon!("search"), "", p.muted, FindFiles)
            ]
            .align_y(Center)
        ]
        .spacing(7);
        let roots = self.roots();
        if roots.len() > 1 {
            let options = roots
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            body = body
                .push(label(self.tr("Carpeta de proyecto"), p.muted, 11))
                .push(
                    pick_list(
                        options,
                        Some(self.file_root.to_string_lossy().into_owned()),
                        |v: String| SelectProject(v.clone().into(), v.into()),
                    )
                    .style(appearance::selector(p))
                    .menu_style(appearance::choices(p))
                    .padding(7)
                    .text_size(12)
                    .width(Fill),
                );
        }
        if !self.drafts.is_empty() {
            let mut drafts = row![].spacing(4);
            for path in self.drafts.keys() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                drafts = drafts.push(control(
                    icon!("clipboard"),
                    &format!("{} •", shorten(&name, 18)),
                    p.accent,
                    File(path.clone()),
                ));
            }
            body = body.push(scrollable(drafts).horizontal().height(36));
        }
        let mut entries = column![].spacing(1);
        for (path, dir) in &self.files {
            let active = self.document.as_ref().is_some_and(|d| d.path == *path);
            let name = if self.folder.parent() == Some(path.as_path()) {
                "↑  ..".into()
            } else if self.file_query.is_empty() {
                path.file_name().unwrap_or_default().to_string_lossy()
            } else {
                path.strip_prefix(&self.file_root)
                    .unwrap_or(path)
                    .to_string_lossy()
            };
            entries = entries.push(
                button(
                    row![
                        glyph(
                            if *dir {
                                icon!("folder")
                            } else {
                                icon!("clipboard")
                            },
                            if *dir || active { p.accent } else { p.muted },
                            14
                        ),
                        label(
                            shorten(&name, limit),
                            if active { p.accent } else { p.fg },
                            12
                        )
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .style(style(p.accent, active))
                .padding([7, 8])
                .width(Fill)
                .on_press(File(path.clone())),
            );
        }
        if self.files.is_empty() {
            entries = entries.push(label(self.tr("Sin archivos"), p.muted, 12));
        }
        body = body
            .push(label(
                shorten(&self.folder.to_string_lossy(), limit + 4),
                p.muted,
                11,
            ))
            .push(scrollable(entries).height(Fill));
        container(body)
            .width(width)
            .height(Fill)
            .padding([2, 10])
            .into()
    }
    fn source<'a>(&'a self, d: &'a crate::project::Document) -> El<'a> {
        let p = self.palette();
        let name = d.path.file_name().unwrap_or_default().to_string_lossy();
        let tab = column![
            container(space().width(Fill).height(2)).style(paint(p.accent)),
            container(
                row![
                    glyph(icon!("clipboard"), p.muted, 13),
                    label(
                        format!("{}{}", shorten(&name, 15), if d.dirty { " •" } else { "" }),
                        if d.dirty { p.accent } else { p.fg },
                        12
                    ),
                    control(icon!("x"), "", p.muted, BackToFiles)
                ]
                .align_y(Center)
                .spacing(5)
            )
            .height(40)
            .center_y(40)
            .padding([0, 7])
            .style(paint(p.base))
        ]
        .width(iced::Shrink);
        let save = button(label(
            self.tr("Guardar"),
            if d.dirty { p.base } else { p.muted },
            12,
        ))
        .padding([6, 10])
        .on_press_maybe(d.dirty.then_some(SaveFile))
        .style(move |_, state| button::Style {
            background: Some(
                match state {
                    button::Status::Disabled => alpha(p.fg, 0.06),
                    button::Status::Hovered => alpha(p.accent, 0.85),
                    _ => p.accent,
                }
                .into(),
            ),
            border: iced::border::rounded(6),
            ..Default::default()
        });
        let header = row![
            tab,
            space().width(Fill),
            save,
            control(icon!("clipboard"), "", p.muted, CopyFile),
            control(icon!("x"), "", p.muted, Dismiss)
        ]
        .align_y(Center)
        .spacing(3);
        let pos = d.content.cursor().position;
        let mut status = row![
            label(
                format!("Ln {}  ·  Col {}", pos.line + 1, d.cursor_column() + 1),
                p.muted,
                11
            ),
            space().width(Fill)
        ]
        .align_y(Center);
        if d.dirty {
            status = status.push(control(
                icon!("rotate-ccw"),
                self.tr("Descartar"),
                p.accent,
                DiscardFile,
            ));
        } else {
            status = status.push(label(self.tr("Guardado"), p.muted, 11));
        }
        status = status
            .push(label(
                format!(
                    "{} {}",
                    d.content.line_count(),
                    self.tr(if d.content.line_count() == 1 {
                        "línea"
                    } else {
                        "líneas"
                    })
                ),
                p.muted,
                11,
            ))
            .spacing(10);
        let area = iced::widget::responsive(move |size| {
            use crate::project::ROW;
            let n = d.content.line_count();
            let leading = iced::widget::text::LineHeight::Absolute(iced::Pixels(ROW));
            let editor = text_editor(&d.content)
                .id("source-input")
                .font(Font::MONOSPACE)
                .size(13)
                .line_height(leading)
                .padding(12)
                .style(move |_, _| text_editor::Style {
                    background: p.base.into(),
                    border: Default::default(),
                    placeholder: p.muted,
                    value: p.fg,
                    selection: alpha(p.accent, 0.32),
                });
            // Keep very large documents virtualized by the native editor.
            if n > crate::project::NUMBERED_ROWS {
                return editor.height(Fill).on_action(EditFile).into();
            }
            let height = (n as f32 * ROW + 24.).max(size.height);
            let gutter = 24. + n.to_string().len() as f32 * 8.;
            let margin = container(
                text(d.line_numbers())
                    .size(13)
                    .color(p.muted)
                    .font(Font::MONOSPACE)
                    .line_height(leading)
                    .width(Fill)
                    .align_x(iced::Right),
            )
            .padding([12, 8])
            .width(gutter)
            .height(height)
            .style(paint(p.panel));
            let code = editor
                .wrapping(iced::widget::text::Wrapping::None)
                .width((d.longest as f32 * 8. + 32.).max(size.width - gutter))
                .height(height)
                .on_action(move |a| {
                    EditorAction(a, iced::Size::new(size.width - gutter, size.height))
                });
            scrollable(row![
                margin,
                scrollable(code)
                    .horizontal()
                    .width(Fill)
                    .id("source-x")
                    .on_scroll(|v| EditorLeft(v.absolute_offset().x))
            ])
            .height(Fill)
            .id("source")
            .on_scroll(|v| EditorOffset(v.absolute_offset().y))
            .into()
        });
        let mut body = column![header, line(p.fg)];
        if let Ok(path) = d.path.strip_prefix(&self.file_root)
            && path.components().count() > 1
        {
            let crumbs = path
                .iter()
                .map(|s| s.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" / ");
            body = body
                .push(container(label(shorten(&crumbs, 52), p.muted, 12)).padding([8, 16]))
                .push(line(p.fg));
        }
        container(
            body.push(area)
                .push(line(p.fg))
                .push(container(status).height(34).center_y(34).padding([0, 10])),
        )
        .width(Fill)
        .height(Fill)
        .into()
    }
}
