//! Storage fill-state tracking, matching RS2 `StateTrackedStorage` / `StorageState`.

use jos_core::Action;
use jos_resource::{Resource, ResourceAmount};

use crate::actor::{Actor, ActorId};
use crate::composite::StorageHandle;
use crate::storage::Storage;
use crate::tracked::TrackedResource;

/// Cached fill state of a disk / limited storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StorageState {
    /// No storage in the slot.
    #[default]
    None,
    /// Present but container inactive.
    Inactive,
    /// Active with plenty of room.
    Normal,
    /// Active with less than 25% capacity left (>= 75% full).
    NearCapacity,
    /// Active and full.
    Full,
}

/// Listener for state transitions.
pub trait StateListener {
    /// State changed.
    fn on_storage_state_changed(&mut self);
}

/// Storage that caches [`StorageState`].
pub struct StateTrackedStorage<R: Resource> {
    delegate: StorageHandle<R>,
    listener: Option<Box<dyn StateListener>>,
    state: StorageState,
}

impl<R: Resource> StateTrackedStorage<R> {
    const NEAR_CAPACITY_THRESHOLD: f64 = 0.75;

    /// Wrap `delegate`.
    #[must_use]
    pub fn new(delegate: StorageHandle<R>, listener: Option<Box<dyn StateListener>>) -> Self {
        let mut s = Self {
            delegate,
            listener,
            state: StorageState::Normal,
        };
        s.state = s.compute_state();
        s
    }

    /// Inner storage.
    #[must_use]
    pub fn delegate(&self) -> StorageHandle<R> {
        self.delegate.clone()
    }

    /// Cached state.
    #[must_use]
    pub fn state(&self) -> StorageState {
        self.state
    }

    fn compute_state(&self) -> StorageState {
        match self.delegate.borrow().capacity() {
            Some(capacity) => {
                Self::compute_state_for(capacity, self.delegate.borrow().get_stored())
            }
            None => StorageState::Normal,
        }
    }

    /// RS2 `computeState(capacity, stored)`.
    #[must_use]
    pub fn compute_state_for(capacity: i64, stored: i64) -> StorageState {
        let fullness = stored as f64 / capacity as f64;
        if fullness >= 1.0 {
            StorageState::Full
        } else if fullness >= Self::NEAR_CAPACITY_THRESHOLD {
            StorageState::NearCapacity
        } else {
            StorageState::Normal
        }
    }

    fn check_state_changed(&mut self) {
        let current = self.compute_state();
        if self.state != current {
            self.state = current;
            if let Some(l) = &mut self.listener {
                l.on_storage_state_changed();
            }
        }
    }
}

impl<R: Resource> Storage<R> for StateTrackedStorage<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let extracted = self
            .delegate
            .borrow_mut()
            .extract(resource, amount, action, actor);
        if extracted > 0 && action.is_execute() {
            self.check_state_changed();
        }
        extracted
    }

    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let inserted = self
            .delegate
            .borrow_mut()
            .insert(resource, amount, action, actor);
        if inserted > 0 && action.is_execute() {
            self.check_state_changed();
        }
        inserted
    }

    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.delegate.borrow().get_all()
    }

    fn get_stored(&self) -> i64 {
        self.delegate.borrow().get_stored()
    }

    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: ActorId,
    ) -> Option<TrackedResource> {
        self.delegate
            .borrow()
            .find_tracked_resource_by_actor_type(resource, actor_type)
    }

    fn capacity(&self) -> Option<i64> {
        self.delegate.borrow().capacity().or(Some(0))
    }
}
