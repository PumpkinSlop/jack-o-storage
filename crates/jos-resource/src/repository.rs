//! Sorted/filtered view over a resource list (grid backing store).
//!
//! Ported from RS2 `ResourceRepositoryImpl` / `ViewList`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::amount::Resource;
use crate::list::{MutableResourceList, ResourceList};

/// Sort direction for the view list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortingDirection {
    /// Low to high.
    Ascending,
    /// High to low.
    Descending,
}

/// Maps a resource key to a view-list entry.
pub type ResourceRepositoryMapper<R, T> = Box<dyn Fn(&R) -> T>;

/// Filter over a mapped resource.
///
/// RS2's `ResourceRepositoryFilter` is `BiPredicate<ResourceRepository, T>`.
/// Ported tests only inspect `T`, so the repository argument is omitted.
pub type ResourceRepositoryFilter<T> = Box<dyn Fn(&T) -> bool>;

/// Caching mapper (RS2 `CachingResourceRepositoryMapper`).
pub struct CachingResourceRepositoryMapper<R: Resource, T> {
    delegate: ResourceRepositoryMapper<R, T>,
    cache: HashMap<R, T>,
}

impl<R: Resource, T: Clone> CachingResourceRepositoryMapper<R, T> {
    /// Wrap `delegate`.
    #[must_use]
    pub fn new(delegate: ResourceRepositoryMapper<R, T>) -> Self {
        Self {
            delegate,
            cache: HashMap::new(),
        }
    }

    /// Apply, caching by resource.
    pub fn apply(&mut self, resource: &R) -> T {
        if let Some(v) = self.cache.get(resource) {
            return v.clone();
        }
        let mapped = (self.delegate)(resource);
        self.cache.insert(resource.clone(), mapped.clone());
        mapped
    }
}

/// Sorted view list used by the repository.
pub struct ViewList<R: Resource, T> {
    list: Vec<T>,
    index: HashMap<R, T>,
}

impl<R: Resource, T: Clone> ViewList<R, T> {
    fn new() -> Self {
        Self {
            list: Vec::new(),
            index: HashMap::new(),
        }
    }

    /// Lookup mapped value.
    pub fn get(&self, resource: &R) -> Option<&T> {
        self.index.get(resource)
    }

    fn remove(&mut self, resource: &R, mapped: &T)
    where
        T: PartialEq,
    {
        if let Some(pos) = self.list.iter().position(|x| x == mapped) {
            self.list.remove(pos);
        }
        self.index.remove(resource);
    }

    fn add_sorted(&mut self, resource: R, mapped: T, cmp: impl Fn(&T, &T) -> Ordering) {
        self.index.insert(resource, mapped.clone());
        self.insert_sorted(mapped, cmp);
    }

    fn insert_sorted(&mut self, mapped: T, cmp: impl Fn(&T, &T) -> Ordering) {
        match self.list.binary_search_by(|probe| cmp(probe, &mapped)) {
            Ok(would_be) => self.list.insert(would_be + 1, mapped),
            Err(insert_at) => self.list.insert(insert_at, mapped),
        }
    }

    fn update(&mut self, mapped: &T, cmp: impl Fn(&T, &T) -> Ordering)
    where
        T: PartialEq + Clone,
    {
        if let Some(pos) = self.list.iter().position(|x| x == mapped) {
            self.list.remove(pos);
        }
        self.insert_sorted(mapped.clone(), cmp);
    }

    /// Immutable view of the sorted list.
    #[must_use]
    pub fn list_view(&self) -> &[T] {
        &self.list
    }

    fn clear(&mut self) {
        self.index.clear();
        self.list.clear();
    }
}

/// How to compare two view entries. Receives current backing amounts.
pub type SortFn<R, T> = Box<dyn Fn(&MutableResourceList<R>, &T, &T) -> Ordering>;

fn cmp_with<R: Resource, T>(
    sort: &SortFn<R, T>,
    identity_sort: &SortFn<R, T>,
    backing_list: &MutableResourceList<R>,
    direction: SortingDirection,
    a: &T,
    b: &T,
) -> Ordering {
    let primary = sort(backing_list, a, b);
    let tied = if primary == Ordering::Equal {
        identity_sort(backing_list, a, b)
    } else {
        primary
    };
    match direction {
        SortingDirection::Ascending => tied,
        SortingDirection::Descending => tied.reverse(),
    }
}

/// Grid-facing resource repository.
pub struct ResourceRepositoryImpl<R: Resource, T> {
    backing_list: MutableResourceList<R>,
    identity_sort: SortFn<R, T>,
    mapper: CachingResourceRepositoryMapper<R, T>,
    sticky_resources: HashSet<R>,
    view_list: ViewList<R, T>,
    sort: SortFn<R, T>,
    filter: ResourceRepositoryFilter<T>,
    listener: Option<Box<dyn FnMut()>>,
    prevent_sorting: bool,
    direction: SortingDirection,
}

/// Trait matching RS2 `ResourceRepository` read surface.
pub trait ResourceRepository<R: Resource, T> {
    /// Amount in the backing list.
    fn get_amount(&self, resource: &R) -> i64;
    /// Whether the resource is sticky.
    fn is_sticky(&self, resource: &R) -> bool;
    /// Sorted view.
    fn view_list(&self) -> &[T];
}

impl<R: Resource, T: Clone + PartialEq + 'static> ResourceRepositoryImpl<R, T> {
    /// Construct like RS2 `ResourceRepositoryImpl`.
    pub fn new(
        mapper: ResourceRepositoryMapper<R, T>,
        backing_list: MutableResourceList<R>,
        sticky_resources: HashSet<R>,
        identity_sort: SortFn<R, T>,
        default_sort: SortFn<R, T>,
    ) -> Self {
        Self {
            backing_list,
            identity_sort,
            mapper: CachingResourceRepositoryMapper::new(mapper),
            sticky_resources,
            view_list: ViewList::new(),
            sort: default_sort,
            filter: Box::new(|_| true),
            listener: None,
            prevent_sorting: false,
            direction: SortingDirection::Ascending,
        }
    }

    fn cmp(&self, a: &T, b: &T) -> Ordering {
        cmp_with(
            &self.sort,
            &self.identity_sort,
            &self.backing_list,
            self.direction,
            a,
            b,
        )
    }

    /// View-change listener.
    pub fn set_listener(&mut self, listener: Option<Box<dyn FnMut()>>) {
        self.listener = listener;
    }

    /// Change sort. Caller must still invoke [`Self::sort`].
    pub fn set_sort(&mut self, the_sort: SortFn<R, T>, direction: SortingDirection) {
        self.sort = the_sort;
        self.direction = direction;
    }

    /// Replace filter and re-sort. Returns whether a previous non-default filter existed.
    pub fn set_filter_and_sort(
        &mut self,
        the_filter: ResourceRepositoryFilter<T>,
    ) -> ResourceRepositoryFilter<T> {
        let previous = std::mem::replace(&mut self.filter, the_filter);
        self.sort();
        previous
    }

    /// Toggle prevent-sorting. Returns whether the flag changed.
    pub fn set_prevent_sorting(&mut self, prevent: bool) -> bool {
        let changed = self.prevent_sorting != prevent;
        self.prevent_sorting = prevent;
        changed
    }

    /// Amount in the backing list.
    #[must_use]
    pub fn get_amount(&self, resource: &R) -> i64 {
        ResourceList::get(&self.backing_list, resource)
    }

    /// Sticky flag.
    #[must_use]
    pub fn is_sticky(&self, resource: &R) -> bool {
        self.sticky_resources.contains(resource)
    }

    /// Rebuild the view list.
    pub fn sort(&mut self) {
        let mut list = ViewList::new();
        let mut resources = self.backing_list.get_all();
        for sticky in &self.sticky_resources {
            if !resources.contains(sticky) {
                resources.push(sticky.clone());
            }
        }
        for resource in resources {
            let mapped = self.mapper.apply(&resource);
            if (self.filter)(&mapped) {
                list.list.push(mapped.clone());
                list.index.insert(resource, mapped);
            }
        }
        list.list.sort_by(|a, b| self.cmp(a, b));
        self.view_list = list;
        self.notify_listener();
    }

    /// Apply a signed change to the backing list and (maybe) the view.
    pub fn update(&mut self, resource: &R, amount: i64) {
        if amount == 0 {
            panic!("Amount must be non-zero");
        }
        let backing_result = if amount < 0 {
            self.backing_list.remove(resource, amount.abs())
        } else {
            Some(self.backing_list.add(resource.clone(), amount))
        };
        let Some(backing_result) = backing_result else {
            return;
        };
        let mapped = self.view_list.get(resource).cloned();
        if let Some(mapped) = mapped {
            self.update_existing(resource, !backing_result.available, &mapped);
            return;
        }
        self.try_add_new_resource(resource);
    }

    fn update_existing(&mut self, resource: &R, removed_from_backing: bool, mapped: &T) {
        if !self.prevent_sorting {
            if removed_from_backing && !self.sticky_resources.contains(resource) {
                self.view_list.remove(resource, mapped);
                self.notify_listener();
            } else {
                let sort = &self.sort;
                let identity_sort = &self.identity_sort;
                let backing_list = &self.backing_list;
                let direction = self.direction;
                self.view_list.update(mapped, |a, b| {
                    cmp_with(sort, identity_sort, backing_list, direction, a, b)
                });
                self.notify_listener();
            }
        }
    }

    fn try_add_new_resource(&mut self, resource: &R) {
        let mapped = self.mapper.apply(resource);
        if (self.filter)(&mapped) {
            let sort = &self.sort;
            let identity_sort = &self.identity_sort;
            let backing_list = &self.backing_list;
            let direction = self.direction;
            self.view_list.add_sorted(resource.clone(), mapped, |a, b| {
                cmp_with(sort, identity_sort, backing_list, direction, a, b)
            });
            self.notify_listener();
        }
    }

    fn notify_listener(&mut self) {
        if let Some(listener) = &mut self.listener {
            listener();
        }
    }

    /// Current view list.
    #[must_use]
    pub fn view_list(&self) -> &[T] {
        self.view_list.list_view()
    }

    /// Copy of the backing list.
    #[must_use]
    pub fn copy_backing_list(&self) -> MutableResourceList<R> {
        self.backing_list.copy()
    }

    /// Clear backing + view.
    pub fn clear(&mut self) {
        self.backing_list.clear();
        self.view_list.clear();
    }
}

impl<R: Resource, T: Clone + PartialEq + 'static> ResourceRepository<R, T>
    for ResourceRepositoryImpl<R, T>
{
    fn get_amount(&self, resource: &R) -> i64 {
        ResourceList::get(&self.backing_list, resource)
    }
    fn is_sticky(&self, resource: &R) -> bool {
        self.sticky_resources.contains(resource)
    }
    fn view_list(&self) -> &[T] {
        self.view_list.list_view()
    }
}

/// Builder matching RS2 `ResourceRepositoryBuilderImpl`.
pub struct ResourceRepositoryBuilder<R: Resource, T> {
    mapper: ResourceRepositoryMapper<R, T>,
    backing_list: MutableResourceList<R>,
    sticky_resources: HashSet<R>,
    identity_sort: SortFn<R, T>,
    default_sort: SortFn<R, T>,
}

impl<R: Resource + std::fmt::Display> ResourceRepositoryBuilder<R, R> {
    /// Identity = `to_string`, default = amount (RS2 test builder).
    pub fn with_default_sorts(mapper: ResourceRepositoryMapper<R, R>) -> Self {
        Self::new(
            mapper,
            Box::new(|_, a, b| a.to_string().cmp(&b.to_string())),
            Box::new(|list, a, b| ResourceList::get(list, a).cmp(&ResourceList::get(list, b))),
        )
    }
}

impl<R: Resource, T: Clone + PartialEq + 'static> ResourceRepositoryBuilder<R, T> {
    /// Construct.
    pub fn new(
        mapper: ResourceRepositoryMapper<R, T>,
        identity_sort: SortFn<R, T>,
        default_sort: SortFn<R, T>,
    ) -> Self {
        Self {
            mapper,
            backing_list: MutableResourceList::create(),
            sticky_resources: HashSet::new(),
            identity_sort,
            default_sort,
        }
    }

    /// Add a resource to the backing list.
    pub fn add_resource(&mut self, resource: R, amount: i64) -> &mut Self {
        self.backing_list.add(resource, amount);
        self
    }

    /// Mark a resource sticky.
    pub fn add_sticky_resource(&mut self, resource: R) -> &mut Self {
        self.sticky_resources.insert(resource);
        self
    }

    /// Build the repository.
    #[must_use]
    pub fn build(self) -> ResourceRepositoryImpl<R, T> {
        ResourceRepositoryImpl::new(
            self.mapper,
            self.backing_list,
            self.sticky_resources,
            self.identity_sort,
            self.default_sort,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amount::ResourceAmount;
    use crate::test_resource::TestResource::{self, A, B, C, D};

    fn builder() -> ResourceRepositoryBuilder<TestResource, TestResource> {
        ResourceRepositoryBuilder::with_default_sorts(Box::new(|r: &TestResource| *r))
    }

    #[test]
    fn should_preserve_order_when_sorting_and_two_resources_have_the_same_quantity() {
        let mut sut = builder().build();
        sut.set_sort(
            Box::new(|list, a, b| ResourceList::get(list, a).cmp(&ResourceList::get(list, b))),
            SortingDirection::Descending,
        );
        sut.update(&A, 10);
        sut.update(&A, 5);
        sut.update(&B, 15);
        sut.update(&C, 2);
        assert_eq!(sut.view_list(), &[B, A, C]);
        sut.update(&A, -15);
        sut.update(&A, 15);
        sut.update(&B, -15);
        sut.update(&B, 15);
        assert_eq!(sut.view_list(), &[B, A, C]);
    }

    #[test]
    fn should_load_resources() {
        let mut b = builder();
        b.add_resource(A, 1)
            .add_resource(A, 1)
            .add_resource(B, 1)
            .add_resource(B, 1)
            .add_resource(D, 1);
        let sut = b.build();
        let state = sut.copy_backing_list().copy_state();
        assert!(state.contains(&ResourceAmount::new(A, 2)));
        assert!(state.contains(&ResourceAmount::new(B, 2)));
        assert!(state.contains(&ResourceAmount::new(D, 1)));
        assert_eq!(sut.get_amount(&A), 2);
        assert_eq!(sut.get_amount(&C), 0);
    }

    #[test]
    fn should_add_new_resource() {
        let mut b = builder();
        b.add_resource(B, 15).add_resource(D, 10);
        let mut sut = b.build();
        sut.sort();
        let notified = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let n = notified.clone();
        sut.set_listener(Some(Box::new(move || n.set(n.get() + 1))));
        sut.update(&A, 12);
        assert_eq!(sut.view_list(), &[D, A, B]);
        assert_eq!(notified.get(), 1);
        assert_eq!(sut.get_amount(&A), 12);
    }

    #[test]
    fn should_set_filter_and_sort() {
        let mut b = builder();
        b.add_resource(A, 10).add_resource(B, 10);
        let mut sut = b.build();
        let _ = sut.set_filter_and_sort(Box::new(|r| *r == A));
        let prev = sut.set_filter_and_sort(Box::new(|r| *r == B));
        assert!(prev(&A));
        assert!(!prev(&B));
        assert_eq!(sut.view_list(), &[B]);
    }

    #[test]
    fn should_not_add_new_resource_when_filtering_does_not_allow_it() {
        let mut b = builder();
        b.add_resource(B, 15).add_resource(D, 10);
        let mut sut = b.build();
        let _ = sut.set_filter_and_sort(Box::new(|r| *r != A));
        let notified = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let n = notified.clone();
        sut.set_listener(Some(Box::new(move || n.set(n.get() + 1))));
        sut.update(&A, 12);
        assert_eq!(sut.view_list(), &[D, B]);
        assert_eq!(notified.get(), 0);
        assert_eq!(sut.get_amount(&A), 12);
    }

    #[test]
    fn should_notify_listener_when_sorting() {
        let mut b = builder();
        b.add_resource(A, 1);
        let mut sut = b.build();
        let notified = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let n = notified.clone();
        sut.set_listener(Some(Box::new(move || n.set(n.get() + 1))));
        sut.sort();
        assert_eq!(notified.get(), 1);
    }

    #[test]
    fn update_zero_panics() {
        let mut sut = builder().build();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sut.update(&A, 0);
        }))
        .is_err());
    }

    #[test]
    fn sticky_resource_stays_in_view_when_emptied() {
        let mut b = builder();
        b.add_resource(A, 5).add_sticky_resource(A);
        let mut sut = b.build();
        sut.sort();
        sut.update(&A, -5);
        assert!(sut.is_sticky(&A));
        assert_eq!(sut.view_list(), &[A]);
        assert_eq!(sut.get_amount(&A), 0);
    }

    #[test]
    fn prevent_sorting_keeps_stale_view_until_reenabled() {
        let mut b = builder();
        b.add_resource(A, 10).add_resource(B, 5);
        let mut sut = b.build();
        sut.sort();
        assert_eq!(sut.view_list(), &[B, A]); // amount ascending: B=5, A=10
        assert!(sut.set_prevent_sorting(true));
        sut.update(&A, -10);
        assert_eq!(sut.view_list(), &[B, A]);
        sut.set_prevent_sorting(false);
        sut.sort();
        assert_eq!(sut.view_list(), &[B]);
    }

    #[test]
    fn mapper_is_cached_across_sorts() {
        use std::cell::Cell;
        use std::rc::Rc;
        let calls = Rc::new(Cell::new(0u32));
        let c = calls.clone();
        let mapper: ResourceRepositoryMapper<TestResource, TestResource> = Box::new(move |r| {
            c.set(c.get() + 1);
            *r
        });
        let mut b = ResourceRepositoryBuilder::with_default_sorts(mapper);
        b.add_resource(A, 15).add_resource(B, 20);
        let mut sut = b.build();
        let _ = sut.set_filter_and_sort(Box::new(|_| true));
        assert_eq!(calls.get(), 2);
        let _ = sut.set_filter_and_sort(Box::new(|_| false));
        let _ = sut.set_filter_and_sort(Box::new(|_| true));
        assert_eq!(calls.get(), 2);
    }
}
