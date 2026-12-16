use super::*;
use iced::widget::{column, opaque};

impl App {
    pub(super) fn action_menu(&self, kind: Panel) -> El<'_> {
        let p = self.palette();
        let keys = &self.prefs.desktop.shortcuts;
        let tab = self.tab();
        let entry = move |title: &str, hint: String, action: Message, enabled: bool| {
            let color = if enabled { p.fg } else { alpha(p.fg, 0.38) };
            button(
                row![
                    label(self.tr(title), color, 13),
                    space().width(Fill),
                    label(hint, p.muted, 11)
                ]
                .spacing(10)
                .align_y(Center),
            )
            .width(Fill)
            .padding([8, 10])
            .style(style(p.accent, false))
            .on_press_maybe(enabled.then(|| MenuAction(Box::new(action))))
        };
        let shortcut = |key: &str| split_hint(key, self.tr("Ctrl Shift"));
        if let Panel::ClipboardAt(id, at) = kind {
            let selected = tab.panes.get(id).is_some_and(|s| s.selection.is_some());
            return iced::widget::responsive(move |size| {
                let menu = column![
                    entry("Copiar", shortcut(&keys.copy), Copy(id), selected),
                    entry("Pegar", shortcut(&keys.paste), Clipboard(id), true)
                ]
                .spacing(2);
                let popup = opaque(
                    container(menu)
                        .width(212)
                        .padding(5)
                        .style(move |_| popup_style(p)),
                );
                container(popup)
                    .padding(
                        iced::Padding::default()
                            .left(at.x.min((size.width - 220.).max(0.)))
                            .top(at.y.min((size.height - 92.).max(0.))),
                    )
                    .into()
            })
            .into();
        }
        let split = kind == Panel::Split;
        let hint = |key: &str| split_hint(key, self.tr("Ctrl Alt Shift"));
        let mut menu = column![].spacing(2);
        if split {
            menu = menu
                .push(entry(
                    "Dividir a la derecha",
                    shortcut(&keys.split_right),
                    Split(Axis::Vertical),
                    tab.panes.len() < crate::workspace::MAX_PANES,
                ))
                .push(entry(
                    "Dividir abajo",
                    shortcut(&keys.split_down),
                    Split(Axis::Horizontal),
                    tab.panes.len() < crate::workspace::MAX_PANES,
                ));
            if tab.panes.len() > 1 {
                menu = menu.push(line(p.fg)).push(entry(
                    "Cerrar panel dividido",
                    hint(&keys.close_pane),
                    Close(tab.active),
                    true,
                ))
            }
        } else {
            let can_move = |i: usize| self.tabs.get(i).is_some_and(|t| t.pinned == tab.pinned);
            menu = menu
                .push(entry(
                    "Guardar espacio",
                    hint(&keys.save_workspace),
                    Open(Panel::SaveSpace),
                    true,
                ))
                .push(entry("Administrar espacios", String::new(), Manage, true))
                .push(entry("Archivos", String::new(), Open(Panel::Files), true))
                .push(entry(
                    "Estado de Git",
                    String::new(),
                    Open(Panel::Changes),
                    true,
                ))
                .push(line(p.fg))
                .push(entry(
                    "Renombrar sesión",
                    hint(&keys.rename_tab),
                    Rename(self.index),
                    true,
                ))
                .push(entry(
                    if tab.pinned {
                        "Desfijar sesión"
                    } else {
                        "Fijar sesión"
                    },
                    String::new(),
                    PinTab,
                    true,
                ))
                .push(entry(
                    "Mover a la izquierda",
                    String::new(),
                    MoveTab(-1),
                    self.index > 0 && can_move(self.index - 1),
                ))
                .push(entry(
                    "Mover a la derecha",
                    String::new(),
                    MoveTab(1),
                    can_move(self.index + 1),
                ))
                .push(line(p.fg))
                .push(entry(
                    "Cerrar sesión",
                    shortcut(&keys.close_tab),
                    CloseTab(self.index),
                    true,
                ));
        }
        let popup = opaque(
            container(menu)
                .width(292)
                .padding(5)
                .style(move |_| popup_style(p)),
        );
        container(popup)
            .align_right(Fill)
            .padding(
                iced::Padding::default()
                    .top(43)
                    .right(if split { 46 } else { 10 }),
            )
            .into()
    }
    pub(super) fn tool_tabs(&self, selected: Panel) -> El<'_> {
        let p = self.palette();
        let mut group = row![].spacing(2);
        for (panel, name) in [
            (Panel::Files, "Archivos"),
            (Panel::History, "Bloques"),
            (Panel::Search, "Buscar"),
        ] {
            let active = selected == panel;
            group = group.push(
                button(
                    label(self.tr(name), if active { p.accent } else { p.muted }, 11)
                        .align_x(Center)
                        .width(Fill),
                )
                .width(Fill)
                .padding([6, 2])
                .style(style(p.accent, active))
                .on_press_maybe((!active).then_some(Open(panel))),
            );
        }
        container(group)
            .padding(4)
            .style(move |_| container::background(p.base).border(iced::border::rounded(7)))
            .into()
    }
}
pub(super) fn popup_style(p: &Colors) -> container::Style {
    container::Style {
        shadow: iced::Shadow {
            color: alpha(Color::BLACK, 0.28),
            offset: iced::Vector::new(0., 7.),
            blur_radius: 18.,
        },
        ..container::background(p.panel)
            .border(iced::border::rounded(9).width(1).color(alpha(p.fg, 0.15)))
    }
}
