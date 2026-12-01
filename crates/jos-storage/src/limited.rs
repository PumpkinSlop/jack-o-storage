//! Capacity-limited storage, matching RS2 `LimitedStorageImpl`.

use jos_core::{Action, CoreValidations};
use jos_resource::{Resource, ResourceAmount};

use crate::actor::Actor;
use crate::composite::StorageHandle;
use crate::storage::{Storage, StorageImpl};
use crate::tracked::TrackedResource;

/// Storage with a capacity.
pub trait LimitedStorage<R: Resource>: Storage<R> {
    /// Capacity in resource units.
    fn get_capacity(&self) -> i64;
}

/// Decorates a storage with a capacity.
pub struct LimitedStorageImpl<R: Resource> {
    delegate: StorageHandle<R>,
    capacity: i64,
}

impl<R: Resource> LimitedStorageImpl<R> {
    /// Wrap `delegate` with `capacity` (>= 0).
    #[must_use]
    pub fn new(delegate: StorageHandle<R>, capacity: i64) -> Self {
        CoreValidations::validate_not_negative(capacity, "Capacity cannot be negative");
        Self { delegate, capacity }
    }

    /// Limited storage over a fresh [`StorageImpl`].
    #[must_use]
    pub fn with_capacity(capacity: i64) -> Self {
        Self::new(crate::composite::handle(StorageImpl::new()), capacity)
    }
}

impl<R: Resource> Storage<R> for LimitedStorageImpl<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        self.delegate
            .borrow_mut()
            .extract(resource, amount, action, actor)
    }

    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let space_remaining = self.capacity - self.delegate.borrow().get_stored();
        if space_remaining == 0 {
            return 0;
        }
        let max_insert = amount.min(space_remaining);
        self.delegate
            .borrow_mut()
            .insert(resource, max_insert, action, actor)
    }

    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.delegate.borrow().get_all()
    }

    fn get_stored(&self) -> i64 {
        self.delegate.borrow().get_stored()
    }

    fn capacity(&self) -> Option<i64> {
        Some(self.capacity)
    }

    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: crate::actor::ActorId,
    ) -> Option<TrackedResource> {
        self.delegate
            .borrow()
            .find_tracked_resource_by_actor_type(resource, actor_type)
    }

    fn insert_priority(&self) -> i32 {
        self.delegate.borrow().insert_priority()
    }

    fn extract_priority(&self) -> i32 {
        self.delegate.borrow().extract_priority()
    }
}
