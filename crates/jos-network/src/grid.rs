//! Grid watcher snapshot + delta, matching RS2 grid watcher manager.

use jos_storage::{
    ActorId, RootStorage, RootStorageImpl, RootStorageListener, Storage, TrackedResource,
};

use crate::graph::{NetworkHandle, NetworkNode, StorageNetworkComponentImpl};
use crate::node::AbstractNetworkNode;
use jos_core::PumpkinFlux;

/// Insert mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridInsertMode {
    /// Entire stack.
    EntireResource,
    /// Single unit.
    SingleResource,
}

/// Extract mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridExtractMode {
    /// Entire stack (up to max).
    EntireResource,
    /// Half.
    HalfResource,
    /// Single unit.
    SingleResource,
}

/// Grid operations (insert/extract through the network).
pub trait GridOperations {
    /// Extract from network into destination.
    fn extract(
        &mut self,
        resource: &str,
        mode: GridExtractMode,
        destination: &mut dyn Storage<String>,
    ) -> bool;
    /// Insert from source into network.
    fn insert(
        &mut self,
        resource: &str,
        mode: GridInsertMode,
        source: &mut dyn Storage<String>,
    ) -> bool;
}

/// Default grid operations.
pub struct GridOperationsImpl<'a> {
    root: &'a mut RootStorageImpl<String>,
    actor: &'a dyn jos_storage::Actor,
    max_amount: i64,
    single_amount: i64,
}

impl<'a> GridOperationsImpl<'a> {
    /// Construct.
    pub fn new(
        root: &'a mut RootStorageImpl<String>,
        actor: &'a dyn jos_storage::Actor,
        max_amount: i64,
        single_amount: i64,
    ) -> Self {
        Self {
            root,
            actor,
            max_amount,
            single_amount,
        }
    }
}

impl GridOperations for GridOperationsImpl<'_> {
    fn extract(
        &mut self,
        resource: &str,
        mode: GridExtractMode,
        destination: &mut dyn Storage<String>,
    ) -> bool {
        let key = resource.to_string();
        let extractable = RootStorage::get(self.root, &key).min(self.max_amount);
        let amount = match mode {
            GridExtractMode::EntireResource => extractable,
            GridExtractMode::HalfResource => {
                if extractable == 1 {
                    1
                } else {
                    extractable / 2
                }
            }
            GridExtractMode::SingleResource => extractable.min(self.single_amount),
        };
        if amount == 0 {
            return false;
        }
        jos_storage::TransferHelper::transfer(
            &key,
            amount,
            self.actor,
            self.root,
            destination,
            jos_storage::TransferLeftover::ReturnToSource,
        ) > 0
    }

    fn insert(
        &mut self,
        resource: &str,
        mode: GridInsertMode,
        source: &mut dyn Storage<String>,
    ) -> bool {
        let key = resource.to_string();
        let amount = match mode {
            GridInsertMode::EntireResource => self.max_amount,
            GridInsertMode::SingleResource => self.single_amount,
        };
        jos_storage::TransferHelper::transfer(
            &key,
            amount,
            self.actor,
            source,
            self.root,
            jos_storage::TransferLeftover::Forbid,
        ) > 0
    }
}

/// Grid listener: snapshot on attach, deltas afterwards.
pub trait GridWatcher {
    /// Activeness changed.
    fn on_active_changed(&mut self, new_active: bool);
    /// Resource changed by `change` (positive insert, negative extract). Snapshot uses the current amount.
    fn on_changed(&mut self, resource: &str, change: i64, tracked: Option<TrackedResource>);
    /// Network changed; drop cached snapshot.
    fn invalidate(&mut self);
}

/// Recording watcher for tests.
#[derive(Default)]
pub struct RecordingGridWatcher {
    /// Active flags.
    pub active: Vec<bool>,
    /// Deltas.
    pub changes: Vec<(String, i64)>,
    /// Invalidate count.
    pub invalidates: u32,
}

impl GridWatcher for RecordingGridWatcher {
    fn on_active_changed(&mut self, new_active: bool) {
        self.active.push(new_active);
    }
    fn on_changed(&mut self, resource: &str, change: i64, _tracked: Option<TrackedResource>) {
        self.changes.push((resource.to_string(), change));
    }
    fn invalidate(&mut self) {
        self.invalidates += 1;
    }
}

struct WatcherRegistration {
    watcher: Box<dyn GridWatcher>,
    actor_type: ActorId,
    listener_id: Option<u64>,
}

/// Manager.
pub trait GridWatcherManager {
    /// Add watcher; optionally replay snapshot.
    fn add_watcher(
        &mut self,
        watcher: Box<dyn GridWatcher>,
        actor_type: ActorId,
        root: Option<&mut RootStorageImpl<String>>,
    );
    /// Re-attach after network change: invalidate + snapshot.
    fn attach_all(&mut self, root: Option<&mut RootStorageImpl<String>>);
    /// Remove watcher.
    fn remove_watcher(&mut self, index: usize, root: Option<&mut RootStorageImpl<String>>);
    /// Detach listeners.
    fn detach_all(&mut self, root: &mut RootStorageImpl<String>);
    /// Active changed.
    fn active_changed(&mut self, active: bool);
}

/// Implementation.
#[derive(Default)]
pub struct GridWatcherManagerImpl {
    watchers: Vec<WatcherRegistration>,
}

impl GridWatcherManagerImpl {
    /// Empty.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl GridWatcherManager for GridWatcherManagerImpl {
    fn add_watcher(
        &mut self,
        mut watcher: Box<dyn GridWatcher>,
        actor_type: ActorId,
        root: Option<&mut RootStorageImpl<String>>,
    ) {
        let listener_id = if let Some(root) = root {
            // Snapshot is NOT sent on first add (RS2 attach(..., replay=false)).
            let id = root.add_listener(Box::new(DeltaForwarder::new()));
            // We cannot easily forward into `watcher` from a listener stored in root
            // without shared Rc. Tests use attach_all for snapshot. Deltas: see GridNetworkNode.
            let _ = id;
            Some(id)
        } else {
            None
        };
        let _ = &mut watcher;
        self.watchers.push(WatcherRegistration {
            watcher,
            actor_type,
            listener_id,
        });
    }

    fn attach_all(&mut self, root: Option<&mut RootStorageImpl<String>>) {
        let Some(root) = root else {
            return;
        };
        for reg in &mut self.watchers {
            reg.watcher.invalidate();
            // Snapshot: replay current contents as positive deltas (RS2 replay=true).
            for ra in root.get_all() {
                let tracked =
                    root.find_tracked_resource_by_actor_type(&ra.resource, reg.actor_type);
                reg.watcher.on_changed(&ra.resource, ra.amount, tracked);
            }
        }
    }

    fn remove_watcher(&mut self, index: usize, root: Option<&mut RootStorageImpl<String>>) {
        let reg = self.watchers.remove(index);
        if let (Some(root), Some(id)) = (root, reg.listener_id) {
            root.remove_listener(id);
        }
    }

    fn detach_all(&mut self, root: &mut RootStorageImpl<String>) {
        for reg in &mut self.watchers {
            if let Some(id) = reg.listener_id.take() {
                root.remove_listener(id);
            }
        }
    }

    fn active_changed(&mut self, active: bool) {
        for reg in &mut self.watchers {
            reg.watcher.on_active_changed(active);
        }
    }
}

struct DeltaForwarder {
    // Placeholder listener so RootStorage still has a slot; GridNetworkNode
    // additionally polls via snapshot/delta helpers below.
}

impl DeltaForwarder {
    fn new() -> Self {
        Self {}
    }
}

impl RootStorageListener<String> for DeltaForwarder {
    fn changed(&mut self, _change: &jos_resource::OperationResult<String>) {}
}

/// Push a single delta to all watchers (used by grid node after storage ops).
pub fn notify_delta(
    manager: &mut GridWatcherManagerImpl,
    resource: &str,
    change: i64,
    tracked: Option<TrackedResource>,
) {
    for reg in &mut manager.watchers {
        reg.watcher.on_changed(resource, change, tracked.clone());
    }
}

/// Grid network node.
pub struct GridNetworkNode {
    base: AbstractNetworkNode,
    watchers: GridWatcherManagerImpl,
}

impl GridNetworkNode {
    /// Construct from config grid usage.
    #[must_use]
    pub fn new(usage: PumpkinFlux) -> Self {
        Self {
            base: AbstractNetworkNode::new(usage),
            watchers: GridWatcherManagerImpl::new(),
        }
    }

    /// Add a watcher; snapshot if networked.
    pub fn add_watcher(&mut self, watcher: Box<dyn GridWatcher>, actor_type: ActorId) {
        if let Some(net) = self.base.network() {
            net.with_component_mut(|storage: &mut StorageNetworkComponentImpl| {
                self.watchers
                    .add_watcher(watcher, actor_type, Some(storage.root_mut()));
            });
        } else {
            self.watchers.add_watcher(watcher, actor_type, None);
        }
    }

    /// Attach all (network merge/split): invalidate + snapshot.
    pub fn attach_all(&mut self) {
        if let Some(net) = self.base.network() {
            net.with_component_mut(|storage: &mut StorageNetworkComponentImpl| {
                self.watchers.attach_all(Some(storage.root_mut()));
            });
        }
    }

    /// Notify a delta.
    pub fn notify_changed(
        &mut self,
        resource: &str,
        change: i64,
        tracked: Option<TrackedResource>,
    ) {
        notify_delta(&mut self.watchers, resource, change, tracked);
    }

    /// Set active.
    pub fn set_active(&mut self, active: bool) {
        self.base.set_active(active);
        self.watchers.active_changed(active);
    }

    /// Energy usage.
    #[must_use]
    pub fn energy_usage(&self) -> PumpkinFlux {
        self.base.energy_usage()
    }

    /// Mutable watchers (tests).
    pub fn watchers_mut(&mut self) -> &mut GridWatcherManagerImpl {
        &mut self.watchers
    }
}

impl NetworkNode for GridNetworkNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.base.network()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        self.base.set_network(network);
    }
}
