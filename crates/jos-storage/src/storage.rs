//! Storage trait and in-memory implementation, matching RS2 `Storage` / `StorageImpl`.

use jos_core::Action;
use jos_resource::{MutableResourceList, Resource, ResourceAmount, ResourceList};

use crate::actor::Actor;
use crate::tracked::TrackedResource;

/// Read-only contents.
#[allow(dead_code)]
pub trait StorageView<R: Resource> {
    /// All stored amounts.
    fn get_all(&self) -> Vec<ResourceAmount<R>>;
    /// Total stored amount.
    fn get_stored(&self) -> i64;
}

/// Insert destination.
#[allow(dead_code)]
pub trait InsertableStorage<R: Resource> {
    /// Insert `amount` of `resource`. Returns inserted count.
    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64;
}

/// Extract source.
#[allow(dead_code)]
pub trait ExtractableStorage<R: Resource> {
    /// Extract up to `amount` of `resource`. Returns extracted count.
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64;
}

/// Combined storage surface plus optional composite/tracked/priority hooks.
pub trait Storage<R: Resource>: 'static {
    /// Extract.
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64;
    /// Insert.
    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64;
    /// Contents.
    fn get_all(&self) -> Vec<ResourceAmount<R>>;
    /// Total stored.
    fn get_stored(&self) -> i64;

    /// Insert priority (higher first). Default 0.
    fn insert_priority(&self) -> i32 {
        0
    }
    /// Extract priority (higher first). Default 0.
    fn extract_priority(&self) -> i32 {
        0
    }

    /// Tracked resource for an actor type, if this storage tracks.
    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: crate::actor::ActorId,
    ) -> Option<TrackedResource> {
        let _ = (resource, actor_type);
        None
    }

    /// Capacity if this is a limited storage.
    fn capacity(&self) -> Option<i64> {
        None
    }

    /// Composite-aware insert. `None` means "not composite-aware; use [`insert`](Self::insert)".
    fn composite_insert(
        &mut self,
        resource: &R,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> Option<crate::composite::Amount> {
        let _ = (resource, amount, action, actor);
        None
    }

    /// Composite-aware extract. `None` means "not composite-aware".
    fn composite_extract(
        &mut self,
        resource: &R,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> Option<crate::composite::Amount> {
        let _ = (resource, amount, action, actor);
        None
    }

    /// Nested composite contains `other` (pointer identity of handles is checked by caller).
    fn contains_nested(&self, _other: &crate::composite::StorageHandle<R>) -> bool {
        false
    }

    /// Called when this storage is added into a composite.
    fn on_added_into_composite(&mut self, _parent: crate::composite::ParentHooks<R>) {}

    /// Called when this storage is removed from a composite.
    fn on_removed_from_composite(&mut self, _parent: &crate::composite::ParentHooks<R>) {}
}

/// In-memory storage backed by a resource list.
#[derive(Clone)]
pub struct StorageImpl<R: Resource> {
    list: MutableResourceList<R>,
    stored: i64,
}

impl<R: Resource> Default for StorageImpl<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Resource> StorageImpl<R> {
    /// Empty storage.
    #[must_use]
    pub fn new() -> Self {
        Self {
            list: MutableResourceList::create(),
            stored: 0,
        }
    }

    /// Wrap an existing list. `stored` is the sum of the list.
    #[must_use]
    pub fn with_list(list: MutableResourceList<R>) -> Self {
        let stored = list.copy_state().iter().map(|ra| ra.amount).sum();
        Self { list, stored }
    }
}

impl<R: Resource> Storage<R> for StorageImpl<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, _actor: &dyn Actor) -> i64 {
        ResourceAmount::validate(resource, amount);
        let available = ResourceList::get(&self.list, resource);
        if available == 0 {
            return 0;
        }
        let max_extract = available.min(amount);
        if action.is_execute() {
            self.list.remove(resource, max_extract);
            self.stored -= max_extract;
        }
        max_extract
    }

    fn insert(&mut self, resource: &R, amount: i64, action: Action, _actor: &dyn Actor) -> i64 {
        ResourceAmount::validate(resource, amount);
        if action.is_execute() {
            self.stored += amount;
            self.list.add(resource.clone(), amount);
        }
        amount
    }

    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.list.copy_state()
    }

    fn get_stored(&self) -> i64 {
        self.stored
    }
}

/// Storage that always returns 0.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopStorage;

impl<R: Resource> Storage<R> for NoopStorage {
    fn extract(&mut self, _resource: &R, _amount: i64, _action: Action, _actor: &dyn Actor) -> i64 {
        0
    }
    fn insert(&mut self, _resource: &R, _amount: i64, _action: Action, _actor: &dyn Actor) -> i64 {
        0
    }
    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        Vec::new()
    }
    fn get_stored(&self) -> i64 {
        0
    }
}

impl<R: Resource, T: Storage<R> + ?Sized> Storage<R> for std::rc::Rc<std::cell::RefCell<T>> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        self.borrow_mut().extract(resource, amount, action, actor)
    }
    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        self.borrow_mut().insert(resource, amount, action, actor)
    }
    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.borrow().get_all()
    }
    fn get_stored(&self) -> i64 {
        self.borrow().get_stored()
    }
    fn insert_priority(&self) -> i32 {
        self.borrow().insert_priority()
    }
    fn extract_priority(&self) -> i32 {
        self.borrow().extract_priority()
    }
    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: crate::actor::ActorId,
    ) -> Option<TrackedResource> {
        self.borrow()
            .find_tracked_resource_by_actor_type(resource, actor_type)
    }
    fn capacity(&self) -> Option<i64> {
        self.borrow().capacity()
    }
    fn composite_insert(
        &mut self,
        resource: &R,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> Option<crate::composite::Amount> {
        self.borrow_mut()
            .composite_insert(resource, amount, action, actor)
    }
    fn composite_extract(
        &mut self,
        resource: &R,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> Option<crate::composite::Amount> {
        self.borrow_mut()
            .composite_extract(resource, amount, action, actor)
    }
    fn contains_nested(&self, other: &crate::composite::StorageHandle<R>) -> bool {
        self.borrow().contains_nested(other)
    }
    fn on_added_into_composite(&mut self, parent: crate::composite::ParentHooks<R>) {
        self.borrow_mut().on_added_into_composite(parent);
    }
    fn on_removed_from_composite(&mut self, parent: &crate::composite::ParentHooks<R>) {
        self.borrow_mut().on_removed_from_composite(parent);
    }
}
