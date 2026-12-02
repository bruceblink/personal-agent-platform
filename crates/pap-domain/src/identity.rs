use crate::DomainError;
use std::fmt;

/// Identifiers are bounded and exact: no implicit trimming or normalization.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Id(String);

impl Id {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::EmptyId);
        }
        if value.len() > 128 || value.trim() != value || value.chars().any(char::is_control) {
            return Err(DomainError::InvalidIdentifier);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

macro_rules! identifier {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $name(Id);
        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
                Id::new(value).map(Self)
            }
            pub fn as_str(&self) -> &str { self.0.as_str() }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
        }
    )+};
}

identifier!(AgentId, SessionId, TaskId, RunId, ActionId, GrantId, EvidenceId);

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CapabilityId(Id);

impl CapabilityId {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::EmptyCapability);
        }
        Id::new(value).map(Self)
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// Opaque exact-match resource identity, not a filesystem path or wildcard.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ResourceId(Id);

impl ResourceId {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        Id::new(value).map(Self)
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

pub const MAX_ARGUMENT_BYTES: usize = 16 * 1024;

/// Bounded canonical bytes. Debug deliberately excludes the contents.
#[derive(Clone, Eq, PartialEq)]
pub struct Arguments(Vec<u8>);

impl Arguments {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Self, DomainError> {
        let bytes = bytes.into();
        if bytes.len() > MAX_ARGUMENT_BYTES {
            return Err(DomainError::InvalidArguments);
        }
        Ok(Self(bytes))
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Arguments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arguments")
            .field("byte_count", &self.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_reject_ambiguous_and_unbounded_values() {
        for value in ["", " ", " leading", "trailing ", "line\nbreak"] {
            assert!(AgentId::new(value).is_err());
        }
        assert!(RunId::new("x".repeat(129)).is_err());
        assert!(RunId::new("x".repeat(128)).is_ok());
        assert_ne!(TaskId::new("one").unwrap(), TaskId::new("ONE").unwrap());
    }

    #[test]
    fn argument_storage_is_bounded_and_debug_is_redacted() {
        let args = Arguments::new(b"private-synthetic-input".to_vec()).unwrap();
        assert!(!format!("{args:?}").contains("private-synthetic-input"));
        assert!(Arguments::new(vec![0; MAX_ARGUMENT_BYTES]).is_ok());
        assert!(Arguments::new(vec![0; MAX_ARGUMENT_BYTES + 1]).is_err());
    }

    /// Entity kinds cannot be interchanged even when their text is identical.
    /// ```compile_fail
    /// use pap_domain::{RunId, TaskId};
    /// let task: TaskId = RunId::new("same-id").unwrap();
    /// ```
    fn _typed_identity_contract() {}
}
