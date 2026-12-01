//! Composite storage, priorities, matching RS2 `composite` package.

use std::cell::RefCell;
use std::rc::Rc;

use jos_core::Action;
use jos_resource::{MutableResourceList, Resource, ResourceAmount, ResourceList};

use crate::actor::{Actor, ActorId};
use crate::storage::Storage;
use crate::tracked::TrackedResource;

/// Handle sharing a storage (Java object identity ≈ `Rc` pointer).
pub type StorageHandle<R> = Rc<RefCell<dyn Storage<R>>>;

/// Wrap a concrete storage in a handle.
#[must_use]
pub fn handle<R: Resource, S: Storage<R>>(storage: S) -> StorageHandle<R> {
    Rc::new(RefCell::new(storage))
}

/// Result of a composite-aware insert/extract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount {
    /// Amount applied to the child.
    pub amount: i64,
    /// Amount to apply to the parent composite cache list.
    pub amount_for_list: i64,
}

impl Amount {
    /// Zero.
    pub const ZERO: Self = Self {
        amount: 0,
        amount_for_list: 0,
    };

    /// Same amount, no list notification.
    #[must_use]
    pub const fn without_notifying_list(self) -> Self {
        Self {
            amount: self.amount,
            amount_for_list: 0,
        }
    }
}

/// Callbacks a child uses to notify its parent composite.
#[derive(Clone)]
pub struct ParentHooks<R: Resource> {
    add_to_cache: Rc<dyn Fn(&R, i64)>,
    remove_from_cache: Rc<dyn Fn(&R, i64)>,
    on_source_added: Rc<dyn Fn(StorageHandle<R>)>,
    on_source_removed: Rc<dyn Fn(StorageHandle<R>)>,
    id: usize,
}

impl<R: Resource> ParentHooks<R> {
    /// Notify parent cache of an addition.
    pub fn add_to_cache(&self, resource: &R, amount: i64) {
        (self.add_to_cache)(resource, amount);
    }
    /// Notify parent cache of a removal.
    pub fn remove_from_cache(&self, resource: &R, amount: i64) {
        (self.remove_from_cache)(resource, amount);
    }
    /// A nested source was added.
    pub fn on_source_added_to_child(&self, source: StorageHandle<R>) {
        (self.on_source_added)(source);
    }
    /// A nested source was removed.
    pub fn on_source_removed_from_child(&self, source: StorageHandle<R>) {
        (self.on_source_removed)(source);
    }
}

impl<R: Resource> PartialEq for ParentHooks<R> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Marker for storages that participate in a composite (RS2 `CompositeAwareChild`).
pub trait CompositeAwareChild<R: Resource>: Storage<R> {}

/// Parent composite API (RS2 `ParentComposite`).
pub trait ParentComposite<R: Resource> {
    /// Nested source added.
    fn on_source_added_to_child(&mut self, source: StorageHandle<R>);
    /// Nested source removed.
    fn on_source_removed_from_child(&mut self, source: &StorageHandle<R>);
    /// Cache insert.
    fn add_to_cache(&mut self, resource: &R, amount: i64);
    /// Cache remove.
    fn remove_from_cache(&mut self, resource: &R, amount: i64);
}

/// Priority provider.
pub trait PriorityProvider {
    /// Higher = insert first.
    fn insert_priority(&self) -> i32;
    /// Higher = extract first.
    fn extract_priority(&self) -> i32;
}

/// Proxy storage with insert/extract priorities.
pub struct PriorityStorage<R: Resource> {
    delegate: StorageHandle<R>,
    insert_priority: i32,
    extract_priority: i32,
}

impl<R: Resource> PriorityStorage<R> {
    /// Wrap `delegate`.
    #[must_use]
    pub fn of(delegate: StorageHandle<R>, insert_priority: i32, extract_priority: i32) -> Self {
        Self {
            delegate,
            insert_priority,
            extract_priority,
        }
    }

    /// Set insert priority.
    pub fn set_insert_priority(&mut self, insert_priority: i32) {
        self.insert_priority = insert_priority;
    }

    /// Set extract priority.
    pub fn set_extract_priority(&mut self, extract_priority: i32) {
        self.extract_priority = extract_priority;
    }
}

impl<R: Resource> Storage<R> for PriorityStorage<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        self.delegate
            .borrow_mut()
            .extract(resource, amount, action, actor)
    }
    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        self.delegate
            .borrow_mut()
            .insert(resource, amount, action, actor)
    }
    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.delegate.borrow().get_all()
    }
    fn get_stored(&self) -> i64 {
        self.delegate.borrow().get_stored()
    }
    fn insert_priority(&self) -> i32 {
        self.insert_priority
    }
    fn extract_priority(&self) -> i32 {
        self.extract_priority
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
        self.delegate.borrow().capacity()
    }
}

/// Composite storage API.
pub trait CompositeStorage<R: Resource>: Storage<R> {
    /// Re-sort sources by priority.
    fn sort_sources(&mut self);
    /// Add a source and re-sort.
    fn add_source(&mut self, source: StorageHandle<R>);
    /// Remove a source.
    fn remove_source(&mut self, source: &StorageHandle<R>);
    /// Current sources (insert-priority order).
    fn sources(&self) -> Vec<StorageHandle<R>>;
    /// Drop every source.
    fn clear_sources(&mut self);
}

struct CompositeInner<R: Resource> {
    insert_sources: Vec<StorageHandle<R>>,
    extract_sources: Vec<StorageHandle<R>>,
    list: MutableResourceList<R>,
    parents: Vec<ParentHooks<R>>,
}

/// Composite storage implementation.
pub struct CompositeStorageImpl<R: Resource> {
    inner: Rc<RefCell<CompositeInner<R>>>,
    hooks_id: usize,
}

impl<R: Resource> Clone for CompositeStorageImpl<R> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            hooks_id: self.hooks_id,
        }
    }
}

impl<R: Resource> CompositeStorageImpl<R> {
    /// Empty composite over a new list.
    #[must_use]
    pub fn new() -> Self {
        Self::with_list(MutableResourceList::create())
    }

    /// Composite with a backing list.
    #[must_use]
    pub fn with_list(list: MutableResourceList<R>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(CompositeInner {
                insert_sources: Vec::new(),
                extract_sources: Vec::new(),
                list,
                parents: Vec::new(),
            })),
            hooks_id: {
                use std::sync::atomic::{AtomicUsize, Ordering};
                static NEXT: AtomicUsize = AtomicUsize::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
        }
    }

    fn hooks(&self) -> ParentHooks<R> {
        let inner = self.inner.clone();
        let inner_added = inner.clone();
        let inner_removed = inner.clone();
        let inner_add = inner.clone();
        let inner_remove = inner;
        ParentHooks {
            add_to_cache: Rc::new(move |r: &R, amt: i64| {
                inner_add.borrow_mut().list.add(r.clone(), amt);
            }),
            remove_from_cache: Rc::new(move |r: &R, amt: i64| {
                inner_remove.borrow_mut().list.remove(r, amt);
            }),
            on_source_added: Rc::new(move |source: StorageHandle<R>| {
                let all = source.borrow().get_all();
                let mut g = inner_added.borrow_mut();
                for ra in all {
                    g.list.add(ra.resource, ra.amount);
                }
            }),
            on_source_removed: Rc::new(move |source: StorageHandle<R>| {
                let all = source.borrow().get_all();
                let mut g = inner_removed.borrow_mut();
                for ra in all {
                    g.list.remove(&ra.resource, ra.amount);
                }
            }),
            id: self.hooks_id,
        }
    }

    fn sort_sources_inner(inner: &mut CompositeInner<R>) {
        inner.insert_sources.sort_by(|a, b| {
            b.borrow()
                .insert_priority()
                .cmp(&a.borrow().insert_priority())
        });
        inner.extract_sources.sort_by(|a, b| {
            b.borrow()
                .extract_priority()
                .cmp(&a.borrow().extract_priority())
        });
    }

    /// Pointer-identity handle to this composite as a [`Storage`].
    #[must_use]
    pub fn handle(&self) -> StorageHandle<R> {
        Rc::new(RefCell::new(self.clone()))
    }
}

impl<R: Resource> Default for CompositeStorageImpl<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Resource> CompositeStorage<R> for CompositeStorageImpl<R> {
    fn sort_sources(&mut self) {
        Self::sort_sources_inner(&mut self.inner.borrow_mut());
    }

    fn add_source(&mut self, source: StorageHandle<R>) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.insert_sources.push(source.clone());
            inner.extract_sources.push(source.clone());
            Self::sort_sources_inner(&mut inner);
            for ra in source.borrow().get_all() {
                inner.list.add(ra.resource, ra.amount);
            }
            let parents = inner.parents.clone();
            drop(inner);
            for parent in parents {
                parent.on_source_added_to_child(source.clone());
            }
        }
        source.borrow_mut().on_added_into_composite(self.hooks());
    }

    fn remove_source(&mut self, source: &StorageHandle<R>) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.insert_sources.retain(|s| !Rc::ptr_eq(s, source));
            inner.extract_sources.retain(|s| !Rc::ptr_eq(s, source));
            for ra in source.borrow().get_all() {
                inner.list.remove(&ra.resource, ra.amount);
            }
            let parents = inner.parents.clone();
            drop(inner);
            for parent in parents {
                parent.on_source_removed_from_child(source.clone());
            }
        }
        source.borrow_mut().on_removed_from_composite(&self.hooks());
    }

    fn sources(&self) -> Vec<StorageHandle<R>> {
        self.source_handles()
    }

    fn clear_sources(&mut self) {
        let sources: Vec<_> = self.inner.borrow().insert_sources.clone();
        for s in sources {
            self.remove_source(&s);
        }
    }
}

impl<R: Resource> CompositeStorageImpl<R> {
    /// Snapshot of insert sources.
    #[must_use]
    pub fn source_handles(&self) -> Vec<StorageHandle<R>> {
        self.inner.borrow().insert_sources.clone()
    }

    /// True if `storage` is a nested composite-aware child of this composite.
    #[must_use]
    pub fn contains_storage(&self, storage: &StorageHandle<R>) -> bool {
        for source in &self.inner.borrow().insert_sources {
            if source.borrow().contains_nested(storage) {
                return true;
            }
        }
        false
    }
}

impl<R: Resource> Storage<R> for CompositeStorageImpl<R> {
    fn extract(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        ResourceAmount::validate(resource, amount);
        let mut remaining = amount;
        let mut to_remove_from_list = 0i64;
        let sources = self.inner.borrow().extract_sources.clone();
        for source in sources {
            let mut src = source.borrow_mut();
            if let Some(extracted) = src.composite_extract(resource, remaining, action, actor) {
                remaining -= extracted.amount;
                to_remove_from_list += extracted.amount_for_list;
            } else {
                let extracted = src.extract(resource, remaining, action, actor);
                remaining -= extracted;
                to_remove_from_list += extracted;
            }
            drop(src);
            if remaining == 0 {
                break;
            }
        }
        let extracted = amount - remaining;
        if action.is_execute() && to_remove_from_list > 0 {
            self.inner
                .borrow_mut()
                .list
                .remove(resource, to_remove_from_list);
        }
        extracted
    }

    fn insert(&mut self, resource: &R, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        ResourceAmount::validate(resource, amount);
        let mut inserted = 0i64;
        let mut to_insert_into_list = 0i64;
        let sources = self.inner.borrow().insert_sources.clone();
        for source in sources {
            let mut src = source.borrow_mut();
            if let Some(amt) = src.composite_insert(resource, amount - inserted, action, actor) {
                inserted += amt.amount;
                to_insert_into_list += amt.amount_for_list;
            } else {
                let amt = src.insert(resource, amount - inserted, action, actor);
                inserted += amt;
                to_insert_into_list += amt;
            }
            drop(src);
            if inserted == amount {
                break;
            }
        }
        if action.is_execute() && to_insert_into_list > 0 {
            self.inner
                .borrow_mut()
                .list
                .add(resource.clone(), to_insert_into_list);
        }
        inserted
    }

    fn get_all(&self) -> Vec<ResourceAmount<R>> {
        self.inner.borrow().list.copy_state()
    }

    fn get_stored(&self) -> i64 {
        self.inner
            .borrow()
            .insert_sources
            .iter()
            .map(|s| s.borrow().get_stored())
            .sum()
    }

    fn find_tracked_resource_by_actor_type(
        &self,
        resource: &R,
        actor_type: ActorId,
    ) -> Option<TrackedResource> {
        self.inner
            .borrow()
            .insert_sources
            .iter()
            .filter_map(|s| {
                s.borrow()
                    .find_tracked_resource_by_actor_type(resource, actor_type)
            })
            .max_by_key(|t| t.time)
    }

    fn on_added_into_composite(&mut self, parent: ParentHooks<R>) {
        self.inner.borrow_mut().parents.push(parent);
    }

    fn on_removed_from_composite(&mut self, parent: &ParentHooks<R>) {
        self.inner.borrow_mut().parents.retain(|p| p != parent);
    }

    fn composite_insert(
        &mut self,
        _resource: &R,
        _amount: i64,
        _action: Action,
        _actor: &dyn Actor,
    ) -> Option<Amount> {
        // RS2 `CompositeStorageImpl` implements `CompositeAwareChild` but
        // `compositeInsert` throws. Disk-drive `ExposedStorage` is *not*
        // `CompositeAwareChild`, so the parent uses ordinary `insert`.
        // Returning `None` matches that nested-composite path.
        None
    }

    fn composite_extract(
        &mut self,
        _resource: &R,
        _amount: i64,
        _action: Action,
        _actor: &dyn Actor,
    ) -> Option<Amount> {
        None
    }

    fn contains_nested(&self, other: &StorageHandle<R>) -> bool {
        self.contains_storage(other)
    }
}
