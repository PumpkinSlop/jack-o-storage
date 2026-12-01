//! Root storage, matching RS2 `RootStorageImpl`.

use jos_core::Action;
use jos_resource::{MutableResourceList, Resource, ResourceAmount};

use crate::actor::{Actor, ActorId};
use crate::composite::{CompositeStorage, CompositeStorageImpl, StorageHandle};
use crate::storage::Storage;
use crate::tracked::TrackedResource;

/// Listener for list changes plus insert intercept.
pub trait RootStorageListener<R: Resource>: 'static {
    /// List change.
    fn changed(&mut self, change: &jos_resource::OperationResult<R>);
    /// Intercept before insert. Return amount consumed (not inserted into storage).
    fn before_insert(&mut self, _resource: &R, _amount: i64) -> i64 {
        0
    }
    /// After insert. Return amount reserved from remaining.
    fn after_insert(&mut self, _resource: &R, _amount: i64) -> i64 {
        0
    }
}

/// Network-facing storage entry point.
pub trait RootStorage<R: Resource>: Storage<R> {
    /// Amount of `resource`.
    fn get(&self, resource: &R) -> i64;
    /// Whether `resource` is stored.
    fn contains(&self, resource: &R) -> bool;
    /// Add a source.
    fn add_source(&mut self, source: StorageHandle<R>);
    /// Remove a source.
    fn remove_source(&mut self, source: &StorageHandle<R>);
    /// Re-sort sources.
    fn sort_sources(&mut self);
    /// Whether any source matches.
    fn has_source(&self, matcher: &dyn Fn(&StorageHandle<R>) -> bool) -> bool;
}

struct ListenerSlot<R: Resource> {
    id: u64,
    listener: Box<dyn RootStorageListener<R>>,
}

/// Root storage implementation.
pub struct RootStorageImpl<R: Resource> {
    storage: CompositeStorageImpl<R>,
    listeners: Vec<ListenerSlot<R>>,
    next_listener_id: u64,
}

impl<R: Resource> Default for RootStorageImpl<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Resource> RootStorageImpl<R> {
    /// Empty root.
    #[must_use]
    pub fn new() -> Self {
        Self::with_list(MutableResourceList::create())
    }

    /// Root over `list`.
    #[must_use]
    pub fn with_list(list: MutableResourceList<R>) -> Self {
        // Composite owns its own copy of the list internally; we keep a clone handle
        // of a *shared* list by constructing composite from the same list instance.
        // CompositeStorageImpl copies the list into its inner; listeners watch via
        // insert/extract on the composite (which updates that inner list).
        Self {
            storage: CompositeStorageImpl::with_list(list),
            listeners: Vec::new(),
            next_listener_id: 1,
        }
    }

    /// Register a listener. Returns an id for [`remove_listener`](Self::remove_listener).
    pub fn add_listener(&mut self, listener: Box<dyn RootStorageListener<R>>) -> u64 {
        let id = self.next_listener_id;
        self.next_listener_id += 1;
        self.listeners.push(ListenerSlot { id, listener });
        id
    }

    /// Remove a listener by id.
    pub fn remove_listener(&mut self, id: u64) {
        self.listeners.retain(|l| l.id != id);
    }

    fn notify_changed(&mut self, change: &jos_resource::OperationResult<R>) {
        for slot in &mut self.listeners {
            slot.listener.changed(change);
        }
    }
}

impl<R: Resource> RootStorage<R> for RootStorageImpl<R> {
    fn get(&self, resource: &R) -> i64 {
        // Amount is the composite cache.
        self.storage
            .get_all()
            .into_iter()
            .find(|ra| ra.resource == *resource)
            .map(|ra| ra.amount)
            .unwrap_or(0)
    }

    fn contains(&self, resource: &R) -> bool {
        self.get(resource) > 0
    }

    fn add_source(&mut self, source: StorageHandle<R>) {
        self.storage.add_source(source);
    }

    fn remove_source(&mut self, source: &StorageHandle<R>) {
        self.storage.remove_source(source);
    }

    fn sort_sources(&mut self) {
        self.storage.sort_sources();
    }

    fn has_source(&self, matcher: &dyn Fn(&StorageHandle<R>) -> bool) -> bool {
        self.storage.sources().iter().any(matcher)
    }
}

impl<R: Resource> Storage<R> for RootStorageImpl<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let before = RootStorage::get(self, resource);
        let extracted = self.storage.extract(resource, amount, action, actor);
        if action.is_execute() && extracted > 0 {
            let after = RootStorage::get(self, resource);
            let change = jos_resource::OperationResult {
                resource: resource.clone(),
                amount: after,
                change: after - before,
                available: after > 0,
            };
            self.notify_changed(&change);
        }
        extracted
    }

    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let mut total_intercepted = 0i64;
        if action.is_execute() {
            for slot in &mut self.listeners {
                let available = amount - total_intercepted;
                let intercepted = slot.listener.before_insert(resource, available);
                if intercepted > available || intercepted < 0 {
                    panic!("Intercepted {intercepted} while {available} was available");
                }
                total_intercepted += intercepted;
                if total_intercepted == amount {
                    return total_intercepted;
                }
            }
        }
        let inserted = self
            .storage
            .insert(resource, amount - total_intercepted, action, actor);
        if inserted > 0 && action.is_execute() {
            let after = RootStorage::get(self, resource);
            let change = jos_resource::OperationResult {
                resource: resource.clone(),
                amount: after,
                change: inserted,
                available: true,
            };
            self.notify_changed(&change);
            notify_after_insert(&mut self.listeners, resource, inserted);
        }
        inserted + total_intercepted
    }

    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.storage.get_all()
    }

    fn get_stored(&self) -> i64 {
        self.storage.get_stored()
    }

    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: ActorId,
    ) -> Option<TrackedResource> {
        self.storage
            .find_tracked_resource_by_actor_type(resource, actor_type)
    }
}

fn notify_after_insert<R: Resource>(
    listeners: &mut [ListenerSlot<R>],
    resource: &R,
    inserted: i64,
) {
    let mut available = inserted;
    for slot in listeners {
        let reserved = slot.listener.after_insert(resource, available);
        if reserved > available || reserved < 0 {
            panic!("Reserved {reserved} while {available} was available");
        }
        available -= reserved;
        if available == 0 {
            return;
        }
    }
}

impl<R: Resource> RootStorageImpl<R> {
    /// Expose the inner composite (tests / network storage component).
    #[must_use]
    pub fn composite(&self) -> CompositeStorageImpl<R> {
        self.storage.clone()
    }
}
