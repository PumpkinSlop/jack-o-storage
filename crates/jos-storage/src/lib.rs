//! Storage, disks, priorities, composite sources, and tracked changes.
//!
//! Ported from Refined Storage 2 `refinedstorage-storage-api`
//! (https://github.com/refinedmods/refinedstorage2).
//! Copyright (c) 2020-2026 Refined Mods, MIT.

mod access;
mod actor;
mod composite;
mod disk;
mod external;
mod limited;
mod root;
mod state;
mod storage;
mod tracked;
mod transfer;

pub use access::AccessMode;
pub use actor::{Actor, ActorId, EmptyActor};
pub use composite::{
    handle, Amount as CompositeAmount, CompositeAwareChild, CompositeStorage, CompositeStorageImpl,
    ParentComposite, ParentHooks, PriorityProvider, PriorityStorage, StorageHandle,
};
pub use disk::{ItemStorageDisk, ItemStorageVariant};
pub use external::{
    ExternalStorage, ExternalStorageListener, ExternalStorageProvider, NoopExternalListener,
};
pub use limited::{LimitedStorage, LimitedStorageImpl};
pub use root::{RootStorage, RootStorageImpl, RootStorageListener};
pub use state::{StateTrackedStorage, StorageState};
pub use storage::{InsertableStorage, NoopStorage, Storage, StorageImpl, StorageView};
pub use tracked::{
    InMemoryTrackedStorageRepository, TrackedResource, TrackedResourceAmount, TrackedStorage,
    TrackedStorageImpl, TrackedStorageRepository,
};
pub use transfer::{TransferHelper, TransferLeftover};

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) mod test_resource {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[allow(dead_code)]
    pub enum TestResource {
        A,
        B,
        C,
        D,
    }
}
