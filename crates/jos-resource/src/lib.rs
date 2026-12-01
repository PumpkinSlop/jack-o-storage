//! Generic resource amounts, lists, filters, and grid view repositories.
//!
//! Ported from Refined Storage 2 `refinedstorage-resource-api`
//! (https://github.com/refinedmods/refinedstorage2).
//! Copyright (c) 2020-2026 Refined Mods, MIT.
//!
//! Resource identity is generic so item *and* later fluid keys can share this
//! model. M0 only ships item-oriented tests.

mod amount;
mod filter;
mod list;
mod repository;

pub use amount::{Resource, ResourceAmount};
pub use filter::{Filter, FilterMode};
pub use list::{
    LazyCopyMutableResourceList, ListenableResourceList, MutableResourceList, OperationResult,
    OrderMode, ResourceList, ResourceListListener,
};
pub use repository::{
    CachingResourceRepositoryMapper, ResourceRepository, ResourceRepositoryBuilder,
    ResourceRepositoryFilter, ResourceRepositoryImpl, ResourceRepositoryMapper, SortFn,
    SortingDirection, ViewList,
};

#[cfg(test)]
pub(crate) mod test_resource {
    /// RS2 `TestResource` fixture.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum TestResource {
        A,
        B,
        C,
        D,
    }

    impl std::fmt::Display for TestResource {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{self:?}")
        }
    }
}
