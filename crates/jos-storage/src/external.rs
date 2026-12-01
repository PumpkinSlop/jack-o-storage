//! External storage, matching RS2 `ExternalStorage`.

use jos_core::Action;
use jos_resource::{MutableResourceList, Resource, ResourceAmount, ResourceList};

use crate::actor::Actor;
use crate::composite::{Amount, ParentHooks, StorageHandle};
use crate::storage::Storage;

/// Iterator-style view of an external inventory.
pub trait ExternalStorageProvider<R: Resource>: Storage<R> {
    /// Snapshot of currently visible resources.
    fn snapshot(&self) -> Vec<ResourceAmount<R>>;
}

/// Called before change detection after an execute.
pub trait ExternalStorageListener<R: Resource> {
    /// About to detect changes for `resource` caused by `actor`.
    fn before_detect_changes(&mut self, resource: &R, actor: &dyn Actor);
}

/// External inventory exposed as a composite-aware storage.
pub struct ExternalStorage<R: Resource> {
    provider: StorageHandle<R>,
    snapshot_fn: Box<dyn Fn(&dyn Storage<R>) -> Vec<ResourceAmount<R>>>,
    parents: Vec<ParentHooks<R>>,
    cache: MutableResourceList<R>,
    listener: Box<dyn ExternalStorageListener<R>>,
}

impl<R: Resource> ExternalStorage<R> {
    /// Wrap a provider. `snapshot_fn` reads the provider's visible contents.
    pub fn new(
        provider: StorageHandle<R>,
        snapshot_fn: Box<dyn Fn(&dyn Storage<R>) -> Vec<ResourceAmount<R>>>,
        listener: Box<dyn ExternalStorageListener<R>>,
    ) -> Self {
        Self {
            provider,
            snapshot_fn,
            parents: Vec::new(),
            cache: MutableResourceList::create(),
            listener,
        }
    }

    /// Convenience: snapshot via [`Storage::get_all`].
    pub fn wrapping(
        provider: StorageHandle<R>,
        listener: Box<dyn ExternalStorageListener<R>>,
    ) -> Self {
        Self::new(provider, Box::new(|s| s.get_all()), listener)
    }

    /// Detect external changes and update the composite cache.
    pub fn detect_changes(&mut self) -> bool {
        let updated = self.build_cache();
        let mut has_changes = self.detect_complete_removals(&updated);
        has_changes |= self.detect_additions_and_partial_removals(&updated);
        has_changes
    }

    fn build_cache(&self) -> MutableResourceList<R> {
        let mut list = MutableResourceList::create();
        let provider = self.provider.borrow();
        for ra in (self.snapshot_fn)(&*provider) {
            list.add(ra.resource, ra.amount);
        }
        list
    }

    fn detect_complete_removals(&mut self, updated: &MutableResourceList<R>) -> bool {
        let removed: Vec<R> = self
            .cache
            .get_all()
            .into_iter()
            .filter(|r| !updated.contains(r))
            .collect();
        for r in &removed {
            self.remove_from_cache(r);
        }
        !removed.is_empty()
    }

    fn detect_additions_and_partial_removals(&mut self, updated: &MutableResourceList<R>) -> bool {
        let mut has_changes = false;
        for resource in updated.get_all() {
            let amount_new = ResourceList::get(updated, &resource);
            let amount_old = ResourceList::get(&self.cache, &resource);
            if amount_old == 0 {
                self.add_to_cache(&resource, amount_new);
                has_changes = true;
            } else {
                has_changes |= self.detect_potential_difference(&resource, amount_new, amount_old);
            }
        }
        has_changes
    }

    fn detect_potential_difference(
        &mut self,
        resource: &R,
        amount_new: i64,
        amount_old: i64,
    ) -> bool {
        let diff = amount_new - amount_old;
        if diff > 0 {
            self.add_to_cache(resource, diff);
            true
        } else if diff < 0 {
            self.remove_from_cache_amount(resource, diff.abs());
            true
        } else {
            false
        }
    }

    fn add_to_cache(&mut self, resource: &R, amount: i64) {
        self.cache.add(resource.clone(), amount);
        for p in &self.parents {
            p.add_to_cache(resource, amount);
        }
    }

    fn remove_from_cache(&mut self, resource: &R) {
        let amount = ResourceList::get(&self.cache, resource);
        self.remove_from_cache_amount(resource, amount);
    }

    fn remove_from_cache_amount(&mut self, resource: &R, amount: i64) {
        self.cache.remove(resource, amount);
        for p in &self.parents {
            p.remove_from_cache(resource, amount);
        }
    }
}

impl<R: Resource> Storage<R> for ExternalStorage<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let extracted = self
            .provider
            .borrow_mut()
            .extract(resource, amount, action, actor);
        if action.is_execute() && extracted > 0 {
            self.listener.before_detect_changes(resource, actor);
            self.detect_changes();
        }
        extracted
    }

    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        let inserted = self
            .provider
            .borrow_mut()
            .insert(resource, amount, action, actor);
        if action.is_execute() && inserted > 0 {
            self.listener.before_detect_changes(resource, actor);
            self.detect_changes();
        }
        inserted
    }

    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.cache.copy_state()
    }

    fn get_stored(&self) -> i64 {
        self.get_all().iter().map(|ra| ra.amount).sum()
    }

    fn on_added_into_composite(&mut self, parent: ParentHooks<R>) {
        self.parents.push(parent);
    }

    fn on_removed_from_composite(&mut self, parent: &ParentHooks<R>) {
        self.parents.retain(|p| p != parent);
    }

    fn composite_insert(
        &mut self,
        resource: &R,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> Option<Amount> {
        let inserted = self.insert(resource, amount, action, actor);
        Some(Amount {
            amount: inserted,
            amount_for_list: 0,
        })
    }

    fn composite_extract(
        &mut self,
        resource: &R,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> Option<Amount> {
        let extracted = self.extract(resource, amount, action, actor);
        Some(Amount {
            amount: extracted,
            amount_for_list: 0,
        })
    }
}

/// No-op listener.
pub struct NoopExternalListener;

impl<R: Resource> ExternalStorageListener<R> for NoopExternalListener {
    fn before_detect_changes(&mut self, _resource: &R, _actor: &dyn Actor) {}
}
