use super::{Layout, Workspace};
use std::{fs, io, path::Path};
use weft_term::layout::{LayoutNode, LayoutPane, Orientation, SplitTree, WindowLayout};
fn translate(node: LayoutNode, tab: &LayoutPane, focus: usize) -> Layout {
    match node {
        LayoutNode::Leaf(id) => Layout::Leaf {
            directory: tab
                .pane_cwds
                .get(&id)
                .or(tab.cwd.as_ref())
                .cloned()
                .unwrap_or_default(),
            focus: id == focus,
        },
        LayoutNode::Split {
            orientation,
            ratio,
            first,
            second,
        } => Layout::Split {
            vertical: orientation == Orientation::SideBySide,
            ratio: f32::from(ratio) / 100.,
            a: Box::new(translate(*first, tab, focus)),
            b: Box::new(translate(*second, tab, focus)),
        },
    }
}
fn convert(record: &str) -> Option<Workspace> {
    let old = WindowLayout::decode(record)?;
    if old.tabs.is_empty() || old.tabs.len() > super::MAX_TABS {
        return None;
    }
    let mut ws = Workspace {
        active: old.focus.min(old.tabs.len() - 1),
        groups: vec![],
        tabs: vec![],
        titles: vec![],
        pinned: vec![],
    };
    for tab in old.tabs {
        let tree = match &tab.layout {
            Some(layout) => SplitTree::decode(layout)?,
            None => SplitTree::new(
                tab.focused_pane
                    .or_else(|| tab.pane_cwds.keys().next().copied())
                    .unwrap_or(0),
            ),
        };
        let leaves = tree.leaves();
        if leaves.len() > super::MAX_PANES {
            return None;
        }
        let focus = tab
            .focused_pane
            .filter(|n| leaves.contains(n))
            .unwrap_or(*leaves.first()?);
        ws.tabs.push(translate(tree.to_layout(), &tab, focus));
        ws.pinned.push(tab.pinned);
        ws.titles.push(tab.custom_title.unwrap_or_default());
    }
    Some(ws)
}

pub fn import(db: &Path, dest: &Path) -> io::Result<usize> {
    // Store::open performs migrations and compaction. Only open a private copy.
    let temp = tempfile::tempdir()?;
    {
        let mut source = fs::File::open(db)?;
        source
            .try_lock_shared()
            .map_err(|_| io::Error::other("Cierra Weft 0.1.x antes de importar"))?;
        let mut copy = fs::File::create_new(temp.path().join("weft.redb"))?;
        io::copy(&mut source, &mut copy)?;
    }
    let records = weft_store::Store::open(temp.path())?.workspaces()?;
    let dir = dest.join("spaces");
    fs::create_dir_all(&dir)?;
    let mut added = 0;
    for (name, value) in records {
        let target = dir.join(super::space_filename(&name));
        if target.try_exists()? {
            continue;
        }
        let layout = convert(&value).ok_or_else(|| io::Error::other("Distribución no válida"))?;
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut file, &layout)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(target).map_err(|e| e.error)?;
        added += 1;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_legacy_layout_once_without_changing_the_old_database() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("iced");
        let old = weft_store::Store::open(root.path()).unwrap();
        let split = LayoutNode::Split {
            orientation: Orientation::SideBySide,
            ratio: 35,
            first: Box::new(LayoutNode::Leaf(5)),
            second: Box::new(LayoutNode::Leaf(6)),
        };
        let pane = LayoutPane {
            cwd: None,
            pane_cwds: [(5, "folder-a".into()), (6, "folder-b".into())].into(),
            layout: Some(SplitTree::from_layout(&split).unwrap().encode()),
            focused_pane: Some(6),
            custom_title: Some("Build".into()),
            pinned: true,
            zoomed: false,
        };
        let data = WindowLayout {
            tabs: vec![pane],
            focus: 0,
            sidebar: false,
        };
        let full = WindowLayout {
            tabs: vec![data.tabs[0].clone(); 64],
            focus: 63,
            sidebar: false,
        };
        assert_eq!(convert(&full.encode()).unwrap().active, 63);
        old.save_workspace("Démo", &data.encode()).unwrap();
        drop(old);
        let db = root.path().join("weft.redb");
        let before = fs::read(&db).unwrap();
        assert_eq!(import(&db, &dest).unwrap(), 1);
        let path = dest
            .join("spaces")
            .join(super::super::space_filename("Démo"));
        let saved = Workspace::read(&path).unwrap();
        assert_eq!(saved.titles, ["Build"]);
        assert_eq!(saved.pinned, [true]);
        let Layout::Split {
            vertical,
            ratio,
            a,
            b,
        } = &saved.tabs[0]
        else {
            panic!("missing split")
        };
        assert!(*vertical && *ratio == 0.35);
        assert!(matches!(**a, Layout::Leaf { focus: false, .. }));
        assert!(matches!(&**b,Layout::Leaf{focus:true,directory} if directory=="folder-b"));
        fs::write(&path, b"newer").unwrap();
        assert_eq!(import(&db, &dest).unwrap(), 0);
        assert_eq!(fs::read(&path).unwrap(), b"newer");
        assert_eq!(fs::read(db).unwrap(), before);
    }
}
