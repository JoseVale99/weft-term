//! Completion sources: paths, executables and the command word.
//!
//! The editor owns the mechanics (find the candidates that extend the word,
//! insert the unique one, extend the clear prefix otherwise). This module owns
//! where the candidates come from, so the block shell and any other front-end
//! complete the same way.

use std::fs;
use std::path::PathBuf;

/// Whether `word` should complete as a path instead of as a command.
///
/// Anything with a separator, or starting with `.` or `~`, names a path. A bare
/// word completes against commands and history, which is what users expect when
/// they press Tab at the start of a line.
pub fn is_path(word: &str) -> bool {
    word.contains(std::path::is_separator) || word.starts_with('.') || word.starts_with('~')
}

/// Paths in the directory the word points into, keeping the typed prefix.
///
/// `word` is the text before the cursor, so `src/ma` lists `src/` and returns
/// `src/main.rs`; directories carry a trailing separator so the next Tab enters
/// them. Empty words are not paths and produce nothing: completing every entry
/// of the current directory on a stray Tab is noise, not help.
pub fn path_candidates(word: &str) -> Vec<String> {
    let Some(slash) = word.rfind(std::path::is_separator) else {
        return Vec::new();
    };
    let (directory, prefix) = (&word[..=slash], &word[slash + 1..]);
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut candidates: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let start = name.get(..prefix.len())?;
            if start != prefix && !(cfg!(windows) && start.eq_ignore_ascii_case(prefix)) {
                return None;
            }
            // The editor requires every suggestion to start with the typed word.
            let mut candidate = format!("{word}{}", &name[prefix.len()..]);
            if entry.path().is_dir() {
                candidate.push_str(&word[slash..=slash]);
            }
            Some(candidate)
        })
        .collect();
    candidates.sort_unstable();
    candidates.dedup();
    candidates
}

/// Executable names found in `PATH`.
///
/// Only names are collected; the shell decides what to run. Duplicates across
/// directories collapse to one candidate, and unreadable entries are skipped.
pub fn executables() -> Vec<String> {
    let Some(path) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    executables_in(std::env::split_paths(&path))
}

/// Executable names in the given directories, in first-seen order.
pub fn executables_in(directories: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
    let mut names = Vec::new();
    for directory in directories {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// Creates a unique scratch directory for a test.
#[cfg(test)]
fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("weft-complete-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("create scratch dir");
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_with_a_separator_are_paths() {
        assert!(is_path("src/main.rs"));
        assert!(is_path("./run"));
        assert!(is_path("~/bin"));
        assert!(!is_path("cargo"));
        assert!(!is_path(""));
    }

    #[test]
    fn a_path_completes_from_its_directory() {
        let dir = scratch("paths");
        fs::write(dir.join("main.rs"), "fn main() {}").expect("write file");
        fs::create_dir_all(dir.join("module")).expect("create module dir");
        fs::write(dir.join("notes.txt"), "notes").expect("write notes");
        let base = dir.to_string_lossy().into_owned();
        let mut found = path_candidates(&format!("{base}/m"));
        found.sort();
        assert_eq!(
            found,
            [format!("{base}/main.rs"), format!("{base}/module/")]
        );
        assert!(path_candidates(&format!("{base}/n")).contains(&format!("{base}/notes.txt")));
        assert!(path_candidates(&format!("{base}/missing/")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(windows)]
    fn completes_windows_paths_with_the_typed_separator_and_prefix() {
        let dir = scratch("native");
        fs::create_dir(dir.join("Proyectos")).expect("folder");
        let base = dir.display();
        assert!(is_path(r"C:\Users"));
        assert_eq!(
            path_candidates(&format!(r"{base}\pro")),
            [format!(r"{base}\proyectos\")]
        );
        assert_eq!(
            path_candidates(&format!("{base}/Pro")),
            [format!("{base}/Proyectos/")]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn executables_skip_directories_and_are_sorted() {
        let dir = scratch("executables");
        fs::write(dir.join("zsh"), "").expect("write zsh");
        fs::write(dir.join("bash"), "").expect("write bash");
        fs::create_dir_all(dir.join("bin")).expect("create bin dir");
        let names = executables_in([dir.clone()]);
        assert_eq!(names, ["bash".to_owned(), "zsh".to_owned()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_directory_completes_to_nothing() {
        assert!(path_candidates("/definitely/not/here/x").is_empty());
    }
}
