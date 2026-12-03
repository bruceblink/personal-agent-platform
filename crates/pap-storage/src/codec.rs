use crate::{Result, StoreError};
use pap_domain::{
    ActionId, Evidence, EvidenceId, EvidenceKind, EvidenceSubject, RunId, SecurityDomain,
    StateTransition, TaskId, TaskState,
};
use pap_runtime::{durable::StoredEvent, MockExecution, RunOutcome};
use rusqlite::Row;

pub(crate) fn sql_error(error: rusqlite::Error) -> StoreError {
    use rusqlite::ErrorCode;
    match error {
        rusqlite::Error::SqliteFailure(code, _) => match code.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => StoreError::Busy,
            ErrorCode::ConstraintViolation => StoreError::Conflict,
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => StoreError::CorruptData,
            _ => StoreError::Storage(format!("sqlite {:?} ({})", code.code, code.extended_code)),
        },
        rusqlite::Error::QueryReturnedNoRows => StoreError::NotFound,
        rusqlite::Error::InvalidColumnType(..)
        | rusqlite::Error::FromSqlConversionFailure(..)
        | rusqlite::Error::IntegralValueOutOfRange(..) => StoreError::CorruptData,
        _ => StoreError::Storage("sqlite operation failed".into()),
    }
}

pub(crate) fn i64_value(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| StoreError::InvalidInput)
}

pub(crate) fn unsigned(value: i64) -> Result<u64> {
    u64::try_from(value).map_err(|_| StoreError::CorruptData)
}

pub(crate) fn size(value: i64) -> Result<usize> {
    usize::try_from(value).map_err(|_| StoreError::CorruptData)
}

pub(crate) fn bool_value(value: i64) -> Result<bool> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(StoreError::CorruptData),
    }
}

pub(crate) fn domain_code(value: SecurityDomain) -> i64 {
    match value {
        SecurityDomain::Personal => 0,
        SecurityDomain::Development => 1,
        SecurityDomain::Office => 2,
        SecurityDomain::Sandbox => 3,
        SecurityDomain::System => 4,
    }
}

pub(crate) fn domain(value: i64) -> Result<SecurityDomain> {
    match value {
        0 => Ok(SecurityDomain::Personal),
        1 => Ok(SecurityDomain::Development),
        2 => Ok(SecurityDomain::Office),
        3 => Ok(SecurityDomain::Sandbox),
        4 => Ok(SecurityDomain::System),
        _ => Err(StoreError::CorruptData),
    }
}

pub(crate) fn state_code(value: TaskState) -> i64 {
    match value {
        TaskState::Created => 0,
        TaskState::Admitted => 1,
        TaskState::Queued => 2,
        TaskState::Running => 3,
        TaskState::WaitingApproval => 4,
        TaskState::Suspended => 5,
        TaskState::Cancelling => 6,
        TaskState::Succeeded => 7,
        TaskState::Failed => 8,
        TaskState::Rejected => 9,
        TaskState::Cancelled => 10,
        TaskState::TimedOut => 11,
        TaskState::OutcomeUnknown => 12,
    }
}

pub(crate) fn state(value: i64) -> Result<TaskState> {
    match value {
        0 => Ok(TaskState::Created),
        1 => Ok(TaskState::Admitted),
        2 => Ok(TaskState::Queued),
        3 => Ok(TaskState::Running),
        4 => Ok(TaskState::WaitingApproval),
        5 => Ok(TaskState::Suspended),
        6 => Ok(TaskState::Cancelling),
        7 => Ok(TaskState::Succeeded),
        8 => Ok(TaskState::Failed),
        9 => Ok(TaskState::Rejected),
        10 => Ok(TaskState::Cancelled),
        11 => Ok(TaskState::TimedOut),
        12 => Ok(TaskState::OutcomeUnknown),
        _ => Err(StoreError::CorruptData),
    }
}

pub(crate) fn subject_parts(subject: &EvidenceSubject) -> (i64, &str) {
    match subject {
        EvidenceSubject::Task(id) => (0, id.as_str()),
        EvidenceSubject::Run(id) => (1, id.as_str()),
        EvidenceSubject::Action(id) => (2, id.as_str()),
    }
}

pub(crate) fn subject(kind: i64, id: String) -> Result<EvidenceSubject> {
    match kind {
        0 => TaskId::new(id).map(EvidenceSubject::Task),
        1 => RunId::new(id).map(EvidenceSubject::Run),
        2 => ActionId::new(id).map(EvidenceSubject::Action),
        _ => return Err(StoreError::CorruptData),
    }
    .map_err(|_| StoreError::CorruptData)
}

pub(crate) fn evidence_code(kind: EvidenceKind) -> i64 {
    match kind {
        EvidenceKind::ResourcesReclaimed => 0,
        EvidenceKind::VerifiedSuccess => 1,
        EvidenceKind::VerifiedFailure => 2,
    }
}

fn evidence_kind(value: i64) -> Result<EvidenceKind> {
    match value {
        0 => Ok(EvidenceKind::ResourcesReclaimed),
        1 => Ok(EvidenceKind::VerifiedSuccess),
        2 => Ok(EvidenceKind::VerifiedFailure),
        _ => Err(StoreError::CorruptData),
    }
}

pub(crate) const EVENT_COLUMNS: &str = "e.id,e.task_id,e.subject_kind,e.subject_id,e.revision,e.from_state,e.to_state,e.evidence_reference,e.evidence_kind,e.evidence_subject_kind,e.evidence_subject_id";

pub(crate) struct RawEvent {
    id: i64,
    task_id: String,
    subject_kind: i64,
    subject_id: String,
    revision: i64,
    from: i64,
    to: i64,
    reference: Option<String>,
    kind: Option<i64>,
    evidence_subject_kind: Option<i64>,
    evidence_subject_id: Option<String>,
}

impl RawEvent {
    pub(crate) fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            task_id: row.get(1)?,
            subject_kind: row.get(2)?,
            subject_id: row.get(3)?,
            revision: row.get(4)?,
            from: row.get(5)?,
            to: row.get(6)?,
            reference: row.get(7)?,
            kind: row.get(8)?,
            evidence_subject_kind: row.get(9)?,
            evidence_subject_id: row.get(10)?,
        })
    }

    pub(crate) fn decode(self) -> Result<StoredEvent> {
        let evidence = match (
            self.reference,
            self.kind,
            self.evidence_subject_kind,
            self.evidence_subject_id,
        ) {
            (None, None, None, None) => None,
            (Some(reference), Some(kind), Some(subject_kind), Some(id)) => Some(Evidence::new(
                EvidenceId::new(reference).map_err(|_| StoreError::CorruptData)?,
                evidence_kind(kind)?,
                subject(subject_kind, id)?,
            )),
            _ => return Err(StoreError::CorruptData),
        };
        let event_subject = subject(self.subject_kind, self.subject_id)?;
        if evidence
            .as_ref()
            .is_some_and(|e| e.subject() != &event_subject)
            || self.id <= 0
            || !(1..=64).contains(&self.revision)
        {
            return Err(StoreError::CorruptData);
        }
        Ok(StoredEvent {
            id: unsigned(self.id)?,
            task_id: TaskId::new(self.task_id).map_err(|_| StoreError::CorruptData)?,
            subject: event_subject,
            transition: StateTransition {
                revision: unsigned(self.revision)?,
                from: state(self.from)?,
                to: state(self.to)?,
                evidence,
            },
        })
    }
}

pub(crate) fn execution_fields(
    execution: Option<&MockExecution>,
) -> Result<(Option<i64>, Option<&str>, Option<i64>)> {
    let Some(execution) = execution else {
        return Ok((None, None, None));
    };
    let (kind, output) = match &execution.outcome {
        RunOutcome::Succeeded { output } => (0, Some(output.as_str())),
        RunOutcome::Failed => (1, None),
        RunOutcome::TimedOut => (2, None),
        RunOutcome::Cancelled => (3, None),
        RunOutcome::OutputLimitExceeded => (4, None),
        RunOutcome::RejectedUnauthorized => (5, None),
    };
    Ok((Some(kind), output, Some(i64_value(execution.elapsed_ms)?)))
}

pub(crate) fn execution(
    kind: Option<i64>,
    output: Option<String>,
    elapsed: Option<i64>,
) -> Result<Option<MockExecution>> {
    match (kind, output, elapsed) {
        (None, None, None) => Ok(None),
        (Some(kind), output, Some(elapsed)) => {
            let outcome = match (kind, output) {
                (0, Some(output)) => RunOutcome::Succeeded { output },
                (1, None) => RunOutcome::Failed,
                (2, None) => RunOutcome::TimedOut,
                (3, None) => RunOutcome::Cancelled,
                (4, None) => RunOutcome::OutputLimitExceeded,
                (5, None) => RunOutcome::RejectedUnauthorized,
                _ => return Err(StoreError::CorruptData),
            };
            Ok(Some(MockExecution {
                outcome,
                elapsed_ms: unsigned(elapsed)?,
            }))
        }
        _ => Err(StoreError::CorruptData),
    }
}
