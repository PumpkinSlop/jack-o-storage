//! Ported RS2 storage-api unit tests.

use jos_core::Action;

use crate::actor::{Actor, ActorId, EmptyActor};
use crate::composite::{handle, CompositeStorage, CompositeStorageImpl, PriorityStorage};
use crate::limited::LimitedStorageImpl;
use crate::root::{RootStorage, RootStorageImpl};
use crate::state::{StateTrackedStorage, StorageState};
use crate::storage::{Storage, StorageImpl};
use crate::test_resource::TestResource::A;
use crate::tracked::TrackedStorageImpl;
use crate::transfer::TransferHelper;
use crate::{AccessMode, ItemStorageDisk, ItemStorageVariant};

struct Named(&'static str);
impl Actor for Named {
    fn name(&self) -> &str {
        self.0
    }
    fn actor_id(&self) -> ActorId {
        ActorId::of::<Named>()
    }
}

struct Player;
impl Actor for Player {
    fn name(&self) -> &str {
        "Player"
    }
    fn actor_id(&self) -> ActorId {
        ActorId::of::<Player>()
    }
}

#[test]
fn storage_impl_insert_extract() {
    let mut sut = StorageImpl::new();
    let actor = EmptyActor;
    assert_eq!(sut.insert(&A, 10, Action::Simulate, &actor), 10);
    assert_eq!(sut.get_stored(), 0);
    assert_eq!(sut.insert(&A, 10, Action::Execute, &actor), 10);
    assert_eq!(sut.get_stored(), 10);
    assert_eq!(sut.extract(&A, 3, Action::Simulate, &actor), 3);
    assert_eq!(sut.get_stored(), 10);
    assert_eq!(sut.extract(&A, 3, Action::Execute, &actor), 3);
    assert_eq!(sut.get_stored(), 7);
    assert_eq!(sut.extract(&A, 100, Action::Execute, &actor), 7);
    assert_eq!(sut.get_stored(), 0);
}

#[test]
fn storage_impl_rejects_non_positive_amount() {
    let mut sut = StorageImpl::new();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sut.insert(&A, 0, Action::Execute, &EmptyActor);
    }))
    .is_err());
}

#[test]
fn limited_storage_respects_capacity() {
    let mut sut = LimitedStorageImpl::with_capacity(10);
    let actor = EmptyActor;
    assert_eq!(sut.insert(&A, 6, Action::Execute, &actor), 6);
    assert_eq!(sut.insert(&A, 10, Action::Execute, &actor), 4);
    assert_eq!(sut.insert(&A, 1, Action::Execute, &actor), 0);
    assert_eq!(sut.get_stored(), 10);
    assert_eq!(sut.capacity(), Some(10));
}

#[test]
fn limited_storage_negative_capacity_panics() {
    assert!(std::panic::catch_unwind(|| {
        let _ = LimitedStorageImpl::<crate::test_resource::TestResource>::with_capacity(-1);
    })
    .is_err());
}

#[test]
fn composite_inserts_across_sources_by_priority() {
    let low = handle(PriorityStorage::of(
        handle(LimitedStorageImpl::with_capacity(10)),
        0,
        0,
    ));
    let high = handle(PriorityStorage::of(
        handle(LimitedStorageImpl::with_capacity(10)),
        10,
        0,
    ));
    let mut composite = CompositeStorageImpl::new();
    composite.add_source(low.clone());
    composite.add_source(high.clone());
    let actor = EmptyActor;
    assert_eq!(composite.insert(&A, 15, Action::Execute, &actor), 15);
    assert_eq!(high.borrow().get_stored(), 10);
    assert_eq!(low.borrow().get_stored(), 5);
}

#[test]
fn composite_extracts_by_extract_priority() {
    let a = handle(PriorityStorage::of(handle(StorageImpl::new()), 0, 5));
    let b = handle(PriorityStorage::of(handle(StorageImpl::new()), 0, 1));
    a.borrow_mut().insert(&A, 10, Action::Execute, &EmptyActor);
    b.borrow_mut().insert(&A, 10, Action::Execute, &EmptyActor);
    let mut composite = CompositeStorageImpl::new();
    composite.add_source(a.clone());
    composite.add_source(b.clone());
    assert_eq!(composite.extract(&A, 12, Action::Execute, &EmptyActor), 12);
    assert_eq!(a.borrow().get_stored(), 0);
    assert_eq!(b.borrow().get_stored(), 8);
}

#[test]
fn composite_remove_source_updates_view() {
    let src = handle(StorageImpl::new());
    src.borrow_mut().insert(&A, 7, Action::Execute, &EmptyActor);
    let mut composite = CompositeStorageImpl::new();
    composite.add_source(src.clone());
    assert_eq!(composite.get_stored(), 7);
    composite.remove_source(&src);
    assert_eq!(composite.get_stored(), 0);
    assert!(composite.get_all().is_empty());
}

#[test]
fn nested_composite_propagates_contents() {
    let inner_src = handle(StorageImpl::new());
    inner_src
        .borrow_mut()
        .insert(&A, 4, Action::Execute, &EmptyActor);
    let inner = CompositeStorageImpl::new();
    let mut inner_mut = inner.clone();
    inner_mut.add_source(inner_src);
    let inner_handle = handle(inner);
    let mut outer = CompositeStorageImpl::new();
    outer.add_source(inner_handle);
    assert_eq!(outer.get_all().iter().map(|ra| ra.amount).sum::<i64>(), 4);
}

#[test]
fn tracked_storage_records_actor_and_time() {
    use std::cell::Cell;
    use std::rc::Rc;
    let clock = Rc::new(Cell::new(100i64));
    let c = clock.clone();
    let mut tracked = TrackedStorageImpl::new(handle(StorageImpl::new()), move || c.get());
    tracked.insert(&A, 5, Action::Execute, &Player);
    let tr = tracked
        .find_tracked_resource_by_actor_type(&A, ActorId::of::<Player>())
        .unwrap();
    assert_eq!(tr.source_name, "Player");
    assert_eq!(tr.time, 100);
    clock.set(250);
    tracked.extract(&A, 1, Action::Execute, &Player);
    let tr = tracked
        .find_tracked_resource_by_actor_type(&A, ActorId::of::<Player>())
        .unwrap();
    assert_eq!(tr.time, 250);
    assert!(tracked
        .find_tracked_resource_by_actor_type(&A, ActorId::of::<Named>())
        .is_none());
}

#[test]
fn state_tracked_near_capacity_and_full() {
    let limited = handle(LimitedStorageImpl::with_capacity(100));
    let mut sut = StateTrackedStorage::new(limited, None);
    assert_eq!(sut.state(), StorageState::Normal);
    sut.insert(&A, 75, Action::Execute, &EmptyActor);
    assert_eq!(sut.state(), StorageState::NearCapacity);
    sut.insert(&A, 25, Action::Execute, &EmptyActor);
    assert_eq!(sut.state(), StorageState::Full);
    sut.extract(&A, 50, Action::Execute, &EmptyActor);
    assert_eq!(sut.state(), StorageState::Normal);
}

#[test]
fn transfer_helper_moves_between_storages() {
    let mut source = StorageImpl::new();
    let mut dest = LimitedStorageImpl::with_capacity(10);
    source.insert(&A, 20, Action::Execute, &EmptyActor);
    let moved = TransferHelper::transfer(
        &A,
        15,
        &EmptyActor,
        &mut source,
        &mut dest,
        crate::TransferLeftover::ReturnToSource,
    );
    assert_eq!(moved, 10);
    assert_eq!(source.get_stored(), 10);
    assert_eq!(dest.get_stored(), 10);
}

#[test]
fn root_storage_aggregates_sources_and_notifies() {
    use std::cell::RefCell;
    use std::rc::Rc;
    struct Rec(Rc<RefCell<Vec<i64>>>);
    impl crate::RootStorageListener<crate::test_resource::TestResource> for Rec {
        fn changed(
            &mut self,
            change: &jos_resource::OperationResult<crate::test_resource::TestResource>,
        ) {
            self.0.borrow_mut().push(change.change);
        }
    }
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut root = RootStorageImpl::new();
    root.add_listener(Box::new(Rec(log.clone())));
    let disk = ItemStorageDisk::create_default(ItemStorageVariant::OneK);
    root.add_source(disk.clone());
    let inserted = root.insert(&A, 50, Action::Execute, &EmptyActor);
    assert_eq!(inserted, 50);
    assert_eq!(RootStorage::get(&root, &A), 50);
    assert!(RootStorage::contains(&root, &A));
    assert_eq!(*log.borrow(), vec![50]);
}

#[test]
fn access_mode_helpers() {
    assert!(AccessMode::Insert.is_insert_only());
    assert!(AccessMode::Extract.is_extract_only());
    assert!(!AccessMode::InsertExtract.is_insert_only());
}

#[test]
fn noop_storage_accepts_nothing() {
    let mut n = crate::NoopStorage;
    assert_eq!(
        Storage::<crate::test_resource::TestResource>::insert(
            &mut n,
            &A,
            1,
            Action::Execute,
            &EmptyActor
        ),
        0
    );
    assert_eq!(
        Storage::<crate::test_resource::TestResource>::get_stored(&n),
        0
    );
}

#[test]
fn actor_empty_name() {
    assert_eq!(EmptyActor.name(), "Empty");
}

#[test]
fn transfer_with_fallback_on_lying_destination() {
    // Destination that simulates accept but executes 0.
    struct Liar;
    impl Storage<crate::test_resource::TestResource> for Liar {
        fn extract(
            &mut self,
            _: &crate::test_resource::TestResource,
            _: i64,
            _: Action,
            _: &dyn Actor,
        ) -> i64 {
            0
        }
        fn insert(
            &mut self,
            _: &crate::test_resource::TestResource,
            amount: i64,
            action: Action,
            _: &dyn Actor,
        ) -> i64 {
            if action.is_execute() {
                0
            } else {
                amount
            }
        }
        fn get_all(&self) -> Vec<jos_resource::ResourceAmount<crate::test_resource::TestResource>> {
            vec![]
        }
        fn get_stored(&self) -> i64 {
            0
        }
    }
    let mut source = StorageImpl::new();
    source.insert(&A, 10, Action::Execute, &EmptyActor);
    let mut dest = Liar;
    let mut fallback = StorageImpl::new();
    let moved = TransferHelper::transfer(
        &A,
        10,
        &EmptyActor,
        &mut source,
        &mut dest,
        crate::TransferLeftover::Other(&mut fallback),
    );
    assert_eq!(moved, 0);
    assert_eq!(fallback.get_stored(), 10);
}
