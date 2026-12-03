//! Recorded PTY corpus: the executable specification of the terminal.
//!
//! A scenario stores the exact bytes a program wrote to a pseudo-terminal and
//! the size they were produced at. Replaying those bytes through the engine
//! yields a snapshot of the grid and of the block model; the snapshot lives in
//! the corpus file, so any behaviour change shows up as a reviewable diff.
//!
//! Each file is JSONL: one header object, one action per line (`feed` or
//! `resize`) and a final `expect` object. Bytes travel as lowercase hex to keep
//! the corpus exact even when the program printed invalid UTF-8.

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::blocks::{BlockState, Blocks};
use crate::grid::{Color, Wide};
use crate::vt::Terminal;

/// Version of the corpus format. A change here invalidates every file.
pub const VERSION: u32 = 1;

/// One recorded program run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub weft_corpus: u32,
    /// Stable name; also the file stem.
    pub name: String,
    /// Why this scenario exists, shown when it fails.
    pub about: String,
    /// Program and arguments that were run.
    pub command: Vec<String>,
    /// Everything the program wrote, as hex.
    pub output: String,
    /// Exit code of the program, when it was observed.
    #[serde(default)]
    pub exit_code: Option<i32>,
    pub cols: usize,
    pub rows: usize,
    /// False when the recording depends on the host and is skipped in CI.
    #[serde(default)]
    pub portable: bool,
    pub actions: Vec<Action>,
    pub expect: Expect,
}

/// One thing that happened while recording.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Action {
    /// Bytes written to the program, already encoded as hex.
    Feed {
        data: String,
    },
    Resize {
        cols: usize,
        rows: usize,
    },
    /// The input editor submitted this command for the open block. The PTY
    /// stream never carries it reliably, so the corpus states it explicitly.
    SetCommand {
        text: String,
    },
}

/// What the engine must produce after replaying every action.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expect {
    pub exit_code: Option<i32>,
    pub title: String,
    pub bracketed_paste: bool,
    pub cursor: (usize, usize),
    pub grid: Vec<Row>,
    pub blocks: Vec<BlockSnap>,
}

/// One screen row as a list of styled runs. Trailing default cells are not
/// stored: the size already says how wide the row is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub runs: Vec<Run>,
}

/// Consecutive cells that share colors and attributes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    /// `default`, `idx:N` or `#rrggbb`.
    pub fg: String,
    pub bg: String,
    /// `b` bold, `d` dim, `i` italic, `u` underline, `l` blink, `r` reverse,
    /// `h` hidden, `s` strike; empty when plain.
    pub flags: String,
}

/// The part of a block that belongs to the spec.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockSnap {
    pub command: String,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub state: String,
    pub output_bytes: usize,
    pub aborted: bool,
}

impl Scenario {
    /// Applies every action and returns the snapshot the engine produced.
    pub fn replay(&self) -> Expect {
        let mut terminal = Terminal::new(self.cols, self.rows);
        let mut blocks = Blocks::new();
        let mut bytes: usize = 0;
        for action in &self.actions {
            match action {
                Action::Feed { data } => {
                    let input = match from_hex(data) {
                        Ok(input) => input,
                        Err(error) => panic!("{error}"),
                    };
                    terminal.feed(&input);
                    bytes += input.len();
                }
                Action::Resize { cols, rows } => terminal.resize(*cols, *rows),
                Action::SetCommand { text } => {
                    blocks.set_command(text.clone());
                }
            }
            for event in terminal.take_events() {
                blocks.apply(&event);
            }
        }
        blocks.add_output(bytes);
        snapshot(&terminal, &blocks)
    }

    /// Serializes the scenario as the JSONL the corpus directory stores.
    pub fn to_jsonl(&self) -> String {
        let mut out = serde_json::to_string(self).expect("scenario is serializable");
        out.push('\n');
        out
    }

    /// Parses one corpus file.
    pub fn from_jsonl(text: &str) -> Result<Self, String> {
        let scenario: Scenario =
            serde_json::from_str(text.trim()).map_err(|error| error.to_string())?;
        if scenario.weft_corpus != VERSION {
            return Err(format!(
                "corpus version {} is not {VERSION}",
                scenario.weft_corpus
            ));
        }
        Ok(scenario)
    }

    /// Writes the scenario as the JSONL stored under the corpus directory.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.to_jsonl()).map_err(|error| error.to_string())
    }

    /// Loads a scenario from disk.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        Self::from_jsonl(&text)
    }
}

/// Builds the expectation for the current terminal state.
pub fn snapshot(terminal: &Terminal, blocks: &Blocks) -> Expect {
    let grid = (0..terminal.grid.rows())
        .map(|y| Row {
            runs: row_runs(terminal, y),
        })
        .collect();
    let blocks: Vec<BlockSnap> = blocks.iter().map(block_snap).collect();
    let exit_code = blocks.iter().rev().find_map(|block| block.exit_code);
    Expect {
        exit_code,
        title: terminal.grid.title.clone(),
        bracketed_paste: terminal.bracketed_paste(),
        cursor: (terminal.grid.cursor().x, terminal.grid.cursor().y),
        grid,
        blocks,
    }
}

fn block_snap(block: &crate::blocks::Block) -> BlockSnap {
    BlockSnap {
        command: block.command.clone(),
        cwd: block.cwd.clone(),
        exit_code: block.exit_code,
        state: match block.state {
            BlockState::Prompt => "prompt".to_owned(),
            BlockState::Running => "running".to_owned(),
            BlockState::Done => "done".to_owned(),
        },
        output_bytes: block.output_bytes,
        aborted: block.aborted,
    }
}

/// Groups the cells of one row into styled runs and drops the trailing
/// default-style padding.
fn row_runs(terminal: &Terminal, y: usize) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for x in 0..terminal.grid.cols() {
        let cell = terminal.grid.cell(x, y);
        if cell.wide == Wide::Trailing {
            continue;
        }
        let fg = color_name(cell.fg);
        let bg = color_name(cell.bg);
        let flags = flags_name(cell.attrs);
        match runs.last_mut() {
            Some(run) if run.fg == fg && run.bg == bg && run.flags == flags => {
                run.text.push(cell.ch);
            }
            _ => runs.push(Run {
                text: cell.ch.to_string(),
                fg,
                bg,
                flags,
            }),
        }
    }
    while runs.last().is_some_and(|run| {
        run.text.chars().all(|ch| ch == ' ')
            && run.fg == "default"
            && run.bg == "default"
            && run.flags.is_empty()
    }) {
        runs.pop();
    }
    runs
}

fn color_name(color: Color) -> String {
    match color {
        Color::Default => "default".to_owned(),
        Color::Indexed(index) => format!("idx:{index}"),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}

fn flags_name(attrs: crate::grid::Attrs) -> String {
    let mut flags = String::new();
    for (on, flag) in [
        (attrs.bold, 'b'),
        (attrs.dim, 'd'),
        (attrs.italic, 'i'),
        (attrs.underline, 'u'),
        (attrs.blink, 'l'),
        (attrs.reverse, 'r'),
        (attrs.hidden, 'h'),
        (attrs.strike, 's'),
    ] {
        if on {
            flags.push(flag);
        }
    }
    flags
}

/// Compares the expectation on disk with a fresh replay. Returns a message
/// describing the first difference.
pub fn diff(expected: &Expect, actual: &Expect) -> Option<String> {
    if expected.exit_code != actual.exit_code {
        return Some(format!(
            "exit code: expected {:?}, got {:?}",
            expected.exit_code, actual.exit_code
        ));
    }
    if expected.title != actual.title {
        return Some(format!(
            "title: expected {:?}, got {:?}",
            expected.title, actual.title
        ));
    }
    if expected.bracketed_paste != actual.bracketed_paste {
        return Some(format!(
            "bracketed paste: expected {}, got {}",
            expected.bracketed_paste, actual.bracketed_paste
        ));
    }
    if expected.cursor != actual.cursor {
        return Some(format!(
            "cursor: expected {:?}, got {:?}",
            expected.cursor, actual.cursor
        ));
    }
    if expected.blocks != actual.blocks {
        return Some(format!(
            "blocks:\n expected {:#?}\n got {:#?}",
            expected.blocks, actual.blocks
        ));
    }
    if expected.grid.len() != actual.grid.len() {
        return Some(format!(
            "rows: expected {}, got {}",
            expected.grid.len(),
            actual.grid.len()
        ));
    }
    for (y, (expected_row, actual_row)) in expected.grid.iter().zip(&actual.grid).enumerate() {
        if expected_row != actual_row {
            let mut message = String::new();
            let _ = writeln!(message, "row {y}:");
            let _ = writeln!(message, " expected {}", render_row(expected_row));
            let _ = writeln!(message, " got      {}", render_row(actual_row));
            return Some(message);
        }
    }
    None
}

/// Renders a row the way the snapshot stores it, for diff messages.
pub fn render_row(row: &Row) -> String {
    let mut out = String::new();
    for run in &row.runs {
        let text = run.text.replace('\n', "\\n").replace('\t', "\\t");
        if run.fg == "default" && run.bg == "default" && run.flags.is_empty() {
            out.push_str(&text);
        } else {
            let _ = write!(out, "<{}|{}|{}>{text}", run.fg, run.bg, run.flags);
        }
    }
    out
}

/// Lowercase hex, two digits per byte.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Inverse of [`to_hex`]. Rejects odd lengths and non-hex digits.
pub fn from_hex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("hex length {} is odd", text.len()));
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        bytes.push((high << 4) | low);
    }
    Ok(bytes)
}

fn hex_digit(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        other => Err(format!("byte {other:#04x} is not hex")),
    }
}
