use crate::{App, Message, Panel};
use iced::{
    keyboard::{Modifiers, key::Physical},
    widget::pane_grid::Axis,
};
use weft_config::Shortcuts;
pub struct Binding {
    pub label: &'static str,
    pub group: &'static str,
    pub get: fn(&Shortcuts) -> &String,
    set: fn(&mut Shortcuts, String),
    name: &'static str,
}
pub const BINDINGS: &[Binding] = &[
    Binding {
        label: "Nueva pestaña",
        group: "Ctrl Shift",
        get: |s| &s.new_tab,
        set: |s, k| s.new_tab = k,
        name: "new_tab",
    },
    Binding {
        label: "Cerrar pestaña",
        group: "Ctrl Shift",
        get: |s| &s.close_tab,
        set: |s, k| s.close_tab = k,
        name: "close_tab",
    },
    Binding {
        label: "Dividir a la derecha",
        group: "Ctrl Shift",
        get: |s| &s.split_right,
        set: |s, k| s.split_right = k,
        name: "split_right",
    },
    Binding {
        label: "Dividir abajo",
        group: "Ctrl Shift",
        get: |s| &s.split_down,
        set: |s, k| s.split_down = k,
        name: "split_down",
    },
    Binding {
        label: "Enfocar siguiente panel",
        group: "Ctrl Shift",
        get: |s| &s.next_pane,
        set: |s, k| s.next_pane = k,
        name: "next_pane",
    },
    Binding {
        label: "Buscar en el espacio",
        group: "Ctrl Shift",
        get: |s| &s.search,
        set: |s, k| s.search = k,
        name: "search",
    },
    Binding {
        label: "Copiar selección de terminal",
        group: "Ctrl Shift",
        get: |s| &s.copy,
        set: |s, k| s.copy = k,
        name: "copy",
    },
    Binding {
        label: "Pegar en la terminal",
        group: "Ctrl Shift",
        get: |s| &s.paste,
        set: |s, k| s.paste = k,
        name: "paste",
    },
    Binding {
        label: "Reabrir última pestaña",
        group: "Ctrl Alt Shift",
        get: |s| &s.reopen_tab,
        set: |s, k| s.reopen_tab = k,
        name: "reopen_tab",
    },
    Binding {
        label: "Cerrar panel dividido",
        group: "Ctrl Alt Shift",
        get: |s| &s.close_pane,
        set: |s, k| s.close_pane = k,
        name: "close_pane",
    },
    Binding {
        label: "Renombrar pestaña",
        group: "Ctrl Alt Shift",
        get: |s| &s.rename_tab,
        set: |s, k| s.rename_tab = k,
        name: "rename_tab",
    },
    Binding {
        label: "Abrir o cerrar el explorador",
        group: "Ctrl Alt Shift",
        get: |s| &s.toggle_explorer,
        set: |s, k| s.toggle_explorer = k,
        name: "toggle_explorer",
    },
    Binding {
        label: "Abrir o cerrar los bloques",
        group: "Ctrl Alt Shift",
        get: |s| &s.toggle_blocks,
        set: |s, k| s.toggle_blocks = k,
        name: "toggle_blocks",
    },
    Binding {
        label: "Mostrar u ocultar sesiones",
        group: "Ctrl Alt Shift",
        get: |s| &s.toggle_sessions,
        set: |s, k| s.toggle_sessions = k,
        name: "toggle_sessions",
    },
    Binding {
        label: "Guardar espacio",
        group: "Ctrl Alt Shift",
        get: |s| &s.save_workspace,
        set: |s, k| s.save_workspace = k,
        name: "save_workspace",
    },
    Binding {
        label: "Abrir Ajustes",
        group: "Ctrl",
        get: |s| &s.settings,
        set: |s, k| s.settings = k,
        name: "settings",
    },
    Binding {
        label: "Guardar archivo en el editor",
        group: "Ctrl",
        get: |s| &s.save_file,
        set: |s, k| s.save_file = k,
        name: "save_file",
    },
    Binding {
        label: "Cerrar archivo en el editor",
        group: "Ctrl",
        get: |s| &s.close_file,
        set: |s, k| s.close_file = k,
        name: "close_file",
    },
    Binding {
        label: "Subir por el historial",
        group: "Shift",
        get: |s| &s.scroll_up,
        set: |s, k| s.scroll_up = k,
        name: "scroll_up",
    },
    Binding {
        label: "Bajar por el historial",
        group: "Shift",
        get: |s| &s.scroll_down,
        set: |s, k| s.scroll_down = k,
        name: "scroll_down",
    },
    Binding {
        label: "Volver al final de la terminal",
        group: "",
        get: |s| &s.return_live,
        set: |s, k| s.return_live = k,
        name: "return_live",
    },
    Binding {
        label: "Cancelar selección de terminal",
        group: "",
        get: |s| &s.clear_selection,
        set: |s, k| s.clear_selection = k,
        name: "clear_selection",
    },
];
pub fn change(keys: &mut Shortcuts, index: usize, key: String) -> Result<(), String> {
    let binding = &BINDINGS[index];
    if BINDINGS.iter().any(|other| {
        other.name != binding.name && other.group == binding.group && (other.get)(keys) == &key
    }) {
        return Err("Ese atajo ya está en uso".into());
    }
    (binding.set)(keys, key);
    Ok(())
}
impl App {
    pub fn shortcut(&self, key: Physical, m: Modifiers) -> Option<Message> {
        let Physical::Code(code) = key else {
            return None;
        };
        let group = match (m.command(), m.shift(), m.alt()) {
            (true, true, true) => "Ctrl Alt Shift",
            (true, true, false) => "Ctrl Shift",
            (true, false, false) => "Ctrl",
            (false, true, false) => "Shift",
            (false, false, false) => "",
            _ => return None,
        };
        if group.is_empty()
            && self.tab().current().offset == 0
            && self.tab().current().selection.is_none()
        {
            return None;
        }
        if group == "Ctrl Shift"
            && code == iced::keyboard::key::Code::Space
            && self.terminal_input_enabled()
            && !self.tab().current().term.grid.alt_active()
        {
            return Some(Message::Open(Panel::Prompt(crate::prompt::Kind::Command)));
        }
        let key = format!("{code:?}");
        let keys = &self.prefs.desktop.shortcuts;
        let b = BINDINGS
            .iter()
            .find(|b| b.group == group && (b.get)(keys) == &key)
            .or_else(|| {
                // Only Command on macOS is both the platform command key and Logo.
                // Explicit bindings in the unshifted group take precedence.
                if group != "Ctrl" || !m.logo() || m.control() {
                    return None;
                }
                BINDINGS
                    .iter()
                    .find(|b| matches!(b.name, "copy" | "paste") && (b.get)(keys) == &key)
            })?;
        let id = self.tab().active;
        let screen = self.tab().current();
        let page = screen.term.grid.rows() as isize;
        use Message::*;
        Some(match b.name {
            "new_tab" => New,
            "close_tab" => CloseTab(self.index),
            "split_right" => Split(Axis::Vertical),
            "split_down" => Split(Axis::Horizontal),
            "next_pane" => {
                let mut panes = self
                    .tab()
                    .panes
                    .iter()
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>();
                panes.sort();
                let pos = panes.iter().position(|x| *x == id)?;
                Focus(panes[(pos + 1) % panes.len()])
            }
            "search" => Open(Panel::Search),
            "copy" if self.terminal_input_enabled() => Copy(id),
            "paste" if self.terminal_input_enabled() => Clipboard(id),
            "reopen_tab" => Reopen,
            "close_pane" => Close(id),
            "rename_tab" => Rename(self.index),
            "toggle_explorer" => Open(Panel::Files),
            "toggle_blocks" => Open(Panel::History),
            "toggle_sessions" => Sidebar,
            "save_workspace" => Open(Panel::SaveSpace),
            "settings" => Open(Panel::Settings),
            "save_file" if self.panel == Some(Panel::Files) => SaveFile,
            "close_file" if self.panel == Some(Panel::Files) && self.document.is_some() => {
                BackToFiles
            }
            "close_file" if self.panel == Some(Panel::Files) => Dismiss,
            "scroll_up" if self.terminal_input_enabled() => Scroll(id, page),
            "scroll_down" if self.terminal_input_enabled() => Scroll(id, -page),
            "return_live" if self.terminal_input_enabled() && screen.offset != 0 => {
                Scroll(id, -(screen.offset as isize))
            }
            "clear_selection" if self.terminal_input_enabled() && screen.selection.is_some() => {
                Scroll(id, 0)
            }
            _ => return None,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_keys_only_conflict_in_the_same_group() {
        let mut keys = Shortcuts::default();
        assert!(change(&mut keys, 0, "KeyW".into()).is_err());
        assert_eq!(keys.new_tab, "KeyT");
        assert!(change(&mut keys, 0, "KeyR".into()).is_ok());
        assert_eq!(keys.new_tab, "KeyR");
    }
}

#[test]
fn native_clipboard_respects_terminal_focus_and_rebindings() {
    use iced::keyboard::key::Code;
    let mut app = App::empty();
    app.prefs.desktop.shortcuts = Shortcuts::default();
    let v = Physical::Code(Code::KeyV);
    assert!(matches!(
        app.shortcut(v, Modifiers::COMMAND | Modifiers::SHIFT),
        Some(Message::Clipboard(_))
    ));
    assert_eq!(
        matches!(
            app.shortcut(Physical::Code(Code::KeyC), Modifiers::LOGO),
            Some(Message::Copy(_))
        ),
        Modifiers::LOGO.command()
    );
    let native = app.shortcut(v, Modifiers::LOGO);
    assert_eq!(
        matches!(native, Some(Message::Clipboard(_))),
        Modifiers::LOGO.command()
    );
    assert!(
        app.shortcut(Physical::Code(Code::KeyC), Modifiers::CTRL)
            .is_none()
    );
    app.panel = Some(Panel::Files);
    app.editor_focused = true;
    assert!(app.shortcut(v, Modifiers::LOGO).is_none());
    app.editor_focused = false;
    app.prefs.desktop.shortcuts.paste = "KeyP".into();
    assert!(app.shortcut(v, Modifiers::LOGO).is_none());
}
