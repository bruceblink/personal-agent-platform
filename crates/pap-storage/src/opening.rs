//! Opening contracts for the authoritative store and bounded read-only snapshots.

use super::{
    i64_value, load, page_limit, read_events, read_limits, sql_error, Result, SqliteStore,
    StoreError, StoreLimits,
};
use pap_domain::TaskId;
use pap_runtime::durable::{StoredEvent, TaskRecord};
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior, MAIN_DB};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenMode {
    Initialize,
    Existing,
    OpenOrCreate,
}

impl SqliteStore {
    /// Compatibility entry point: initialize a blank store or open an existing
    /// store with exactly the supplied limits.
    pub fn open(path: impl AsRef<Path>, limits: StoreLimits) -> Result<Self> {
        open_mutable(path.as_ref(), OpenMode::OpenOrCreate, Some(limits))
    }

    /// Explicitly initialize a new or blank database. An initialized store is
    /// a conflict, not a request to replace or reset it.
    pub fn initialize(path: impl AsRef<Path>, limits: StoreLimits) -> Result<Self> {
        open_mutable(path.as_ref(), OpenMode::Initialize, Some(limits))
    }

    /// Open an existing authoritative database using its persisted limits.
    /// Never creates a database or initializes an unversioned database.
    pub fn open_existing(path: impl AsRef<Path>) -> Result<Self> {
        open_mutable(path.as_ref(), OpenMode::Existing, None)
    }

    /// Compatibility entry point: initialize a blank store with defaults or
    /// open an existing store using its persisted limits. Control-plane tools
    /// which must not create a database should use open_existing instead.
    pub fn open_persisted(path: impl AsRef<Path>) -> Result<Self> {
        open_mutable(path.as_ref(), OpenMode::OpenOrCreate, None)
    }

    pub fn limits(&self) -> StoreLimits {
        self.limits
    }

    /// Strict file-side-effect-free inspection of a stable standalone snapshot.
    /// See ReadOnlySqliteStore::open_snapshot for the consistency precondition.
    pub fn open_read_only(path: impl AsRef<Path>, max_bytes: usize) -> Result<ReadOnlySqliteStore> {
        ReadOnlySqliteStore::open_snapshot(path, max_bytes)
    }
}

fn open_mutable(path: &Path, mode: OpenMode, expected: Option<StoreLimits>) -> Result<SqliteStore> {
    let expected = expected.map(StoreLimits::validate).transpose()?;
    if path.as_os_str().is_empty() || (mode == OpenMode::Existing && path == Path::new(":memory:"))
    {
        return Err(StoreError::InvalidInput);
    }

    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if mode != OpenMode::Existing {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    // Deliberately do not enable URI options, including immutable or nolock.
    let mut connection = Connection::open_with_flags(path, flags).map_err(sql_error)?;
    configure(&connection)?;
    connection
        .pragma_update(None, "synchronous", "FULL")
        .map_err(sql_error)?;
    let synchronous: i64 = connection
        .pragma_query_value(None, "synchronous", |r| r.get(0))
        .map_err(sql_error)?;
    if synchronous != 2 {
        return Err(StoreError::Storage(
            "SQLite durability configuration unavailable".into(),
        ));
    }

    // Classify and validate before requesting any persistent journal-mode
    // change. One connection and an IMMEDIATE transaction own the decision.
    let (limits, journal) = {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let limits = match version(&tx)? {
            0 if mode != OpenMode::Existing => {
                if !schema_objects(&tx)?.is_empty() {
                    return Err(StoreError::UnsupportedSchema);
                }
                let limits = expected.unwrap_or_default();
                tx.execute_batch(include_str!("schema.sql"))
                    .map_err(sql_error)?;
                tx.execute(
                    "INSERT INTO store_limits VALUES(1,?1,?2,?3,?4,?5)",
                    params![
                        i64::from(limits.max_agents),
                        i64::from(limits.max_tasks),
                        i64::from(limits.max_queued),
                        i64::from(limits.max_active),
                        i64_value(limits.max_reserved_cost_microunits)?
                    ],
                )
                .map_err(sql_error)?;
                validate_existing(&tx, Some(limits))?
            }
            1 => {
                let limits = validate_existing(&tx, expected)?;
                if mode == OpenMode::Initialize {
                    return Err(StoreError::Conflict);
                }
                limits
            }
            _ => return Err(StoreError::UnsupportedSchema),
        };
        let journal: String = tx
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .map_err(sql_error)?;
        tx.commit().map_err(sql_error)?;
        (limits, journal)
    };

    if journal != "wal" && !(path == Path::new(":memory:") && journal == "memory") {
        // WAL cannot be enabled inside a transaction. The database has already
        // passed admission; if the mode transition is busy or fails, an
        // initialized schema may remain. Reopen it explicitly; never delete it.
        let journal: String = connection
            .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
            .map_err(sql_error)?;
        if journal != "wal" {
            return Err(StoreError::Storage("SQLite WAL mode unavailable".into()));
        }
        // Revalidate on the same connection after the separate WAL transition.
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        validate_existing(&tx, Some(limits))?;
        tx.commit().map_err(sql_error)?;
    }
    Ok(SqliteStore { connection, limits })
}

fn configure(connection: &Connection) -> Result<()> {
    connection
        .busy_timeout(Duration::from_millis(250))
        .map_err(sql_error)?;
    connection
        .pragma_update(None, "trusted_schema", false)
        .map_err(sql_error)?;
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(sql_error)?;
    let foreign_keys: i64 = connection
        .pragma_query_value(None, "foreign_keys", |r| r.get(0))
        .map_err(sql_error)?;
    if foreign_keys != 1 {
        return Err(StoreError::Storage(
            "SQLite foreign keys unavailable".into(),
        ));
    }
    Ok(())
}

fn version(connection: &Connection) -> Result<i64> {
    connection
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(sql_error)
}

type SchemaObject = (String, String, String, Option<String>);

fn schema_objects(connection: &Connection) -> Result<Vec<SchemaObject>> {
    let mut stmt = connection
        .prepare(
            "SELECT type,name,tbl_name,sql FROM sqlite_schema
             WHERE name NOT GLOB 'sqlite_*' ORDER BY type,name LIMIT 32",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(sql_error)
}

fn validate_existing(
    connection: &Connection,
    expected: Option<StoreLimits>,
) -> Result<StoreLimits> {
    if version(connection)? != 1 {
        return Err(StoreError::UnsupportedSchema);
    }
    // The exact migration is the v1 schema authority. Comparing objects also
    // rejects missing tables, unexpected triggers and changed constraints.
    let reference = Connection::open_in_memory().map_err(sql_error)?;
    reference
        .execute_batch(include_str!("schema.sql"))
        .map_err(sql_error)?;
    if schema_objects(connection)? != schema_objects(&reference)? {
        return Err(StoreError::UnsupportedSchema);
    }
    let metadata_rows: i64 = connection
        .query_row("SELECT COUNT(*) FROM store_limits", [], |r| r.get(0))
        .map_err(sql_error)?;
    if metadata_rows != 1 {
        return Err(StoreError::CorruptData);
    }
    let limits = read_limits(connection)?;
    if expected.is_some_and(|expected| expected != limits) {
        return Err(StoreError::ConfigurationMismatch);
    }
    let integrity: String = connection
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(sql_error)?;
    if integrity != "ok" {
        return Err(StoreError::CorruptData);
    }
    let mut check = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(sql_error)?;
    if check
        .query([])
        .map_err(sql_error)?
        .next()
        .map_err(sql_error)?
        .is_some()
    {
        return Err(StoreError::CorruptData);
    }
    Ok(limits)
}

/// A bounded, read-only in-memory database image. No SQLite connection is
/// opened on the source path, so queries cannot create or change its sidecars.
pub struct ReadOnlySqliteStore {
    connection: Connection,
    limits: StoreLimits,
}

impl ReadOnlySqliteStore {
    /// The trusted caller must supply a stable, standalone SQLite snapshot,
    /// for example a completed VACUUM INTO image. This is not an atomic copy
    /// operation on an active database. WAL-format images and sidecars are
    /// rejected; never use immutable/nolock to read a live WAL database.
    pub fn open_snapshot(path: impl AsRef<Path>, max_bytes: usize) -> Result<Self> {
        let path = path.as_ref();
        if max_bytes < 100 || path.as_os_str().is_empty() {
            return Err(StoreError::InvalidInput);
        }
        if !fs::symlink_metadata(path).map_err(io_error)?.is_file() {
            return Err(StoreError::InvalidInput);
        }
        reject_sidecars(path)?;
        let mut source = File::open(path).map_err(io_error)?;
        let before = source.metadata().map_err(io_error)?;
        if !before.is_file() {
            return Err(StoreError::InvalidInput);
        }
        let size = usize::try_from(before.len()).map_err(|_| StoreError::Capacity)?;
        if size > max_bytes || i64::try_from(size).is_err() {
            return Err(StoreError::Capacity);
        }
        if size < 100 {
            return Err(StoreError::CorruptData);
        }
        let mut header = [0_u8; 100];
        source.read_exact(&mut header).map_err(io_error)?;
        if &header[..16] != b"SQLite format 3\0" {
            return Err(StoreError::CorruptData);
        }
        if header[18] != 1 || header[19] != 1 {
            return Err(StoreError::UnsupportedSchema);
        }
        source.seek(SeekFrom::Start(0)).map_err(io_error)?;
        let mut connection = Connection::open_in_memory().map_err(sql_error)?;
        connection
            .deserialize_read_exact(MAIN_DB, &mut source, size, true)
            .map_err(sql_error)?;
        let mut trailing = [0_u8; 1];
        if source.read(&mut trailing).map_err(io_error)? != 0 {
            return Err(StoreError::Busy);
        }
        let after = source.metadata().map_err(io_error)?;
        if before.len() != after.len()
            || before.modified().map_err(io_error)? != after.modified().map_err(io_error)?
        {
            return Err(StoreError::Busy);
        }
        reject_sidecars(path)?;
        configure(&connection)?;
        connection
            .pragma_update(None, "query_only", true)
            .map_err(sql_error)?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(sql_error)?;
        let limits = validate_existing(&tx, None)?;
        tx.commit().map_err(sql_error)?;
        Ok(Self { connection, limits })
    }

    pub fn limits(&self) -> StoreLimits {
        self.limits
    }

    pub fn get(&mut self, id: &TaskId) -> Result<TaskRecord> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(sql_error)?;
        let record = load(&tx, id)?.record;
        tx.commit().map_err(sql_error)?;
        Ok(record)
    }

    pub fn events_after(&mut self, cursor: u64, limit: usize) -> Result<Vec<StoredEvent>> {
        read_events(
            &mut self.connection,
            Some(i64_value(cursor)?),
            page_limit(limit)?,
        )
    }

    pub fn pending_outbox(&mut self, limit: usize) -> Result<Vec<StoredEvent>> {
        read_events(&mut self.connection, None, page_limit(limit)?)
    }
}

fn reject_sidecars(path: &Path) -> Result<()> {
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(suffix);
        match fs::symlink_metadata(&sidecar) {
            Ok(_) => return Err(StoreError::UnsupportedSchema),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(error)),
        }
    }
    Ok(())
}

fn io_error(error: io::Error) -> StoreError {
    match error.kind() {
        io::ErrorKind::NotFound => StoreError::NotFound,
        io::ErrorKind::UnexpectedEof => StoreError::CorruptData,
        _ => StoreError::Storage(format!("snapshot I/O failed: {:?}", error.kind())),
    }
}
