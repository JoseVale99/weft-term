use crate::{App, Message, workspace};
use iced::{Task, keyboard, widget::text_editor};
use std::{io::Read, path::Path};

pub struct Transfer {
    pub import: bool,
    pub picking: bool,
    pub content: text_editor::Content,
    pub error: String,
}

fn read(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err("Se requiere un archivo de texto".into());
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(65537).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() > 65536 {
        return Err("El archivo supera los 64 KiB".into());
    }
    Ok(text)
}
impl App {
    pub fn start_transfer(&mut self, import: bool) -> Task<Message> {
        let data = if import {
            Ok(String::new())
        } else {
            workspace::export(&self.prefs)
        };
        match data {
            Ok(data) => {
                self.transfer = Some(Transfer {
                    import,
                    picking: false,
                    content: text_editor::Content::with_text(&data),
                    error: String::new(),
                });
                self.notice.clear();
                return iced::widget::operation::focus("transfer");
            }
            Err(e) => self.notice = e,
        }
        Task::none()
    }
    pub fn update_transfer(&mut self, msg: &Message) -> Option<Task<Message>> {
        use Message::*;
        let t = self.transfer.as_mut()?;
        match msg {
            Dismiss
            | Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => self.transfer = None,
            PickToml if t.import && !t.picking => {
                t.picking = true;
                self.generation += 1;
                let id = self.generation;
                let title = if self.prefs.english {
                    "Select a TOML file"
                } else {
                    "Seleccionar archivo TOML"
                };
                return Some(Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter("TOML", &["toml", "TOML"])
                            .add_filter("Text", &["txt"])
                            .pick_file()
                            .await?;
                        Some(read(file.path()))
                    },
                    move |result| TomlPicked(id, result),
                ));
            }
            TomlPicked(id, result) if t.picking && *id == self.generation => {
                t.picking = false;
                if let Some(result) = result {
                    match result {
                        Ok(text) => {
                            t.content = text_editor::Content::with_text(text);
                            t.error.clear();
                        }
                        Err(e) => t.error = e.clone(),
                    }
                }
            }
            TransferEdit(_) | TransferDrop(_) | TransferAccept if t.picking => {}
            TransferEdit(a) if t.import || !a.is_edit() => {
                t.error.clear();
                t.content.perform(a.clone());
            }
            TransferDrop(path) if t.import => match read(path) {
                Ok(value) => {
                    t.content = text_editor::Content::with_text(&value);
                    t.error.clear();
                }
                Err(e) => t.error = e,
            },
            TransferAccept if t.import => {
                match workspace::import(&t.content.text(), &self.themes) {
                    Ok(mut prefs) => {
                        self.opacity_changed = None;
                        // Appearance-only TOML import/export does not replace the shell.
                        prefs.shell.clone_from(&self.prefs.shell);
                        prefs
                            .startup_directory
                            .clone_from(&self.prefs.startup_directory);
                        prefs.restore_session = self.prefs.restore_session;
                        prefs.sidebar = self.prefs.sidebar;
                        // Font metrics are derived locally and never part of TOML.
                        if prefs.family == self.saved.family && prefs.font == self.saved.font {
                            prefs.advance = self.saved.advance;
                        }
                        // These TOML fields have dedicated controls in Preferences. Keep
                        // the redundant nested values stable for change detection.
                        let base = &self.saved.desktop;
                        prefs.desktop.cursor = base.cursor;
                        prefs.desktop.language = base.language;
                        prefs.desktop.density = base.density;
                        prefs.desktop.terminal_context = base.terminal_context;
                        prefs.desktop.font_family.clone_from(&base.font_family);
                        self.prefs = prefs;
                        self.theme_data = self.palette().export();
                        self.invalidate();
                        self.notice = self
                            .tr(if self.appearance_dirty() {
                                "TOML importado. Guarda para conservarlo."
                            } else {
                                "Ajustes sin cambios"
                            })
                            .into();
                        self.transfer = None;
                    }
                    Err(e) => t.error = e,
                }
            }
            TransferAccept => {
                let data = t.content.text();
                self.transfer = None;
                self.notice = self.tr("TOML copiado al portapapeles").into();
                return Some(iced::clipboard::write(data));
            }
            Output(..) | Ended(..) | Resize(..) | Bounds(..) | Focused(_) | Blink
            | ProbeResult(_) | ImportedSpaces(_) | Agent(_) => return None,
            _ => {}
        }
        Some(Task::none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Message::*;
    #[test]
    fn importing_unchanged_appearance_does_not_require_resaving() {
        let mut app = App::empty();
        app.panel = Some(crate::Panel::Settings);
        app.prefs.family = "Monospace".into();
        app.prefs.cursor = 1;
        app.prefs.desktop.cursor = weft_config::Cursor::Block;
        app.saved = app.prefs.clone();
        let _ = app.update(ExportToml);
        app.transfer.as_mut().unwrap().import = true;
        let _ = app.update(TransferAccept);
        assert_eq!(app.saved, app.prefs);
        assert!(!app.appearance_dirty());
    }
    #[test]
    fn dropping_toml_requires_explicit_preview_and_does_not_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appearance.toml");
        let mut app = App::empty();
        app.panel = Some(crate::Panel::Settings);
        let saved = app.saved.clone();
        let mut changed = saved.clone();
        app.prefs.startup_directory = dir.path().display().to_string();
        let before_preview = app.prefs.clone();
        changed.opacity = 0.57;
        changed.font = if saved.font == 17 { 19 } else { 17 };
        std::fs::write(&path, workspace::export(&changed).unwrap()).unwrap();
        let _ = app.update(ImportToml);
        let _ = app.update(TransferDrop(path.clone()));
        assert_eq!(app.prefs, before_preview);
        let _ = app.update(TransferAccept);
        assert_eq!(
            app.prefs.startup_directory,
            dir.path().display().to_string()
        );
        assert!(app.transfer.is_none());
        assert_eq!(app.prefs.opacity, 0.57);
        assert_eq!(app.prefs.font, changed.font);
        assert_eq!(
            app.prefs.advance,
            crate::typography::advance(&changed.family, changed.font)
        );
        assert!(app.appearance_dirty());
        assert_eq!(app.saved, saved);
        std::fs::write(&path, "x".repeat(65537)).unwrap();
        assert!(read(&path).is_err());
        let _ = app.update(ImportToml);
        let _ = app.update(TransferAccept);
        assert!(!app.transfer.as_ref().unwrap().error.is_empty());
        let _ = app.update(Dismiss);
        assert_eq!(app.prefs.opacity, 0.57);
    }
}

#[cfg(test)]
mod picker_tests {
    use super::*;
    use Message::*;
    #[test]
    fn cancel_and_late_file_selection_preserve_the_current_text() {
        let mut app = App::empty();
        app.panel = Some(crate::Panel::Settings);
        let _ = app.update(ImportToml);
        let _ = app.update(PickToml);
        let id = app.generation;
        let _ = app.update(Dismiss);
        let _ = app.update(ImportToml);
        app.transfer.as_mut().unwrap().content = text_editor::Content::with_text("draft");
        let _ = app.update(PickToml);
        let _ = app.update(TomlPicked(id, Some(Ok("stale".into()))));
        assert!(app.transfer.as_ref().unwrap().picking);
        let _ = app.update(TomlPicked(app.generation, None));
        let t = app.transfer.as_ref().unwrap();
        assert!(!t.picking);
        assert_eq!(t.content.text(), "draft");
        let _ = app.update(PickToml);
        let _ = app.update(TomlPicked(app.generation, Some(Ok("new text".to_owned()))));
        assert_eq!(app.transfer.as_ref().unwrap().content.text(), "new text");
        assert!(!app.appearance_dirty());
    }
}
