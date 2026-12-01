//! Resource lists, matching RS2 `ResourceList` / `MutableResourceListImpl`.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use jos_core::CoreValidations;

use crate::amount::{Resource, ResourceAmount};

/// Read-only view of stored resources.
pub trait ResourceList<R: Resource> {
    /// Copy of every stored amount.
    fn copy_state(&self) -> Vec<ResourceAmount<R>>;
    /// Set of stored resource identities.
    fn get_all(&self) -> Vec<R>;
    /// Amount of `resource`, or 0.
    fn get(&self, resource: &R) -> i64;
    /// Whether `resource` is stored.
    fn contains(&self, resource: &R) -> bool;
    /// Whether the list is empty.
    fn is_empty(&self) -> bool;
}

/// Result of an add/remove, matching RS2 `OperationResult`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationResult<R: Resource> {
    /// Resource affected.
    pub resource: R,
    /// Amount now stored (0 if removed).
    pub amount: i64,
    /// Signed delta.
    pub change: i64,
    /// Still present after the operation.
    pub available: bool,
}

/// Hash vs insertion-order map backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderMode {
    /// `HashMap` (RS2 `MutableResourceListImpl.create()`).
    Hash,
    /// Insertion-order (RS2 `orderPreserving()`).
    Preserve,
}

/// In-memory mutable list.
#[derive(Clone)]
pub struct MutableResourceList<R: Resource> {
    entries: Entries<R>,
}

#[derive(Clone)]
enum Entries<R: Resource> {
    Hash(HashMap<R, i64>),
    Ordered(IndexMap<R, i64>),
}

impl<R: Resource> MutableResourceList<R> {
    /// Unordered list (RS2 `create()`).
    #[must_use]
    pub fn create() -> Self {
        Self {
            entries: Entries::Hash(HashMap::new()),
        }
    }

    /// Insertion-order list (RS2 `orderPreserving()`).
    #[must_use]
    pub fn order_preserving() -> Self {
        Self {
            entries: Entries::Ordered(IndexMap::new()),
        }
    }

    fn get_amount(&self, resource: &R) -> Option<i64> {
        match &self.entries {
            Entries::Hash(m) => m.get(resource).copied(),
            Entries::Ordered(m) => m.get(resource).copied(),
        }
    }

    fn insert_amount(&mut self, resource: R, amount: i64) {
        match &mut self.entries {
            Entries::Hash(m) => {
                m.insert(resource, amount);
            }
            Entries::Ordered(m) => {
                m.insert(resource, amount);
            }
        }
    }

    fn remove_key(&mut self, resource: &R) {
        match &mut self.entries {
            Entries::Hash(m) => {
                m.remove(resource);
            }
            Entries::Ordered(m) => {
                m.shift_remove(resource);
            }
        }
    }

    fn keys(&self) -> Vec<R> {
        match &self.entries {
            Entries::Hash(m) => m.keys().cloned().collect(),
            Entries::Ordered(m) => m.keys().cloned().collect(),
        }
    }

    fn iter_amounts(&self) -> Vec<(R, i64)> {
        match &self.entries {
            Entries::Hash(m) => m.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            Entries::Ordered(m) => m.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        }
    }

    fn clear_entries(&mut self) {
        match &mut self.entries {
            Entries::Hash(m) => m.clear(),
            Entries::Ordered(m) => m.clear(),
        }
    }

    fn is_empty_entries(&self) -> bool {
        match &self.entries {
            Entries::Hash(m) => m.is_empty(),
            Entries::Ordered(m) => m.is_empty(),
        }
    }

    /// Add `amount` (> 0) of `resource`.
    pub fn add(&mut self, resource: R, amount: i64) -> OperationResult<R> {
        ResourceAmount::validate(&resource, amount);
        if let Some(existing) = self.get_amount(&resource) {
            CoreValidations::validate_larger_than_zero(
                amount,
                "Amount to increment must be larger than 0",
            );
            let new_amount = existing + amount;
            self.insert_amount(resource.clone(), new_amount);
            OperationResult {
                resource,
                amount: new_amount,
                change: amount,
                available: true,
            }
        } else {
            self.insert_amount(resource.clone(), amount);
            OperationResult {
                resource,
                amount,
                change: amount,
                available: true,
            }
        }
    }

    /// Add a [`ResourceAmount`].
    pub fn add_amount(&mut self, amount: ResourceAmount<R>) -> OperationResult<R> {
        self.add(amount.resource, amount.amount)
    }

    /// Remove up to `amount` of `resource`. `None` if the resource is absent.
    pub fn remove(&mut self, resource: &R, amount: i64) -> Option<OperationResult<R>> {
        ResourceAmount::validate(resource, amount);
        let existing = self.get_amount(resource)?;
        if existing - amount <= 0 {
            self.remove_key(resource);
            Some(OperationResult {
                resource: resource.clone(),
                amount: 0,
                change: -existing,
                available: false,
            })
        } else {
            CoreValidations::validate_larger_than_zero(
                amount,
                "Amount to decrement must be larger than 0",
            );
            CoreValidations::validate_larger_than_zero(
                existing - amount,
                "Cannot decrement, amount will be zero or negative",
            );
            let new_amount = existing - amount;
            self.insert_amount(resource.clone(), new_amount);
            Some(OperationResult {
                resource: resource.clone(),
                amount: new_amount,
                change: -amount,
                available: true,
            })
        }
    }

    /// Remove a [`ResourceAmount`].
    pub fn remove_amount(&mut self, amount: &ResourceAmount<R>) -> Option<OperationResult<R>> {
        self.remove(&amount.resource, amount.amount)
    }

    /// Drop every entry.
    pub fn clear(&mut self) {
        self.clear_entries();
    }

    /// Independent copy.
    #[must_use]
    pub fn copy(&self) -> Self {
        Self {
            entries: self.entries.clone(),
        }
    }
}

impl<R: Resource> ResourceList<R> for MutableResourceList<R> {
    fn copy_state(&self) -> Vec<ResourceAmount<R>> {
        self.iter_amounts()
            .into_iter()
            .map(|(resource, amount)| ResourceAmount { resource, amount })
            .collect()
    }

    fn get_all(&self) -> Vec<R> {
        self.keys()
    }

    fn get(&self, resource: &R) -> i64 {
        self.get_amount(resource).unwrap_or(0)
    }

    fn contains(&self, resource: &R) -> bool {
        self.get_amount(resource).is_some()
    }

    fn is_empty(&self) -> bool {
        self.is_empty_entries()
    }
}

impl<R: Resource> std::fmt::Debug for MutableResourceList<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.entries {
            Entries::Hash(m) => write!(f, "{m:?}"),
            Entries::Ordered(m) => write!(f, "{m:?}"),
        }
    }
}

/// Listener invoked after mutations performed *through this wrapper*.
pub trait ResourceListListener<R: Resource> {
    /// A change occurred.
    fn changed(&mut self, change: &OperationResult<R>);
}

/// List that notifies listeners (RS2 `ListenableResourceList`).
pub struct ListenableResourceList<R: Resource> {
    delegate: MutableResourceList<R>,
    listeners: Vec<Box<dyn ResourceListListener<R>>>,
}

impl<R: Resource> ListenableResourceList<R> {
    /// Wrap a backing list.
    #[must_use]
    pub fn new(delegate: MutableResourceList<R>) -> Self {
        Self {
            delegate,
            listeners: Vec::new(),
        }
    }

    /// Register a listener.
    pub fn add_listener(&mut self, listener: Box<dyn ResourceListListener<R>>) {
        self.listeners.push(listener);
    }

    /// Remove all listeners (identity of boxed listeners is not comparable).
    pub fn clear_listeners(&mut self) {
        self.listeners.clear();
    }

    /// Add through the wrapper and notify.
    pub fn add(&mut self, resource: R, amount: i64) -> OperationResult<R> {
        let result = self.delegate.add(resource, amount);
        for listener in &mut self.listeners {
            listener.changed(&result);
        }
        result
    }

    /// Remove through the wrapper and notify if successful.
    pub fn remove(&mut self, resource: &R, amount: i64) -> Option<OperationResult<R>> {
        let result = self.delegate.remove(resource, amount)?;
        for listener in &mut self.listeners {
            listener.changed(&result);
        }
        Some(result)
    }

    /// Borrow the backing list.
    #[must_use]
    pub fn inner(&self) -> &MutableResourceList<R> {
        &self.delegate
    }

    /// Mutably borrow the backing list (does *not* notify).
    pub fn inner_mut(&mut self) -> &mut MutableResourceList<R> {
        &mut self.delegate
    }
}

impl<R: Resource> ResourceList<R> for ListenableResourceList<R> {
    fn copy_state(&self) -> Vec<ResourceAmount<R>> {
        self.delegate.copy_state()
    }
    fn get_all(&self) -> Vec<R> {
        self.delegate.get_all()
    }
    fn get(&self, resource: &R) -> i64 {
        self.delegate.get(resource)
    }
    fn contains(&self, resource: &R) -> bool {
        self.delegate.contains(resource)
    }
    fn is_empty(&self) -> bool {
        self.delegate.is_empty()
    }
}

/// Lazily copy-on-write list (RS2 `LazyCopyMutableResourceList`).
pub struct LazyCopyMutableResourceList<R: Resource> {
    original: MutableResourceList<R>,
    updates: MutableResourceList<R>,
    pulled: HashSet<R>,
}

impl<R: Resource> LazyCopyMutableResourceList<R> {
    /// Wrap `original`. Mutations copy entries into `updates` on first touch.
    #[must_use]
    pub fn create(original: MutableResourceList<R>) -> Self {
        Self {
            original,
            updates: MutableResourceList::create(),
            pulled: HashSet::new(),
        }
    }

    fn pull_into_updates(&mut self, resource: &R) {
        if !self.pulled.insert(resource.clone()) {
            return;
        }
        let amount = ResourceList::get(&self.original, resource);
        if amount > 0 {
            self.updates.add(resource.clone(), amount);
        }
    }

    /// Add, pulling the original entry first.
    pub fn add(&mut self, resource: R, amount: i64) -> OperationResult<R> {
        ResourceAmount::validate(&resource, amount);
        self.pull_into_updates(&resource);
        self.updates.add(resource, amount)
    }

    /// Remove, pulling the original entry first.
    pub fn remove(&mut self, resource: &R, amount: i64) -> Option<OperationResult<R>> {
        ResourceAmount::validate(resource, amount);
        self.pull_into_updates(resource);
        self.updates.remove(resource, amount)
    }

    /// Clear by pulling every original key then clearing updates.
    pub fn clear(&mut self) {
        for key in self.original.get_all() {
            self.pulled.insert(key);
        }
        self.updates.clear();
    }

    /// Copy of this lazy list.
    #[must_use]
    pub fn copy(&self) -> Self {
        Self {
            original: self.original.copy(),
            updates: self.updates.copy(),
            pulled: self.pulled.clone(),
        }
    }
}

impl<R: Resource> ResourceList<R> for LazyCopyMutableResourceList<R> {
    fn copy_state(&self) -> Vec<ResourceAmount<R>> {
        let mut out: HashMap<R, i64> = HashMap::new();
        for ra in self.original.copy_state() {
            if !self.pulled.contains(&ra.resource) {
                out.insert(ra.resource, ra.amount);
            }
        }
        for ra in self.updates.copy_state() {
            out.insert(ra.resource, ra.amount);
        }
        out.into_iter()
            .map(|(resource, amount)| ResourceAmount { resource, amount })
            .collect()
    }

    fn get_all(&self) -> Vec<R> {
        let mut all: HashSet<R> = self.original.get_all().into_iter().collect();
        for p in &self.pulled {
            all.remove(p);
        }
        all.extend(self.updates.get_all());
        all.into_iter().collect()
    }

    fn get(&self, resource: &R) -> i64 {
        if self.pulled.contains(resource) {
            ResourceList::get(&self.updates, resource)
        } else {
            ResourceList::get(&self.original, resource)
        }
    }

    fn contains(&self, resource: &R) -> bool {
        if self.pulled.contains(resource) {
            ResourceList::contains(&self.updates, resource)
        } else {
            ResourceList::contains(&self.original, resource)
        }
    }

    fn is_empty(&self) -> bool {
        self.get_all().is_empty()
    }
}

impl<R: Resource> std::fmt::Debug for LazyCopyMutableResourceList<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} -> {:?}", self.original, self.updates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_resource::TestResource::{self, A, B, C, D};

    fn assert_state_contains(
        list: &MutableResourceList<TestResource>,
        expected: &[(TestResource, i64)],
    ) {
        let mut state = list.copy_state();
        state.sort_by(|a, b| format!("{:?}", a.resource).cmp(&format!("{:?}", b.resource)));
        let mut exp = expected.to_vec();
        exp.sort_by(|a, b| format!("{:?}", a.0).cmp(&format!("{:?}", b.0)));
        assert_eq!(state.len(), exp.len());
        for (ra, (r, amt)) in state.iter().zip(exp) {
            assert_eq!(ra.resource, r);
            assert_eq!(ra.amount, amt);
        }
    }

    #[test]
    fn test_initial_state() {
        let sut = MutableResourceList::<TestResource>::create();
        assert!(sut.copy_state().is_empty());
        assert!(sut.is_empty());
    }

    #[test]
    fn should_add_new_resource() {
        let mut sut = MutableResourceList::create();
        let result = sut.add(A, 10);
        assert_eq!(result.change, 10);
        assert_eq!(result.amount, 10);
        assert_eq!(result.resource, A);
        assert!(result.available);
        assert_state_contains(&sut, &[(A, 10)]);
        assert_eq!(ResourceList::get(&sut, &A), 10);
        assert!(sut.contains(&A));
        assert!(!sut.is_empty());
        assert_eq!(sut.get_all(), vec![A]);
    }

    #[test]
    fn should_add_new_resource_with_resource_amount_directly() {
        let mut sut = MutableResourceList::create();
        let result = sut.add_amount(ResourceAmount::new(A, 10));
        assert_eq!(result.change, 10);
        assert_eq!(result.amount, 10);
        assert_eq!(result.resource, A);
        assert!(result.available);
    }

    #[test]
    fn should_add_multiple_of_same_resource() {
        let mut sut = MutableResourceList::create();
        let r1 = sut.add(A, 10);
        let r2 = sut.add(A, 5);
        assert_eq!(r1.amount, 10);
        assert_eq!(r2.change, 5);
        assert_eq!(r2.amount, 15);
        assert_eq!(ResourceList::get(&sut, &A), 15);
    }

    #[test]
    fn should_add_multiple_of_different_resources() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 10);
        sut.add(A, 5);
        sut.add(B, 3);
        assert_eq!(ResourceList::get(&sut, &A), 15);
        assert_eq!(ResourceList::get(&sut, &B), 3);
        assert_state_contains(&sut, &[(A, 15), (B, 3)]);
    }

    #[test]
    fn should_not_add_invalid_resource_or_amount() {
        let mut sut = MutableResourceList::create();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sut.add(A, 0);
        }))
        .is_err());
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sut.add(A, -1);
        }))
        .is_err());
    }

    #[test]
    fn should_not_remove_resource_when_it_is_not_available() {
        let mut sut = MutableResourceList::create();
        assert!(sut.remove(&A, 10).is_none());
    }

    #[test]
    fn should_remove_resource_partly() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 20);
        sut.add(B, 6);
        let result = sut.remove(&A, 5).unwrap();
        assert_eq!(result.change, -5);
        assert_eq!(result.amount, 15);
        assert!(result.available);
        assert_eq!(ResourceList::get(&sut, &A), 15);
        assert_eq!(ResourceList::get(&sut, &B), 6);
    }

    #[test]
    fn should_remove_resource_partly_with_resource_amount() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 20);
        sut.add(B, 6);
        let result = sut.remove_amount(&ResourceAmount::new(A, 5)).unwrap();
        assert_eq!(result.change, -5);
        assert_eq!(result.amount, 15);
    }

    #[test]
    fn should_remove_resource_completely() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 20);
        sut.add(B, 6);
        let result = sut.remove(&A, 20).unwrap();
        assert_eq!(result.change, -20);
        assert_eq!(result.amount, 0);
        assert!(!result.available);
        assert!(!sut.contains(&A));
        assert_eq!(sut.get_all(), vec![B]);
    }

    #[test]
    fn should_remove_last_resource_of_resource_list() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 1);
        let result = sut.remove(&A, 1).unwrap();
        assert!(!result.available);
        assert!(sut.is_empty());
    }

    #[test]
    fn should_not_remove_resource_with_more_than_is_available() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 20);
        sut.add(B, 6);
        let result = sut.remove(&A, 21).unwrap();
        assert_eq!(result.change, -20);
        assert!(!result.available);
        assert!(!sut.contains(&A));
    }

    #[test]
    fn should_not_remove_invalid_resource_or_amount() {
        let mut sut = MutableResourceList::create();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sut.remove(&A, 0);
        }))
        .is_err());
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sut.remove(&A, -1);
        }))
        .is_err());
    }

    #[test]
    fn should_clear_list() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 10);
        sut.add(B, 5);
        assert_eq!(sut.copy_state().len(), 2);
        sut.clear();
        assert!(sut.copy_state().is_empty());
        assert!(sut.is_empty());
    }

    #[test]
    fn should_copy_list() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 10);
        sut.add(B, 5);
        let mut copy = sut.copy();
        sut.add(A, 1);
        sut.add(C, 3);
        copy.add(A, 2);
        copy.add(D, 3);
        assert_eq!(ResourceList::get(&sut, &A), 11);
        assert_eq!(ResourceList::get(&copy, &A), 12);
        assert!(sut.contains(&C));
        assert!(copy.contains(&D));
        assert!(!copy.contains(&C));
    }

    #[test]
    fn test_to_string() {
        let mut sut = MutableResourceList::create();
        sut.add(A, 10);
        sut.add(B, 5);
        let result = format!("{sut:?}");
        assert!(result.starts_with('{'));
        assert!(result.contains("A: 10") || result.contains("A:10"));
        assert!(result.contains("B: 5") || result.contains("B:5"));
        assert!(result.ends_with('}'));
    }

    #[test]
    fn order_preserving_keeps_insertion_order() {
        let mut sut = MutableResourceList::order_preserving();
        sut.add(B, 1);
        sut.add(A, 1);
        sut.add(C, 1);
        assert_eq!(sut.get_all(), vec![B, A, C]);
    }

    #[test]
    fn listenable_notifies_on_add_and_remove() {
        use std::cell::RefCell;
        use std::rc::Rc;

        struct Rec(Rc<RefCell<Vec<i64>>>);
        impl ResourceListListener<TestResource> for Rec {
            fn changed(&mut self, change: &OperationResult<TestResource>) {
                self.0.borrow_mut().push(change.change);
            }
        }

        let log = Rc::new(RefCell::new(Vec::new()));
        let mut list = ListenableResourceList::new(MutableResourceList::create());
        list.add_listener(Box::new(Rec(log.clone())));
        list.add(A, 5);
        list.remove(&A, 2);
        assert_eq!(*log.borrow(), vec![5, -2]);
    }

    #[test]
    fn lazy_copy_only_copies_touched_entries() {
        let mut original = MutableResourceList::create();
        original.add(A, 10);
        original.add(B, 5);
        let mut lazy = LazyCopyMutableResourceList::create(original.copy());
        lazy.add(A, 3);
        assert_eq!(ResourceList::get(&lazy, &A), 13);
        assert_eq!(ResourceList::get(&lazy, &B), 5);
        assert_eq!(ResourceList::get(&original, &A), 10);
        lazy.remove(&B, 5);
        assert!(!lazy.contains(&B));
        assert!(original.contains(&B));
    }
}
