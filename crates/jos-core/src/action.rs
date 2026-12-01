//! Simulate vs execute, matching RS2 `Action`.

/// Whether an insert/extract/energy operation should mutate state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Compute the result without mutating.
    Simulate,
    /// Apply the mutation.
    Execute,
}

impl Action {
    /// True when this action mutates storage.
    #[must_use]
    pub const fn is_execute(self) -> bool {
        matches!(self, Self::Execute)
    }
}
