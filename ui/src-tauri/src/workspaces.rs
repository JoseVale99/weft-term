//! Named desktop layouts stored using the existing portable layout format.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use weft_term::layout::{LayoutPane, WindowLayout};

use crate::session::DesktopSessions;

pub struct DesktopStore(pub Mutex<weft_store::Store>);

#[derive(Deserialize)]
pub struct TabToSave {
    pub id: u64,
    pub custom_title: Option<String>,
    pub pinned: bool,
}

#[derive(Serialize)]
pub struct OpenedTab {
    pub id: u64,
    pub custom_title: Option<String>,
    pub pinned: bool,
}

#[derive(Serialize)]
pub struct OpenedWorkspace {
    pub tabs: Vec<OpenedTab>,
    pub active: usize,
}

#[tauri::command]
pub async fn workspace_list(
    store: tauri::State<'_, Arc<DesktopStore>>,
) -> Result<Vec<String>, String> {
    let store = Arc::clone(store.inner());
    crate::background(move || list_workspaces(&store)).await
}

fn list_workspaces(store: &DesktopStore) -> Result<Vec<String>, String> {
    Ok(store
        .0
        .lock()
        .map_err(|_| "workspace store unavailable")?
        .workspaces()
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|(name, _)| name)
        .collect())
}

#[tauri::command]
pub async fn workspace_save(
    store: tauri::State<'_, Arc<DesktopStore>>,
    sessions: tauri::State<'_, Arc<DesktopSessions>>,
    name: String,
    tabs: Vec<TabToSave>,
    active: u64,
) -> Result<(), String> {
    let store = Arc::clone(store.inner());
    let sessions = Arc::clone(sessions.inner());
    crate::background(move || save_workspace(&store, &sessions, &name, tabs, active)).await
}

fn save_workspace(
    store: &DesktopStore,
    sessions: &DesktopSessions,
    name: &str,
    tabs: Vec<TabToSave>,
    active: u64,
) -> Result<(), String> {
    if tabs.is_empty() || tabs.len() > 64 {
        return Err("save between 1 and 64 tabs".to_owned());
    }
    let unique: std::collections::BTreeSet<_> = tabs.iter().map(|tab| tab.id).collect();
    if unique.len() != tabs.len() {
        return Err("workspace tabs must refer to distinct sessions".to_owned());
    }
    let focus = tabs
        .iter()
        .position(|tab| tab.id == active)
        .ok_or("active tab is missing")?;
    let mut saved = Vec::with_capacity(tabs.len());
    for tab in tabs {
        if tab
            .custom_title
            .as_ref()
            .is_some_and(|title| title.chars().count() > 64 || title.chars().any(char::is_control))
        {
            return Err("tab name must have at most 64 printable characters".to_owned());
        }
        let snapshot = sessions
            .snapshot(tab.id, None)?
            .ok_or("session snapshot unavailable")?;
        saved.push(LayoutPane {
            pane_cwds: BTreeMap::new(),
            focused_pane: None,
            custom_title: tab.custom_title,
            pinned: tab.pinned,
            cwd: snapshot.cwd,
            layout: None,
            zoomed: false,
        });
    }
    let record = WindowLayout {
        tabs: saved,
        focus,
        sidebar: false,
    }
    .encode();
    store
        .0
        .lock()
        .map_err(|_| "workspace store unavailable")?
        .save_workspace(name, &record)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn workspace_open(
    store: tauri::State<'_, Arc<DesktopStore>>,
    sessions: tauri::State<'_, Arc<DesktopSessions>>,
    name: String,
) -> Result<OpenedWorkspace, String> {
    let store = Arc::clone(store.inner());
    let sessions = Arc::clone(sessions.inner());
    crate::background(move || open_workspace(&store, &sessions, &name)).await
}

fn open_workspace(
    store: &DesktopStore,
    sessions: &DesktopSessions,
    name: &str,
) -> Result<OpenedWorkspace, String> {
    let record = store
        .0
        .lock()
        .map_err(|_| "workspace store unavailable")?
        .workspaces()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|(saved, _)| saved == name)
        .ok_or("workspace is missing")?
        .1;
    let layout = WindowLayout::decode(&record).ok_or("workspace layout is unreadable")?;
    if layout.tabs.is_empty() || layout.tabs.len() > 64 {
        return Err("invalid workspace tab count".to_owned());
    }
    if layout.tabs.iter().any(|tab| tab.layout.is_some()) {
        return Err("This workspace has split panes. Open it with the GPU frontend until desktop split migration is complete.".to_owned());
    }
    let mut opened: Vec<OpenedTab> = Vec::new();
    for tab in layout.tabs {
        let directory = tab
            .focused_pane
            .and_then(|id| tab.pane_cwds.get(&id))
            .or(tab.cwd.as_ref())
            .or_else(|| tab.pane_cwds.values().next())
            .map(std::path::Path::new);
        match sessions.create_in(100, 30, directory, None) {
            Ok(id) => opened.push(OpenedTab {
                id,
                custom_title: tab.custom_title,
                pinned: tab.pinned,
            }),
            Err(error) => {
                for tab in opened {
                    let _ = sessions.close(tab.id);
                }
                return Err(error);
            }
        }
    }
    Ok(OpenedWorkspace {
        active: layout.focus.min(opened.len() - 1),
        tabs: opened,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn store(name: &str) -> (DesktopStore, PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "weft-desktop-workspaces-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        (
            DesktopStore(Mutex::new(weft_store::Store::open(&path).expect("store"))),
            path,
        )
    }

    fn saved_tab(directory: Option<&Path>) -> LayoutPane {
        LayoutPane {
            pane_cwds: BTreeMap::new(),
            focused_pane: None,
            custom_title: None,
            pinned: false,
            cwd: directory.map(|path| path.to_string_lossy().into_owned()),
            layout: None,
            zoomed: false,
        }
    }

    fn record(store: &DesktopStore, name: &str, tabs: Vec<LayoutPane>) {
        let layout = WindowLayout {
            tabs,
            focus: 0,
            sidebar: false,
        };
        store
            .0
            .lock()
            .expect("lock")
            .save_workspace(name, &layout.encode())
            .expect("record");
    }

    #[test]
    fn native_sessions_and_layout_metadata_round_trip_through_redb() {
        let (store, root) = store("roundtrip");
        let first_directory = root.join("API 日本語");
        let second_directory = root.join("Tests");
        std::fs::create_dir_all(&first_directory).expect("first directory");
        std::fs::create_dir_all(&second_directory).expect("second directory");
        let sessions = DesktopSessions::default();
        let first = sessions
            .create_in(80, 24, Some(&first_directory), None)
            .expect("first shell");
        let second = sessions
            .create_in(80, 24, Some(&second_directory), None)
            .expect("second shell");
        save_workspace(
            &store,
            &sessions,
            "Backend",
            vec![
                TabToSave {
                    id: first,
                    custom_title: Some("API 日本語".to_owned()),
                    pinned: true,
                },
                TabToSave {
                    id: second,
                    custom_title: Some("Tests".to_owned()),
                    pinned: false,
                },
            ],
            second,
        )
        .expect("save");
        drop(store);
        let store = DesktopStore(Mutex::new(weft_store::Store::open(&root).expect("reopen")));
        assert_eq!(list_workspaces(&store).expect("list"), ["Backend"]);
        let opened = open_workspace(&store, &sessions, "Backend").expect("open");
        assert_eq!(opened.tabs.len(), 2);
        assert_eq!(opened.active, 1);
        assert!(opened.tabs[0].pinned);
        assert!(!opened.tabs[1].pinned);
        assert_eq!(opened.tabs[0].custom_title.as_deref(), Some("API 日本語"));
        assert_eq!(opened.tabs[1].custom_title.as_deref(), Some("Tests"));
        assert_ne!(opened.tabs[0].id, first);
        let snapshot = sessions
            .snapshot(opened.tabs[0].id, None)
            .expect("snapshot")
            .expect("initial");
        assert_eq!(snapshot.cwd.as_deref(), first_directory.to_str());
        let snapshot = sessions
            .snapshot(opened.tabs[1].id, None)
            .expect("snapshot")
            .expect("initial");
        assert_eq!(snapshot.cwd.as_deref(), second_directory.to_str());
        assert!(sessions.snapshot(first, None).is_ok());
        assert!(sessions.snapshot(second, None).is_ok());
        drop(sessions);
        drop(store);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn invalid_save_requests_leave_the_store_unchanged() {
        let (store, root) = store("invalid");
        let sessions = DesktopSessions::default();
        let id = sessions.create(80, 24).expect("shell");
        let tab = || TabToSave {
            id,
            custom_title: None,
            pinned: false,
        };
        assert!(save_workspace(&store, &sessions, "Empty", Vec::new(), id).is_err());
        assert!(save_workspace(&store, &sessions, "Duplicate", vec![tab(), tab()], id).is_err());
        assert!(save_workspace(&store, &sessions, "Active", vec![tab()], id + 1).is_err());
        assert!(save_workspace(&store, &sessions, " ", vec![tab()], id).is_err());
        assert!(
            save_workspace(
                &store,
                &sessions,
                "Invalid title",
                vec![TabToSave {
                    id,
                    custom_title: Some("Bad\nTitle".to_owned()),
                    pinned: false,
                }],
                id
            )
            .is_err()
        );
        assert!(
            save_workspace(
                &store,
                &sessions,
                "Missing",
                vec![TabToSave {
                    id: id + 1,
                    custom_title: None,
                    pinned: false,
                }],
                id + 1
            )
            .is_err()
        );
        assert!(list_workspaces(&store).expect("list").is_empty());
        drop(sessions);
        drop(store);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn legacy_split_layouts_are_refused_before_any_session_is_created() {
        let (store, root) = store("legacy");
        let sessions = DesktopSessions::default();
        let existing = sessions.create(80, 24).expect("existing shell");
        let mut tab = saved_tab(None);
        let mut tree = weft_term::SplitTree::new(1);
        tree.split(1, 2, weft_term::Orientation::SideBySide);
        tab.layout = Some(tree.encode());
        record(&store, "Split", vec![tab]);
        let error = open_workspace(&store, &sessions, "Split")
            .err()
            .expect("refused");
        assert!(error.contains("split panes"));
        let next = sessions.create(80, 24).expect("next shell");
        assert_eq!(next, existing + 1);
        assert!(sessions.snapshot(existing, None).is_ok());
        drop(sessions);
        drop(store);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn a_failed_partial_open_closes_only_its_new_sessions() {
        let (store, root) = store("rollback");
        let sessions = DesktopSessions::default();
        let existing = sessions.create(80, 24).expect("existing shell");
        record(
            &store,
            "Broken",
            vec![
                saved_tab(Some(&root)),
                saved_tab(Some(&root.join("missing"))),
            ],
        );
        assert!(open_workspace(&store, &sessions, "Broken").is_err());
        assert!(sessions.snapshot(existing, None).is_ok());
        assert!(sessions.snapshot(existing + 1, None).is_err());
        let next = sessions.create(80, 24).expect("next shell");
        assert_eq!(next, existing + 2);
        drop(sessions);
        drop(store);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn legacy_single_pane_directory_maps_are_restored() {
        let (store, root) = store("legacy-directory");
        let sessions = DesktopSessions::default();
        let mut tab = saved_tab(None);
        tab.pane_cwds.insert(7, root.to_string_lossy().into_owned());
        tab.focused_pane = Some(7);
        record(&store, "Legacy", vec![tab]);
        let opened = open_workspace(&store, &sessions, "Legacy").expect("open legacy");
        let snapshot = sessions
            .snapshot(opened.tabs[0].id, None)
            .expect("snapshot")
            .expect("initial");
        assert_eq!(snapshot.cwd.as_deref(), root.to_str());
        drop(sessions);
        drop(store);
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}
