use crate::{codec::*, Result, StoreError};
use pap_domain::{
    Action, Agent, AgentId, Arguments, CapabilityId, EvidenceId, EvidenceKind, EvidenceSubject,
    GrantId, ResourceId, Run, RunId, SecurityDomain, Session, SessionId, StateTransition, Task,
    TaskId, TaskState,
};
use pap_runtime::{durable::TaskRecord, MockExecution, MockRequest, RunOutcome};
use rusqlite::{params, Connection, OptionalExtension, Row};

pub(crate) struct Loaded {
    pub record: TaskRecord,
    pub generation: u64,
    pub enabled: bool,
    pub max_duration_ms: Option<u64>,
    pub max_output_bytes: Option<usize>,
}

struct RawTask {
    agent_id: String,
    domain: i64,
    state: i64,
    revision: i64,
    generation: i64,
    grant_id: String,
    cost: i64,
    capability: String,
    input: String,
    output: String,
    work_ms: i64,
    max_duration_ms: Option<i64>,
    max_output_bytes: Option<i64>,
    outcome: Option<i64>,
    execution_output: Option<String>,
    elapsed: Option<i64>,
}

impl RawTask {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            agent_id: row.get(0)?,
            domain: row.get(1)?,
            state: row.get(2)?,
            revision: row.get(3)?,
            generation: row.get(4)?,
            grant_id: row.get(5)?,
            cost: row.get(6)?,
            capability: row.get(7)?,
            input: row.get(8)?,
            output: row.get(9)?,
            work_ms: row.get(10)?,
            max_duration_ms: row.get(11)?,
            max_output_bytes: row.get(12)?,
            outcome: row.get(13)?,
            execution_output: row.get(14)?,
            elapsed: row.get(15)?,
        })
    }
}

struct RawRun {
    id: String,
    task_id: String,
    session_id: String,
    agent_id: String,
    domain: i64,
    state: i64,
    revision: i64,
}

struct RawAction {
    id: String,
    run_id: String,
    task_id: String,
    session_id: String,
    agent_id: String,
    domain: i64,
    capability: String,
    version: i64,
    resource: String,
    arguments: Vec<u8>,
    state: i64,
    revision: i64,
}

pub(crate) fn read_agent(db: &Connection, id: &AgentId) -> Result<(Agent, bool)> {
    let (name, stored_domain, enabled): (String, i64, i64) = db
        .query_row(
            "SELECT name,domain,enabled FROM agents WHERE id=?1",
            [id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(sql_error)?;
    let agent = Agent::new(id.clone(), name, domain(stored_domain)?)
        .map_err(|_| StoreError::CorruptData)?;
    Ok((agent, bool_value(enabled)?))
}

fn history(
    db: &Connection,
    task_id: &TaskId,
    owner: &EvidenceSubject,
) -> Result<Vec<StateTransition>> {
    let (kind, id) = subject_parts(owner);
    let mut stmt = db.prepare(&format!(
        "SELECT {EVENT_COLUMNS} FROM events e WHERE e.task_id=?1 AND e.subject_kind=?2 AND e.subject_id=?3 ORDER BY e.revision LIMIT 65"
    )).map_err(sql_error)?;
    let rows = stmt
        .query_map(params![task_id.as_str(), kind, id], RawEvent::read)
        .map_err(sql_error)?;
    let mut events = Vec::new();
    for row in rows {
        let event = row.map_err(sql_error)?.decode()?;
        if &event.subject != owner || &event.task_id != task_id || events.len() >= 64 {
            return Err(StoreError::CorruptData);
        }
        events.push(event.transition);
    }
    Ok(events)
}

/// Rebuild every lifecycle through the domain replay API. SQL snapshots and
/// independently stored relationships must agree with that authoritative replay.
pub(crate) fn load(db: &Connection, id: &TaskId) -> Result<Loaded> {
    let raw = db.query_row(
        "SELECT agent_id,domain,state,revision,generation,grant_id,estimated_cost,request_capability,request_input,request_output,work_ms,max_duration_ms,max_output_bytes,execution_outcome,execution_output,execution_elapsed_ms FROM tasks WHERE id=?1",
        [id.as_str()], RawTask::read,
    ).map_err(sql_error)?;
    let agent_id = AgentId::new(raw.agent_id.clone()).map_err(|_| StoreError::CorruptData)?;
    let (agent, enabled) = read_agent(db, &agent_id).map_err(missing_is_corrupt)?;
    if domain(raw.domain)? != agent.domain() || agent.domain() != SecurityDomain::Sandbox {
        return Err(StoreError::CorruptData);
    }
    let task = Task::restore(
        id.clone(),
        &agent,
        history(db, id, &EvidenceSubject::Task(id.clone()))?,
    )
    .map_err(|_| StoreError::CorruptData)?;
    check_snapshot(task.state(), task.revision(), raw.state, raw.revision)?;

    let raw_run = db.query_row(
        "SELECT id,task_id,session_id,agent_id,domain,state,revision FROM runs WHERE task_id=?1",
        [id.as_str()], |row| Ok(RawRun {
            id: row.get(0)?, task_id: row.get(1)?, session_id: row.get(2)?,
            agent_id: row.get(3)?, domain: row.get(4)?, state: row.get(5)?, revision: row.get(6)?,
        }),
    ).map_err(sql_error).map_err(missing_is_corrupt)?;
    let (session_agent, session_domain, session_open): (String, i64, i64) = db
        .query_row(
            "SELECT agent_id,domain,is_open FROM sessions WHERE id=?1",
            [&raw_run.session_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(sql_error)
        .map_err(missing_is_corrupt)?;
    if raw_run.task_id != id.as_str()
        || raw_run.agent_id != raw.agent_id
        || raw_run.domain != raw.domain
        || session_agent != raw.agent_id
        || session_domain != raw.domain
    {
        return Err(StoreError::CorruptData);
    }
    let mut session = Session::new(
        SessionId::new(raw_run.session_id.clone()).map_err(|_| StoreError::CorruptData)?,
        &agent,
    );
    if !bool_value(session_open)? {
        session.close();
    }
    let run_id = RunId::new(raw_run.id.clone()).map_err(|_| StoreError::CorruptData)?;
    let run = Run::restore(
        run_id.clone(),
        &task,
        &session,
        history(db, id, &EvidenceSubject::Run(run_id))?,
    )
    .map_err(|_| StoreError::CorruptData)?;
    check_snapshot(run.state(), run.revision(), raw_run.state, raw_run.revision)?;

    let raw_action = db.query_row(
        "SELECT id,run_id,task_id,session_id,agent_id,domain,capability,capability_version,resource,arguments,state,revision FROM actions WHERE task_id=?1",
        [id.as_str()], |row| Ok(RawAction {
            id: row.get(0)?, run_id: row.get(1)?, task_id: row.get(2)?, session_id: row.get(3)?,
            agent_id: row.get(4)?, domain: row.get(5)?, capability: row.get(6)?, version: row.get(7)?,
            resource: row.get(8)?, arguments: row.get(9)?, state: row.get(10)?, revision: row.get(11)?,
        }),
    ).map_err(sql_error).map_err(missing_is_corrupt)?;
    if raw_action.run_id != raw_run.id
        || raw_action.task_id != id.as_str()
        || raw_action.session_id != raw_run.session_id
        || raw_action.agent_id != raw.agent_id
        || raw_action.domain != raw.domain
        || raw_action.capability != raw.capability
        || !raw_action.resource.starts_with("synthetic:")
    {
        return Err(StoreError::CorruptData);
    }
    let request = MockRequest {
        capability: CapabilityId::new(raw.capability).map_err(|_| StoreError::CorruptData)?,
        input: raw.input,
        output: raw.output,
        work_ms: unsigned(raw.work_ms)?,
    };
    let arguments = Arguments::new(raw_action.arguments).map_err(|_| StoreError::CorruptData)?;
    if arguments
        != request
            .canonical_arguments()
            .map_err(|_| StoreError::CorruptData)?
    {
        return Err(StoreError::CorruptData);
    }
    let action_id =
        pap_domain::ActionId::new(raw_action.id).map_err(|_| StoreError::CorruptData)?;
    let action = Action::restore(
        action_id.clone(),
        &run,
        request.capability.clone(),
        u32::try_from(raw_action.version).map_err(|_| StoreError::CorruptData)?,
        ResourceId::new(raw_action.resource).map_err(|_| StoreError::CorruptData)?,
        arguments,
        history(db, id, &EvidenceSubject::Action(action_id))?,
    )
    .map_err(|_| StoreError::CorruptData)?;
    check_snapshot(
        action.state(),
        action.revision(),
        raw_action.state,
        raw_action.revision,
    )?;
    if task.state() != run.state()
        || (task.state() == TaskState::Queued && action.state() != TaskState::Created)
        || (task.state() != TaskState::Queued && action.state() != task.state())
    {
        return Err(StoreError::CorruptData);
    }
    let loaded = Loaded {
        record: TaskRecord {
            agent,
            session,
            task,
            run,
            action,
            grant_id: GrantId::new(raw.grant_id).map_err(|_| StoreError::CorruptData)?,
            request,
            estimated_cost_microunits: unsigned(raw.cost)?,
            execution: execution(raw.outcome, raw.execution_output, raw.elapsed)?,
        },
        generation: unsigned(raw.generation)?,
        enabled,
        max_duration_ms: raw.max_duration_ms.map(unsigned).transpose()?,
        max_output_bytes: raw.max_output_bytes.map(size).transpose()?,
    };
    validate_materialization(db, &loaded)?;
    Ok(loaded)
}

fn missing_is_corrupt(error: StoreError) -> StoreError {
    if error == StoreError::NotFound {
        StoreError::CorruptData
    } else {
        error
    }
}

fn check_snapshot(
    actual_state: TaskState,
    actual_revision: u64,
    stored_state: i64,
    stored_revision: i64,
) -> Result<()> {
    if actual_state != state(stored_state)? || actual_revision != unsigned(stored_revision)? {
        return Err(StoreError::CorruptData);
    }
    Ok(())
}

fn validate_materialization(db: &Connection, loaded: &Loaded) -> Result<()> {
    let record = &loaded.record;
    let id = record.task.id().as_str();
    let queued: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM queue WHERE task_id=?1)",
            [id],
            |r| r.get(0),
        )
        .map_err(sql_error)?;
    let reservation: Option<i64> = db
        .query_row(
            "SELECT cost FROM reservations WHERE task_id=?1",
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(sql_error)?;
    let claim: Option<(String, i64)> = db
        .query_row(
            "SELECT agent_id,generation FROM claims WHERE task_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(sql_error)?;
    let spent: Option<(String, i64)> = db
        .query_row(
            "SELECT action_id,generation FROM spent_actions WHERE task_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(sql_error)?;
    let state = record.task.state();
    let active = matches!(
        state,
        TaskState::Running | TaskState::Cancelling | TaskState::OutcomeUnknown
    );
    if queued != (state == TaskState::Queued)
        || claim.is_some() != active
        || reservation.is_some() != (queued || active)
        || reservation
            .map(unsigned)
            .transpose()?
            .is_some_and(|cost| cost != record.estimated_cost_microunits)
        || (loaded.max_duration_ms.is_some() != loaded.max_output_bytes.is_some())
    {
        return Err(StoreError::CorruptData);
    }
    if let Some((owner, generation)) = claim {
        if owner != record.agent.id().as_str() || unsigned(generation)? != loaded.generation {
            return Err(StoreError::CorruptData);
        }
    }
    if loaded.generation == 0 {
        if spent.is_some()
            || loaded.max_duration_ms.is_some()
            || record.execution.is_some()
            || !matches!(state, TaskState::Queued | TaskState::Cancelled)
        {
            return Err(StoreError::CorruptData);
        }
    } else {
        let Some((action, original_generation)) = spent else {
            return Err(StoreError::CorruptData);
        };
        if action != record.action.id().as_str()
            || original_generation != 1
            || loaded.max_duration_ms.is_none()
            || queued
            || (state == TaskState::OutcomeUnknown && loaded.generation != 2)
            || (matches!(state, TaskState::Running | TaskState::Cancelling)
                && loaded.generation != 1)
        {
            return Err(StoreError::CorruptData);
        }
        if let Some(execution) = &record.execution {
            if !state.is_terminal() || loaded.generation != 1 {
                return Err(StoreError::CorruptData);
            }
            validate_execution(
                record,
                execution,
                loaded.max_duration_ms.ok_or(StoreError::CorruptData)?,
                loaded.max_output_bytes.ok_or(StoreError::CorruptData)?,
            )
            .map_err(|_| StoreError::CorruptData)?;
            let expected = match execution.outcome {
                RunOutcome::Succeeded { .. } => TaskState::Succeeded,
                RunOutcome::Cancelled => TaskState::Cancelled,
                RunOutcome::TimedOut => TaskState::TimedOut,
                _ => TaskState::Failed,
            };
            if state != expected {
                return Err(StoreError::CorruptData);
            }
        } else if state.is_terminal() && loaded.generation != 2 {
            return Err(StoreError::CorruptData);
        }
    }
    let reconciled = loaded.generation == 2 && state.is_terminal();
    let mut stmt = db.prepare("SELECT subject_kind,subject_id,reference,evidence_kind FROM reclamations WHERE task_id=?1 ORDER BY subject_kind").map_err(sql_error)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(sql_error)?;
    let mut count = 0;
    for row in rows {
        let (kind, subject_id, reference, evidence_kind) = row.map_err(sql_error)?;
        if !reconciled
            || count >= 3
            || evidence_kind != 0
            || kind != count as i64
            || subject(kind, subject_id)? != record.subjects()[count]
            || EvidenceId::new(reference).is_err()
        {
            return Err(StoreError::CorruptData);
        }
        count += 1;
    }
    if count != if reconciled { 3 } else { 0 } {
        return Err(StoreError::CorruptData);
    }
    if reconciled {
        let expected = if state == TaskState::Succeeded {
            EvidenceKind::VerifiedSuccess
        } else if state == TaskState::Failed {
            EvidenceKind::VerifiedFailure
        } else {
            return Err(StoreError::CorruptData);
        };
        for history in [
            record.task.history(),
            record.run.history(),
            record.action.history(),
        ] {
            if history
                .last()
                .and_then(|e| e.evidence.as_ref())
                .map(|e| e.kind())
                != Some(expected)
            {
                return Err(StoreError::CorruptData);
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_execution(
    record: &TaskRecord,
    execution: &MockExecution,
    duration: u64,
    output_limit: usize,
) -> Result<()> {
    i64_value(execution.elapsed_ms)?;
    if execution.elapsed_ms > duration {
        return Err(StoreError::InvalidInput);
    }
    let valid = match &execution.outcome {
        RunOutcome::Succeeded { output } => {
            output == &record.request.output
                && output.len() <= output_limit
                && execution.elapsed_ms == record.request.work_ms
                && execution.elapsed_ms < duration
        }
        RunOutcome::Failed => {
            record.request.output.len() <= output_limit
                && execution.elapsed_ms == record.request.work_ms
                && execution.elapsed_ms < duration
        }
        RunOutcome::TimedOut => {
            record.request.output.len() <= output_limit
                && execution.elapsed_ms == duration
                && record.request.work_ms >= duration
        }
        RunOutcome::Cancelled => execution.elapsed_ms <= record.request.work_ms,
        RunOutcome::OutputLimitExceeded => {
            record.request.output.len() > output_limit && execution.elapsed_ms == 0
        }
        RunOutcome::RejectedUnauthorized => execution.elapsed_ms == 0,
    };
    if !valid {
        return Err(StoreError::InvalidInput);
    }
    Ok(())
}

pub(crate) fn insert_record(db: &Connection, record: &TaskRecord) -> Result<()> {
    let invocation = record.action.invocation();
    db.execute(
        "INSERT INTO tasks(id,agent_id,domain,state,revision,grant_id,estimated_cost,request_capability,request_input,request_output,work_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![record.task.id().as_str(), record.agent.id().as_str(), domain_code(record.agent.domain()), state_code(record.task.state()), i64_value(record.task.revision())?, record.grant_id.as_str(), i64_value(record.estimated_cost_microunits)?, record.request.capability.as_str(), record.request.input, record.request.output, i64_value(record.request.work_ms)?],
    ).map_err(sql_error)?;
    db.execute(
        "INSERT INTO runs(id,task_id,session_id,agent_id,domain,state,revision) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![record.run.id().as_str(), record.task.id().as_str(), record.session.id().as_str(), record.agent.id().as_str(), domain_code(record.agent.domain()), state_code(record.run.state()), i64_value(record.run.revision())?],
    ).map_err(sql_error)?;
    db.execute(
        "INSERT INTO actions(id,run_id,task_id,session_id,agent_id,domain,capability,capability_version,resource,arguments,state,revision) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![record.action.id().as_str(), record.run.id().as_str(), record.task.id().as_str(), record.session.id().as_str(), record.agent.id().as_str(), domain_code(record.agent.domain()), invocation.capability().as_str(), i64::from(invocation.capability_version()), invocation.resource().as_str(), invocation.arguments().as_bytes(), state_code(record.action.state()), i64_value(record.action.revision())?],
    ).map_err(sql_error)?;
    for (subject, events) in [
        (
            EvidenceSubject::Task(record.task.id().clone()),
            record.task.history(),
        ),
        (
            EvidenceSubject::Run(record.run.id().clone()),
            record.run.history(),
        ),
        (
            EvidenceSubject::Action(record.action.id().clone()),
            record.action.history(),
        ),
    ] {
        append_events(db, record.task.id(), &subject, events)?;
    }
    Ok(())
}

pub(crate) fn save_changes(
    db: &Connection,
    previous: &TaskRecord,
    next: &TaskRecord,
) -> Result<()> {
    let (outcome, output, elapsed) = execution_fields(next.execution.as_ref())?;
    let changed = db.execute(
        "UPDATE tasks SET state=?1,revision=?2,execution_outcome=?3,execution_output=?4,execution_elapsed_ms=?5 WHERE id=?6 AND revision=?7",
        params![state_code(next.task.state()), i64_value(next.task.revision())?, outcome, output, elapsed, next.task.id().as_str(), i64_value(previous.task.revision())?],
    ).map_err(sql_error)?;
    if changed != 1 {
        return Err(StoreError::Conflict);
    }
    for (table, id, current, revision, prior) in [
        (
            "runs",
            next.run.id().as_str(),
            next.run.state(),
            next.run.revision(),
            previous.run.revision(),
        ),
        (
            "actions",
            next.action.id().as_str(),
            next.action.state(),
            next.action.revision(),
            previous.action.revision(),
        ),
    ] {
        let changed = db
            .execute(
                &format!("UPDATE {table} SET state=?1,revision=?2 WHERE id=?3 AND revision=?4"),
                params![
                    state_code(current),
                    i64_value(revision)?,
                    id,
                    i64_value(prior)?
                ],
            )
            .map_err(sql_error)?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
    }
    for (subject, before, after) in [
        (
            EvidenceSubject::Task(next.task.id().clone()),
            previous.task.history(),
            next.task.history(),
        ),
        (
            EvidenceSubject::Run(next.run.id().clone()),
            previous.run.history(),
            next.run.history(),
        ),
        (
            EvidenceSubject::Action(next.action.id().clone()),
            previous.action.history(),
            next.action.history(),
        ),
    ] {
        if !after.starts_with(before) || after.len() > 64 {
            return Err(StoreError::CorruptData);
        }
        append_events(db, next.task.id(), &subject, &after[before.len()..])?;
    }
    Ok(())
}

fn append_events(
    db: &Connection,
    task_id: &TaskId,
    subject: &EvidenceSubject,
    events: &[StateTransition],
) -> Result<()> {
    let (subject_kind, subject_id) = subject_parts(subject);
    for event in events {
        let evidence = event.evidence.as_ref();
        let evidence_subject = evidence.map(|e| subject_parts(e.subject()));
        db.execute(
            "INSERT INTO events(task_id,subject_kind,subject_id,revision,from_state,to_state,evidence_reference,evidence_kind,evidence_subject_kind,evidence_subject_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![task_id.as_str(), subject_kind, subject_id, i64_value(event.revision)?, state_code(event.from), state_code(event.to), evidence.map(|e| e.reference().as_str()), evidence.map(|e| evidence_code(e.kind())), evidence_subject.map(|e| e.0), evidence_subject.map(|e| e.1)],
        ).map_err(sql_error)?;
        let event_id = db.last_insert_rowid();
        if event_id <= 0 {
            return Err(StoreError::CorruptData);
        }
        db.execute("INSERT INTO outbox(event_id) VALUES(?1)", [event_id])
            .map_err(sql_error)?;
    }
    Ok(())
}
