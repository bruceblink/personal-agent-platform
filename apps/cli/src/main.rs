//! Trusted local control-plane CLI. Queries inspect a bounded, standalone
//! snapshot; ACK, cancellation and synthetic submission explicitly mutate an
//! existing authoritative store. Submission never authorizes or executes work.

use pap_domain::{
    ActionId, AgentId, CapabilityId, DomainError, GrantId, ResourceId, RunId, SessionId, TaskId,
};
use pap_runtime::{durable::TaskSubmission, MockRequest};
use pap_storage::{SqliteStore, StoreError};
use std::{env, ffi::OsString, fs, io, path::PathBuf, process::ExitCode};

const SNAPSHOT_MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_SQL_INTEGER: u64 = i64::MAX as u64;
const MAX_EVENT_PAGE: u64 = 200;
const MAX_REVISION: u64 = 64;

const USAGE: &str = "\
usage: pap-storage events <snapshot-path> [cursor [limit]]
       pap-storage get <snapshot-path> <task-id>
       pap-storage ack <db-path> <event-id>
       pap-storage cancel <db-path> <task-id> <expected-revision>
       pap-storage submit <db-path> <agent-id> <task-id> <session-id> <run-id> \
<action-id> <grant-id> <capability> <capability-version> <resource> <input> \
<work-ms> <output> <estimated-cost-microunits>
events/get: stable standalone rollback-mode snapshot, at most 64 MiB.
cursor: 0..=i64::MAX (default 0); limit: 1..=200 (default 100).
ack: positive event ID; cancel: revision 0..=64.
submit: positive u32 capability version; synthetic: resource; bounded request;
        nonnegative i64 work and cost. Cost is supplied by the trusted host.
ack/cancel/submit require an existing authoritative database.
Use --help for this usage.";

enum Operation {
    Events { cursor: u64, limit: usize },
    Get(TaskId),
    Ack(u64),
    Cancel { id: TaskId, revision: u64 },
    Submit(Box<TaskSubmission>),
}

impl Operation {
    fn name(&self) -> &'static str {
        match self {
            Self::Events { .. } => "events",
            Self::Get(_) => "get",
            Self::Ack(_) => "ack",
            Self::Cancel { .. } => "cancel",
            Self::Submit(_) => "submit",
        }
    }
}

struct Invocation {
    path: PathBuf,
    operation: Operation,
}

type ParseResult<T> = Result<T, &'static str>;

fn text_arg(args: &mut impl Iterator<Item = OsString>, field: &'static str) -> ParseResult<String> {
    args.next().ok_or(field)?.into_string().map_err(|_| field)
}

fn decimal(value: OsString, min: u64, max: u64, field: &'static str) -> ParseResult<u64> {
    let value = value.into_string().map_err(|_| field)?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(field);
    }
    let number: u64 = value.parse().map_err(|_| field)?;
    if !(min..=max).contains(&number) {
        return Err(field);
    }
    Ok(number)
}

fn number_arg(
    args: &mut impl Iterator<Item = OsString>,
    min: u64,
    max: u64,
    field: &'static str,
) -> ParseResult<u64> {
    decimal(args.next().ok_or(field)?, min, max, field)
}

fn parse_submit(args: &mut impl Iterator<Item = OsString>) -> ParseResult<TaskSubmission> {
    let agent_id =
        AgentId::new(text_arg(args, "invalid agent-id")?).map_err(|_| "invalid agent-id")?;
    let task_id = TaskId::new(text_arg(args, "invalid task-id")?).map_err(|_| "invalid task-id")?;
    let session_id =
        SessionId::new(text_arg(args, "invalid session-id")?).map_err(|_| "invalid session-id")?;
    let run_id = RunId::new(text_arg(args, "invalid run-id")?).map_err(|_| "invalid run-id")?;
    let action_id =
        ActionId::new(text_arg(args, "invalid action-id")?).map_err(|_| "invalid action-id")?;
    let grant_id =
        GrantId::new(text_arg(args, "invalid grant-id")?).map_err(|_| "invalid grant-id")?;
    let capability = CapabilityId::new(text_arg(args, "invalid capability")?)
        .map_err(|_| "invalid capability")?;
    let capability_version =
        number_arg(args, 1, u64::from(u32::MAX), "invalid capability-version")? as u32;
    let resource =
        ResourceId::new(text_arg(args, "invalid resource")?).map_err(|_| "invalid resource")?;
    if !resource.as_str().starts_with("synthetic:") {
        return Err("resource must be synthetic");
    }
    let input = text_arg(args, "invalid input")?;
    let work_ms = number_arg(args, 0, MAX_SQL_INTEGER, "invalid work-ms")?;
    let output = text_arg(args, "invalid output")?;
    let estimated_cost_microunits = number_arg(
        args,
        0,
        MAX_SQL_INTEGER,
        "invalid estimated-cost-microunits",
    )?;
    let request = MockRequest {
        capability,
        input,
        work_ms,
        output,
    };
    request
        .canonical_arguments()
        .map_err(|_| "request exceeds argument budget")?;
    Ok(TaskSubmission {
        agent_id,
        task_id,
        session_id,
        run_id,
        action_id,
        grant_id,
        capability_version,
        resource,
        request,
        estimated_cost_microunits,
    })
}

// No filesystem or database calls are permitted in parsing. Validate the
// entire command, including static domain/SQLite bounds, before opening.
fn parse(mut args: impl Iterator<Item = OsString>) -> ParseResult<Invocation> {
    let command = text_arg(&mut args, "missing or invalid command")?;
    let path = PathBuf::from(args.next().ok_or("missing database path")?);
    if path.as_os_str().is_empty()
        || path.as_os_str() == ":memory:"
        || path.as_os_str().as_encoded_bytes().starts_with(b"file:")
    {
        return Err("invalid database path");
    }
    let operation = match command.as_str() {
        "events" => {
            let cursor = args
                .next()
                .map(|value| decimal(value, 0, MAX_SQL_INTEGER, "invalid cursor"))
                .transpose()?
                .unwrap_or(0);
            let limit = args
                .next()
                .map(|value| decimal(value, 1, MAX_EVENT_PAGE, "invalid limit"))
                .transpose()?
                .unwrap_or(100) as usize;
            Operation::Events { cursor, limit }
        }
        "get" => Operation::Get(
            TaskId::new(text_arg(&mut args, "invalid task-id")?).map_err(|_| "invalid task-id")?,
        ),
        "ack" => Operation::Ack(number_arg(
            &mut args,
            1,
            MAX_SQL_INTEGER,
            "invalid event-id",
        )?),
        "cancel" => Operation::Cancel {
            id: TaskId::new(text_arg(&mut args, "invalid task-id")?)
                .map_err(|_| "invalid task-id")?,
            revision: number_arg(&mut args, 0, MAX_REVISION, "invalid expected-revision")?,
        },
        "submit" => Operation::Submit(Box::new(parse_submit(&mut args)?)),
        _ => return Err("unknown command"),
    };
    if args.next().is_some() {
        return Err("unexpected extra arguments");
    }
    Ok(Invocation { path, operation })
}

fn require_regular_file(path: &std::path::Path) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(StoreError::InvalidInput),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(StoreError::NotFound),
        Err(_) => Err(StoreError::Storage("database metadata unavailable".into())),
    }
}

fn execute(invocation: Invocation) -> Result<(), StoreError> {
    let Invocation { path, operation } = invocation;
    require_regular_file(&path)?;
    match operation {
        Operation::Events { cursor, limit } => {
            let mut store = SqliteStore::open_read_only(&path, SNAPSHOT_MAX_BYTES)?;
            for event in store.events_after(cursor, limit)? {
                println!(
                    "id={} task={:?} subject={:?} transition={:?}",
                    event.id, event.task_id, event.subject, event.transition
                );
            }
        }
        Operation::Get(id) => {
            let mut store = SqliteStore::open_read_only(&path, SNAPSHOT_MAX_BYTES)?;
            println!("{:?}", store.get(&id)?);
        }
        Operation::Ack(id) => SqliteStore::open_existing(&path)?.acknowledge(id)?,
        Operation::Cancel { id, revision } => {
            let mut store = SqliteStore::open_existing(&path)?;
            println!("{:?}", store.cancel(&id, revision)?);
        }
        Operation::Submit(input) => {
            let mut store = SqliteStore::open_existing(&path)?;
            println!("{:?}", store.submit(*input)?);
        }
    }
    Ok(())
}

fn error_kind(error: &StoreError) -> &'static str {
    match error {
        StoreError::Domain(DomainError::StaleRevision) => "stale_revision",
        StoreError::Domain(_) => "domain",
        StoreError::Authorization(_) => "authorization_denied",
        StoreError::NotFound => "not_found",
        StoreError::Conflict => "conflict",
        StoreError::Capacity => "capacity",
        StoreError::InvalidInput => "invalid_input",
        StoreError::CorruptData => "corrupt_data",
        StoreError::UnsupportedSchema => "unsupported_schema",
        StoreError::ConfigurationMismatch => "configuration_mismatch",
        StoreError::Busy => "busy",
        StoreError::Storage(_) => "storage",
    }
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1).peekable();
    if args
        .peek()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        let _ = args.next();
        if args.next().is_none() {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        eprintln!("usage_error: unexpected help arguments\n{USAGE}");
        return ExitCode::from(2);
    }
    let invocation = match parse(args) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("usage_error: {error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let command = invocation.operation.name();
    if let Err(error) = execute(invocation) {
        eprintln!("{command} failed: {}", error_kind(&error));
        if matches!(command, "events" | "get") && error == StoreError::UnsupportedSchema {
            eprintln!("queries require a stable standalone rollback-mode snapshot");
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
