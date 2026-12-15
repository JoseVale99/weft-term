use crate::{App, Message, Panel, project};
use iced::Task;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Default)]
pub struct Results {
    pub files: Vec<(PathBuf, PathBuf)>,
    pub partial: bool,
}
#[derive(Default)]
pub struct Search {
    pub results: Results,
    pub pending: Option<Instant>,
    pub running: bool,
    pub expanded: Option<(u64, iced::widget::pane_grid::Pane, weft_term::BlockId)>,
}
pub const DELAY: Duration = Duration::from_millis(180);
impl App {
    pub fn roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for screen in self
            .tabs
            .iter()
            .filter(|tab| tab.group.id == self.tab().group.id)
            .flat_map(|tab| tab.panes.iter().map(|(_, s)| s))
        {
            let path = PathBuf::from(&screen.directory);
            if path.is_absolute() && !roots.contains(&path) {
                roots.push(path);
            }
        }
        roots
    }
    pub fn queue_search(&mut self) {
        self.generation += 1;
        self.search = Search::default();
        if self.panel == Some(Panel::Search) && !self.query.trim().is_empty() {
            self.search.pending = Some(Instant::now());
        }
    }
    pub fn find_projects(&mut self) -> Task<Message> {
        if self.panel != Some(Panel::Search)
            || self.search.pending.is_none_or(|t| t.elapsed() < DELAY)
        {
            return Task::none();
        }
        let roots = self.roots();
        let query = self.query.trim().to_lowercase();
        let generation = self.generation;
        self.search.pending = None;
        self.search.running = true;
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let mut results = Results::default();
            for root in roots {
                if tx.is_canceled() {
                    return;
                }
                let Ok((paths, limited)) = project::search(&root, &query) else {
                    results.partial = true;
                    continue;
                };
                results.partial |= limited;
                let room = 100 - results.files.len();
                results.partial |= paths.len() > room;
                results
                    .files
                    .extend(paths.into_iter().take(room).map(|p| (root.clone(), p)));
                if results.files.len() == 100 {
                    results.partial = true;
                    break;
                }
            }
            let _ = tx.send(results);
        });
        Task::perform(
            async move {
                rx.await.unwrap_or_else(|_| Results {
                    partial: true,
                    ..Default::default()
                })
            },
            move |r| Message::ProjectHits(generation, r),
        )
    }
    pub fn select_project(&mut self, root: PathBuf, path: PathBuf) -> std::io::Result<()> {
        if !self.roots().contains(&root) || !path.starts_with(&root) || root.canonicalize()? != root
        {
            return Err(std::io::Error::other("Ruta fuera del proyecto"));
        }
        let folder = if path.is_dir() {
            path.as_path()
        } else {
            path.parent().unwrap_or(&root)
        };
        let old = std::mem::replace(&mut self.file_root, root.clone());
        if let Err(e) = self.open_file(folder) {
            self.file_root = old;
            return Err(e);
        }
        self.document = None;
        self.panel = Some(Panel::Files);
        Ok(())
    }
}

// Zsh writes a padded PROMPT_EOL_MARK before its precmd hooks close the block.
pub fn transcript<'a>(shell: &str, done: bool, output: &'a str) -> &'a str {
    if done
        && shell == "zsh"
        && let Some((text, padding)) = output.rsplit_once('%')
        && padding.len() >= 32
        && padding.bytes().all(|b| b == b' ')
    {
        return text;
    }
    output
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layout, Tab};
    #[test]
    fn project_selection_is_limited_to_open_roots_and_stale_hits_are_ignored() {
        let mut app = App::empty();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let child = root.join("app");
        std::fs::create_dir(&child).unwrap();
        app.tabs.push(Tab::new(1, &Layout::initial(true)));
        let id = app.tab().active;
        app.active().panes.get_mut(id).unwrap().directory = root.to_string_lossy().into_owned();
        app.panel = Some(Panel::Search);
        let _ = app.update(Message::Query("app".into()));
        let first = app.generation;
        let _ = app.update(Message::Query("new".into()));
        let _ = app.update(Message::ProjectHits(
            first,
            Results {
                files: vec![(root.clone(), child.clone())],
                partial: false,
            },
        ));
        assert!(app.search.results.files.is_empty());
        assert!(app.select_project(child.clone(), child.clone()).is_err());
        app.select_project(root, child.clone()).unwrap();
        assert_eq!(app.folder, child);
    }
}

#[test]
fn zsh_prompt_padding_is_not_command_output() {
    let raw = format!("100%\n%{}", " ".repeat(80));
    assert_eq!(transcript("zsh", true, &raw), "100%\n");
    assert_eq!(transcript("bash", true, &raw), raw);
    assert_eq!(transcript("zsh", false, &raw), raw);
    assert_eq!(transcript("zsh", true, "100%  "), "100%  ");
}

#[test]
fn new_output_invalidates_cached_line_hits() {
    let mut screen = crate::terminal::Screen::new();
    screen.feed(b"one\r\n");
    assert!(screen.matching_lines("two").is_empty());
    screen.feed(b"Two");
    assert_eq!(screen.matching_lines("two").len(), 1);
    assert_eq!(screen.matching_lines("one").len(), 1);
}
