//! Access mode of a storage, matching RS2 `AccessMode`.

/// Insert / extract permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AccessMode {
    /// Insertions and extractions.
    #[default]
    InsertExtract,
    /// Insert-only. Contents still visible in the grid.
    Insert,
    /// Extract-only.
    Extract,
}

impl AccessMode {
    /// True for insert-only.
    #[must_use]
    pub const fn is_insert_only(self) -> bool {
        matches!(self, Self::Insert)
    }

    /// True for extract-only.
    #[must_use]
    pub const fn is_extract_only(self) -> bool {
        matches!(self, Self::Extract)
    }
}
