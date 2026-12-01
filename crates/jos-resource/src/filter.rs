//! Allow/block resource filters, matching RS2 `Filter` / `FilterMode`.

use std::collections::HashSet;

use crate::amount::Resource;

/// Allow-list vs block-list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FilterMode {
    /// Only listed resources pass.
    Allow,
    /// Listed resources are rejected; everything else passes.
    #[default]
    Block,
}

/// Resource filter with optional normalizer (e.g. strip NBT).
pub struct Filter<R: Resource> {
    filters: HashSet<R>,
    mode: FilterMode,
    normalizer: Box<dyn Fn(&R) -> R>,
}

impl<R: Resource> Default for Filter<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Resource> Filter<R> {
    /// Empty block-list (allows all).
    #[must_use]
    pub fn new() -> Self {
        Self {
            filters: HashSet::new(),
            mode: FilterMode::Block,
            normalizer: Box::new(|r: &R| r.clone()),
        }
    }

    /// Current mode.
    #[must_use]
    pub fn mode(&self) -> FilterMode {
        self.mode
    }

    /// Replace the identity normalizer.
    pub fn set_normalizer<F>(&mut self, normalizer: F)
    where
        F: Fn(&R) -> R + 'static,
    {
        self.normalizer = Box::new(normalizer);
    }

    /// Set allow vs block.
    pub fn set_mode(&mut self, mode: FilterMode) {
        self.mode = mode;
    }

    /// True if `resource` passes the current filter.
    #[must_use]
    pub fn is_allowed(&self, resource: &R) -> bool {
        let normalized = (self.normalizer)(resource);
        match self.mode {
            FilterMode::Allow => self.filters.contains(&normalized),
            FilterMode::Block => !self.filters.contains(&normalized),
        }
    }

    /// Replace the filter set (normalized on insert).
    pub fn set_filters(&mut self, filters: impl IntoIterator<Item = R>) {
        self.filters.clear();
        self.filters
            .extend(filters.into_iter().map(|r| (self.normalizer)(&r)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_resource::TestResource::{A, B, C};

    #[test]
    fn test_defaults() {
        let sut = Filter::<crate::test_resource::TestResource>::new();
        assert_eq!(sut.mode(), FilterMode::Block);
    }

    #[test]
    fn test_empty_blocklist_should_allow_all() {
        let sut = Filter::new();
        assert!(sut.is_allowed(&A));
    }

    #[test]
    fn test_empty_allowlist_allows_none() {
        let mut sut = Filter::new();
        sut.set_mode(FilterMode::Allow);
        assert!(!sut.is_allowed(&A));
    }

    #[test]
    fn test_allowlist() {
        let mut sut = Filter::new();
        sut.set_mode(FilterMode::Allow);
        sut.set_filters([A, B]);
        assert!(sut.is_allowed(&A));
        assert!(sut.is_allowed(&B));
        assert!(!sut.is_allowed(&C));
    }

    #[test]
    fn test_blocklist() {
        let mut sut = Filter::new();
        sut.set_filters([A, B]);
        assert!(!sut.is_allowed(&A));
        assert!(!sut.is_allowed(&B));
        assert!(sut.is_allowed(&C));
    }

    #[test]
    fn should_be_able_to_modify_filters() {
        let mut sut = Filter::new();
        sut.set_filters([B]);
        let allows_dirt = sut.is_allowed(&A);
        let allows_stone = sut.is_allowed(&B);
        let allows_sponge = sut.is_allowed(&C);

        sut.set_filters([A, C]);
        assert!(allows_dirt);
        assert!(!allows_stone);
        assert!(allows_sponge);
        assert!(!sut.is_allowed(&A));
        assert!(sut.is_allowed(&B));
        assert!(!sut.is_allowed(&C));
    }

    #[test]
    fn test_allowlist_normalizer() {
        let mut sut = Filter::new();
        sut.set_normalizer(|r| if *r == A { B } else { *r });
        sut.set_mode(FilterMode::Allow);
        sut.set_filters([A]);
        assert!(sut.is_allowed(&A));
        assert!(sut.is_allowed(&B));
        assert!(!sut.is_allowed(&C));
    }

    #[test]
    fn test_blocklist_normalizer() {
        let mut sut = Filter::new();
        sut.set_normalizer(|r| if *r == A { B } else { *r });
        sut.set_mode(FilterMode::Block);
        sut.set_filters([A]);
        assert!(!sut.is_allowed(&A));
        assert!(!sut.is_allowed(&B));
        assert!(sut.is_allowed(&C));
    }
}
