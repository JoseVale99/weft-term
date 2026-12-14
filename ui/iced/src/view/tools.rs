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
    pub(super) fn prompt_menu(&self, kind: Kind) -> El<'_> {
        let p = self.palette();
        let s = self.tab().current();
        let (title, current) = match kind {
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
            let mut entry = row![
                label(&item.label, if selected { p.accent } else { p.fg }, 13),
                space().width(Fill)
            ]
            .align_y(Center);
            if selected {
                entry = entry.push(glyph(icon!("check"), p.accent, 14))
            }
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
                    scrollable(list).height(Fill)
                ]
                .spacing(7),
            )
            .padding(10)
            .width(312)
            .height(209)
            .style(move |_| {
                container::background(p.panel)
                    .border(iced::border::rounded(12).width(1).color(alpha(p.fg, 0.16)))
            }),
        )
    }
    pub(super) fn explorer(&self) -> El<'_> {
        let p = self.palette();
        let (fg, muted, accent) = (p.fg, p.muted, p.accent);
        let available = (self.width - if self.prefs.sidebar { 202. } else { 48. } - 170.).max(308.);
        let width = self
            .file_width
            .unwrap_or(if self.document.is_some() {
                self.width * 0.55
            } else {
                358.
            })
            .clamp(308., available);
        let head = row![
            glyph(icon!("folder-open"), accent, 16),
            label(self.tr("Archivos"), fg, 16),
            space().width(Fill),
            control(icon!("x"), "", muted, Dismiss)
        ]
        .spacing(9)
        .align_y(Center);
        let mut body = column![head, line(fg)].spacing(10);
        if !self.drafts.is_empty() {
            let mut drafts = row![].spacing(4);
            for path in self.drafts.keys() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                drafts = drafts.push(control(
                    icon!("clipboard"),
                    &format!("{} •", shorten(&name, 20)),
                    accent,
                    File(path.clone()),
                ));
            }
            body = body.push(scrollable(drafts).horizontal().height(38))
        }
        if let Some(d) = &self.document {
            let path = d.path.strip_prefix(&self.file_root).unwrap_or(&d.path);
            let pos = d.content.cursor().position;
            body = body
                .push(
                    row![
                        control(icon!("folder"), self.tr("Volver"), muted, BackToFiles),
                        space().width(Fill),
                        control(icon!("clipboard"), self.tr("Copiar"), muted, CopyFile),
                        button(label(
                            self.tr("Guardar"),
                            if d.dirty { p.base } else { muted },
                            13
                        ))
                        .padding([7, 12])
                        .style(move |_, state| button::Style {
                            background: Some(
                                if state == button::Status::Disabled {
                                    alpha(fg, 0.05)
                                } else {
                                    accent
                                }
                                .into()
                            ),
                            border: iced::border::rounded(8),
                            ..Default::default()
                        })
                        .on_press_maybe(d.dirty.then_some(SaveFile))
                    ]
                    .align_y(Center)
                    .spacing(5),
                )
                .push(label(
                    format!("{}{}", if d.dirty { "●  " } else { "" }, path.display()),
                    if d.dirty { accent } else { fg },
                    13,
                ))
                .push(
                    text_editor(&d.content)
                        .font(Font::MONOSPACE)
                        .size(13)
                        .line_height(iced::widget::text::LineHeight::Relative(1.6))
                        .padding(14)
                        .height(Fill)
                        .on_action(EditFile)
                        .style(move |_, _| text_editor::Style {
                            background: p.base.into(),
                            border: iced::border::rounded(10).width(1).color(alpha(fg, 0.12)),
                            placeholder: muted,
                            value: fg,
                            selection: alpha(accent, 0.32),
                        }),
                );
            let mut status = row![
                label(
                    format!(
                        "Ln {}  ·  Col {}   |   {} líneas",
                        pos.line + 1,
                        pos.column + 1,
                        d.content.line_count()
                    ),
                    muted,
                    12
                ),
                space().width(Fill)
            ]
            .align_y(Center);
            if d.dirty {
                status = status.push(control(
                    icon!("rotate-ccw"),
                    self.tr("Descartar"),
                    muted,
                    DiscardFile,
                ))
            }
            body = body.push(status);
        } else {
            body = body
                .push(label(
                    shorten(&self.folder.to_string_lossy(), 46),
                    muted,
                    12,
                ))
                .push(
                    row![
                        text_input(self.tr("Buscar archivos…"), &self.file_query)
                            .on_input(FileQuery)
                            .on_submit(FindFiles)
                            .style(field(p))
                            .size(13)
                            .padding(9),
                        control(icon!("search"), "", accent, FindFiles),
                        control(icon!("rotate-ccw"), "", muted, File(self.file_root.clone()))
                    ]
                    .align_y(Center),
                );
            let mut entries = column![].spacing(1);
            for (path, dir) in &self.files {
                let dir = *dir;
                let name = if self.folder.parent() == Some(path.as_path()) {
                    "..".into()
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
                                if dir {
                                    icon!("folder")
                                } else {
                                    icon!("clipboard")
                                },
                                if dir { accent } else { muted },
                                14
                            ),
                            label(shorten(&name, 56), fg, 13)
                        ]
                        .spacing(9)
                        .align_y(Center),
                    )
                    .style(style(accent, false))
                    .padding([7, 8])
                    .width(Fill)
                    .on_press(File(path.clone())),
                );
            }
            if self.files.is_empty() {
                entries = entries.push(label(self.tr("Sin archivos"), muted, 13))
            }
            body = body.push(scrollable(entries).height(Fill))
        }
        if !self.notice.is_empty() {
            body = body.push(label(self.tr(&self.notice), accent, 13))
        }
        container(body)
            .padding(15)
            .width(width)
            .height(Fill)
            .style(paint(p.panel))
            .into()
    }
}
