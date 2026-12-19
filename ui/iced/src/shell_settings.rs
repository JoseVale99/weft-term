use crate::{App, Message, Panel, workspace::Preferences};
use iced::Task;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Options {
    context: bool,
    icons: bool,
    user: bool,
    host: bool,
    time: bool,
    node: bool,
    hide_directory: bool,
    hide_git: bool,
    symbol: weft_config::PromptSymbol,
}
impl From<&Preferences> for Options {
    fn from(p: &Preferences) -> Self {
        let d = &p.desktop;
        Self {
            context: p.context,
            icons: d.listing_icons,
            user: d.prompt_user,
            host: d.prompt_host,
            time: d.prompt_time,
            node: d.prompt_node,
            hide_directory: d.prompt_hide_directory,
            hide_git: d.prompt_hide_git,
            symbol: d.prompt_symbol,
        }
    }
}

/// Publish just shell-facing values, separately from TOML so all supported
/// shells can read them with builtins. Replacement exposes one complete
/// snapshot to readers, even when terminals are prompting during Save.
pub fn publish(path: &std::path::Path, prefs: &Preferences) -> std::io::Result<()> {
    use std::io::Write as _;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;
    let o = Options::from(prefs);
    let symbol = match o.symbol {
        weft_config::PromptSymbol::Chevron => b'0',
        weft_config::PromptSymbol::Dollar => b'1',
        weft_config::PromptSymbol::Colon => b'2',
    };
    let mut bytes = [b'0'; 10];
    for (byte, enabled) in bytes.iter_mut().zip([
        o.context,
        o.icons,
        o.user,
        o.host,
        o.time,
        o.node,
        o.hide_directory,
        o.hide_git,
    ]) {
        *byte += u8::from(enabled);
    }
    bytes[8] = symbol;
    bytes[9] = b'\n';
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

impl App {
    pub fn outdated_shells(&self) -> usize {
        let options = Options::from(&self.saved);
        self.tabs
            .iter()
            .flat_map(|tab| tab.panes.iter())
            .filter(|(_, s)| s.outdated(options))
            .count()
    }
    pub fn restart_shells(&mut self) -> Task<Message> {
        if !std::mem::take(&mut self.confirm_restart)
            || self.panel != Some(Panel::Settings)
            || self.appearance_dirty()
        {
            return Task::none();
        }
        let options = Options::from(&self.saved);
        let mut tasks = Vec::new();
        let mut failed = false;
        for tab in &mut self.tabs {
            for (&id, screen) in tab.panes.iter_mut() {
                if screen.outdated(options) {
                    match screen.restart(tab.id, id, &self.saved) {
                        Ok(task) => tasks.push(task),
                        Err(_) => failed = true,
                    }
                }
            }
        }
        self.notice = if failed {
            "No se pudieron reiniciar todas las terminales"
        } else {
            "Terminales reiniciadas"
        }
        .into();
        Task::batch(tasks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{Layout, Tab};
    #[test]
    fn publish_replaces_the_complete_data_only_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shell-options");
        let mut prefs = Preferences {
            context: false,
            ..Preferences::default()
        };
        let d = &mut prefs.desktop;
        d.listing_icons = false;
        d.prompt_user = true;
        d.prompt_host = false;
        d.prompt_time = true;
        d.prompt_node = false;
        d.prompt_hide_directory = true;
        d.prompt_hide_git = false;
        d.prompt_symbol = weft_config::PromptSymbol::Chevron;
        publish(&path, &prefs).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"001010100\n");
        prefs.context = true;
        prefs.desktop.prompt_symbol = weft_config::PromptSymbol::Dollar;
        publish(&path, &prefs).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"101010101\n");
    }

    #[test]
    fn restart_is_explicit_and_only_uses_saved_shell_preferences() {
        let mut app = App::empty();
        app.tabs.push(Tab::new(1, &Layout::initial(true)));
        let pane = app.tab().active;
        let old = Options::from(&app.saved);
        let screen = app.active().panes.get_mut(pane).unwrap();
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        screen.input = Some(std::sync::Arc::new(tx));
        screen.started_with = Some(old);
        app.saved.opacity = 0.82;
        assert_eq!(app.outdated_shells(), 0);
        app.saved.desktop.prompt_time = !app.saved.desktop.prompt_time;
        app.prefs = app.saved.clone();
        app.panel = Some(Panel::Settings);
        assert_eq!(app.outdated_shells(), 1);
        let _ = app.update(Message::RestartShells);
        assert_eq!(app.tab().current().epoch, 0);
        let _ = app.update(Message::AskRestart);
        assert!(app.confirm_restart);
        let _ = app.update(Message::Dismiss);
        assert!(!app.confirm_restart);
        assert_eq!(app.panel, Some(Panel::Settings));
        app.active()
            .panes
            .get_mut(pane)
            .unwrap()
            .end("closed".into());
        assert_eq!(app.outdated_shells(), 0);
    }
    #[test]
    fn stale_pty_events_do_not_replace_the_new_prompt_or_close_its_shell() {
        let mut app = App::empty();
        app.tabs.push(Tab::new(1, &Layout::initial(true)));
        let pane = app.tab().active;
        app.active().panes.get_mut(pane).unwrap().epoch = 1;
        let _ = app.update(Message::Output(1, pane, 0, b"stale".to_vec()));
        let _ = app.update(Message::Ended(1, pane, 0, "old".into()));
        let _ = app.update(Message::Output(1, pane, 1, b"fresh".to_vec()));
        assert_eq!(app.tab().current().copy_text(), "fresh");
        assert!(app.tab().current().error.is_none());
    }
}
