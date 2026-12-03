//! The input line editor.
//!
//! It is a pure text buffer: no terminal, no key codes, no rendering. The
//! front-end decodes keys into operations, asks for the text and draws it. That
//! keeps every editing rule testable without a real terminal, and lets the same
//! editor serve the ANSI front-end today and the GPU window later.

use unicode_segmentation::UnicodeSegmentation;

/// Result of a completion request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Completion {
    /// The buffer changed; redraw and send another `Tab` to keep cycling.
    Inserted,
    /// Several candidates share no longer prefix. Show them to the user.
    Ambiguous(Vec<String>),
    /// Nothing matched the current word.
    None,
}

/// Steps kept for undo. Deeper than any line a human edits by hand.
const UNDO_LIMIT: usize = 256;

/// Time between changes that still belong to one undo step.
const COALESCE: std::time::Duration = std::time::Duration::from_millis(600);

/// What one undo step reaches back to.
///
/// Changes that arrive within [`COALESCE`] and all add or all remove text
/// merge with the previous step, so typing a word or holding backspace is one
/// `Ctrl+Z`; a cursor move or a paste starts a new one.
#[derive(Debug, Clone)]
struct Step {
    text: String,
    cursor: usize,
    adds: bool,
    at: std::time::Instant,
}

/// A multiline text buffer with a grapheme-aware cursor, a kill ring and undo.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    text: String,
    cursor: usize,
    /// Column the user is aiming for while moving vertically.
    desired_column: Option<usize>,
    kills: Vec<String>,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl Editor {
    /// Creates an empty editor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Current text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Cursor as a byte offset on a grapheme boundary.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Replaces the whole buffer and leaves the cursor at the end.
    ///
    /// It starts a new undo step, so a recalled history entry can be undone
    /// like anything else.
    pub fn set_text(&mut self, text: impl Into<String>) {
        let text = sanitize(&text.into());
        if text == self.text {
            self.cursor = self.text.len();
            return;
        }
        self.record(true, true);
        self.text = text;
        self.cursor = self.text.len();
        self.desired_column = None;
    }

    /// Empties the buffer and returns what it held.
    ///
    /// It also empties the undo history: the submitted line lives in the
    /// command history, and the next line starts with a clean slate.
    pub fn take(&mut self) -> String {
        self.cursor = 0;
        self.desired_column = None;
        self.undo.clear();
        self.redo.clear();
        std::mem::take(&mut self.text)
    }

    /// Inserts text at the cursor.
    ///
    /// Control characters are dropped except newline and tab, so a paste cannot
    /// inject escape sequences into the terminal.
    pub fn insert(&mut self, text: &str) {
        let text = sanitize(text);
        if text.is_empty() {
            return;
        }
        // A pasted block, or text starting a new line, is never one step with
        // what was typed before it.
        let paste = text.chars().count() > 1 || text.starts_with('\n');
        self.record(true, paste);
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.desired_column = None;
    }

    /// Inserts a line break.
    pub fn insert_newline(&mut self) {
        self.insert("\n");
    }

    /// Removes the grapheme before the cursor.
    pub fn backspace(&mut self) {
        if let Some((start, _)) = self.previous_grapheme() {
            self.record(false, false);
            self.text.replace_range(start..self.cursor, "");
            self.cursor = start;
            self.desired_column = None;
        }
    }

    /// Removes the grapheme after the cursor.
    pub fn delete_forward(&mut self) {
        if let Some((_, end)) = self.next_grapheme() {
            self.record(false, false);
            self.text.replace_range(self.cursor..end, "");
            self.desired_column = None;
        }
    }

    /// Moves one grapheme to the left.
    pub fn move_left(&mut self) {
        if let Some((start, _)) = self.previous_grapheme() {
            self.cursor = start;
        }
        self.desired_column = None;
    }

    /// Moves one grapheme to the right.
    pub fn move_right(&mut self) {
        if let Some((_, end)) = self.next_grapheme() {
            self.cursor = end;
        }
        self.desired_column = None;
    }

    /// Moves to the start of the previous word.
    pub fn move_word_left(&mut self) {
        self.cursor = word_start(&self.text, self.cursor);
        self.desired_column = None;
    }

    /// Moves past the end of the next word.
    pub fn move_word_right(&mut self) {
        self.cursor = word_end(&self.text, self.cursor);
        self.desired_column = None;
    }

    /// Moves to the start of the current visual line.
    pub fn move_home(&mut self) {
        self.cursor = line_start(&self.text, self.cursor);
        self.desired_column = None;
    }

    /// Moves to the end of the current visual line.
    pub fn move_end(&mut self) {
        self.cursor = line_end(&self.text, self.cursor);
        self.desired_column = None;
    }

    /// Moves to the beginning of the buffer.
    pub fn move_buffer_start(&mut self) {
        self.cursor = 0;
        self.desired_column = None;
    }

    /// Moves to the end of the buffer.
    pub fn move_buffer_end(&mut self) {
        self.cursor = self.text.len();
        self.desired_column = None;
    }

    /// Moves one visual line up, keeping the column when possible.
    pub fn move_up(&mut self) {
        let (row, column) = self.line_column();
        let column = self.desired_column.unwrap_or(column);
        self.desired_column = Some(column);
        self.cursor = if row == 0 {
            0
        } else {
            byte_at(&self.text, row - 1, column)
        };
    }

    /// Moves one visual line down, keeping the column when possible.
    pub fn move_down(&mut self) {
        let (row, column) = self.line_column();
        let column = self.desired_column.unwrap_or(column);
        self.desired_column = Some(column);
        let rows = self.rows();
        self.cursor = if row + 1 >= rows {
            self.text.len()
        } else {
            byte_at(&self.text, row + 1, column)
        };
    }

    /// Deletes from the cursor to the end of the line, or joins lines at the end.
    pub fn kill_to_end(&mut self) {
        let end = line_end(&self.text, self.cursor);
        let end = if end == self.cursor {
            (end + 1).min(self.text.len())
        } else {
            end
        };
        self.kill(self.cursor..end);
    }

    /// Deletes from the start of the line to the cursor.
    pub fn kill_to_start(&mut self) {
        let start = line_start(&self.text, self.cursor);
        self.kill(start..self.cursor);
    }

    /// Deletes the previous word.
    pub fn kill_word_back(&mut self) {
        let start = word_start(&self.text, self.cursor);
        self.kill(start..self.cursor);
    }

    /// Deletes the next word.
    pub fn kill_word_forward(&mut self) {
        let end = word_end(&self.text, self.cursor);
        self.kill(self.cursor..end);
    }

    /// Whether there is a change to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether an undone change can be redone.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Goes back one step, returning the cursor to where it was.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.current(step.at));
        self.text = step.text;
        self.cursor = step.cursor.min(self.text.len());
        self.desired_column = None;
        true
    }

    /// Reapplies the last undone step.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.current(step.at));
        self.text = step.text;
        self.cursor = step.cursor.min(self.text.len());
        self.desired_column = None;
        true
    }

    /// Remembers the state before a change, merging with the previous step when
    /// the change continues it.
    fn record(&mut self, adds: bool, boundary: bool) {
        let now = std::time::Instant::now();
        self.redo.clear();
        let merge = !boundary
            && self
                .undo
                .last()
                .is_some_and(|step| step.adds == adds && now.duration_since(step.at) < COALESCE);
        if merge {
            if let Some(step) = self.undo.last_mut() {
                step.at = now;
            }
            return;
        }
        self.undo.push(Step {
            text: self.text.clone(),
            cursor: self.cursor,
            adds,
            at: now,
        });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
    }

    fn current(&self, at: std::time::Instant) -> Step {
        Step {
            text: self.text.clone(),
            cursor: self.cursor,
            adds: false,
            at,
        }
    }

    /// Inserts the most recent killed text.
    pub fn yank(&mut self) {
        if let Some(text) = self.kills.first().cloned() {
            self.insert(&text);
        }
    }

    /// Row and character column of the cursor, both zero-based.
    pub fn line_column(&self) -> (usize, usize) {
        let row = self.text[..self.cursor].matches('\n').count();
        let start = line_start(&self.text, self.cursor);
        let column = self.text[start..self.cursor].chars().count();
        (row, column)
    }

    /// Number of visual lines, at least one.
    pub fn rows(&self) -> usize {
        self.text.matches('\n').count() + 1
    }

    /// The word being completed: everything since the last whitespace.
    pub fn word(&self) -> &str {
        let start = word_start(&self.text, self.cursor);
        &self.text[start..self.cursor]
    }

    /// Inserts the unique completion for the current word, or its longest
    /// common prefix when there are several candidates.
    pub fn complete(&mut self, candidates: &[String]) -> Completion {
        let word = self.word().to_owned();
        match pick(&word, candidates) {
            Pick::None => Completion::None,
            Pick::Unique(only) => {
                self.insert(&only[word.len()..]);
                Completion::Inserted
            }
            Pick::Prefix(prefix) => {
                self.insert(&prefix[word.len()..]);
                Completion::Inserted
            }
            Pick::Ambiguous(matching) => Completion::Ambiguous(matching),
        }
    }

    /// Replaces the word with the matching path, or its longest common prefix.
    ///
    /// Paths replace the whole word instead of extending it: `src/m` plus
    /// `src/main.rs` must become `src/main.rs`, never `src/msrc/main.rs`.
    pub fn complete_path(&mut self, candidates: &[String]) -> Completion {
        let word = self.word().to_owned();
        if word.is_empty() {
            return Completion::None;
        }
        match pick(&word, candidates) {
            Pick::None => Completion::None,
            Pick::Unique(only) => self.replace_word(&word, only),
            Pick::Prefix(prefix) => self.replace_word(&word, &prefix),
            Pick::Ambiguous(matching) => Completion::Ambiguous(matching),
        }
    }

    /// Replaces the current word with `value`, which must extend it.
    fn replace_word(&mut self, word: &str, value: &str) -> Completion {
        if value.len() <= word.len() {
            return Completion::None;
        }
        let start = self.cursor - word.len();
        self.record(true, true);
        self.text.replace_range(start..self.cursor, value);
        self.cursor = start + value.len();
        self.desired_column = None;
        Completion::Inserted
    }

    fn previous_grapheme(&self) -> Option<(usize, usize)> {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map(|(start, grapheme)| (start, start + grapheme.len()))
    }

    fn next_grapheme(&self) -> Option<(usize, usize)> {
        self.text[self.cursor..]
            .grapheme_indices(true)
            .next()
            .map(|(offset, grapheme)| (self.cursor + offset, self.cursor + offset + grapheme.len()))
    }

    fn kill(&mut self, range: std::ops::Range<usize>) {
        if range.is_empty() {
            return;
        }
        // Every kill is its own step: `Ctrl+W Ctrl+W` undoes one word at a time.
        self.record(false, true);
        let killed = self.text[range.clone()].to_owned();
        self.text.replace_range(range.clone(), "");
        self.cursor = range.start;
        self.desired_column = None;
        self.kills.insert(0, killed);
        self.kills.truncate(16);
    }
}

fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect()
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |index| index + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |index| at + index)
}

fn word_start(text: &str, at: usize) -> usize {
    let mut chars = text[..at].char_indices().rev().peekable();
    while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
        chars.next();
    }
    let mut start = at;
    while chars.peek().is_some_and(|(_, c)| !c.is_whitespace()) {
        start = chars.next().map_or(start, |(index, _)| index);
    }
    start
}

fn word_end(text: &str, at: usize) -> usize {
    let mut chars = text[at..].char_indices().peekable();
    while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
        chars.next();
    }
    while chars.peek().is_some_and(|(_, c)| !c.is_whitespace()) {
        chars.next();
    }
    while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
        chars.next();
    }
    chars.peek().map_or(text.len(), |(index, _)| at + index)
}

fn byte_at(text: &str, row: usize, column: usize) -> usize {
    let mut start = 0;
    for _ in 0..row {
        let Some(offset) = text[start..].find('\n') else {
            return text.len();
        };
        start += offset + 1;
    }
    let line = &text[start..line_end(text, start)];
    line.char_indices()
        .nth(column)
        .map_or(start + line.len(), |(index, _)| start + index)
}

/// What a candidate list offers for one word.
enum Pick<'a> {
    None,
    Unique(&'a String),
    Prefix(String),
    Ambiguous(Vec<String>),
}

fn pick<'a>(word: &str, candidates: &'a [String]) -> Pick<'a> {
    let matching: Vec<&String> = candidates
        .iter()
        .filter(|candidate| candidate.starts_with(word))
        .collect();
    if matching.is_empty() {
        return Pick::None;
    }
    if let [only] = matching.as_slice() {
        return Pick::Unique(only);
    }
    let prefix = common_prefix(&matching);
    if prefix.len() > word.len() {
        Pick::Prefix(prefix)
    } else {
        Pick::Ambiguous(matching.into_iter().cloned().collect())
    }
}

fn common_prefix(candidates: &[&String]) -> String {
    let Some(first) = candidates.first() else {
        return String::new();
    };
    let mut prefix = String::new();
    for c in first.chars() {
        prefix.push(c);
        if !candidates
            .iter()
            .all(|candidate| candidate.starts_with(&prefix))
        {
            prefix.pop();
            break;
        }
    }
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn inserts_at_the_cursor() {
        let mut editor = Editor::new();
        editor.insert("abcd");
        editor.move_left();
        editor.move_left();
        editor.insert("XY");
        assert_eq!(editor.text(), "abXYcd");
        assert_eq!(editor.cursor(), 4);
    }

    #[test]
    fn editing_works_on_multibyte_text() {
        let mut editor = Editor::new();
        editor.insert("añ");
        assert_eq!(editor.text(), "añ");
        editor.backspace();
        assert_eq!(editor.text(), "a");
        editor.insert("é");
        editor.backspace();
        editor.backspace();
        assert_eq!(editor.text(), "");
    }

    #[test]
    fn backspace_removes_a_whole_grapheme() {
        let mut editor = Editor::new();
        editor.insert("e\u{0301}");
        editor.backspace();
        assert_eq!(editor.text(), "");
    }

    #[test]
    fn control_characters_are_dropped_from_paste() {
        let mut editor = Editor::new();
        editor.insert("ls\u{1b}[31m");
        assert_eq!(editor.text(), "ls[31m");
    }

    #[test]
    fn word_movement_skips_spaces() {
        let mut editor = Editor::new();
        editor.insert("cargo test --all");
        editor.move_word_left();
        assert_eq!(&editor.text()[editor.cursor()..], "--all");
        editor.move_word_left();
        assert_eq!(&editor.text()[editor.cursor()..], "test --all");
        editor.move_word_right();
        assert_eq!(&editor.text()[editor.cursor()..], "--all");
    }

    #[test]
    fn home_and_end_stay_on_the_visual_line() {
        let mut editor = Editor::new();
        editor.insert("one\ntwo");
        editor.move_up();
        editor.move_home();
        assert_eq!(editor.cursor(), 0);
        editor.move_end();
        assert_eq!(editor.cursor(), 3);
    }

    #[test]
    fn vertical_movement_keeps_the_desired_column() {
        let mut editor = Editor::new();
        editor.insert("abcdef\nx\nlonger");
        assert_eq!(editor.line_column(), (2, 6));
        editor.move_up();
        assert_eq!(editor.line_column(), (1, 1));
        editor.move_up();
        assert_eq!(editor.line_column(), (0, 6));
        editor.move_down();
        assert_eq!(editor.line_column(), (1, 1));
    }

    #[test]
    fn kill_and_yank_round_trip() {
        let mut editor = Editor::new();
        editor.insert("git status");
        editor.kill_word_back();
        assert_eq!(editor.text(), "git ");
        editor.yank();
        assert_eq!(editor.text(), "git status");
    }

    #[test]
    fn kill_to_end_joins_lines_at_the_end() {
        let mut editor = Editor::new();
        editor.insert("one\ntwo");
        editor.move_up();
        editor.move_end();
        editor.kill_to_end();
        assert_eq!(editor.text(), "onetwo");
    }

    #[test]
    fn unique_completion_inserts_the_remainder() {
        let mut editor = Editor::new();
        editor.insert("car");
        let candidates = vec!["cargo".to_owned(), "cat".to_owned()];
        assert_eq!(editor.complete(&candidates), Completion::Inserted);
        assert_eq!(editor.text(), "cargo");
    }

    #[test]
    fn path_completion_replaces_the_whole_word() {
        let mut editor = Editor::new();
        editor.insert("src/ma");
        let candidates = vec!["src/main.rs".to_owned(), "src/Makefile".to_owned()];
        assert_eq!(editor.complete_path(&candidates), Completion::Inserted);
        assert_eq!(editor.text(), "src/main.rs");
        assert_eq!(editor.cursor(), "src/main.rs".len());
    }

    #[test]
    fn path_completion_stops_at_the_shared_directory_prefix() {
        let mut editor = Editor::new();
        editor.insert("src/ma");
        let candidates = vec!["src/main.rs".to_owned(), "src/main_test.rs".to_owned()];
        assert_eq!(editor.complete_path(&candidates), Completion::Inserted);
        assert_eq!(editor.text(), "src/main");
    }

    #[test]
    fn path_completion_lists_the_ambiguous_candidates() {
        let mut editor = Editor::new();
        editor.insert("src/");
        let candidates = vec!["src/main.rs".to_owned(), "src/lib.rs".to_owned()];
        assert_eq!(
            editor.complete_path(&candidates),
            Completion::Ambiguous(vec!["src/main.rs".to_owned(), "src/lib.rs".to_owned()])
        );
        assert_eq!(editor.text(), "src/");
    }

    #[test]
    fn an_empty_word_never_completes_to_a_path() {
        let mut editor = Editor::new();
        let candidates = vec!["src/main.rs".to_owned()];
        assert_eq!(editor.complete_path(&candidates), Completion::None);
    }

    #[test]
    fn ambiguous_completion_inserts_the_common_prefix() {
        let mut editor = Editor::new();
        editor.insert("ca");
        let candidates = vec!["cargo".to_owned(), "cargo-test".to_owned()];
        assert_eq!(editor.complete(&candidates), Completion::Inserted);
        assert_eq!(editor.text(), "cargo");
        assert_eq!(
            editor.complete(&candidates),
            Completion::Ambiguous(vec!["cargo".to_owned(), "cargo-test".to_owned()])
        );
    }

    #[test]
    fn take_clears_the_buffer() {
        let mut editor = Editor::new();
        editor.insert("ls -la");
        assert_eq!(editor.take(), "ls -la");
        assert!(editor.is_empty());
        assert_eq!(editor.cursor(), 0);
    }

    #[test]
    fn undo_restores_the_previous_text_and_cursor() {
        let mut editor = Editor::new();
        let text = "echo hola";
        for c in text.chars() {
            editor.insert(&c.to_string());
        }
        editor.move_left();
        assert_eq!(editor.cursor(), text.len() - 1);
        assert!(editor.undo());
        assert_eq!(editor.text(), "");
        assert_eq!(editor.cursor(), 0);
        assert!(editor.redo());
        assert_eq!(editor.text(), text);
        // Redo returns to the cursor the user had when they asked for undo.
        assert_eq!(editor.cursor(), text.len() - 1);
    }

    #[test]
    fn deletes_are_undone_one_word_at_a_time() {
        let mut editor = Editor::new();
        editor.insert("git status");
        editor.kill_word_back();
        editor.kill_word_back();
        assert_eq!(editor.text(), "");
        assert!(editor.undo());
        assert_eq!(editor.text(), "git ");
        assert!(editor.undo());
        assert_eq!(editor.text(), "git status");
        assert!(editor.undo());
        assert_eq!(editor.text(), "");
        assert!(!editor.undo());
    }

    #[test]
    fn a_history_recall_can_be_undone() {
        let mut editor = Editor::new();
        editor.insert("draft");
        editor.set_text("cargo test");
        assert!(editor.undo());
        assert_eq!(editor.text(), "draft");
    }

    #[test]
    fn taking_the_line_clears_the_undo_history() {
        let mut editor = Editor::new();
        editor.insert("ls");
        assert_eq!(editor.take(), "ls");
        assert!(!editor.can_undo());
        assert!(!editor.undo());
    }

    #[test]
    fn undo_stops_at_the_beginning() {
        let mut editor = Editor::new();
        editor.insert("");
        assert!(!editor.can_undo());
        assert!(!editor.undo());
    }

    #[test]
    fn line_column_counts_characters_not_bytes() {
        let mut editor = Editor::new();
        editor.insert("áé");
        assert_eq!(editor.line_column(), (0, 2));
    }

    /// The behaviour the editor must reproduce, kept as a plain string and a
    /// byte cursor. Only ASCII and newlines are generated, so one byte is one
    /// character and the model stays obviously correct.
    #[derive(Debug, Default)]
    struct Model {
        text: String,
        cursor: usize,
    }

    impl Model {
        fn insert(&mut self, c: char) {
            self.text.insert(self.cursor, c);
            self.cursor += c.len_utf8();
        }

        fn newline(&mut self) {
            self.insert('\n');
        }

        fn backspace(&mut self) {
            if let Some(c) = self.text[..self.cursor].chars().next_back() {
                self.cursor -= c.len_utf8();
                self.text.remove(self.cursor);
            }
        }

        fn delete_forward(&mut self) {
            if self.cursor < self.text.len() {
                self.text.remove(self.cursor);
            }
        }

        fn left(&mut self) {
            if let Some(c) = self.text[..self.cursor].chars().next_back() {
                self.cursor -= c.len_utf8();
            }
        }

        fn right(&mut self) {
            if let Some(c) = self.text[self.cursor..].chars().next() {
                self.cursor += c.len_utf8();
            }
        }

        fn home(&mut self) {
            self.cursor = self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1);
        }

        fn end(&mut self) {
            self.cursor = self.text[self.cursor..]
                .find('\n')
                .map_or(self.text.len(), |i| self.cursor + i);
        }
    }

    #[derive(Debug, Clone, Copy)]
    enum Op {
        Insert(char),
        Newline,
        Backspace,
        Delete,
        Left,
        Right,
        Home,
        End,
    }

    fn op() -> proptest::strategy::BoxedStrategy<Op> {
        use proptest::prelude::*;
        prop_oneof![
            (0x20u8..0x7f).prop_map(|byte| Op::Insert(char::from(byte))),
            Just(Op::Newline),
            Just(Op::Backspace),
            Just(Op::Delete),
            Just(Op::Left),
            Just(Op::Right),
            Just(Op::Home),
            Just(Op::End),
        ]
        .boxed()
    }

    fn apply(op: Op, editor: &mut Editor, model: &mut Model) {
        match op {
            Op::Insert(c) => {
                editor.insert(&c.to_string());
                model.insert(c);
            }
            Op::Newline => {
                editor.insert_newline();
                model.newline();
            }
            Op::Backspace => {
                editor.backspace();
                model.backspace();
            }
            Op::Delete => {
                editor.delete_forward();
                model.delete_forward();
            }
            Op::Left => {
                editor.move_left();
                model.left();
            }
            Op::Right => {
                editor.move_right();
                model.right();
            }
            Op::Home => {
                editor.move_home();
                model.home();
            }
            Op::End => {
                editor.move_end();
                model.end();
            }
        }
    }

    proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig {
            cases: 300,
            ..proptest::prelude::ProptestConfig::default()
        })]

        #[test]
        fn editing_matches_the_reference_model(ops in proptest::collection::vec(op(), 0..48)) {
            let mut editor = Editor::new();
            let mut model = Model::default();
            for op in ops {
                apply(op, &mut editor, &mut model);
                prop_assert_eq!(editor.text(), model.text.as_str());
                prop_assert_eq!(editor.cursor(), model.cursor);
            }
        }

        #[test]
        fn undo_and_redo_round_trip_the_final_state(ops in proptest::collection::vec(op(), 1..32)) {
            let mut editor = Editor::new();
            let mut model = Model::default();
            for op in ops {
                apply(op, &mut editor, &mut model);
            }
            let final_text = editor.text().to_owned();
            let final_cursor = editor.cursor();
            let mut steps = 0;
            while editor.undo() {
                steps += 1;
                prop_assert!(steps < 1_000);
            }
            prop_assert_eq!(editor.text(), "");
            prop_assert_eq!(editor.cursor(), 0);
            while editor.redo() {}
            prop_assert_eq!(editor.text(), final_text.as_str());
            prop_assert_eq!(editor.cursor(), final_cursor);
        }
    }
}
