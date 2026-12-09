//! `redb` database for histories, sessions and the restore record.
//!
//! The log files stay the source of truth for a new install; the database is
//! the fast path. The first time a store opens, the logs are imported once and
//! remembered in a metadata row, so no entry is duplicated when both writers
//! exist. Keys are zero-padded counters, which keeps ordering lexicographic and
//! makes trimming the oldest rows a range removal. Every write opens one short
//! transaction, so a killed process can lose at most the entry being written.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use redb::{Database, ReadableTable, ReadableTableMetadata, TableDefinition};

use crate::{SessionEntry, encode};

const META: TableDefinition<&str, u64> = TableDefinition::new("meta");
pub(crate) const HISTORY: TableDefinition<&str, &str> = TableDefinition::new("history");
pub(crate) const SESSIONS: TableDefinition<&str, &str> = TableDefinition::new("sessions");
pub(crate) const BLOCKS: TableDefinition<&str, &str> = TableDefinition::new("blocks");
pub(crate) const WORKFLOWS: TableDefinition<&str, &str> = TableDefinition::new("workflows");
pub(crate) const LAYOUT: TableDefinition<&str, &str> = TableDefinition::new("layout");
pub(crate) const WORKSPACES: TableDefinition<&str, &str> = TableDefinition::new("workspaces");
pub(crate) const USAGE: TableDefinition<&str, &str> = TableDefinition::new("usage");

/// Schema version this build writes.
pub const SCHEMA: u64 = 3;

const IMPORTED: &str = "imported";

/// Opens (or creates) the database at `path`.
pub(crate) fn open(path: &Path) -> io::Result<Database> {
    open_versioned(path, SCHEMA)
}

/// Opens a database with an explicit on-disk schema version.
///
/// A newer file is refused instead of being downgraded: only forward
/// migrations exist, so an old build writing to a new file could lose data.
pub(crate) fn open_versioned(path: &Path, version: u64) -> io::Result<Database> {
    let database = create(path)?;
    let stored = read_meta(&database)?.unwrap_or(0);
    if stored > version {
        return Err(io::Error::other(format!(
            "{} was written by a newer weft (schema {stored}, this build supports {version})",
            path.display()
        )));
    }
    for step in stored..version {
        migrate(&database, step + 1)?;
    }
    write_meta(&database, version)?;
    Ok(database)
}

/// Opens a database, starting over when a kill left the file unreadable.
///
/// `redb` appends to a journal before it touches the main file, so a process
/// killed while writing leaves a journal the next open cannot replay, and the
/// database would stay closed for good. Its rows are only the newest ones, so
/// moving the pair aside loses the interrupted transaction and nothing else.
fn create(path: &Path) -> io::Result<Database> {
    match Database::create(path) {
        Ok(database) => return Ok(database),
        // Another window holds the database: redb takes one writer at a time,
        // so the second terminal runs without one instead of losing the first
        // window's data to a "broken" rename. Only a file redb cannot open at
        // all is worth setting aside.
        Err(redb::DatabaseError::DatabaseAlreadyOpen) => {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "another weft window is using the database",
            ));
        }
        Err(_) => set_aside(path),
    }
    Database::create(path).map_err(failure)
}

fn set_aside(path: &Path) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    for suffix in ["", ".j"] {
        let from = PathBuf::from(format!("{}{suffix}", path.display()));
        if !from.exists() {
            continue;
        }
        let to = PathBuf::from(format!("{}.broken-{stamp}{suffix}", path.display()));
        let _ = fs::rename(&from, &to);
    }
}

/// Applies the migration that produces `target`.
///
/// Version 1 is the first schema: the tables only need to exist. Later versions
/// append one arm each; the match is exhaustive so a step cannot be forgotten.
fn migrate(database: &Database, target: u64) -> io::Result<()> {
    match target {
        1 => {
            let write = database.begin_write().map_err(failure)?;
            write.open_table(HISTORY).map_err(failure)?;
            write.open_table(SESSIONS).map_err(failure)?;
            write.open_table(BLOCKS).map_err(failure)?;
            write.open_table(WORKFLOWS).map_err(failure)?;
            write.open_table(LAYOUT).map_err(failure)?;
            write.open_table(META).map_err(failure)?;
            write.commit().map_err(failure)?;
            Ok(())
        }
        2 => {
            let write = database.begin_write().map_err(failure)?;
            write.open_table(WORKSPACES).map_err(failure)?;
            write.commit().map_err(failure)
        }
        3 => {
            let write = database.begin_write().map_err(failure)?;
            write.open_table(USAGE).map_err(failure)?;
            write.commit().map_err(failure)
        }
        other => Err(io::Error::other(format!("no migration for schema {other}"))),
    }
}

/// Reads a metadata value.
pub(crate) fn read_meta(database: &Database) -> io::Result<Option<u64>> {
    let read = database.begin_read().map_err(failure)?;
    let table = match read.open_table(META) {
        Ok(table) => table,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    let schema = table
        .get("schema")
        .map_err(failure)?
        .map(|value| value.value());
    Ok(schema)
}

fn write_meta(database: &Database, version: u64) -> io::Result<()> {
    let write = database.begin_write().map_err(failure)?;
    {
        let mut table = write.open_table(META).map_err(failure)?;
        table.insert("schema", version).map_err(failure)?;
    }
    write.commit().map_err(failure)
}

/// Whether the log files were already imported into `database`.
pub(crate) fn imported(database: &Database) -> io::Result<bool> {
    let read = database.begin_read().map_err(failure)?;
    let table = read.open_table(META).map_err(failure)?;
    let value = table.get(IMPORTED).map_err(failure)?;
    Ok(value.is_some())
}

/// Imports the legacy log files once, in the same transaction that records the
/// fact, so an interruption either imports everything or nothing.
pub(crate) fn import(
    database: &Database,
    history: &[String],
    sessions: &[SessionEntry],
) -> io::Result<()> {
    let write = database.begin_write().map_err(failure)?;
    {
        let mut lines = write.open_table(HISTORY).map_err(failure)?;
        let mut next = next_index(&lines)?;
        for line in history {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            lines
                .insert(key(next).as_str(), encode(line).as_str())
                .map_err(failure)?;
            next += 1;
        }
        drop(lines);

        let mut entries = write.open_table(SESSIONS).map_err(failure)?;
        for (next, entry) in (next_index(&entries)?..).zip(sessions) {
            let record = format!(
                "{}	{}	{}	{}	{}",
                entry.at,
                entry.exit,
                entry.duration_ms,
                encode(&entry.cwd),
                encode(&entry.command)
            );
            entries
                .insert(key(next).as_str(), record.as_str())
                .map_err(failure)?;
        }
        drop(entries);

        let mut meta = write.open_table(META).map_err(failure)?;
        meta.insert(IMPORTED, 1).map_err(failure)?;
    }
    write.commit().map_err(failure)
}

fn failure(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

/// Key of the `index`-th entry of a table.
fn key(index: u64) -> String {
    format!("{index:020}")
}

/// Number of rows in a table.
fn count(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
) -> io::Result<u64> {
    let read = database.begin_read().map_err(failure)?;
    let open = match read.open_table(table) {
        Ok(open) => open,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(0),
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    open.len().map_err(failure)
}

/// Appends history lines in one transaction.
pub(crate) fn append_history(database: &Database, lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let write = database.begin_write().map_err(failure)?;
    {
        let mut table = write.open_table(HISTORY).map_err(failure)?;
        let mut next = next_index(&table)?;
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            table
                .insert(key(next).as_str(), encode(line).as_str())
                .map_err(failure)?;
            next += 1;
        }
    }
    write.commit().map_err(failure)
}

/// Appends session records in one transaction.
pub(crate) fn append_sessions(database: &Database, entries: &[SessionEntry]) -> io::Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let write = database.begin_write().map_err(failure)?;
    {
        let mut table = write.open_table(SESSIONS).map_err(failure)?;
        for (next, entry) in (next_index(&table)?..).zip(entries) {
            let record = format!(
                "{}\t{}\t{}\t{}\t{}",
                entry.at,
                entry.exit,
                entry.duration_ms,
                encode(&entry.cwd),
                encode(&entry.command)
            );
            table
                .insert(key(next).as_str(), record.as_str())
                .map_err(failure)?;
        }
    }
    write.commit().map_err(failure)
}

/// Appends one raw record to an indexed table.
pub(crate) fn append_record(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
    record: &str,
) -> io::Result<()> {
    let write = database.begin_write().map_err(failure)?;
    {
        let mut open = write.open_table(table).map_err(failure)?;
        let next = next_index(&open)?;
        open.insert(key(next).as_str(), record).map_err(failure)?;
    }
    write.commit().map_err(failure)
}

/// Inserts or replaces a record keyed by name.
pub(crate) fn save(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
    name: &str,
    record: &str,
) -> io::Result<()> {
    let write = database.begin_write().map_err(failure)?;
    {
        let mut open = write.open_table(table).map_err(failure)?;
        open.insert(name, record).map_err(failure)?;
    }
    write.commit().map_err(failure)
}

/// Reads one row, if the table or the name is missing.
pub(crate) fn get(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
    name: &str,
) -> io::Result<Option<String>> {
    let read = database.begin_read().map_err(failure)?;
    let open = match read.open_table(table) {
        Ok(open) => open,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    Ok(open
        .get(name)
        .map_err(failure)?
        .map(|value| value.value().to_owned()))
}

/// Deletes one named workspace in a single transaction.
pub(crate) fn delete_workspace(database: &Database, name: &str) -> io::Result<()> {
    let write = database.begin_write().map_err(failure)?;
    {
        let mut table = write.open_table(WORKSPACES).map_err(failure)?;
        table.remove(name).map_err(failure)?;
    }
    write.commit().map_err(failure)
}

/// Every `(name, record)` pair of a keyed table, ordered by name.
pub(crate) fn all(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
) -> io::Result<Vec<(String, String)>> {
    let read = database.begin_read().map_err(failure)?;
    let open = match read.open_table(table) {
        Ok(open) => open,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    open.iter()
        .map_err(failure)?
        .map(|row| {
            row.map(|(name, record)| (name.value().to_owned(), record.value().to_owned()))
                .map_err(failure)
        })
        .collect()
}

/// Index of the row a new entry would get.
fn next_index(table: &redb::Table<'_, &str, &str>) -> io::Result<u64> {
    let last = table.last().map_err(failure)?;
    Ok(last
        .and_then(|(key, _)| key.value().parse::<u64>().ok())
        .map_or(0, |index| index + 1))
}

/// Keeps only the newest `limit` history lines.
pub(crate) fn trim(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
    limit: usize,
) -> io::Result<()> {
    let total = count(database, table)?;
    if total <= limit as u64 {
        return Ok(());
    }
    let write = database.begin_write().map_err(failure)?;
    {
        let mut open = write.open_table(table).map_err(failure)?;
        let stale: Vec<String> = open
            .iter()
            .map_err(failure)?
            .take(usize::try_from(total - limit as u64).unwrap_or(usize::MAX))
            .map(|row| row.map(|(key, _)| key.value().to_owned()).map_err(failure))
            .collect::<io::Result<_>>()?;
        for key in stale {
            open.remove(key.as_str()).map_err(failure)?;
        }
    }
    write.commit().map_err(failure)
}

/// Removes usage rows stamped before `before` unix seconds.
///
/// Rows carry their timestamp in the first field of the value, so the scan is
/// a full pass; usage writes are rare and the table is bounded by retention.
pub(crate) fn prune_before(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
    before: u64,
) -> io::Result<usize> {
    let read = database.begin_read().map_err(failure)?;
    let open = match read.open_table(table) {
        Ok(open) => open,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(0),
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    let stale: Vec<String> = open
        .iter()
        .map_err(failure)?
        .filter_map(|row| {
            row.ok().and_then(|(key, value)| {
                let value = value.value();
                let at = value.split('\t').next()?.parse::<u64>().ok()?;
                (at < before).then(|| key.value().to_owned())
            })
        })
        .collect();
    drop(open);
    drop(read);
    let count = stale.len();
    if count == 0 {
        return Ok(0);
    }
    let write = database.begin_write().map_err(failure)?;
    {
        let mut open = write.open_table(table).map_err(failure)?;
        for key in stale {
            open.remove(key.as_str()).map_err(failure)?;
        }
    }
    write.commit().map_err(failure)?;
    Ok(count)
}

/// Empties a table.
pub(crate) fn clear(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
) -> io::Result<()> {
    let write = database.begin_write().map_err(failure)?;
    {
        let mut open = write.open_table(table).map_err(failure)?;
        open.retain(|_, _| false).map_err(failure)?;
    }
    write.commit().map_err(failure)
}

/// Newest `limit` values of a table, newest first.
pub(crate) fn recent(
    database: &Database,
    table: TableDefinition<'static, &'static str, &'static str>,
    limit: usize,
) -> io::Result<Vec<String>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let read = database.begin_read().map_err(failure)?;
    let open = match read.open_table(table) {
        Ok(open) => open,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    let mut values: Vec<String> = open
        .iter()
        .map_err(failure)?
        .rev()
        .take(limit)
        .map(|row| {
            row.map(|(_, value)| value.value().to_owned())
                .map_err(failure)
        })
        .collect::<io::Result<_>>()?;
    values.reverse();
    Ok(values)
}

/// Removes a stale lock-free journal left behind by a crash.
///
/// `redb` recovers on open by replaying what it wrote, so nothing is repaired
/// here; this only removes a temporary copy a killed import could leave in the
/// data directory.
pub(crate) fn remove_temporary(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if Path::new(&name)
            .extension()
            .is_some_and(|extension| extension == "tmp")
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Path of the database inside a data directory.
pub(crate) fn database_path(root: &Path) -> PathBuf {
    root.join("weft.redb")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("weft-db-{}-{name}.redb", std::process::id()));
        let _ = fs::remove_file(&path);
        path
    }

    #[test]
    fn a_fresh_database_is_stamped_with_the_current_schema() {
        let path = path("fresh");
        let database = open(&path).unwrap();
        assert_eq!(read_meta(&database).unwrap(), Some(SCHEMA));
        drop(database);

        let database = open(&path).unwrap();
        assert_eq!(read_meta(&database).unwrap(), Some(SCHEMA));
        drop(database);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_newer_database_is_refused() {
        let path = path("newer");
        let database = open(&path).unwrap();
        drop(database);

        let error = open_versioned(&path, 0).unwrap_err();
        assert!(error.to_string().contains("newer weft"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn workspace_migration_preserves_existing_records() {
        let path = path("workspaces-migration");
        let database = open_versioned(&path, 1).expect("old schema");
        save(&database, LAYOUT, "window", "old-layout").expect("save layout");
        append_history(&database, &["cargo test".to_owned()]).expect("history");
        save(&database, WORKFLOWS, "build", "old-workflow").expect("workflow");
        drop(database);

        let database = open(&path).expect("upgrade");
        assert_eq!(read_meta(&database).expect("schema"), Some(SCHEMA));
        assert_eq!(
            get(&database, LAYOUT, "window").expect("layout").as_deref(),
            Some("old-layout")
        );
        assert_eq!(
            recent(&database, HISTORY, 10).expect("history"),
            ["cargo test"]
        );
        assert_eq!(
            get(&database, WORKFLOWS, "build")
                .expect("workflow")
                .as_deref(),
            Some("old-workflow")
        );
        assert_eq!(
            all(&database, WORKSPACES).expect("workspaces"),
            Vec::<(String, String)>::new()
        );
        save(&database, WORKSPACES, "Backend", "new-layout").expect("workspace");
        drop(database);

        let database = open(&path).expect("reopen");
        assert_eq!(
            get(&database, WORKSPACES, "Backend")
                .expect("workspace")
                .as_deref(),
            Some("new-layout")
        );
        drop(database);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn importing_is_idempotent_for_the_reader() {
        let path = path("import");
        let database = open(&path).unwrap();
        assert!(!imported(&database).unwrap());
        import(&database, &["uno".to_owned()], &[]).unwrap();
        assert!(imported(&database).unwrap());
        assert_eq!(recent(&database, HISTORY, 10).unwrap().len(), 1);
        drop(database);
        let _ = fs::remove_file(path);
    }
}
