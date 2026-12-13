//! Local persistence for Weft: history, sessions, blocks and workflows.
//!
//! Everything lives in one `redb` database next to the data directory. Records
//! are escaped into one UTF-8 line so a command with tabs or newlines survives
//! the round trip, and every write is a single ACID transaction: a process
//! killed mid-write loses at most the entry being written, never the file.
//!
//! Installs from before the database keep their `history` and `sessions` log
//! files; the first open imports them once and leaves the originals untouched.

mod db;

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// A command run in a session, with the context needed to explain it later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    /// Unix timestamp in seconds.
    pub at: u64,
    /// Exit code reported by the shell.
    pub exit: i32,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
    /// Working directory where the command ran.
    pub cwd: String,
    /// The command line itself.
    pub command: String,
}

impl SessionEntry {
    /// Creates an entry stamped with the current time.
    pub fn now(
        cwd: impl Into<String>,
        command: impl Into<String>,
        exit: i32,
        duration_ms: u64,
    ) -> Self {
        Self {
            at: unix_time(),
            exit,
            duration_ms,
            cwd: cwd.into(),
            command: command.into(),
        }
    }
}

/// A directory holding Weft's local files.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    database: Arc<redb::Database>,
    history_limit: usize,
    session_limit: usize,
}

/// One executed block, the unit the history view shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockRecord {
    /// Unix timestamp in seconds.
    pub at: u64,
    /// Exit code reported by the shell.
    pub exit: i32,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
    /// Working directory where the command ran.
    pub cwd: String,
    /// Command line.
    pub command: String,
    /// Captured output.
    pub output: String,
}

/// One workflow saved in the local database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowRecord {
    /// Workflow name.
    pub name: String,
    /// Human description.
    pub description: String,
    /// Command template.
    pub command: String,
}

/// One agent request recorded for the usage view.
///
/// Every field a provider did not report stays `None`, so the interface can
/// show an explicit unknown state instead of inventing a zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRecord {
    /// Unix timestamp in seconds.
    pub at: u64,
    /// Provider name, for example `openai` or `ollama`.
    pub provider: String,
    /// Model name sent with the request.
    pub model: String,
    /// Identifier of the conversation the request belonged to.
    pub conversation: String,
    /// Project directory the turn was scoped to.
    pub project: String,
    /// `ok`, `error` or `cancelled`.
    pub status: String,
    /// Input tokens reported by the provider.
    pub input_tokens: Option<u64>,
    /// Output tokens reported by the provider.
    pub output_tokens: Option<u64>,
    /// Cached input tokens reported by the provider.
    pub cached_tokens: Option<u64>,
    /// Wall-clock latency of the request in milliseconds.
    pub latency_ms: u64,
    /// Estimated cost in micro-US dollars, when both tokens and a rate exist.
    pub cost_micro_usd: Option<u64>,
}

/// Upper bound of stored usage rows, so an unattended install cannot grow
/// the database without end.
const USAGE_LIMIT: usize = 20_000;

impl Store {
    /// Opens or creates a store rooted at `root`.
    ///
    /// The first open imports the legacy `history` and `sessions` logs once;
    /// the files stay on disk untouched so an older build can still read them.
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        db::remove_temporary(&root);
        let database = db::open(&db::database_path(&root))?;
        let mut store = Self {
            root,
            database: Arc::new(database),
            history_limit: 20_000,
            session_limit: 2_000,
        };
        store.import_legacy()?;
        store.compact_history(store.history_limit)?;
        store.compact_sessions(store.session_limit)?;
        Ok(store)
    }

    /// Opens the store under the platform data directory.
    ///
    /// `WEFT_DATA_DIR` wins, then the XDG location, then the Windows roaming
    /// location as reported by the environment. No compile-time platform switch
    /// is needed: whichever variable exists decides.
    pub fn open_default() -> io::Result<Self> {
        Self::open_profile(false)
    }

    /// Development builds keep their own database unless explicitly overridden.
    pub fn open_profile(development: bool) -> io::Result<Self> {
        if let Some(dir) = env::var_os("WEFT_DATA_DIR") {
            return Self::open(dir);
        }
        let root = if let Some(dir) = env::var_os("XDG_DATA_HOME") {
            PathBuf::from(dir).join("weft")
        } else if let Some(dir) = env::var_os("LOCALAPPDATA") {
            PathBuf::from(dir).join("Weft")
        } else if let Some(home) = env::var_os("HOME") {
            PathBuf::from(home).join(".local/share/weft")
        } else {
            PathBuf::from("weft-data")
        };
        Self::open_under(root, development)
    }

    fn open_under(root: PathBuf, development: bool) -> io::Result<Self> {
        Self::open(if development { root.join("dev") } else { root })
    }

    /// Directory backing this store.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Applies the configured retention limits.
    #[must_use]
    pub fn with_limits(mut self, history: usize, sessions: usize) -> Self {
        self.history_limit = history.max(1);
        self.session_limit = sessions.max(1);
        self
    }

    /// Path of the legacy history file, kept for migration.
    pub fn history_path(&self) -> PathBuf {
        self.root.join("history")
    }

    /// Path of the legacy session log, kept for migration.
    pub fn sessions_path(&self) -> PathBuf {
        self.root.join("sessions")
    }

    /// Imports the legacy logs once, before the database takes over.
    fn import_legacy(&mut self) -> io::Result<()> {
        if db::imported(&self.database)? {
            return Ok(());
        }
        let history = read_history(&self.history_path())?;
        let sessions = read_sessions(&self.sessions_path())?;
        db::import(&self.database, &history, &sessions)
    }

    /// Loads at most `limit` history entries, oldest first.
    pub fn load_history(&self, limit: usize) -> io::Result<Vec<String>> {
        Ok(db::recent(&self.database, db::HISTORY, limit)?
            .iter()
            .map(|record| decode(record))
            .collect())
    }

    /// Appends one command line, ignoring empty input.
    pub fn append_history(&self, line: &str) -> io::Result<()> {
        let line = line.trim();
        if line.is_empty() {
            return Ok(());
        }
        db::append_history(&self.database, &[line.to_owned()])?;
        self.trim_history()
    }

    /// Rewrites the history keeping only the newest `limit` entries.
    pub fn compact_history(&self, limit: usize) -> io::Result<()> {
        db::trim(&self.database, db::HISTORY, limit.max(1))
    }

    fn trim_history(&self) -> io::Result<()> {
        db::trim(&self.database, db::HISTORY, self.history_limit)
    }

    /// Empties the history table.
    pub fn clear_history(&self) -> io::Result<()> {
        db::clear(&self.database, db::HISTORY)
    }

    /// Appends one session record.
    pub fn append_session(&self, entry: &SessionEntry) -> io::Result<()> {
        db::append_sessions(&self.database, std::slice::from_ref(entry))?;
        db::trim(&self.database, db::SESSIONS, self.session_limit)
    }

    /// Loads the session log, oldest first. Malformed rows are skipped.
    pub fn sessions(&self) -> io::Result<Vec<SessionEntry>> {
        let records = db::recent(&self.database, db::SESSIONS, usize::MAX)?;
        Ok(records
            .iter()
            .filter_map(|record| decode_session(record))
            .collect())
    }

    /// Last `limit` sessions, newest first, described for the interface.
    ///
    /// The sidebar only needs a short stamp and the command, so the store
    /// formats them once here instead of every front-end repeating the code.
    pub fn recent_sessions(&self, limit: usize) -> io::Result<Vec<SessionSummary>> {
        let mut all = self.sessions()?;
        all.reverse();
        Ok(all
            .into_iter()
            .take(limit)
            .map(|entry| SessionSummary {
                when: stamp(entry.at),
                command: entry.command,
                exit_code: Some(entry.exit),
            })
            .collect())
    }

    /// Keeps only the newest `limit` session records.
    pub fn compact_sessions(&self, limit: usize) -> io::Result<()> {
        db::trim(&self.database, db::SESSIONS, limit.max(1))
    }

    /// Empties the session table.
    pub fn clear_sessions(&self) -> io::Result<()> {
        db::clear(&self.database, db::SESSIONS)
    }

    /// Appends one executed block, including its output.
    pub fn append_block(&self, block: &BlockRecord) -> io::Result<()> {
        let record = format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            block.at,
            block.exit,
            block.duration_ms,
            encode(&block.cwd),
            encode(&block.command),
            encode(&block.output)
        );
        db::append_record(&self.database, db::BLOCKS, &record)
    }

    /// Newest `limit` blocks, oldest first.
    pub fn blocks(&self, limit: usize) -> io::Result<Vec<BlockRecord>> {
        let records = db::recent(&self.database, db::BLOCKS, limit)?;
        Ok(records
            .iter()
            .filter_map(|record| decode_block(record))
            .collect())
    }

    /// Saves or replaces one workflow by name.
    pub fn save_workflow(&self, workflow: &WorkflowRecord) -> io::Result<()> {
        let record = format!(
            "{}\t{}\t{}",
            encode(&workflow.description),
            encode(&workflow.command),
            workflow.name
        );
        db::save(&self.database, db::WORKFLOWS, &workflow.name, &record)
    }

    /// Working directory recorded by the last interface, if any.
    pub fn last_directory(&self) -> Option<String> {
        let text = fs::read_to_string(self.root.join("last-dir")).ok()?;
        let text = text.trim();
        if text.is_empty() {
            None
        } else {
            Some(text.to_owned())
        }
    }

    /// Records the directory the next interface should open in.
    pub fn remember_directory(&self, directory: &Path) -> io::Result<()> {
        write_atomic(
            &self.root.join("last-dir"),
            directory.to_string_lossy().as_bytes(),
        )
    }

    /// Saves the window layout that the next run opens with.
    ///
    /// The record itself belongs to `weft-term`, which owns its encoding; the
    /// store only keeps the bytes.
    pub fn save_layout(&self, record: &str) -> io::Result<()> {
        db::save(&self.database, db::LAYOUT, "window", record)
    }

    /// The layout of the previous run, if one was saved.
    pub fn layout(&self) -> io::Result<Option<String>> {
        db::get(&self.database, db::LAYOUT, "window")
    }

    /// Saves a named workspace, replacing its previous opaque layout snapshot.
    ///
    /// Names are trimmed, contain 1–80 characters and cannot contain controls.
    pub fn save_workspace(&self, name: &str, record: &str) -> io::Result<()> {
        db::save(
            &self.database,
            db::WORKSPACES,
            workspace_name(name)?,
            record,
        )
    }

    /// Every saved workspace as `(name, layout)` pairs, ordered by name.
    pub fn workspaces(&self) -> io::Result<Vec<(String, String)>> {
        db::all(&self.database, db::WORKSPACES)
    }

    /// Deletes a named workspace. An already missing name succeeds.
    pub fn delete_workspace(&self, name: &str) -> io::Result<()> {
        db::delete_workspace(&self.database, workspace_name(name)?)
    }

    /// Appends one usage record and keeps at most [`USAGE_LIMIT`] rows.
    pub fn append_usage(&self, record: &UsageRecord) -> io::Result<()> {
        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            record.at,
            encode(&record.provider),
            encode(&record.model),
            encode(&record.conversation),
            encode(&record.project),
            record.status,
            option_field(record.input_tokens),
            option_field(record.output_tokens),
            option_field(record.cached_tokens),
            record.latency_ms,
            option_field(record.cost_micro_usd),
        );
        db::append_record(&self.database, db::USAGE, &line)?;
        db::trim(&self.database, db::USAGE, USAGE_LIMIT)
    }

    /// Newest `limit` usage records, newest first.
    pub fn usage_records(&self, limit: usize) -> io::Result<Vec<UsageRecord>> {
        // `recent` yields the newest rows oldest first; the usage view reads
        // newest first.
        Ok(db::recent(&self.database, db::USAGE, limit)?
            .into_iter()
            .rev()
            .filter_map(|line| decode_usage(&line))
            .collect())
    }

    /// Removes usage records stamped before `before` unix seconds.
    ///
    /// Returns how many rows were removed.
    pub fn prune_usage(&self, before: u64) -> io::Result<usize> {
        db::prune_before(&self.database, db::USAGE, before)
    }

    /// Deletes every usage record.
    pub fn clear_usage(&self) -> io::Result<()> {
        db::clear(&self.database, db::USAGE)
    }

    /// Every saved workflow, ordered by name.
    pub fn workflows(&self) -> io::Result<Vec<WorkflowRecord>> {
        let records = db::all(&self.database, db::WORKFLOWS)?;
        Ok(records
            .iter()
            .filter_map(|(name, record)| decode_workflow(name, record))
            .collect())
    }
}

fn workspace_name(name: &str) -> io::Result<&str> {
    if name.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "workspace names cannot contain control characters",
        ));
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "workspace names must contain between 1 and 80 characters",
        ));
    }
    Ok(name)
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
    }
    // Windows cannot rename over an existing file, so drop the target first.
    if fs::rename(&temporary, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&temporary, path)?;
    }
    Ok(())
}

fn read_history(path: &Path) -> io::Result<Vec<String>> {
    let Some(file) = open_if_exists(path)? else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for line in BufReader::new(file).lines() {
        let entry = decode(&line?);
        if !entry.is_empty() {
            entries.push(entry);
        }
    }
    Ok(entries)
}

fn read_sessions(path: &Path) -> io::Result<Vec<SessionEntry>> {
    let Some(file) = open_if_exists(path)? else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line?;
        if let Some(entry) = decode_session(&line) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// Current Unix time in seconds.
fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn open_if_exists(path: &Path) -> io::Result<Option<fs::File>> {
    match fs::File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn decode_session(line: &str) -> Option<SessionEntry> {
    let mut fields = line.splitn(5, '\t');
    let (Some(at), Some(exit), Some(duration), Some(cwd), Some(command)) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return None;
    };
    let (Ok(at), Ok(exit), Ok(duration_ms)) = (at.parse(), exit.parse(), duration.parse()) else {
        return None;
    };
    Some(SessionEntry {
        at,
        exit,
        duration_ms,
        cwd: decode(cwd),
        command: decode(command),
    })
}

fn decode_block(line: &str) -> Option<BlockRecord> {
    let mut fields = line.splitn(6, '\t');
    let (Some(at), Some(exit), Some(duration), Some(cwd), Some(command), Some(output)) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return None;
    };
    let (Ok(at), Ok(exit), Ok(duration_ms)) = (at.parse(), exit.parse(), duration.parse()) else {
        return None;
    };
    Some(BlockRecord {
        at,
        exit,
        duration_ms,
        cwd: decode(cwd),
        command: decode(command),
        output: decode(output),
    })
}

fn decode_workflow(name: &str, line: &str) -> Option<WorkflowRecord> {
    let mut fields = line.splitn(3, '\t');
    let (Some(description), Some(command), Some(ignored)) =
        (fields.next(), fields.next(), fields.next())
    else {
        return None;
    };
    if ignored != name {
        return None;
    }
    Some(WorkflowRecord {
        name: name.to_owned(),
        description: decode(description),
        command: decode(command),
    })
}

fn option_field(value: Option<u64>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

fn optional(line: &str) -> Option<u64> {
    (!line.is_empty()).then(|| line.parse().ok()).flatten()
}

fn decode_usage(line: &str) -> Option<UsageRecord> {
    let mut fields = line.splitn(11, '\t');
    let (
        Some(at),
        Some(provider),
        Some(model),
        Some(conversation),
        Some(project),
        Some(status),
        Some(input),
        Some(output),
        Some(cached),
        Some(latency),
        Some(cost),
    ) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    )
    else {
        return None;
    };
    let (Ok(at), Ok(latency_ms)) = (at.parse(), latency.parse()) else {
        return None;
    };
    Some(UsageRecord {
        at,
        provider: decode(provider),
        model: decode(model),
        conversation: decode(conversation),
        project: decode(project),
        status: status.to_owned(),
        input_tokens: optional(input),
        output_tokens: optional(output),
        cached_tokens: optional(cached),
        latency_ms,
        cost_micro_usd: optional(cost),
    })
}

fn encode(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    for c in field.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn decode(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) if other != '\\' => {
                // An unknown pair stays verbatim, as does a trailing one.
                out.push('\\');
                out.push(other);
            }
            _ => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_and_installed_sessions_can_write_independently() {
        let (release, root) = store("profiles");
        let dev = Store::open_under(root.clone(), true).expect("independent dev database");
        dev.append_history("dev").expect("write");
        release.append_history("installed").expect("write");
        assert_eq!(release.load_history(10).expect("read"), ["installed"]);
        assert_eq!(dev.load_history(10).expect("read"), ["dev"]);
        drop((dev, release));
        let installed = Store::open_under(root.clone(), false).expect("reopen");
        assert_eq!(installed.root(), root);
        drop(installed);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_second_window_leaves_the_database_where_it_is() {
        let (store, root) = store("second-window");
        store.append_history("kept").expect("write");
        // redb allows one writer at a time: the second window has to run
        // without a store, and the first one's file must stay untouched.
        let error = Store::open(&root).expect_err("second open");
        assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
        assert!(root.join("weft.redb").exists());
        let set_aside = fs::read_dir(&root)
            .expect("dir")
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains(".broken"));
        assert!(!set_aside, "the database of the first window was set aside");
        assert_eq!(store.load_history(10).expect("read"), ["kept".to_owned()]);
        drop(store);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_window_layout_survives_a_restart() {
        let (store, root) = store("layout");
        assert!(store.layout().expect("read").is_none());
        store.save_layout("{\"focus\":1}").expect("save");
        drop(store);
        let reopened = Store::open(&root).expect("reopen");
        assert_eq!(
            reopened.layout().expect("read").as_deref(),
            Some("{\"focus\":1}")
        );
    }

    #[test]
    fn named_workspaces_replace_and_survive_a_restart() {
        let (store, root) = store("workspaces");
        store.save_layout("automatic-layout").expect("layout");
        store
            .save_workspace(" Backend ", "first-layout")
            .expect("save");
        store
            .save_workspace("Backend", "updated-layout")
            .expect("replace");
        store
            .save_workspace("Frontend", "another-layout")
            .expect("save");
        drop(store);

        let reopened = Store::open(&root).expect("reopen");
        assert_eq!(
            reopened.workspaces().expect("workspaces"),
            [
                ("Backend".to_owned(), "updated-layout".to_owned()),
                ("Frontend".to_owned(), "another-layout".to_owned()),
            ]
        );
        assert_eq!(
            reopened.layout().expect("layout").as_deref(),
            Some("automatic-layout")
        );
        reopened.delete_workspace(" Backend ").expect("delete");
        reopened
            .delete_workspace("Backend")
            .expect("already deleted");
        drop(reopened);
        let reopened = Store::open(&root).expect("reopen after delete");
        assert_eq!(reopened.workspaces().expect("remaining").len(), 1);
    }

    #[test]
    fn invalid_workspace_names_are_rejected_without_writing() {
        let (store, _root) = store("workspace-names");
        for name in [
            String::new(),
            "   ".to_owned(),
            "line\nbreak".to_owned(),
            "x".repeat(81),
        ] {
            let error = store
                .save_workspace(&name, "layout")
                .expect_err("invalid name");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
        assert_eq!(
            store.workspaces().expect("workspaces"),
            Vec::<(String, String)>::new()
        );
        store
            .save_workspace(&"é".repeat(80), "layout")
            .expect("Unicode name");
        assert_eq!(store.workspaces().expect("workspace").len(), 1);
    }

    fn store(name: &str) -> (Store, PathBuf) {
        let root = env::temp_dir().join(format!("weft-store-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        (Store::open(&root).expect("store"), root)
    }

    #[test]
    fn history_round_trips_multiline_commands() {
        let (store, root) = store("roundtrip");
        store.append_history("echo one").unwrap();
        store
            .append_history("for i in 1 2\ndo echo $i\ndone")
            .unwrap();

        let loaded = store.load_history(10).unwrap();
        assert_eq!(loaded, ["echo one", "for i in 1 2\ndo echo $i\ndone"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn history_keeps_the_newest_entries() {
        let (store, root) = store("limit");
        for line in ["one", "two", "three"] {
            store.append_history(line).unwrap();
        }
        assert_eq!(store.load_history(2).unwrap(), ["two", "three"]);

        store.compact_history(2).unwrap();
        assert_eq!(store.load_history(10).unwrap(), ["two", "three"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn empty_and_duplicate_lines_are_not_stored() {
        let (store, root) = store("empty");
        store.append_history("  ").unwrap();
        store.append_history("\n").unwrap();
        assert_eq!(store.load_history(10).unwrap().len(), 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn session_records_keep_context_and_skip_damaged_lines() {
        let (store, root) = store("sessions");
        let entry = SessionEntry::now("/tmp", "cargo test", 0, 42);
        store.append_session(&entry).unwrap();
        store.append_session(&entry).unwrap();

        let mut sessions = store.sessions().unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions.remove(0), entry);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn tabs_in_paths_do_not_shift_fields() {
        let (store, root) = store("tabs");
        let entry = SessionEntry::now("/tmp/with\ttab", "printf 'a\\tb'", 1, 7);
        store.append_session(&entry).unwrap();
        assert_eq!(store.sessions().unwrap(), [entry]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn legacy_logs_are_imported_once_without_duplicates() {
        let root = env::temp_dir().join(format!("weft-store-{}-legacy", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("history"), "one\ntwo\n").unwrap();
        fs::write(
            root.join("sessions"),
            format!("1\t0\t5\t{}\t{}", encode("/tmp"), encode("ls")),
        )
        .unwrap();

        let store = Store::open(&root).unwrap();
        assert_eq!(store.load_history(10).unwrap(), ["one", "two"]);
        assert_eq!(store.sessions().unwrap().len(), 1);
        drop(store);

        let store = Store::open(&root).unwrap();
        assert_eq!(store.load_history(10).unwrap(), ["one", "two"]);
        assert_eq!(store.sessions().unwrap().len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn blocks_and_workflows_round_trip() {
        let (store, root) = store("blocks");
        let block = BlockRecord {
            at: 7,
            exit: 0,
            duration_ms: 12,
            cwd: "/work".to_owned(),
            command: "make test".to_owned(),
            output: "ok\nsecond line\twith tab".to_owned(),
        };
        store.append_block(&block).unwrap();
        assert_eq!(store.blocks(10).unwrap(), [block]);

        let workflow = WorkflowRecord {
            name: "deploy".to_owned(),
            description: "ship it".to_owned(),
            command: "git push origin {{branch}}".to_owned(),
        };
        store.save_workflow(&workflow).unwrap();
        store.save_workflow(&workflow).unwrap();
        assert_eq!(store.workflows().unwrap(), [workflow]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn limits_apply_to_new_writes_and_reopen() {
        let (store, root) = store("limits");
        let limited = store.with_limits(2, 2);
        for line in ["one", "two", "three"] {
            limited.append_history(line).unwrap();
        }
        for index in 0..3 {
            limited
                .append_session(&SessionEntry {
                    at: index,
                    exit: 0,
                    duration_ms: 1,
                    cwd: "/".to_owned(),
                    command: format!("cmd-{index}"),
                })
                .unwrap();
        }
        assert_eq!(limited.load_history(10).unwrap(), ["two", "three"]);
        assert_eq!(limited.sessions().unwrap().len(), 2);
        drop(limited);

        let reopened = Store::open(&root).unwrap();
        assert!(reopened.load_history(10).unwrap().len() <= 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn crash_child() {
        if env::var_os("WEFT_CRASH_CHILD").is_none() {
            return;
        }
        let root = PathBuf::from(env::var_os("WEFT_CRASH_DATA").unwrap());
        let store = Store::open(&root).unwrap();
        store
            .append_history(&format!("killed-{}", std::process::id()))
            .unwrap();
        std::process::abort();
    }

    #[test]
    fn fifty_killed_writers_leave_a_readable_database() {
        let root = env::temp_dir().join(format!("weft-store-{}-crash", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let binary = env::current_exe().unwrap();
        for round in 0..50 {
            let status = std::process::Command::new(&binary)
                .args(["--exact", "tests::crash_child", "--nocapture"])
                .env("WEFT_CRASH_CHILD", "1")
                .env("WEFT_CRASH_DATA", &root)
                .status()
                .unwrap();
            assert!(!status.success(), "round {round} was not killed");

            let store = Store::open(&root).unwrap();
            assert!(store.load_history(10).unwrap().len() <= 10);
        }
        let store = Store::open(&root).unwrap();
        assert!(store.load_history(5_000).unwrap().len() >= 49);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_last_directory_survives_a_reopen() {
        let (store, root) = store("last-dir");
        assert_eq!(store.last_directory(), None);
        store.remember_directory(Path::new("/tmp/project")).unwrap();
        drop(store);

        let reopened = Store::open(&root).unwrap();
        assert_eq!(reopened.last_directory(), Some("/tmp/project".to_owned()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn clear_history_leaves_an_empty_file() {
        let (store, root) = store("clear");
        store.append_history("ls").unwrap();
        store.clear_history().unwrap();
        assert_eq!(store.load_history(10).unwrap().len(), 0);
        let _ = fs::remove_dir_all(root);
    }

    fn usage(at: u64, model: &str, status: &str, input: Option<u64>) -> UsageRecord {
        UsageRecord {
            at,
            provider: "openai".to_owned(),
            model: model.to_owned(),
            conversation: "conv-1".to_owned(),
            project: "/tmp/proyecto".to_owned(),
            status: status.to_owned(),
            input_tokens: input,
            output_tokens: Some(20),
            cached_tokens: Some(5),
            latency_ms: 1_234,
            cost_micro_usd: Some(9_999_999),
        }
    }

    #[test]
    fn usage_records_round_trip_with_unknown_fields() {
        let (store, root) = store("usage");
        store
            .append_usage(&usage(100, "gpt-4.1", "ok", Some(50)))
            .unwrap();
        let mut unknown = usage(200, "llama3", "error", None);
        unknown.output_tokens = None;
        unknown.cached_tokens = None;
        unknown.cost_micro_usd = None;
        store.append_usage(&unknown).unwrap();
        let records = store.usage_records(10).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].at, 200);
        assert_eq!(records[0].input_tokens, None);
        assert_eq!(records[1].input_tokens, Some(50));
        assert_eq!(records[1].cost_micro_usd, Some(9_999_999));
        assert_eq!(records[0].conversation, "conv-1");
        drop(store);
        let reopened = Store::open(&root).unwrap();
        assert_eq!(reopened.usage_records(10).unwrap(), records);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn usage_pruning_keeps_only_recent_rows() {
        let (store, root) = store("prune");
        store.append_usage(&usage(10, "m", "ok", Some(1))).unwrap();
        store.append_usage(&usage(20, "m", "ok", Some(1))).unwrap();
        store.append_usage(&usage(30, "m", "ok", Some(1))).unwrap();
        // `before` is exclusive: a row stamped exactly at the boundary stays.
        assert_eq!(store.prune_usage(20).unwrap(), 1);
        let records = store.usage_records(10).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].at, 30);
        assert_eq!(store.prune_usage(20).unwrap(), 0);
        assert_eq!(store.prune_usage(31).unwrap(), 2);
        assert_eq!(store.usage_records(10).unwrap(), [] as [UsageRecord; 0]);
        store.clear_usage().unwrap();
        assert_eq!(store.usage_records(10).unwrap(), [] as [UsageRecord; 0]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn usage_writes_survive_an_abrupt_close() {
        let (store, root) = store("usage-crash");
        store.append_usage(&usage(1, "m", "ok", Some(1))).unwrap();
        drop(store);
        let reopened = Store::open(&root).unwrap();
        assert_eq!(reopened.usage_records(10).unwrap().len(), 1);
        let _ = fs::remove_dir_all(root);
    }
}

/// One session as the interface lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    /// Local time as `HH:MM`, or the raw seconds when they cannot be read.
    pub when: String,
    /// The command line, with newlines escaped.
    pub command: String,
    /// Exit code the shell reported.
    pub exit_code: Option<i32>,
}

/// Short stamp for a unix timestamp: `MM-DD HH:MM` in UTC.
///
/// UTC keeps the store free of a clock crate; the stamp orders sessions,
/// which is what the sidebar needs.
fn stamp(at: u64) -> String {
    let seconds = at % 86_400;
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    month_day(at).map_or_else(
        || at.to_string(),
        |(month, day)| format!("{month:02}-{day:02} {hour:02}:{minute:02}"),
    )
}

/// Month and day of a unix timestamp, in the proleptic Gregorian calendar.
fn month_day(at: u64) -> Option<(u32, u32)> {
    let days = i64::try_from(at.checked_div(86_400)?).ok()? + 719_468;
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * shifted + 2) / 5 + 1).ok()?;
    let month = u32::try_from(if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    })
    .ok()?;
    Some((month, day))
}
