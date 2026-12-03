CREATE TABLE store_limits (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    max_agents INTEGER NOT NULL CHECK (max_agents > 0),
    max_tasks INTEGER NOT NULL CHECK (max_tasks > 0),
    max_queued INTEGER NOT NULL CHECK (max_queued > 0 AND max_queued <= max_tasks),
    max_active INTEGER NOT NULL CHECK (max_active > 0 AND max_active <= max_tasks),
    max_reserved_cost INTEGER NOT NULL CHECK (max_reserved_cost >= 0)
) STRICT;

CREATE TABLE agents (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(CAST(id AS BLOB)) BETWEEN 1 AND 128),
    name TEXT NOT NULL CHECK (length(CAST(name AS BLOB)) BETWEEN 1 AND 128),
    domain INTEGER NOT NULL CHECK (domain BETWEEN 0 AND 4),
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1))
) STRICT;

CREATE TABLE sessions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(CAST(id AS BLOB)) BETWEEN 1 AND 128),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    domain INTEGER NOT NULL CHECK (domain BETWEEN 0 AND 4),
    is_open INTEGER NOT NULL CHECK (is_open IN (0, 1))
) STRICT;

CREATE TABLE tasks (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(CAST(id AS BLOB)) BETWEEN 1 AND 128),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    domain INTEGER NOT NULL CHECK (domain BETWEEN 0 AND 4),
    state INTEGER NOT NULL CHECK (state BETWEEN 0 AND 12),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 0 AND 64),
    generation INTEGER NOT NULL DEFAULT 0 CHECK (generation >= 0),
    grant_id TEXT NOT NULL CHECK (length(CAST(grant_id AS BLOB)) BETWEEN 1 AND 128),
    estimated_cost INTEGER NOT NULL CHECK (estimated_cost >= 0),
    request_capability TEXT NOT NULL CHECK (length(CAST(request_capability AS BLOB)) BETWEEN 1 AND 128),
    request_input TEXT NOT NULL,
    request_output TEXT NOT NULL,
    work_ms INTEGER NOT NULL CHECK (work_ms >= 0),
    max_duration_ms INTEGER CHECK (max_duration_ms >= 0),
    max_output_bytes INTEGER CHECK (max_output_bytes >= 0),
    execution_outcome INTEGER CHECK (execution_outcome BETWEEN 0 AND 5),
    execution_output TEXT,
    execution_elapsed_ms INTEGER CHECK (execution_elapsed_ms >= 0),
    CHECK (length(CAST(request_input AS BLOB)) + length(CAST(request_output AS BLOB)) + 25 <= 16384),
    CHECK ((max_duration_ms IS NULL) = (max_output_bytes IS NULL)),
    CHECK ((execution_outcome IS NULL) = (execution_elapsed_ms IS NULL)),
    CHECK ((execution_outcome = 0 AND execution_output IS NOT NULL)
        OR (execution_outcome IS NULL AND execution_output IS NULL)
        OR (execution_outcome != 0 AND execution_output IS NULL)),
    CHECK (execution_output IS NULL OR length(CAST(execution_output AS BLOB)) <= 16384)
) STRICT;

CREATE TABLE runs (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(CAST(id AS BLOB)) BETWEEN 1 AND 128),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    session_id TEXT NOT NULL REFERENCES sessions(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    domain INTEGER NOT NULL CHECK (domain BETWEEN 0 AND 4),
    state INTEGER NOT NULL CHECK (state BETWEEN 0 AND 12),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 0 AND 64)
) STRICT;

CREATE TABLE actions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(CAST(id AS BLOB)) BETWEEN 1 AND 128),
    run_id TEXT NOT NULL UNIQUE REFERENCES runs(id),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    session_id TEXT NOT NULL REFERENCES sessions(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    domain INTEGER NOT NULL CHECK (domain BETWEEN 0 AND 4),
    capability TEXT NOT NULL CHECK (length(CAST(capability AS BLOB)) BETWEEN 1 AND 128),
    capability_version INTEGER NOT NULL CHECK (capability_version BETWEEN 1 AND 4294967295),
    resource TEXT NOT NULL CHECK (length(CAST(resource AS BLOB)) BETWEEN 1 AND 128),
    arguments BLOB NOT NULL CHECK (length(arguments) <= 16384),
    state INTEGER NOT NULL CHECK (state BETWEEN 0 AND 12),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 0 AND 64)
) STRICT;

CREATE TABLE queue (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id)
) STRICT;

CREATE TABLE reservations (
    task_id TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id),
    cost INTEGER NOT NULL CHECK (cost >= 0)
) STRICT;

CREATE TABLE claims (
    task_id TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id),
    agent_id TEXT NOT NULL UNIQUE REFERENCES agents(id),
    generation INTEGER NOT NULL CHECK (generation > 0)
) STRICT;

-- An execution intent permanently spends an ActionId, even if the process dies
-- before Policy::consume. Uncertainty never permits automatic re-execution.
CREATE TABLE spent_actions (
    action_id TEXT PRIMARY KEY NOT NULL REFERENCES actions(id),
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    generation INTEGER NOT NULL CHECK (generation > 0)
) STRICT;

CREATE TABLE events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    subject_kind INTEGER NOT NULL CHECK (subject_kind BETWEEN 0 AND 2),
    subject_id TEXT NOT NULL CHECK (length(CAST(subject_id AS BLOB)) BETWEEN 1 AND 128),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 64),
    from_state INTEGER NOT NULL CHECK (from_state BETWEEN 0 AND 12),
    to_state INTEGER NOT NULL CHECK (to_state BETWEEN 0 AND 12),
    evidence_reference TEXT CHECK (length(CAST(evidence_reference AS BLOB)) BETWEEN 1 AND 128),
    evidence_kind INTEGER CHECK (evidence_kind BETWEEN 0 AND 2),
    evidence_subject_kind INTEGER CHECK (evidence_subject_kind BETWEEN 0 AND 2),
    evidence_subject_id TEXT CHECK (length(CAST(evidence_subject_id AS BLOB)) BETWEEN 1 AND 128),
    UNIQUE (subject_kind, subject_id, revision),
    CHECK ((evidence_reference IS NULL AND evidence_kind IS NULL
            AND evidence_subject_kind IS NULL AND evidence_subject_id IS NULL)
        OR (evidence_reference IS NOT NULL AND evidence_kind IS NOT NULL
            AND evidence_subject_kind IS NOT NULL AND evidence_subject_id IS NOT NULL))
) STRICT;
CREATE INDEX events_task_history ON events(task_id, subject_kind, revision);

CREATE TABLE outbox (
    event_id INTEGER PRIMARY KEY REFERENCES events(id)
) STRICT;

-- Reconciliation requires resource reclamation in addition to lifecycle result
-- evidence. Retain these separate references after releasing reservations.
CREATE TABLE reclamations (
    task_id TEXT NOT NULL REFERENCES tasks(id),
    subject_kind INTEGER NOT NULL CHECK (subject_kind BETWEEN 0 AND 2),
    subject_id TEXT NOT NULL CHECK (length(CAST(subject_id AS BLOB)) BETWEEN 1 AND 128),
    reference TEXT NOT NULL CHECK (length(CAST(reference AS BLOB)) BETWEEN 1 AND 128),
    evidence_kind INTEGER NOT NULL CHECK (evidence_kind = 0),
    PRIMARY KEY (task_id, subject_kind)
) STRICT;

PRAGMA user_version = 1;
