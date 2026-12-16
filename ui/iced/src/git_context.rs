//! Event-driven Git context for the visible pane. No idle timer or per-tab workers.
use crate::{App, Message};
use iced::{Task, widget::pane_grid::Pane};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone, Debug)]
pub struct Status {
    pub branch: String,
    pub dirty: bool,
}

fn parse(bytes: &[u8]) -> Option<Status> {
    let mut branch = None;
    let mut oid = None;
    let mut dirty = false;
    for record in bytes.split(|&b| b == 0).filter(|s| !s.is_empty()) {
        if let Some(head) = record.strip_prefix(b"# branch.head ") {
            branch = Some(head);
        } else if let Some(hash) = record.strip_prefix(b"# branch.oid ") {
            oid = Some(hash);
        } else if !record.starts_with(b"# ") {
            dirty = true;
        }
    }
    let name = match branch? {
        b"(detached)" => oid?.get(..7)?,
        head => head,
    };
    Some(Status {
        branch: String::from_utf8_lossy(name).into_owned(),
        dirty,
    })
}

fn read(directory: &Path) -> Option<Status> {
    if !directory.is_absolute() || !directory.ancestors().any(|p| p.join(".git").exists()) {
        return None;
    }
    let mut child = Command::new("git")
        .current_dir(directory)
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--no-renames",
            "--no-ahead-behind",
            "--untracked-files=normal",
            "--ignore-submodules=all",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Headers precede paths. Stop once we have enough output to prove a change.
    let mut bytes = Vec::new();
    let result = child.stdout.take()?.take(65536).read_to_end(&mut bytes);
    let status = child.wait().ok()?;
    result.ok()?;
    if !status.success() && bytes.len() < 65536 {
        return None;
    }
    parse(&bytes)
}

type Key = (u64, Pane, u64, u64);

#[derive(Default)]
pub struct Tracker {
    key: Option<Key>,
    directory: String,
    running: bool,
    queued: bool,
    pub status: Option<Status>,
}
impl Tracker {
    fn request(&mut self, key: Key, directory: &str, force: bool) -> bool {
        if self.key == Some(key) && self.directory == directory && !force {
            return false;
        }
        if self.directory != directory {
            self.status = None;
            self.directory = directory.to_owned();
        }
        self.key = Some(key);
        if self.running {
            self.queued = true;
            false
        } else {
            self.running = true;
            true
        }
    }

    fn complete(&mut self, status: Option<Status>) -> bool {
        if std::mem::take(&mut self.queued) {
            return true;
        }
        self.running = false;
        self.status = status;
        false
    }

    fn query(&self) -> Task<Message> {
        let path = self.directory.clone();
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("git-context".into())
            .spawn(move || {
                let _ = tx.send(read(Path::new(&path)));
            });
        Task::perform(
            async move { rx.await.unwrap_or_default() },
            Message::GitContext,
        )
    }
}

impl App {
    // Only the outer Iced event loop schedules queries, never nested UI actions.
    pub(super) fn handle(&mut self, message: Message) -> Task<Message> {
        if let Message::GitContext(result) = message {
            return if self.git.complete(result) {
                self.git.query()
            } else {
                Task::none()
            };
        }
        let force = matches!(
            message,
            Message::Focused(true)
                | Message::SaveFile
                | Message::ResolveLeave(true)
                | Message::ChangesReady(..)
        );
        let task = self.update(message);
        if let Some(tab) = self.tabs.get(self.index) {
            let screen = tab.current();
            let key = (tab.id, tab.active, screen.epoch, screen.prompt_epoch);
            if self.git.request(key, &screen.directory, force) {
                return Task::batch([task, self.git.query()]);
            }
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_distinguishes_clean_modified_untracked_and_detached_states() {
        let clean = b"# branch.oid 00123456789ab\0# branch.head main\0";
        let status = parse(clean).unwrap();
        assert_eq!(status.branch, "main");
        assert!(!status.dirty);
        for record in ["? file", "1 M. N... file", "u UU file"] {
            let mut changed = clean.to_vec();
            changed.extend_from_slice(record.as_bytes());
            assert!(parse(&changed).unwrap().dirty);
        }
        assert_eq!(
            parse(b"# branch.oid 00123456789ab\0# branch.head (detached)\0")
                .unwrap()
                .branch,
            "0012345"
        );
        assert!(parse(b"").is_none());
    }

    #[test]
    fn background_query_coalesces_changes_and_ignores_stale_results() {
        let mut app = App::empty();
        app.tabs.push(crate::workspace::Tab::new(
            1,
            &crate::workspace::Layout::initial(true),
        ));
        let tab = app.tab();
        let key = (tab.id, tab.active, 0, 0);
        let mut tracker = Tracker::default();
        assert!(tracker.request(key, "/a", false));
        assert!(!tracker.request(key, "/a", false));
        assert!(!tracker.request(key, "/b", false));
        assert!(tracker.complete(Some(Status {
            branch: "old".into(),
            dirty: true
        })));
        assert!(tracker.status.is_none());
        assert!(!tracker.complete(Some(Status {
            branch: "new".into(),
            dirty: false
        })));
        assert_eq!(tracker.status.unwrap().branch, "new");
    }
}
