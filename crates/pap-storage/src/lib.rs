//! SQLite authority for the synthetic single-action runtime.
//!
//! Every mutation uses an IMMEDIATE transaction. Entity snapshots, lifecycle
//! events, queue membership, reservations and Outbox entries commit together.
//! Authorization contexts are never serialized. The durable ActionId ledger
//! records execution intent before any Mock runs; interrupted intents require
//! explicit recovery and reconciliation instead of automatic retry.

mod codec;
mod data;

pub use pap_runtime::durable::{StoreError, StoreLimits};

use codec::*;
use data::{load, read_agent, save_changes, Loaded};
use pap_domain::{
    AdmissionSnapshot, Agent, AgentId, AuthorizationError, DomainError, EvidenceSubject, Policy,
    SessionId, TaskId, TaskState,
};
use pap_runtime::{
    durable::{
        ClaimTicket, ClaimedTask, Reconciliation, StoredEvent, TaskRecord, TaskStore,
        TaskSubmission,
    },
    MockExecution, RunOutcome,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::{collections::BTreeMap, path::Path, time::Duration};

pub type Result<T> = std::result::Result<T, StoreError>;

/// One connection per owner. Independent connections coordinate through SQLite;
/// no process-local mutex is used to enforce global or per-Agent admission.
pub struct SqliteStore {
    connection: Connection,
    limits: StoreLimits,
}

impl SqliteStore {
    /// Opens or migrates a store, without changing execution outcomes.
    /// The caller must stop the previous executor before `recover_interrupted`.
    pub fn open(path: impl AsRef<Path>, limits: StoreLimits) -> Result<Self> {
        let limits = limits.validate()?;
        let path = path.as_ref();
        let mut connection = Connection::open(path).map_err(sql_error)?;
        connection
            .busy_timeout(Duration::from_millis(250))
            .map_err(sql_error)?;
        let initial_version: i64 = connection
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(sql_error)?;
        if !matches!(initial_version, 0 | 1) {
            return Err(StoreError::UnsupportedSchema);
        }
        connection
            .pragma_update(None, "foreign_keys", true)
            .map_err(sql_error)?;
        let journal: String = connection
            .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
            .map_err(sql_error)?;
        if journal != "wal" && !(path == Path::new(":memory:") && journal == "memory") {
            return Err(StoreError::Storage("SQLite WAL mode unavailable".into()));
        }
        connection
            .pragma_update(None, "synchronous", "FULL")
            .map_err(sql_error)?;
        connection
            .pragma_update(None, "trusted_schema", false)
            .map_err(sql_error)?;
        let foreign_keys: i64 = connection
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .map_err(sql_error)?;
        let synchronous: i64 = connection
            .pragma_query_value(None, "synchronous", |r| r.get(0))
            .map_err(sql_error)?;
        if foreign_keys != 1 || synchronous != 2 {
            return Err(StoreError::Storage(
                "SQLite durability configuration unavailable".into(),
            ));
        }
        {
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(sql_error)?;
            let version: i64 = transaction
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(sql_error)?;
            match version {
                0 => {
                    let tables: i64 = transaction
                        .query_row(
                            "SELECT COUNT(*) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*'",
                            [],
                            |r| r.get(0),
                        )
                        .map_err(sql_error)?;
                    if tables != 0 {
                        return Err(StoreError::UnsupportedSchema);
                    }
                    transaction
                        .execute_batch(include_str!("schema.sql"))
                        .map_err(sql_error)?;
                    transaction
                        .execute(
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
                }
                1 => {}
                _ => return Err(StoreError::UnsupportedSchema),
            }
            let persisted = read_limits(&transaction)?;
            if persisted != limits {
                return Err(StoreError::ConfigurationMismatch);
            }
            let mut check = transaction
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
            drop(check);
            transaction.commit().map_err(sql_error)?;
        }
        Ok(Self { connection, limits })
    }

    /// Opens a store using the limits persisted in its own SQLite metadata.
    ///
    /// This is intended for recovery and inspection tools. A new database has no
    /// metadata yet and uses the default limits; an existing database must decode
    /// and validate its persisted limits before opening the authoritative store.
    pub fn open_persisted(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let connection = Connection::open(path).map_err(sql_error)?;
        let limits = match read_limits(&connection) {
            Ok(limits) => limits,
            Err(StoreError::Storage(message)) if message.contains("no such table") => {
                StoreLimits::default()
            }
            Err(error) => return Err(error),
        };
        drop(connection);
        Self::open(path, limits)
    }

    /// Agent identities and configuration are immutable. Re-registration is
    /// idempotent only when the complete Agent matches, and never re-enables it.
    pub fn register_agent(&mut self, agent: &Agent) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        match read_agent(&transaction, agent.id()) {
            Ok((stored, _)) if &stored == agent => return transaction.commit().map_err(sql_error),
            Ok(_) => return Err(StoreError::Conflict),
            Err(StoreError::NotFound) => {}
            Err(error) => return Err(error),
        }
        let count: i64 = transaction
            .query_row("SELECT COUNT(*) FROM agents", [], |r| r.get(0))
            .map_err(sql_error)?;
        if unsigned(count)? >= u64::from(self.limits.max_agents) {
            return Err(StoreError::Capacity);
        }
        transaction
            .execute(
                "INSERT INTO agents(id,name,domain,enabled) VALUES(?1,?2,?3,1)",
                params![
                    agent.id().as_str(),
                    agent.name(),
                    domain_code(agent.domain())
                ],
            )
            .map_err(sql_error)?;
        transaction.commit().map_err(sql_error)
    }

    pub fn set_agent_enabled(&mut self, id: &AgentId, enabled: bool) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        read_agent(&transaction, id)?;
        transaction
            .execute(
                "UPDATE agents SET enabled=?1 WHERE id=?2",
                params![enabled, id.as_str()],
            )
            .map_err(sql_error)?;
        transaction.commit().map_err(sql_error)
    }

    /// Closing a session prevents further claims and execution admission. It
    /// does not assert that an already running executor has stopped.
    pub fn close_session(&mut self, id: &SessionId) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let changed = transaction
            .execute("UPDATE sessions SET is_open=0 WHERE id=?1", [id.as_str()])
            .map_err(sql_error)?;
        if changed != 1 {
            return Err(StoreError::NotFound);
        }
        transaction.commit().map_err(sql_error)
    }

    pub fn submit(&mut self, input: TaskSubmission) -> Result<TaskRecord> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        match load(&transaction, &input.task_id) {
            Ok(stored) => {
                if !stored.record.matches_submission(&input) {
                    return Err(StoreError::Conflict);
                }
                transaction.commit().map_err(sql_error)?;
                return Ok(stored.record);
            }
            Err(StoreError::NotFound) => {}
            Err(error) => return Err(error),
        }
        let (agent, enabled) = read_agent(&transaction, &input.agent_id)?;
        if !enabled {
            return Err(AuthorizationError::AgentDisabled.into());
        }
        let counts = counts(&transaction)?;
        if counts.tasks >= u64::from(self.limits.max_tasks)
            || counts.queued >= u64::from(self.limits.max_queued)
            || counts
                .cost
                .checked_add(input.estimated_cost_microunits)
                .filter(|cost| *cost <= self.limits.max_reserved_cost_microunits)
                .is_none()
        {
            return Err(StoreError::Capacity);
        }
        let record = TaskRecord::queued(agent, input)?;
        let existing_session: Option<(String, i64, i64)> = transaction
            .query_row(
                "SELECT agent_id,domain,is_open FROM sessions WHERE id=?1",
                [record.session.id().as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(sql_error)?;
        if let Some((owner, session_domain, is_open)) = existing_session {
            if owner != record.agent.id().as_str()
                || domain(session_domain)? != record.agent.domain()
            {
                return Err(StoreError::Conflict);
            }
            if !bool_value(is_open)? {
                return Err(DomainError::SessionClosed.into());
            }
        } else {
            transaction
                .execute(
                    "INSERT INTO sessions(id,agent_id,domain,is_open) VALUES(?1,?2,?3,1)",
                    params![
                        record.session.id().as_str(),
                        record.agent.id().as_str(),
                        domain_code(record.agent.domain())
                    ],
                )
                .map_err(sql_error)?;
        }
        data::insert_record(&transaction, &record)?;
        transaction
            .execute(
                "INSERT INTO queue(task_id) VALUES(?1)",
                [record.task.id().as_str()],
            )
            .map_err(sql_error)?;
        transaction
            .execute(
                "INSERT INTO reservations(task_id,cost) VALUES(?1,?2)",
                params![
                    record.task.id().as_str(),
                    i64_value(record.estimated_cost_microunits)?
                ],
            )
            .map_err(sql_error)?;
        transaction.commit().map_err(sql_error)?;
        Ok(record)
    }

    pub fn get(&mut self, id: &TaskId) -> Result<TaskRecord> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(sql_error)?;
        let record = load(&transaction, id)?.record;
        transaction.commit().map_err(sql_error)?;
        Ok(record)
    }

    pub fn cancel(&mut self, id: &TaskId, expected_revision: u64) -> Result<TaskRecord> {
        i64_value(expected_revision)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let previous = load(&transaction, id)?.record;
        if previous.task.revision() != expected_revision {
            return Err(DomainError::StaleRevision.into());
        }
        let mut next = previous.clone();
        next.request_cancel()?;
        save_changes(&transaction, &previous, &next)?;
        if previous.task.state() == TaskState::Queued && next.task.state() == TaskState::Cancelled {
            transaction
                .execute("DELETE FROM queue WHERE task_id=?1", [id.as_str()])
                .map_err(sql_error)?;
            release_reservation(&transaction, id)?;
        }
        transaction.commit().map_err(sql_error)?;
        Ok(next)
    }

    /// The host must already have stopped the previous executor. This operation
    /// changes durable uncertainty and fences old tickets; it does not kill OS
    /// processes. Repeating it is idempotent and never requeues an Action.
    pub fn recover_interrupted(&mut self, limit: usize) -> Result<Vec<TaskId>> {
        let limit = page_limit(limit)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let ids = {
            let mut stmt = transaction
                .prepare("SELECT id FROM tasks WHERE state IN (3,6) ORDER BY rowid LIMIT ?1")
                .map_err(sql_error)?;
            let rows = stmt
                .query_map([limit], |r| r.get::<_, String>(0))
                .map_err(sql_error)?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(
                    TaskId::new(row.map_err(sql_error)?).map_err(|_| StoreError::CorruptData)?,
                );
            }
            ids
        };
        for id in &ids {
            let previous = load(&transaction, id)?;
            let generation = next_generation(previous.generation)?;
            let mut next = previous.record.clone();
            next.mark_unknown()?;
            save_changes(&transaction, &previous.record, &next)?;
            transaction
                .execute(
                    "UPDATE tasks SET generation=?1 WHERE id=?2",
                    params![generation, id.as_str()],
                )
                .map_err(sql_error)?;
            let changed = transaction
                .execute(
                    "UPDATE claims SET generation=?1 WHERE task_id=?2",
                    params![generation, id.as_str()],
                )
                .map_err(sql_error)?;
            if changed != 1 {
                return Err(StoreError::CorruptData);
            }
        }
        transaction.commit().map_err(sql_error)?;
        Ok(ids)
    }

    pub fn reconcile(
        &mut self,
        id: &TaskId,
        expected_revision: u64,
        evidence: &Reconciliation,
    ) -> Result<TaskRecord> {
        i64_value(expected_revision)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let previous = load(&transaction, id)?.record;
        if previous.task.revision() != expected_revision {
            return Err(DomainError::StaleRevision.into());
        }
        let mut next = previous.clone();
        next.reconcile(evidence)?;
        save_changes(&transaction, &previous, &next)?;
        for reclaimed in &evidence.reclaimed {
            let (kind, subject_id) = subject_parts(reclaimed.subject());
            transaction.execute("INSERT INTO reclamations(task_id,subject_kind,subject_id,reference,evidence_kind) VALUES(?1,?2,?3,?4,?5)", params![id.as_str(), kind, subject_id, reclaimed.reference().as_str(), evidence_code(reclaimed.kind())]).map_err(sql_error)?;
        }
        release_claim(&transaction, id)?;
        transaction.commit().map_err(sql_error)?;
        Ok(next)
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

    /// Idempotent ACK. A missing durable event is an error; an already ACKed
    /// event is accepted. The retained journal preserves replay and audit IDs.
    pub fn acknowledge(&mut self, event_id: u64) -> Result<()> {
        if event_id == 0 {
            return Err(StoreError::InvalidInput);
        }
        let event_id = i64_value(event_id)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let exists: bool = transaction
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM events WHERE id=?1)",
                [event_id],
                |r| r.get(0),
            )
            .map_err(sql_error)?;
        if !exists {
            return Err(StoreError::NotFound);
        }
        transaction
            .execute("DELETE FROM outbox WHERE event_id=?1", [event_id])
            .map_err(sql_error)?;
        transaction.commit().map_err(sql_error)
    }
}

impl TaskStore for SqliteStore {
    fn claim_next(&mut self, policy: &Policy, now_ms: u64) -> Result<Option<ClaimedTask>> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let counts = counts(&transaction)?;
        if counts.tasks > u64::from(self.limits.max_tasks)
            || counts.queued > u64::from(self.limits.max_queued)
            || counts.active > u64::from(self.limits.max_active)
            || counts.cost > self.limits.max_reserved_cost_microunits
        {
            return Err(StoreError::CorruptData);
        }
        if counts.active >= u64::from(self.limits.max_active) {
            transaction.commit().map_err(sql_error)?;
            return Ok(None);
        }
        // A denied head item must not starve unrelated authorized work. The
        // durable queue limit bounds the entire scan; a corrupt item is never
        // skipped. Queue rows and costs remain unchanged for denied candidates.
        let candidates = {
            let mut stmt = transaction.prepare(
                "SELECT t.id FROM queue q JOIN tasks t ON t.id=q.task_id WHERE NOT EXISTS (SELECT 1 FROM claims c WHERE c.agent_id=t.agent_id) ORDER BY q.sequence LIMIT ?1"
            ).map_err(sql_error)?;
            let rows = stmt
                .query_map([i64::from(self.limits.max_queued)], |r| {
                    r.get::<_, String>(0)
                })
                .map_err(sql_error)?;
            let mut candidates = Vec::new();
            for row in rows {
                candidates.push(
                    TaskId::new(row.map_err(sql_error)?).map_err(|_| StoreError::CorruptData)?,
                );
            }
            candidates
        };
        let mut first_denial = None;
        let mut selected = None;
        for id in candidates {
            let previous = load(&transaction, &id)?;
            if !previous.enabled {
                first_denial
                    .get_or_insert(StoreError::Authorization(AuthorizationError::AgentDisabled));
                continue;
            }
            if !previous.record.session.is_open() {
                first_denial.get_or_insert(StoreError::Domain(DomainError::SessionClosed));
                continue;
            }
            let load_snapshot = AdmissionSnapshot {
                active_runs: usize::try_from(counts.active).map_err(|_| StoreError::CorruptData)?,
                queued_runs: usize::try_from(
                    counts
                        .queued
                        .checked_sub(1)
                        .ok_or(StoreError::CorruptData)?,
                )
                .map_err(|_| StoreError::CorruptData)?,
                reserved_cost_microunits: counts
                    .cost
                    .checked_sub(previous.record.estimated_cost_microunits)
                    .ok_or(StoreError::CorruptData)?,
                requested_cost_microunits: previous.record.estimated_cost_microunits,
            };
            match policy.authorize(
                &previous.record.grant_id,
                previous.record.action.invocation(),
                now_ms,
                load_snapshot,
            ) {
                Ok(context) => {
                    selected = Some((id, previous, load_snapshot, context));
                    break;
                }
                Err(error) => {
                    first_denial.get_or_insert(StoreError::Authorization(error));
                }
            }
        }
        let Some((id, previous, load_snapshot, context)) = selected else {
            if let Some(error) = first_denial {
                return Err(error);
            }
            transaction.commit().map_err(sql_error)?;
            return Ok(None);
        };
        let budget = context.budget();
        let duration = i64_value(budget.max_duration_ms)?;
        let output =
            i64::try_from(budget.max_output_bytes).map_err(|_| StoreError::InvalidInput)?;
        let generation = next_generation(previous.generation)?;
        let mut next = previous.record.clone();
        next.start()?;
        transaction
            .execute(
                "INSERT INTO spent_actions(action_id,task_id,generation) VALUES(?1,?2,?3)",
                params![next.action.id().as_str(), id.as_str(), generation],
            )
            .map_err(sql_error)?;
        transaction
            .execute(
                "INSERT INTO claims(task_id,agent_id,generation) VALUES(?1,?2,?3)",
                params![id.as_str(), next.agent.id().as_str(), generation],
            )
            .map_err(sql_error)?;
        save_changes(&transaction, &previous.record, &next)?;
        transaction
            .execute(
                "UPDATE tasks SET generation=?1,max_duration_ms=?2,max_output_bytes=?3 WHERE id=?4",
                params![generation, duration, output, id.as_str()],
            )
            .map_err(sql_error)?;
        let removed = transaction
            .execute("DELETE FROM queue WHERE task_id=?1", [id.as_str()])
            .map_err(sql_error)?;
        if removed != 1 {
            return Err(StoreError::CorruptData);
        }
        transaction.commit().map_err(sql_error)?;
        Ok(Some(ClaimedTask {
            ticket: ClaimTicket {
                task_id: id,
                generation: unsigned(generation)?,
            },
            record: next,
            context,
            load: load_snapshot,
        }))
    }

    fn claim_state(&mut self, ticket: &ClaimTicket) -> Result<TaskState> {
        i64_value(ticket.generation)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(sql_error)?;
        let loaded = load(&transaction, &ticket.task_id)?;
        verify_ticket(&loaded, ticket)?;
        if !loaded.enabled {
            return Err(AuthorizationError::AgentDisabled.into());
        }
        if !loaded.record.session.is_open() {
            return Err(DomainError::SessionClosed.into());
        }
        let state = loaded.record.task.state();
        transaction.commit().map_err(sql_error)?;
        Ok(state)
    }

    fn complete_mock(
        &mut self,
        ticket: &ClaimTicket,
        execution: MockExecution,
    ) -> Result<TaskRecord> {
        i64_value(ticket.generation)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let previous = load(&transaction, &ticket.task_id)?;
        verify_ticket(&previous, ticket)?;
        let execution = if previous.record.task.state() == TaskState::Cancelling {
            MockExecution {
                outcome: RunOutcome::Cancelled,
                elapsed_ms: execution.elapsed_ms,
            }
        } else {
            execution
        };
        data::validate_execution(
            &previous.record,
            &execution,
            previous.max_duration_ms.ok_or(StoreError::CorruptData)?,
            previous.max_output_bytes.ok_or(StoreError::CorruptData)?,
        )?;
        let mut next = previous.record.clone();
        next.finish_mock(execution)?;
        save_changes(&transaction, &previous.record, &next)?;
        release_claim(&transaction, &ticket.task_id)?;
        transaction.commit().map_err(sql_error)?;
        Ok(next)
    }
}

fn verify_ticket(loaded: &Loaded, ticket: &ClaimTicket) -> Result<()> {
    if ticket.generation == 0
        || loaded.generation != ticket.generation
        || !matches!(
            loaded.record.task.state(),
            TaskState::Running | TaskState::Cancelling
        )
    {
        return Err(StoreError::Conflict);
    }
    Ok(())
}

fn next_generation(current: u64) -> Result<i64> {
    i64_value(current.checked_add(1).ok_or(StoreError::InvalidInput)?)
}

fn release_reservation(db: &Connection, id: &TaskId) -> Result<()> {
    if db
        .execute("DELETE FROM reservations WHERE task_id=?1", [id.as_str()])
        .map_err(sql_error)?
        != 1
    {
        return Err(StoreError::CorruptData);
    }
    Ok(())
}

fn release_claim(db: &Connection, id: &TaskId) -> Result<()> {
    if db
        .execute("DELETE FROM claims WHERE task_id=?1", [id.as_str()])
        .map_err(sql_error)?
        != 1
    {
        return Err(StoreError::CorruptData);
    }
    release_reservation(db, id)
}

fn read_limits(db: &Connection) -> Result<StoreLimits> {
    let values: (i64, i64, i64, i64, i64) = db.query_row("SELECT max_agents,max_tasks,max_queued,max_active,max_reserved_cost FROM store_limits WHERE singleton=1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(sql_error)?;
    StoreLimits {
        max_agents: u32::try_from(values.0).map_err(|_| StoreError::CorruptData)?,
        max_tasks: u32::try_from(values.1).map_err(|_| StoreError::CorruptData)?,
        max_queued: u32::try_from(values.2).map_err(|_| StoreError::CorruptData)?,
        max_active: u32::try_from(values.3).map_err(|_| StoreError::CorruptData)?,
        max_reserved_cost_microunits: unsigned(values.4)?,
    }
    .validate()
    .map_err(|_| StoreError::CorruptData)
}

struct Counts {
    tasks: u64,
    queued: u64,
    active: u64,
    cost: u64,
}

fn counts(db: &Connection) -> Result<Counts> {
    let values: (i64, i64, i64, i64) = db.query_row("SELECT (SELECT COUNT(*) FROM tasks),(SELECT COUNT(*) FROM queue),(SELECT COUNT(*) FROM claims),(SELECT COALESCE(SUM(cost),0) FROM reservations)", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(sql_error)?;
    Ok(Counts {
        tasks: unsigned(values.0)?,
        queued: unsigned(values.1)?,
        active: unsigned(values.2)?,
        cost: unsigned(values.3)?,
    })
}

fn page_limit(limit: usize) -> Result<i64> {
    if !(1..=200).contains(&limit) {
        return Err(StoreError::InvalidInput);
    }
    i64::try_from(limit).map_err(|_| StoreError::InvalidInput)
}

fn read_events(
    connection: &mut Connection,
    cursor: Option<i64>,
    limit: i64,
) -> Result<Vec<StoredEvent>> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Deferred)
        .map_err(sql_error)?;
    let events = {
        let query = if cursor.is_some() {
            format!("SELECT {EVENT_COLUMNS} FROM events e WHERE e.id>?1 ORDER BY e.id LIMIT ?2")
        } else {
            format!("SELECT {EVENT_COLUMNS} FROM outbox o JOIN events e ON e.id=o.event_id WHERE e.id>?1 ORDER BY e.id LIMIT ?2")
        };
        let mut stmt = transaction.prepare(&query).map_err(sql_error)?;
        let rows = stmt
            .query_map(params![cursor.unwrap_or(0), limit], RawEvent::read)
            .map_err(sql_error)?;
        let mut events = Vec::new();
        for row in rows {
            events.push(row.map_err(sql_error)?.decode()?);
        }
        events
    };
    let mut records = BTreeMap::new();
    for event in &events {
        if let std::collections::btree_map::Entry::Vacant(entry) =
            records.entry(event.task_id.clone())
        {
            entry.insert(load(&transaction, &event.task_id)?.record);
        }
        let record = records.get(&event.task_id).ok_or(StoreError::CorruptData)?;
        let history = match &event.subject {
            EvidenceSubject::Task(id) if id == record.task.id() => record.task.history(),
            EvidenceSubject::Run(id) if id == record.run.id() => record.run.history(),
            EvidenceSubject::Action(id) if id == record.action.id() => record.action.history(),
            _ => return Err(StoreError::CorruptData),
        };
        let index = usize::try_from(
            event
                .transition
                .revision
                .checked_sub(1)
                .ok_or(StoreError::CorruptData)?,
        )
        .map_err(|_| StoreError::CorruptData)?;
        if history.get(index) != Some(&event.transition) {
            return Err(StoreError::CorruptData);
        }
    }
    transaction.commit().map_err(sql_error)?;
    Ok(events)
}

#[cfg(test)]
mod tests;
