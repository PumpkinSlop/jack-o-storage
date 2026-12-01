//! Tracked storage mutations, matching RS2 `tracked` package.

use std::collections::HashMap;
use std::fmt;

use jos_core::Action;
use jos_resource::{Resource, ResourceAmount};

use crate::actor::{Actor, ActorId};
use crate::composite::StorageHandle;
use crate::storage::Storage;

/// Last mutation of a resource by an actor type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedResource {
    /// Actor display name.
    pub source_name: String,
    /// Clock value at last mutation.
    pub time: i64,
}

impl TrackedResource {
    /// Construct.
    #[must_use]
    pub fn new(source_name: impl Into<String>, time: i64) -> Self {
        Self {
            source_name: source_name.into(),
            time,
        }
    }

    /// Update name + time.
    pub fn update(&mut self, new_source_name: impl Into<String>, new_time: i64) {
        self.source_name = new_source_name.into();
        self.time = new_time;
    }
}

impl fmt::Display for TrackedResource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TrackedResource{{sourceName='{}', time={}}}",
            self.source_name, self.time
        )
    }
}

/// Resource amount plus optional tracking info.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedResourceAmount<R: Resource> {
    /// Amount.
    pub resource_amount: ResourceAmount<R>,
    /// Tracking, if any.
    pub tracked_resource: Option<TrackedResource>,
}

/// Persistence for tracked resources.
pub trait TrackedStorageRepository<R: Resource> {
    /// Record a mutation.
    fn update(&mut self, resource: &R, actor: &dyn Actor, time: i64);
    /// Lookup by actor type.
    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: ActorId,
    ) -> Option<TrackedResource>;
}

/// In-memory repository.
#[derive(Default)]
pub struct InMemoryTrackedStorageRepository<R: Resource> {
    tracked: HashMap<ActorId, HashMap<R, TrackedResource>>,
}

impl<R: Resource> InMemoryTrackedStorageRepository<R> {
    /// Empty repo.
    #[must_use]
    pub fn new() -> Self {
        Self {
            tracked: HashMap::new(),
        }
    }
}

impl<R: Resource> TrackedStorageRepository<R> for InMemoryTrackedStorageRepository<R> {
    fn update(&mut self, resource: &R, actor: &dyn Actor, time: i64) {
        let map = self.tracked.entry(actor.actor_id()).or_default();
        if let Some(existing) = map.get_mut(resource) {
            existing.update(actor.name(), time);
        } else {
            map.insert(resource.clone(), TrackedResource::new(actor.name(), time));
        }
    }

    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: ActorId,
    ) -> Option<TrackedResource> {
        self.tracked
            .get(&actor_type)
            .and_then(|m| m.get(resource))
            .cloned()
    }
}

/// Storage that records mutations.
pub trait TrackedStorage<R: Resource>: Storage<R> {}

/// Decorates a storage with tracking.
pub struct TrackedStorageImpl<R: Resource> {
    delegate: StorageHandle<R>,
    repository: InMemoryTrackedStorageRepository<R>,
    clock: Box<dyn Fn() -> i64>,
}

impl<R: Resource> TrackedStorageImpl<R> {
    /// Track `delegate` using `clock` (unix millis in RS2 tests).
    pub fn new(delegate: StorageHandle<R>, clock: impl Fn() -> i64 + 'static) -> Self {
        Self {
            delegate,
            repository: InMemoryTrackedStorageRepository::new(),
            clock: Box::new(clock),
        }
    }
}

impl<R: Resource> Storage<R> for TrackedStorageImpl<R> {
    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let inserted = self
            .delegate
            .borrow_mut()
            .insert(resource, amount, action, actor);
        if inserted > 0 && action.is_execute() {
            self.repository.update(resource, actor, (self.clock)());
        }
        inserted
    }

    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let extracted = self
            .delegate
            .borrow_mut()
            .extract(resource, amount, action, actor);
        if extracted > 0 && action.is_execute() {
            self.repository.update(resource, actor, (self.clock)());
        }
        extracted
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
        self.repository
            .find_tracked_resource_by_actor_type(resource, actor_type)
    }

    fn capacity(&self) -> Option<i64> {
        self.delegate.borrow().capacity()
    }

    fn insert_priority(&self) -> i32 {
        self.delegate.borrow().insert_priority()
    }

    fn extract_priority(&self) -> i32 {
        self.delegate.borrow().extract_priority()
    }
}

impl<R: Resource> TrackedStorage<R> for TrackedStorageImpl<R> {}
