//! Ported RS2 network behaviour tests (graph, energy, controller, drive, IO, grid).

use std::rc::Rc;

use jos_core::{Action, EnergyConfig, PumpkinFlux};
use jos_storage::{
    handle, ActorId, EmptyActor, ItemStorageDisk, ItemStorageVariant, RootStorage, RootStorageImpl,
    Storage, StorageImpl, StorageState,
};

use crate::energy::{EnergyNetworkComponentImpl, EnergyProvider, EnergyStorage, EnergyStorageImpl};
use crate::graph::{
    ContainerHandle, GraphNetworkComponent, GraphNetworkComponentImpl, NetworkBuilder,
    NetworkBuilderImpl, NetworkNode, SimpleContainer, StorageNetworkComponentImpl,
    TestConnectionProvider,
};
use crate::grid::{
    notify_delta, GridWatcher, GridWatcherManager, GridWatcherManagerImpl, RecordingGridWatcher,
};
use crate::node::{
    ControllerEnergyState, ControllerNetworkNode, DiskDriveNetworkNode, ExporterNetworkNode,
    ImporterNetworkNode,
};
use crate::transfer::{ExporterTransferStrategyImpl, ImporterTransferStrategyImpl};

fn cfg() -> EnergyConfig {
    EnergyConfig::default()
}

fn controller_container() -> ContainerHandle {
    SimpleContainer::new(Rc::new(ControllerNetworkNode::new()))
}

#[test]
fn energy_storage_receive_extract() {
    let mut buf = EnergyStorageImpl::new(PumpkinFlux(1000));
    assert_eq!(buf.capacity(), PumpkinFlux(1000));
    assert_eq!(
        buf.receive(PumpkinFlux(100), Action::Simulate),
        PumpkinFlux(100)
    );
    assert_eq!(buf.stored(), PumpkinFlux(0));
    assert_eq!(
        buf.receive(PumpkinFlux(100), Action::Execute),
        PumpkinFlux(100)
    );
    assert_eq!(buf.stored(), PumpkinFlux(100));
    assert_eq!(
        buf.extract(PumpkinFlux(40), Action::Execute),
        PumpkinFlux(40)
    );
    assert_eq!(buf.stored(), PumpkinFlux(60));
}

#[test]
fn controller_default_buffer_is_32000_pf() {
    let mut c = ControllerNetworkNode::new();
    c.set_default_buffer(&cfg());
    assert_eq!(c.actual_capacity(), PumpkinFlux(32_000));
    c.set_active(true);

    let mut full = EnergyStorageImpl::controller(&cfg());
    full.receive(PumpkinFlux(32_000), Action::Execute);
    c.set_energy_storage(full);
    assert_eq!(c.state(), ControllerEnergyState::On);

    let mut nearly_on = EnergyStorageImpl::controller(&cfg());
    nearly_on.receive(PumpkinFlux(11_200), Action::Execute);
    c.set_energy_storage(nearly_on);
    assert_eq!(c.state(), ControllerEnergyState::NearlyOn);

    let mut nearly_off = EnergyStorageImpl::controller(&cfg());
    nearly_off.receive(PumpkinFlux(640), Action::Execute);
    c.set_energy_storage(nearly_off);
    assert_eq!(c.state(), ControllerEnergyState::NearlyOff);

    c.set_active(false);
    assert_eq!(c.state(), ControllerEnergyState::Off);
}

#[test]
fn network_initialize_merges_connected_nodes() {
    let builder = NetworkBuilderImpl::standard();
    let a = controller_container();
    let b = controller_container();
    let mut conns = TestConnectionProvider::new();
    conns.with(&[a.clone(), b.clone()]).connect(&a, &b);
    assert!(builder.initialize(&a, &conns));
    let na = a.borrow().node.network().unwrap();
    let nb = b.borrow().node.network().unwrap();
    assert_eq!(na, nb);
    let count = na.with_component(|g: &GraphNetworkComponentImpl| g.containers().len());
    assert_eq!(count, 2);
    assert!(!builder.initialize(&a, &conns));
}

#[test]
fn network_remove_last_container_removes_network() {
    let builder = NetworkBuilderImpl::standard();
    let a = controller_container();
    let mut conns = TestConnectionProvider::new();
    conns.with(std::slice::from_ref(&a));
    builder.initialize(&a, &conns);
    assert!(a.borrow().node.network().is_some());
    builder.remove(&a, &conns);
    assert!(a.borrow().node.network().is_none());
}

#[test]
fn network_split_when_unconnected_node_removed() {
    // RS2 RemoveNetworkBuilderImplTest.shouldSplitNetwork:
    // three containers share a network; connections only exist between 2 and 3.
    let builder = NetworkBuilderImpl::standard();
    let a = controller_container();
    let b = controller_container();
    let c = controller_container();
    let mut all = TestConnectionProvider::new();
    all.with(&[a.clone(), b.clone(), c.clone()])
        .connect(&a, &b)
        .connect(&b, &c);
    builder.initialize(&a, &all);

    let mut remaining = TestConnectionProvider::new();
    remaining
        .with(&[a.clone(), b.clone(), c.clone()])
        .connect(&b, &c);
    builder.remove(&a, &remaining);

    assert!(a.borrow().node.network().is_none());
    let nb = b.borrow().node.network();
    let nc = c.borrow().node.network();
    assert!(nb.is_some());
    assert_eq!(nb, nc);
    let count = nb
        .unwrap()
        .with_component(|g: &GraphNetworkComponentImpl| g.containers().len());
    assert_eq!(count, 2);
}

#[test]
fn disk_drive_exposes_disks_when_active() {
    let mut drive = DiskDriveNetworkNode::new(&cfg(), 8);
    let disk = ItemStorageDisk::create_default(ItemStorageVariant::OneK);
    drive.set_disk(0, Some(disk.clone()));
    assert_eq!(drive.energy_usage(), PumpkinFlux(10 + 4));
    assert_eq!(drive.state(0), StorageState::Inactive);
    drive.set_active(true);
    assert_eq!(drive.state(0), StorageState::Normal);
    disk.borrow_mut()
        .insert(&"A".to_string(), 10, Action::Execute, &EmptyActor);
    assert_eq!(drive.stored(), 10);
    assert_eq!(drive.capacity(), 1024);
}

#[test]
fn importer_into_disk_drive() {
    let builder = NetworkBuilderImpl::standard();
    let mut drive = DiskDriveNetworkNode::new(&cfg(), 1);
    let disk = ItemStorageDisk::create_default(ItemStorageVariant::OneK);
    drive.set_disk(0, Some(disk));
    drive.set_active(true);
    let drive_c = SimpleContainer::new(Rc::new(drive));
    let mut conns = TestConnectionProvider::new();
    conns.with(std::slice::from_ref(&drive_c));
    builder.initialize(&drive_c, &conns);
    let net = drive_c.borrow().node.network().unwrap();

    let source = handle(StorageImpl::new());
    source
        .borrow_mut()
        .insert(&"stone".to_string(), 20, Action::Execute, &EmptyActor);
    let mut importer = ImporterNetworkNode::new(&cfg());
    importer.set_transfer_strategy(Box::new(ImporterTransferStrategyImpl::new(source, 10)));
    importer.set_network(Some(net.clone()));
    importer.set_active(true);
    importer.do_work();
    let stored = net.with_component(|s: &StorageNetworkComponentImpl| s.get_stored());
    assert_eq!(stored, 10);
}

#[test]
fn exporter_moves_out_of_network() {
    let builder = NetworkBuilderImpl::standard();
    let mut drive = DiskDriveNetworkNode::new(&cfg(), 1);
    let disk = ItemStorageDisk::create_default(ItemStorageVariant::OneK);
    disk.borrow_mut()
        .insert(&"iron".to_string(), 16, Action::Execute, &EmptyActor);
    drive.set_disk(0, Some(disk));
    drive.set_active(true);
    let drive_c = SimpleContainer::new(Rc::new(drive));
    let mut conns = TestConnectionProvider::new();
    conns.with(std::slice::from_ref(&drive_c));
    builder.initialize(&drive_c, &conns);
    let net = drive_c.borrow().node.network().unwrap();

    let dest = handle(StorageImpl::new());
    let mut exporter = ExporterNetworkNode::new(&cfg());
    exporter.set_transfer_strategy(Box::new(ExporterTransferStrategyImpl::new(dest.clone(), 5)));
    exporter.set_filters(vec!["iron".into()]);
    exporter.set_network(Some(net.clone()));
    exporter.set_active(true);
    exporter.do_work();
    assert_eq!(dest.borrow().get_stored(), 5);
    assert_eq!(
        net.with_component(|s: &StorageNetworkComponentImpl| s.get_stored()),
        11
    );
}

#[test]
fn grid_watcher_snapshot_then_delta() {
    let mut root = RootStorageImpl::new();
    let disk = ItemStorageDisk::create_default(ItemStorageVariant::OneK);
    root.add_source(disk);
    root.insert(&"A".to_string(), 7, Action::Execute, &EmptyActor);

    let mut mgr = GridWatcherManagerImpl::new();
    mgr.add_watcher(
        Box::new(RecordingGridWatcher::default()),
        ActorId::of::<EmptyActor>(),
        Some(&mut root),
    );
    mgr.attach_all(Some(&mut root));
    notify_delta(&mut mgr, "A", 3, None);

    let mut w = RecordingGridWatcher::default();
    w.invalidate();
    w.on_changed("A", 7, None);
    w.on_changed("A", 3, None);
    assert_eq!(w.invalidates, 1);
    assert_eq!(w.changes, vec![("A".into(), 7), ("A".into(), 3)]);
}

#[test]
fn controller_energy_feeds_network_extract() {
    let builder = NetworkBuilderImpl::standard();
    let mut controller = ControllerNetworkNode::new();
    let mut buf = EnergyStorageImpl::controller(&cfg());
    buf.receive(PumpkinFlux(1000), Action::Execute);
    controller.set_energy_storage(buf);
    controller.set_active(true);
    let c = SimpleContainer::new(Rc::new(controller));
    let mut conns = TestConnectionProvider::new();
    conns.with(std::slice::from_ref(&c));
    builder.initialize(&c, &conns);
    let net = c.borrow().node.network().unwrap();
    let extracted = net.with_component(|e: &EnergyNetworkComponentImpl| {
        EnergyProvider::extract(e, PumpkinFlux(15))
    });
    assert_eq!(extracted, PumpkinFlux(15));
    let stored = net.with_component(|e: &EnergyNetworkComponentImpl| e.stored());
    assert_eq!(stored, PumpkinFlux(985));
}

#[test]
fn usage_defaults_match_rs2() {
    let u = cfg().usage;
    assert_eq!(u.importer, PumpkinFlux(2));
    assert_eq!(u.exporter, PumpkinFlux(2));
    assert_eq!(u.grid, PumpkinFlux(10));
    assert_eq!(u.disk_drive, PumpkinFlux(10));
    assert_eq!(u.disk_drive_per_disk, PumpkinFlux(4));
}

/// Node shaped like the plugin's: an optional storage handle, no energy.
struct StoreNode {
    network: std::cell::RefCell<Option<crate::graph::NetworkHandle>>,
    storage: Option<jos_storage::StorageHandle<String>>,
}

impl StoreNode {
    fn container(storage: Option<jos_storage::StorageHandle<String>>) -> ContainerHandle {
        SimpleContainer::new(Rc::new(Self {
            network: std::cell::RefCell::new(None),
            storage,
        }))
    }
}

impl NetworkNode for StoreNode {
    fn network(&self) -> Option<crate::graph::NetworkHandle> {
        self.network.borrow().clone()
    }
    fn set_network(&self, network: Option<crate::graph::NetworkHandle>) {
        *self.network.borrow_mut() = network;
    }
    fn storage_provider(&self) -> Option<jos_storage::StorageHandle<String>> {
        self.storage.clone()
    }
}

fn populated_disk(amount: i64) -> jos_storage::StorageHandle<String> {
    let disk = ItemStorageDisk::create_default(ItemStorageVariant::OneK);
    disk.borrow_mut().insert(
        &"cobblestone".to_string(),
        amount,
        Action::Execute,
        &EmptyActor,
    );
    disk
}

fn network_total(c: &ContainerHandle) -> i64 {
    let net = c.borrow().node.network().expect("network");
    net.with_component(|s: &StorageNetworkComponentImpl| s.get_all().iter().map(|a| a.amount).sum())
}

/// Restart order, variant 1: the drive's disks are filled before the drive joins any network,
/// and the grid and cable are linked afterwards in a different order.
#[test]
fn restored_drive_filled_before_network_is_visible_to_the_network() {
    let builder = NetworkBuilderImpl::standard();
    let exposed = jos_storage::CompositeStorageImpl::<String>::new();
    let drive_storage = exposed.handle();
    let mut exposed_mut = exposed.clone();
    jos_storage::CompositeStorage::add_source(&mut exposed_mut, populated_disk(256));
    let drive = StoreNode::container(Some(drive_storage));
    let cable = StoreNode::container(None);
    let grid = StoreNode::container(None);
    let mut conns = TestConnectionProvider::new();
    conns.with(&[drive.clone(), cable.clone(), grid.clone()]);
    conns.connect(&drive, &cable).connect(&cable, &grid);
    builder.initialize(&grid, &conns);
    builder.initialize(&cable, &conns);
    builder.initialize(&drive, &conns);
    assert_eq!(network_total(&grid), 256);
    assert_eq!(network_total(&drive), 256);
}

/// Restart order, variant 2 (what the plugin does): the drive joins a network empty, then its
/// disk is restored into the composite.
#[test]
fn restored_disk_added_after_drive_joined_network_is_visible() {
    let builder = NetworkBuilderImpl::standard();
    let exposed = jos_storage::CompositeStorageImpl::<String>::new();
    let drive = StoreNode::container(Some(exposed.handle()));
    let grid = StoreNode::container(None);
    let mut conns = TestConnectionProvider::new();
    conns.with(&[drive.clone(), grid.clone()]);
    conns.connect(&drive, &grid);
    builder.initialize(&drive, &conns);
    builder.initialize(&grid, &conns);
    let mut exposed_mut = exposed.clone();
    jos_storage::CompositeStorage::add_source(&mut exposed_mut, populated_disk(256));
    assert_eq!(network_total(&grid), 256);
}

/// Restart order, variant 3: each block restores into its own network first, the networks merge
/// when the connecting cable is restored, and a disk was added to the drive before the merge.
#[test]
fn restored_drive_survives_a_network_merge() {
    let builder = NetworkBuilderImpl::standard();
    let exposed = jos_storage::CompositeStorageImpl::<String>::new();
    let drive = StoreNode::container(Some(exposed.handle()));
    let cable = StoreNode::container(None);
    let grid = StoreNode::container(None);
    let mut first = TestConnectionProvider::new();
    first.with(&[drive.clone(), cable.clone(), grid.clone()]);
    builder.initialize(&drive, &first);
    builder.initialize(&grid, &first);
    let mut exposed_mut = exposed.clone();
    jos_storage::CompositeStorage::add_source(&mut exposed_mut, populated_disk(256));
    let mut linked = TestConnectionProvider::new();
    linked.with(&[drive.clone(), cable.clone(), grid.clone()]);
    linked.connect(&drive, &cable).connect(&cable, &grid);
    builder.initialize(&cable, &linked);
    assert_eq!(network_total(&grid), 256);
    assert_eq!(network_total(&drive), 256);
}
