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
    [".git", "node_modules", "target", ".venv"]
        .iter()
        .any(|directory| {
            name == *directory || (cfg!(windows) && name.eq_ignore_ascii_case(directory))
        })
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
    let query = query.replace('/', std::path::MAIN_SEPARATOR_STR);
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
            if relative.to_lowercase().contains(&query) {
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
