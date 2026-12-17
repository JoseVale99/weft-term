use iced::widget::text_editor;
use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Serialize;
use std::{fs, path::Component};
include!("../../shared/browse.rs");
pub fn search(root: &Path, query: &str) -> Result<(Vec<PathBuf>, bool), String> {
    if !root.is_absolute() || root.canonicalize().ok().as_deref() != Some(root) {
        return Err("Ruta no válida".into());
    }
    let listing = browse(root, "", &query.to_lowercase())?;
    Ok((
        listing
            .entries
            .into_iter()
            .map(|e| root.join(e.path))
            .collect(),
        listing.limited,
    ))
}
const MAX_BYTES: usize = 2 * 1024 * 1024;
fn editable(text: &str) -> bool {
    text.len() <= MAX_BYTES && !text.contains('\0') && text.lines().all(|line| line.len() <= 65536)
}

pub const ROW: f32 = 24.;
pub const NUMBERED_ROWS: usize = 2048;
pub struct Document {
    pub offset: f32,
    pub left: f32,
    pub longest: usize,
    pub path: PathBuf,
    original: String,
    pub content: text_editor::Content,
    pub dirty: bool,
}
fn read(root: &Path, path: &Path) -> io::Result<String> {
    if !root.is_absolute()
        || !path.starts_with(root)
        || path.canonicalize()? != path
        || !path.is_file()
    {
        return Err(io::Error::other("Archivo fuera del proyecto o no regular"));
    }
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    if !editable(&text) {
        return Err(io::Error::other(
            "Solo texto UTF-8 de hasta 2 MiB y 64 KiB por línea",
        ));
    }
    Ok(text)
}
impl Document {
    pub fn open(root: &Path, path: PathBuf) -> io::Result<Self> {
        let original = read(root, &path)?;
        let content = text_editor::Content::with_text(&original);
        if content.text() != original {
            return Err(io::Error::other("Formato de líneas incompatible"));
        }
        Ok(Self {
            path,
            offset: 0.,
            left: 0.,
            longest: Self::columns(&original),
            original,
            content,
            dirty: false,
        })
    }
    fn columns(text: &str) -> usize {
        text.lines()
            .map(|line| {
                line.chars()
                    .map(|c| match c {
                        '\t' => 4,
                        c if c.is_ascii() => 1,
                        _ => 2,
                    })
                    .sum()
            })
            .max()
            .unwrap_or_default()
    }
    // Borrow a prefix shared by every document, including during cursor blinks.
    pub fn line_numbers(&self) -> &'static str {
        static GUTTER: std::sync::OnceLock<(String, Vec<usize>)> = std::sync::OnceLock::new();
        let (text, ends) = GUTTER.get_or_init(|| {
            let mut text = String::new();
            let mut ends = vec![0];
            for n in 1..=NUMBERED_ROWS {
                if n > 1 {
                    text.push('\n');
                }
                text.push_str(&n.to_string());
                ends.push(text.len());
            }
            (text, ends)
        });
        &text[..ends[self.content.line_count().min(NUMBERED_ROWS)]]
    }
    pub fn cursor_column(&self) -> usize {
        let pos = self.content.cursor().position;
        self.content
            .line(pos.line)
            .and_then(|line| {
                line.text
                    .get(..pos.column)
                    .map(|prefix| prefix.chars().count())
            })
            .unwrap_or(pos.column)
    }
    pub fn follow_column(&self, width: f32) -> f32 {
        if self.longest as f32 * 8. + 32. <= width {
            return 0.;
        }
        let pos = self.content.cursor().position;
        let x = self
            .content
            .line(pos.line)
            .and_then(|line| {
                line.text
                    .get(..pos.column)
                    .map(crate::typography::source_width)
            })
            .unwrap_or_default();
        self.left.clamp((x + 32. - width.max(32.)).max(0.), x)
    }
    pub fn follow_cursor(&self, height: f32) -> f32 {
        let y = self.content.cursor().position.line as f32 * ROW;
        self.offset
            .clamp((y + ROW + 24. - height.max(ROW + 24.)).max(0.), y)
    }
    pub fn discard(&mut self) {
        self.content = text_editor::Content::with_text(&self.original);
        self.longest = Self::columns(&self.original);
        self.dirty = false;
        self.offset = 0.;
        self.left = 0.;
    }
    pub fn edit(&mut self, action: text_editor::Action) {
        let changed = action.is_edit();
        self.content.perform(action);
        if changed {
            let value = self.content.text();
            if self.content.line_count() <= NUMBERED_ROWS {
                self.longest = Self::columns(&value);
            }
            self.dirty = value != self.original
        }
    }
    pub fn save(&mut self, root: &Path) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let text = self.content.text();
        if !editable(&text) {
            return Err(io::Error::other("El texto supera los límites del editor"));
        }
        let parent = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if !parent.starts_with(root) || parent.canonicalize()? != parent {
            return Err(io::Error::other("Directorio modificado"));
        }
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(text.as_bytes())?;
        let permissions = self.path.metadata()?.permissions();
        if permissions.readonly() {
            return Err(io::Error::other("Solo lectura"));
        }
        temp.as_file().set_permissions(permissions)?;
        temp.as_file().sync_all()?;
        if read(root, &self.path)? != self.original {
            return Err(io::Error::other(
                "El archivo cambió en disco. Se conserva el borrador.",
            ));
        }
        temp.persist(&self.path)?;

        self.original = text;
        self.dirty = false;
        Ok(())
    }
}

pub fn changes(root: &Path) -> io::Result<Vec<String>> {
    let mut child = Command::new("git")
        .current_dir(root)
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=normal",
            "--ignore-submodules=all",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut bytes = Vec::new();
    let result = child
        .stdout
        .take()
        .expect("piped stdout")
        .take(1024 * 1024)
        .read_to_end(&mut bytes);
    let status = child.wait()?;
    result?;
    if bytes.len() >= 1024 * 1024 {
        return Err(io::Error::other("Demasiados cambios para mostrar"));
    }
    if !status.success() {
        return Err(io::Error::other("No se pudo consultar el repositorio Git"));
    }
    Ok(bytes
        .split(|b| *b == 0)
        .filter(|r| !r.is_empty())
        .take(301)
        .map(|r| String::from_utf8_lossy(r).escape_debug().to_string())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches_nested_paths_without_dependencies() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        for dir in ["app", "node_modules"] {
            fs::create_dir(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("Server.php"), "").unwrap();
        }
        assert_eq!(
            search(&root, "SERVER").unwrap().0,
            vec![root.join("app/Server.php")]
        );
    }
    #[test]
    fn saves_whole_document_and_preserves_external_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("notes");
        std::fs::write(&path, "á\n").unwrap();
        let mut doc = Document::open(&root, path.clone()).unwrap();
        doc.edit(text_editor::Action::Edit(text_editor::Edit::Insert('x')));
        doc.save(&root).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xá\n");
        doc.edit(text_editor::Action::Edit(text_editor::Edit::Insert('z')));
        std::fs::write(&path, "external").unwrap();
        assert!(doc.save(&root).is_err());
        assert!(doc.dirty);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "external");
    }
    #[test]
    fn large_file_selection_edit_scroll_and_save() {
        use text_editor::{Action, Edit, Motion};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("large.rs");
        let original = "let number = 123;\n".repeat(12000);
        std::fs::write(&path, &original).unwrap();
        let mut doc = Document::open(&root, path.clone()).unwrap();
        doc.edit(Action::Move(Motion::DocumentEnd));
        assert!(doc.follow_cursor(400.) > 0.);
        doc.edit(Action::Select(Motion::Left));
        assert!(doc.content.selection().is_some());
        assert!(!doc.dirty);
        doc.edit(Action::Edit(Edit::Insert('!')));
        doc.save(&root).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{}!", original.trim_end())
        );
        assert!(!editable(&"a\n".repeat(MAX_BYTES / 2 + 1)));
    }
    #[test]
    fn refuses_truncation_binary_and_outside_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("notes");
        for data in [vec![0], vec![65; 65537]] {
            std::fs::write(&path, data).unwrap();
            assert!(Document::open(&root, path.clone()).is_err());
        }
        std::fs::write(&path, "ok").unwrap();
        assert!(Document::open(&root.join("sub"), path).is_err());
    }
}
