//! Read-only browsing rooted in the starting directory of a native pane.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;

use crate::session::{BlockDto, DesktopSessions};

const SEARCH_RESULTS: usize = 100;
const SEARCH_BUDGET: usize = 20_000;
const DIRECTORY_LIMIT: usize = 2_000;

#[derive(Serialize)]
pub struct Entry {
    path: String,
    directory: bool,
}

#[derive(Serialize)]
pub struct Listing {
    id: u64,
    root: String,
    entries: Vec<Entry>,
    limited: bool,
}

fn excluded(name: &str) -> bool {
    matches!(name, ".git" | "node_modules" | "target" | ".venv")
}

fn resolve(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut path = root.to_owned();
    for part in Path::new(relative).components() {
        let Component::Normal(part) = part else {
            return Err("Ruta fuera del proyecto".into());
        };
        if excluded(&part.to_string_lossy()) {
            return Err("Directorio excluido".into());
        }
        path.push(part);
        if fs::symlink_metadata(&path)
            .map_err(|error| error.to_string())?
            .is_symlink()
        {
            return Err("La ruta contiene un enlace simbólico".into());
        }
    }
    let path = path.canonicalize().map_err(|error| error.to_string())?;
    if path.starts_with(root) {
        Ok(path)
    } else {
        Err("Ruta fuera del proyecto".into())
    }
}

fn browse(root: &Path, relative: &str, query: &str) -> Result<Listing, String> {
    let start = resolve(root, relative)?;
    let recursive = !query.is_empty();
    let mut stack = vec![start];
    let mut entries = Vec::new();
    let mut visited = 0;
    let mut limited = false;
    let budget = if recursive {
        SEARCH_BUDGET
    } else {
        DIRECTORY_LIMIT
    };
    'scan: while let Some(directory) = stack.pop() {
        let children = match fs::read_dir(&directory) {
            Ok(children) => children,
            Err(error) if directory == root || !recursive => return Err(error.to_string()),
            Err(_) => continue,
        };
        for child in children.flatten() {
            if visited >= budget || (recursive && entries.len() >= SEARCH_RESULTS) {
                limited = true;
                break 'scan;
            }
            visited += 1;
            let Some(name) = child.file_name().into_string().ok() else {
                continue;
            };
            if excluded(&name) {
                continue;
            }
            let kind = child.file_type().map_err(|error| error.to_string())?;
            if !kind.is_file() && !kind.is_dir() {
                continue;
            }
            let path = child.path();
            let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
            let Some(relative) = relative.to_str() else {
                continue;
            };
            let relative = relative.to_owned();
            if relative.to_lowercase().contains(query) {
                entries.push(Entry {
                    path: relative,
                    directory: kind.is_dir(),
                });
            }
            if recursive && kind.is_dir() {
                stack.push(path);
            }
        }
    }
    entries.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(Listing {
        id: 0,
        root: root.display().to_string(),
        entries,
        limited,
    })
}

fn preview(root: &Path, relative: &str) -> Result<String, String> {
    const LIMIT: u64 = 64 * 1024;
    let path = resolve(root, relative)?;
    if !path.is_file() {
        return Err("Selecciona un archivo de texto".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > LIMIT || bytes.contains(&0) {
        return Err("La vista previa admite texto UTF-8 de hasta 64 KiB".into());
    }
    String::from_utf8(bytes).map_err(|_| "La vista previa admite texto UTF-8".into())
}

#[tauri::command]
pub async fn project_list(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
    path: String,
    query: String,
) -> Result<Listing, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || {
        let mut listing = browse(
            &sessions.project_root(id)?,
            &path,
            &query.trim().to_lowercase(),
        )?;
        listing.id = id;
        Ok(listing)
    })
    .await
}

#[derive(Serialize)]
pub struct ProjectRoot {
    id: u64,
    root: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct GitContext {
    branch: String,
    dirty: bool,
}

fn parse_git_context(status: &str) -> Option<GitContext> {
    let mut branch = None;
    let mut detached = None;
    let mut dirty = false;
    for line in status.split('\0') {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            branch = Some(head);
        } else if let Some(oid) = line.strip_prefix("# branch.oid ") {
            detached = oid.get(..7);
        } else if !line.is_empty() && !line.starts_with('#') {
            dirty = true;
        }
    }
    let branch = match branch? {
        "(detached)" => format!("HEAD {}", detached?),
        head => head.to_owned(),
    };
    Some(GitContext { branch, dirty })
}

#[tauri::command]
pub async fn project_git_context(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
) -> Result<Option<GitContext>, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || {
        let Some(cwd) = sessions.cwd(id)? else {
            return Ok(None);
        };
        // A passive status check must avoid optional writes and repository hooks.
        let output = platform::git()
            .args([
                "--no-optional-locks",
                "-c",
                "core.fsmonitor=false",
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--no-ahead-behind",
                "--no-renames",
                "--untracked-files=normal",
                "--ignore-submodules=all",
            ])
            .current_dir(cwd)
            .output();
        Ok(output
            .ok()
            .filter(|result| result.status.success())
            .and_then(|result| parse_git_context(&String::from_utf8_lossy(&result.stdout))))
    })
    .await
}

mod platform {
    use std::process::Command;

    pub(super) fn git() -> Command {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut command = Command::new("git");
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
            command
        }
        #[cfg(not(windows))]
        Command::new("git")
    }
}

#[tauri::command]
pub async fn project_roots(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    ids: Vec<u64>,
) -> Result<Vec<ProjectRoot>, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || {
        if ids.len() > 1024 {
            return Err("El espacio tiene demasiados paneles".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut roots = Vec::new();
        for id in ids {
            let root = sessions.project_root(id)?;
            if seen.insert(root.clone()) {
                roots.push(ProjectRoot {
                    id,
                    root: root.display().to_string(),
                });
            }
        }
        Ok(roots)
    })
    .await
}

#[tauri::command]
pub async fn project_preview(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
    path: String,
) -> Result<String, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || preview(&sessions.project_root(id)?, &path)).await
}

#[tauri::command]
pub async fn terminal_blocks(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    ids: Vec<u64>,
    query: String,
) -> Result<Vec<BlockDto>, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || {
        let ids = ids.into_iter().collect::<std::collections::BTreeSet<_>>();
        if ids.len() > 1024 || query.len() > 1024 {
            return Err("La búsqueda supera los límites del espacio".into());
        }
        let query = query.trim().to_lowercase();
        let mut blocks = Vec::new();
        for id in ids {
            blocks.extend(sessions.blocks(id, &query)?);
            if blocks.len() >= SEARCH_RESULTS {
                blocks.truncate(SEARCH_RESULTS);
                break;
            }
        }
        Ok(blocks)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_context_distinguishes_clean_dirty_and_detached_heads() {
        assert_eq!(
            parse_git_context("# branch.oid (initial)\0# branch.head main\0"),
            Some(GitContext {
                branch: "main".into(),
                dirty: false
            })
        );
        assert_eq!(
            parse_git_context("# branch.oid 0123456789\0# branch.head (detached)\0? new file\0"),
            Some(GitContext {
                branch: "HEAD 0123456".into(),
                dirty: true
            })
        );
        assert_eq!(parse_git_context(""), None);
    }

    #[test]
    fn project_browsing_search_and_preview_stay_in_the_starting_directory() {
        let root = std::env::temp_dir().join(format!("weft-project-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("project/src")).expect("project");
        fs::create_dir_all(root.join("project/target")).expect("excluded");
        fs::write(root.join("project/src/Informe.txt"), "你好").expect("file");
        fs::write(root.join("project/target/informe.txt"), "generated").expect("excluded file");
        fs::write(root.join("informe.txt"), "outside").expect("outside file");
        let project = root.join("project").canonicalize().expect("root");
        let listing = browse(&project, "", "").expect("browse");
        assert_eq!(listing.entries.len(), 1);
        assert_eq!(listing.entries[0].path, "src");
        let found = browse(&project, "", "informe").expect("search");
        assert_eq!(found.entries.len(), 1);
        assert_eq!(
            preview(&project, &found.entries[0].path).expect("preview"),
            "你好"
        );
        assert!(preview(&project, "../informe.txt").is_err());
        assert!(browse(&project, "target", "").is_err());
        fs::remove_dir_all(root).expect("cleanup");
    }
}
