//! Pure domain contracts. No database, network, GUI, credentials, or OS access.
//!
//! Entity IDs cannot be interchanged:
//! ```compile_fail
//! use pap_domain::{RunId, TaskId};
//! let task: TaskId = RunId::new("same-id").unwrap();
//! ```

mod identity;
mod lifecycle;
mod model;
mod policy;

pub use identity::*;
pub use lifecycle::*;
pub use model::*;
pub use policy::*;

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SecurityDomain {
    Personal,
    Development,
    Office,
    Sandbox,
    /// Retained for the original prototype; it grants no system privileges.
    System,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Budget {
    pub max_duration_ms: u64,
    pub max_output_bytes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DomainError {
    EmptyId,
    EmptyCapability,
    InvalidIdentifier,
    InvalidName,
    InvalidArguments,
    InvalidVersion,
    RelationshipMismatch,
    SessionClosed,
    WrongState,
    StaleRevision,
    RevisionExhausted,
    EvidenceRequired,
    InvalidEvidence,
    InvalidHistory,
    HistoryLimitExceeded,
    IllegalTransition { from: TaskState, to: TaskState },
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DomainError {}
