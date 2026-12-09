//! Named desktop layouts stored using the existing portable layout format.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use weft_term::layout::{LayoutNode, LayoutPane, Orientation, SplitTree, WindowLayout};

use crate::session::DesktopSessions;

pub struct DesktopStore(pub Arc<Mutex<weft_store::Store>>);

#[derive(Deserialize)]
pub struct TabToSave {
    pub id: u64,
    pub custom_title: Option<String>,
    pub pinned: bool,
    pub layout: Option<LayoutNode>,
    pub focused: Option<usize>,
}

#[derive(Serialize)]
pub struct OpenedTab {
    pub id: u64,
    pub custom_title: Option<String>,
    pub pinned: bool,
    pub layout: LayoutNode,
    pub focused: usize,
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
    let mut pane_ids = BTreeSet::new();
    for tab in tabs {
        let tree = checked_tree(tab.layout.clone(), tab.id)?;
        if tree.leaves().into_iter().any(|pane| !pane_ids.insert(pane)) {
            return Err("workspace panes must refer to distinct sessions".to_owned());
        }
        saved.push(capture_tab(sessions, tab, &tree)?);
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

fn capture_tab(
    sessions: &DesktopSessions,
    tab: TabToSave,
    tree: &SplitTree,
) -> Result<LayoutPane, String> {
    if tab
        .custom_title
        .as_ref()
        .is_some_and(|title| title.chars().count() > 64 || title.chars().any(char::is_control))
    {
        return Err("tab name must have at most 64 printable characters".to_owned());
    }
    let leaves = tree.leaves();
    let focused = tab.focused.unwrap_or(leaves[0]);
    if !tree.contains(focused) {
        return Err("focused pane is missing".to_owned());
    }
    let mut pane_cwds = BTreeMap::new();
    for &pane in &leaves {
        if let Some(cwd) = sessions.cwd(pane as u64)? {
            pane_cwds.insert(pane, cwd);
        }
    }
    Ok(LayoutPane {
        cwd: pane_cwds.get(&focused).cloned(),
        pane_cwds,
        focused_pane: Some(focused),
        custom_title: tab.custom_title,
        pinned: tab.pinned,
        layout: (leaves.len() > 1).then(|| tree.encode()),
        zoomed: false,
    })
}

#[tauri::command]
pub async fn tab_close(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    tab: TabToSave,
) -> Result<LayoutPane, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || close_tab(&sessions, tab)).await
}

fn close_tab(sessions: &DesktopSessions, tab: TabToSave) -> Result<LayoutPane, String> {
    let tree = checked_tree(tab.layout.clone(), tab.id)?;
    let remembered = capture_tab(sessions, tab, &tree)?;
    sessions.close_many(tree.leaves().into_iter().map(|pane| pane as u64))?;
    Ok(remembered)
}

#[tauri::command]
pub async fn tab_reopen(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    settings: tauri::State<'_, crate::SettingsPath>,
    tab: LayoutPane,
) -> Result<OpenedTab, String> {
    let sessions = Arc::clone(state.inner());
    let path = settings.0.clone();
    crate::background(move || {
        let config = weft_config::Config::load(path).map_err(|error| error.to_string())?;
        let mut opened = restore_tabs(&sessions, vec![tab], config.terminal.shell.as_deref())?;
        opened.pop().ok_or_else(|| "tab is missing".to_owned())
    })
    .await
}

fn checked_tree(layout: Option<LayoutNode>, id: u64) -> Result<SplitTree, String> {
    let tree = match layout {
        Some(layout) => SplitTree::from_layout(&layout).ok_or("invalid split layout")?,
        None => SplitTree::new(usize::try_from(id).map_err(|_| "invalid pane id")?),
    };
    if tree.leaves().len() > 16 {
        return Err("a tab supports at most 16 panes".to_owned());
    }
    Ok(tree)
}

#[derive(Deserialize)]
pub enum PaneAction {
    Split(Orientation),
    Close,
}

#[derive(Serialize)]
pub struct PaneChange {
    layout: LayoutNode,
    focused: usize,
}

#[tauri::command]
pub async fn pane_change(
    sessions: tauri::State<'_, Arc<DesktopSessions>>,
    settings: tauri::State<'_, crate::SettingsPath>,
    layout: LayoutNode,
    focused: usize,
    action: PaneAction,
) -> Result<PaneChange, String> {
    let sessions = Arc::clone(sessions.inner());
    let path = settings.0.clone();
    crate::background(move || {
        let config = weft_config::Config::load(path).map_err(|error| error.to_string())?;
        change_pane(
            &sessions,
            layout,
            focused,
            action,
            config.terminal.shell.as_deref(),
        )
    })
    .await
}

fn change_pane(
    sessions: &DesktopSessions,
    layout: LayoutNode,
    focused: usize,
    action: PaneAction,
    shell: Option<&str>,
) -> Result<PaneChange, String> {
    let mut tree = checked_tree(Some(layout), 0)?;
    if !tree.contains(focused) {
        return Err("focused pane is missing".to_owned());
    }
    let focused = match action {
        PaneAction::Split(orientation) => {
            if tree.leaves().len() >= 16 {
                return Err("a tab supports at most 16 panes".to_owned());
            }
            let id = sessions.create_child(focused as u64, 100, 30, shell)? as usize;
            tree.split(focused, id, orientation);
            id
        }
        PaneAction::Close => {
            let next = tree
                .remove(focused)
                .ok_or("close the tab to remove its last pane")?;
            sessions.close(focused as u64)?;
            next
        }
    };
    Ok(PaneChange {
        layout: tree.to_layout(),
        focused,
    })
}

#[tauri::command]
pub async fn workspace_open(
    store: tauri::State<'_, Arc<DesktopStore>>,
    sessions: tauri::State<'_, Arc<DesktopSessions>>,
    settings: tauri::State<'_, crate::SettingsPath>,
    name: String,
) -> Result<OpenedWorkspace, String> {
    let store = Arc::clone(store.inner());
    let sessions = Arc::clone(sessions.inner());
    let path = settings.0.clone();
    crate::background(move || {
        let config = weft_config::Config::load(path).map_err(|error| error.to_string())?;
        open_workspace(&store, &sessions, &name, config.terminal.shell.as_deref())
    })
    .await
}

fn open_workspace(
    store: &DesktopStore,
    sessions: &DesktopSessions,
    name: &str,
    shell: Option<&str>,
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
    let tabs = restore_tabs(sessions, layout.tabs, shell)?;
    Ok(OpenedWorkspace {
        active: layout.focus.min(tabs.len() - 1),
        tabs,
    })
}

fn restore_tabs(
    sessions: &DesktopSessions,
    tabs: Vec<LayoutPane>,
    shell: Option<&str>,
) -> Result<Vec<OpenedTab>, String> {
    let mut created = Vec::new();
    let opened = tabs
        .into_iter()
        .map(|tab| {
            let tree = match &tab.layout {
                Some(record) => SplitTree::decode(record).ok_or("invalid saved split layout")?,
                None => SplitTree::new(
                    tab.focused_pane
                        .or_else(|| tab.pane_cwds.keys().next().copied())
                        .unwrap_or(0),
                ),
            };
            let leaves = tree.leaves();
            if leaves.len() > 16 {
                return Err("a tab supports at most 16 panes".to_owned());
            }
            let mut ids = BTreeMap::new();
            for pane in leaves {
                let cwd = tab.pane_cwds.get(&pane).or(tab.cwd.as_ref());
                let id = sessions.create_in(100, 30, cwd.map(Path::new), shell)?;
                created.push(id);
                ids.insert(pane, id as usize);
            }
            let layout = remap(tree.to_layout(), &ids);
            let focused = tab
                .focused_pane
                .and_then(|pane| ids.get(&pane))
                .copied()
                .unwrap_or_else(|| first_leaf(&layout));
            Ok(OpenedTab {
                id: first_leaf(&layout) as u64,
                custom_title: tab.custom_title,
                pinned: tab.pinned,
                layout,
                focused,
            })
        })
        .collect::<Result<Vec<_>, String>>();
    match opened {
        Ok(tabs) => Ok(tabs),
        Err(error) => {
            for id in created {
                let _ = sessions.close(id);
            }
            Err(error)
        }
    }
}

fn remap(node: LayoutNode, ids: &BTreeMap<usize, usize>) -> LayoutNode {
    match node {
        LayoutNode::Leaf(id) => LayoutNode::Leaf(ids[&id]),
        LayoutNode::Split {
            orientation,
            ratio,
            first,
            second,
        } => LayoutNode::Split {
            orientation,
            ratio,
            first: Box::new(remap(*first, ids)),
            second: Box::new(remap(*second, ids)),
        },
    }
}

fn first_leaf(node: &LayoutNode) -> usize {
    match node {
        LayoutNode::Leaf(id) => *id,
        LayoutNode::Split { first, .. } => first_leaf(first),
    }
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
            DesktopStore(Arc::new(Mutex::new(
                weft_store::Store::open(&path).expect("store"),
            ))),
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
                    layout: None,
                    focused: None,
                },
                TabToSave {
                    id: second,
                    custom_title: Some("Tests".to_owned()),
                    pinned: false,
                    layout: None,
                    focused: None,
                },
            ],
            second,
        )
        .expect("save");
        drop(store);
        let store = DesktopStore(Arc::new(Mutex::new(
            weft_store::Store::open(&root).expect("reopen"),
        )));
        assert_eq!(list_workspaces(&store).expect("list"), ["Backend"]);
        let opened = open_workspace(&store, &sessions, "Backend", None).expect("open");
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
            layout: None,
            focused: None,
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
                    layout: None,
                    focused: None,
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
                    layout: None,
                    focused: None,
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
    fn legacy_splits_restore_directories_focus_and_ratios() {
        let (store, root) = store("legacy");
        let sessions = DesktopSessions::default();
        let existing = sessions.create(80, 24).expect("existing shell");
        let second = root.join("second");
        std::fs::create_dir(&second).expect("directory");
        let mut tab = saved_tab(Some(&root));
        let mut tree = SplitTree::new(17);
        tree.split(17, 21, Orientation::SideBySide);
        tree.resize(17, 15);
        tab.layout = Some(tree.encode());
        tab.focused_pane = Some(21);
        tab.pane_cwds
            .insert(21, second.to_string_lossy().into_owned());
        record(&store, "Split", vec![tab]);
        let opened = open_workspace(&store, &sessions, "Split", None).expect("restored");
        let tab = &opened.tabs[0];
        let focused = tab.focused;
        assert_ne!(tab.id, focused as u64);
        assert_eq!(
            sessions.cwd(tab.id).expect("first").as_deref(),
            root.to_str()
        );
        assert_eq!(
            sessions.cwd(focused as u64).expect("second").as_deref(),
            second.to_str()
        );
        assert!(matches!(tab.layout, LayoutNode::Split { ratio: 65, .. }));
        save_workspace(
            &store,
            &sessions,
            "Resaved",
            vec![TabToSave {
                id: tab.id,
                custom_title: Some("Dividida".to_owned()),
                pinned: true,
                layout: Some(tab.layout.clone()),
                focused: Some(focused),
            }],
            tab.id,
        )
        .expect("resave restored split");
        let resaved = open_workspace(&store, &sessions, "Resaved", None).expect("reopen redb");
        assert!(matches!(
            resaved.tabs[0].layout,
            LayoutNode::Split { ratio: 65, .. }
        ));
        assert_eq!(
            sessions
                .cwd(resaved.tabs[0].focused as u64)
                .expect("cwd")
                .as_deref(),
            second.to_str()
        );
        let changed = change_pane(
            &sessions,
            tab.layout.clone(),
            focused,
            PaneAction::Split(Orientation::Stacked),
            None,
        )
        .expect("split");
        assert_eq!(
            sessions
                .cwd(changed.focused as u64)
                .expect("new pane")
                .as_deref(),
            second.to_str()
        );
        let changed = change_pane(
            &sessions,
            changed.layout,
            changed.focused,
            PaneAction::Close,
            None,
        )
        .expect("close");
        assert_eq!(changed.focused, focused);
        let remembered = close_tab(
            &sessions,
            TabToSave {
                id: tab.id,
                custom_title: Some("Dividida".to_owned()),
                pinned: true,
                layout: Some(changed.layout),
                focused: Some(focused),
            },
        )
        .expect("close split tab");
        assert!(sessions.cwd(tab.id).is_err());
        assert!(sessions.cwd(focused as u64).is_err());
        let reopened = restore_tabs(&sessions, vec![remembered], None).expect("reopen");
        assert_eq!(reopened[0].custom_title.as_deref(), Some("Dividida"));
        assert_eq!(
            sessions
                .cwd(reopened[0].focused as u64)
                .expect("cwd")
                .as_deref(),
            second.to_str()
        );
        assert!(sessions.cwd(existing).is_ok());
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
        assert!(open_workspace(&store, &sessions, "Broken", None).is_err());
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
        let opened = open_workspace(&store, &sessions, "Legacy", None).expect("open legacy");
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
