use super::*;
use iced::keyboard::{Key, key::Named};
use iced::widget::{column, text_editor};

fn composer_key(event: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    if matches!(event.status, text_editor::Status::Focused { .. })
        && event.key == Key::Named(Named::Enter)
    {
        Some(if event.modifiers.shift() {
            text_editor::Binding::Enter
        } else {
            text_editor::Binding::Custom(Send)
        })
    } else {
        text_editor::Binding::from_key_press(event)
    }
}

impl App {
    pub(super) fn assistant(&self) -> El<'_> {
        let p = self.palette();
        let (fg, muted, accent) = (p.fg, p.muted, p.accent);
        let chat = &self.chat;
        let tr = |es: &'static str, en: &'static str| if self.prefs.english { en } else { es };
        let head = row![
            column![
                row![
                    glyph(icon!("bot"), accent, 19),
                    label(tr("Asistente", "Assistant"), fg, 19).font(Font {
                        weight: iced::font::Weight::Semibold,
                        ..Default::default()
                    })
                ]
                .spacing(9)
                .align_y(Center),
                label(
                    chat.model
                        .as_deref()
                        .unwrap_or(tr("Modelo sin configurar", "No model configured")),
                    muted,
                    12
                )
            ]
            .spacing(5),
            space().width(Fill),
            button(label(
                tr("Configurar proveedor", "Configure provider"),
                fg,
                13
            ))
            .padding([9, 13])
            .style(move |_, status| button::Style {
                background: Some(
                    if status == button::Status::Hovered {
                        alpha(accent, 0.10)
                    } else {
                        p.panel
                    }
                    .into()
                ),
                border: iced::border::rounded(9).width(1).color(alpha(fg, 0.12)),
                ..Default::default()
            })
            .on_press(Open(Panel::Provider)),
            control(icon!("x"), "", muted, Dismiss)
        ]
        .align_y(Center)
        .spacing(10);
        let mut actions = row![
            control(
                icon!("plus"),
                tr("Nuevo chat", "New chat"),
                muted,
                ClearChat
            ),
            control(
                icon!("folder"),
                if chat.tools {
                    tr("Desactivar herramientas", "Disable tools")
                } else {
                    tr("Activar herramientas", "Enable tools")
                },
                if chat.tools { accent } else { muted },
                ToggleTools
            )
        ]
        .spacing(8);
        if chat.model.is_some() {
            actions = actions.push(control(
                icon!("check"),
                tr("Probar conexión", "Test connection"),
                muted,
                Probe,
            ))
        }
        let mut page=column![head,actions,label(if chat.tools{tr("Las herramientas comparten archivos, comandos y salida con el proveedor. Cada orden requiere aprobación.","Tools can share files, commands and output with the provider. Each command requires approval.")}else{tr("Solo chat. Cambiar de modo inicia otra conversación.","Chat only. Switching modes starts a new conversation.")},muted,12),line(fg)].spacing(14);
        let mut conversation = column![].width(Fill).spacing(16);
        for (question, answer) in &chat.turns {
            for (is_user, body) in [(true, question), (false, answer)] {
                let bubble = container(
                    label(body, fg, 14).line_height(iced::widget::text::LineHeight::Relative(1.55)),
                )
                .padding([10, 14])
                .max_width(550)
                .style(move |_| {
                    container::background(if is_user {
                        alpha(accent, 0.10)
                    } else {
                        p.panel
                    })
                    .border(iced::border::rounded(12))
                });
                let align = if is_user { iced::Right } else { iced::Left };
                conversation = conversation.push(
                    container(
                        column![
                            label(
                                if is_user {
                                    tr("TÚ", "YOU")
                                } else {
                                    tr("ASISTENTE", "ASSISTANT")
                                },
                                muted,
                                11
                            ),
                            bubble
                        ]
                        .spacing(5)
                        .align_x(align),
                    )
                    .align_x(align)
                    .width(Fill),
                )
            }
        }
        page = page.push(scrollable(conversation).height(Fill).anchor_bottom());
        if !self.notice.is_empty() {
            page = page.push(label(self.tr(&self.notice), accent, 12))
        }
        if let Some(error) = &chat.error {
            page = page.push(label(self.tr(error), p.ansi[1], 13));
            if !chat.turns.is_empty() && !chat.busy {
                page = page.push(control(
                    icon!("rotate-ccw"),
                    tr("Reintentar", "Retry"),
                    accent,
                    Retry,
                ))
            }
        }
        if let Some((command, reason)) = &chat.pending {
            page = page
                .push(label(self.tr(reason), muted, 12))
                .push(mono(command, fg))
                .push(row![
                    control(icon!("x"), tr("Rechazar", "Reject"), fg, Decide(false)),
                    control(icon!("check"), tr("Ejecutar", "Run"), accent, Decide(true))
                ]);
        }
        let input = text_editor(&chat.input)
            .id("entry")
            .placeholder(tr("Pregunta sobre el proyecto…", "Ask about the project…"))
            .size(14)
            .padding(12)
            .min_height(44)
            .max_height(160)
            .key_binding(composer_key)
            .on_action(ChatInput)
            .style(move |_, status| text_editor::Style {
                background: p.panel.into(),
                border: iced::border::rounded(12).width(1).color(
                    if matches!(status, text_editor::Status::Focused { .. }) {
                        accent
                    } else {
                        alpha(fg, 0.15)
                    },
                ),
                placeholder: muted,
                value: fg,
                selection: alpha(accent, 0.33),
            });
        let submit = button(
            row![
                glyph(
                    if chat.busy {
                        icon!("x")
                    } else {
                        icon!("send-horizontal")
                    },
                    p.base,
                    15
                ),
                label(
                    if chat.busy {
                        tr("Cancelar", "Cancel")
                    } else {
                        tr("Enviar", "Send")
                    },
                    p.base,
                    13
                )
            ]
            .align_y(Center)
            .spacing(6),
        )
        .padding([13, 15])
        .style(move |_, state| button::Style {
            background: Some(
                alpha(
                    accent,
                    match state {
                        button::Status::Disabled => 0.4,
                        button::Status::Hovered => 0.84,
                        _ => 1.,
                    },
                )
                .into(),
            ),
            border: iced::border::rounded(10),
            ..Default::default()
        })
        .on_press_maybe(if chat.busy {
            Some(Stop)
        } else {
            (chat.pending.is_none() && !chat.input.is_empty()).then_some(Send)
        });
        page = page
            .push(line(fg))
            .push(row![input, submit].spacing(10).align_y(iced::Bottom));
        container(
            container(page)
                .max_width(768)
                .padding([24, 32])
                .height(Fill),
        )
        .center_x(Fill)
        .height(Fill)
        .style(paint(p.base))
        .into()
    }
}
