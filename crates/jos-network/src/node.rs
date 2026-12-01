//! Network nodes: controller, disk drive, importer, exporter.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use jos_core::{Action, EnergyConfig, PumpkinFlux};
use jos_resource::{Filter, FilterMode};
use jos_storage::{
    Actor, ActorId, CompositeStorage, CompositeStorageImpl, StorageHandle, StorageState,
};

use crate::energy::{EnergyProvider, EnergyStorage, EnergyStorageImpl};
use crate::graph::{NetworkHandle, NetworkNode};
use crate::transfer::{ExporterTransferStrategy, ImporterTransferStrategy};

/// Actor wrapping a node name.
pub struct NetworkNodeActor {
    name: String,
}

impl NetworkNodeActor {
    /// Construct.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl Actor for NetworkNodeActor {
    fn name(&self) -> &str {
        &self.name
    }
    fn actor_id(&self) -> ActorId {
        ActorId::of::<NetworkNodeActor>()
    }
}

/// Shared node base.
pub struct AbstractNetworkNode {
    network: RefCell<Option<NetworkHandle>>,
    active: Cell<bool>,
    energy_usage: Cell<PumpkinFlux>,
}

impl AbstractNetworkNode {
    /// Construct.
    #[must_use]
    pub fn new(energy_usage: PumpkinFlux) -> Self {
        Self {
            network: RefCell::new(None),
            active: Cell::new(false),
            energy_usage: Cell::new(energy_usage),
        }
    }

    /// Work tick: extract energy if active.
    pub fn do_work(&self) {
        if !self.active.get() {
            return;
        }
        if let Some(net) = self.network.borrow().clone() {
            net.with_component(|energy: &crate::energy::EnergyNetworkComponentImpl| {
                EnergyProvider::extract(energy, self.energy_usage.get());
            });
        }
    }

    /// Set activeness.
    pub fn set_active(&self, active: bool) {
        self.active.set(active);
    }

    /// Active?
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active.get()
    }

    /// Energy usage.
    #[must_use]
    pub fn energy_usage(&self) -> PumpkinFlux {
        self.energy_usage.get()
    }

    /// Set usage.
    pub fn set_energy_usage(&self, usage: PumpkinFlux) {
        self.energy_usage.set(usage);
    }

    /// Current network.
    #[must_use]
    pub fn network(&self) -> Option<NetworkHandle> {
        self.network.borrow().clone()
    }

    /// Set network.
    pub fn set_network(&self, network: Option<NetworkHandle>) {
        *self.network.borrow_mut() = network;
    }
}

impl NetworkNode for AbstractNetworkNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.network.borrow().clone()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        *self.network.borrow_mut() = network;
    }
}

/// Controller energy LED state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerEnergyState {
    /// Off / empty / inactive.
    Off,
    /// 1–29%.
    NearlyOff,
    /// 30–39%.
    NearlyOn,
    /// >= 40%.
    On,
}

struct ControllerEnergy {
    storage: RefCell<Option<EnergyStorageImpl>>,
    active: Rc<Cell<bool>>,
}

impl EnergyProvider for ControllerEnergy {
    fn stored(&self) -> PumpkinFlux {
        if !self.active.get() {
            return PumpkinFlux::ZERO;
        }
        self.storage
            .borrow()
            .as_ref()
            .map(EnergyStorage::stored)
            .unwrap_or(PumpkinFlux::ZERO)
    }
    fn capacity(&self) -> PumpkinFlux {
        if !self.active.get() {
            return PumpkinFlux::ZERO;
        }
        self.storage
            .borrow()
            .as_ref()
            .map(EnergyStorage::capacity)
            .unwrap_or(PumpkinFlux::ZERO)
    }
    fn extract(&self, amount: PumpkinFlux) -> PumpkinFlux {
        match self.storage.borrow_mut().as_mut() {
            Some(s) => s.extract(amount, Action::Execute),
            None => PumpkinFlux::ZERO,
        }
    }
}

/// Controller node.
pub struct ControllerNetworkNode {
    base: AbstractNetworkNode,
    energy: Rc<ControllerEnergy>,
    active_flag: Rc<Cell<bool>>,
}

impl ControllerNetworkNode {
    /// New controller with no buffer yet.
    #[must_use]
    pub fn new() -> Self {
        let active_flag = Rc::new(Cell::new(false));
        Self {
            base: AbstractNetworkNode::new(PumpkinFlux::ZERO),
            energy: Rc::new(ControllerEnergy {
                storage: RefCell::new(None),
                active: active_flag.clone(),
            }),
            active_flag,
        }
    }

    /// Attach a buffer.
    pub fn set_energy_storage(&mut self, storage: EnergyStorageImpl) {
        *self.energy.storage.borrow_mut() = Some(storage);
    }

    /// Attach the default controller buffer from config.
    pub fn set_default_buffer(&mut self, config: &EnergyConfig) {
        self.set_energy_storage(EnergyStorageImpl::controller(config));
    }

    /// LED state.
    #[must_use]
    pub fn state(&self) -> ControllerEnergyState {
        if !self.base.is_active() || self.energy.storage.borrow().is_none() {
            return ControllerEnergyState::Off;
        }
        let stored = self
            .energy
            .storage
            .borrow()
            .as_ref()
            .map(EnergyStorage::stored)
            .unwrap_or(PumpkinFlux::ZERO);
        let cap = self
            .energy
            .storage
            .borrow()
            .as_ref()
            .map(EnergyStorage::capacity)
            .unwrap_or(PumpkinFlux::ZERO);
        if cap.get() == 0 {
            return ControllerEnergyState::Off;
        }
        let pct = stored.get() as f64 / cap.get() as f64;
        if pct >= 0.4 {
            ControllerEnergyState::On
        } else if pct >= 0.3 {
            ControllerEnergyState::NearlyOn
        } else if pct >= 0.01 {
            ControllerEnergyState::NearlyOff
        } else {
            ControllerEnergyState::Off
        }
    }

    /// Actual stored, ignoring activeness.
    #[must_use]
    pub fn actual_stored(&self) -> PumpkinFlux {
        self.energy
            .storage
            .borrow()
            .as_ref()
            .map(EnergyStorage::stored)
            .unwrap_or(PumpkinFlux::ZERO)
    }

    /// Actual capacity, ignoring activeness.
    #[must_use]
    pub fn actual_capacity(&self) -> PumpkinFlux {
        self.energy
            .storage
            .borrow()
            .as_ref()
            .map(EnergyStorage::capacity)
            .unwrap_or(PumpkinFlux::ZERO)
    }

    /// Set active.
    pub fn set_active(&mut self, active: bool) {
        self.base.set_active(active);
        self.active_flag.set(active);
    }

    /// Active?
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.base.is_active()
    }
}

impl Default for ControllerNetworkNode {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkNode for ControllerNetworkNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.base.network()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        self.base.set_network(network);
    }
    fn energy_provider(&self) -> Option<Rc<dyn EnergyProvider>> {
        Some(self.energy.clone())
    }
}

/// Disk drive: N slots of item disks, exposed as one composite storage.
pub struct DiskDriveNetworkNode {
    base: AbstractNetworkNode,
    slots: Vec<Option<StorageHandle<String>>>,
    exposed: CompositeStorageImpl<String>,
    exposed_handle: StorageHandle<String>,
    energy_per_disk: PumpkinFlux,
    base_energy: PumpkinFlux,
}

impl DiskDriveNetworkNode {
    /// `size` slots. Energy from config (disk drive + per disk).
    #[must_use]
    pub fn new(config: &EnergyConfig, size: usize) -> Self {
        let exposed = CompositeStorageImpl::new();
        let exposed_handle = jos_storage::handle(exposed.clone());
        Self {
            base: AbstractNetworkNode::new(config.usage.disk_drive),
            slots: vec![None; size],
            exposed,
            exposed_handle,
            energy_per_disk: config.usage.disk_drive_per_disk,
            base_energy: config.usage.disk_drive,
        }
    }

    /// Slot count.
    #[must_use]
    pub fn size(&self) -> usize {
        self.slots.len()
    }

    /// Insert a disk in `index`.
    pub fn set_disk(&mut self, index: usize, disk: Option<StorageHandle<String>>) {
        if let Some(old) = self.slots[index].take() {
            if self.base.is_active() {
                self.exposed.remove_source(&old);
            }
        }
        if let Some(new) = disk {
            if self.base.is_active() {
                self.exposed.add_source(new.clone());
            }
            self.slots[index] = Some(new);
        }
        self.refresh_energy();
    }

    fn refresh_energy(&mut self) {
        let occupied = self.slots.iter().filter(|s| s.is_some()).count() as i64;
        self.base.set_energy_usage(PumpkinFlux(
            self.base_energy.get() + self.energy_per_disk.get() * occupied,
        ));
    }

    /// LED for a slot.
    #[must_use]
    pub fn state(&self, index: usize) -> StorageState {
        match &self.slots[index] {
            None => StorageState::None,
            Some(_) if !self.base.is_active() => StorageState::Inactive,
            Some(s) => match s.borrow().capacity() {
                Some(cap) => jos_storage::StateTrackedStorage::<String>::compute_state_for(
                    cap,
                    s.borrow().get_stored(),
                ),
                None => StorageState::Normal,
            },
        }
    }

    /// Set active, exposing or hiding disks.
    pub fn set_active(&mut self, active: bool) {
        let was = self.base.is_active();
        self.base.set_active(active);
        if was == active {
            return;
        }
        if active {
            for s in self.slots.iter().flatten() {
                self.exposed.add_source(s.clone());
            }
        } else {
            self.exposed.clear_sources();
        }
    }

    /// Stored across disks.
    #[must_use]
    pub fn stored(&self) -> i64 {
        self.slots
            .iter()
            .filter_map(|s| s.as_ref().map(|h| h.borrow().get_stored()))
            .sum()
    }

    /// Capacity across disks.
    #[must_use]
    pub fn capacity(&self) -> i64 {
        self.slots
            .iter()
            .filter_map(|s| s.as_ref().and_then(|h| h.borrow().capacity()))
            .sum()
    }

    /// Do work.
    pub fn do_work(&mut self) {
        self.base.do_work();
    }

    /// Energy usage.
    #[must_use]
    pub fn energy_usage(&self) -> PumpkinFlux {
        self.base.energy_usage()
    }
}

impl NetworkNode for DiskDriveNetworkNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.base.network()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        self.base.set_network(network);
    }
    fn storage_provider(&self) -> Option<StorageHandle<String>> {
        Some(self.exposed_handle.clone())
    }
}

/// Importer.
pub struct ImporterNetworkNode {
    base: AbstractNetworkNode,
    filter: Filter<String>,
    actor: NetworkNodeActor,
    transfer: Option<Box<dyn ImporterTransferStrategy>>,
}

impl ImporterNetworkNode {
    /// Construct with config usage.
    #[must_use]
    pub fn new(config: &EnergyConfig) -> Self {
        Self::with_usage(config.usage.importer)
    }

    /// Construct with explicit usage.
    #[must_use]
    pub fn with_usage(energy_usage: PumpkinFlux) -> Self {
        Self {
            base: AbstractNetworkNode::new(energy_usage),
            filter: Filter::new(),
            actor: NetworkNodeActor::new("Importer"),
            transfer: None,
        }
    }

    /// Strategy.
    pub fn set_transfer_strategy(&mut self, strategy: Box<dyn ImporterTransferStrategy>) {
        self.transfer = Some(strategy);
    }

    /// Filter mode.
    pub fn set_filter_mode(&mut self, mode: FilterMode) {
        self.filter.set_mode(mode);
    }

    /// Filters.
    pub fn set_filters(&mut self, filters: impl IntoIterator<Item = String>) {
        self.filter.set_filters(filters);
    }

    /// Tick.
    pub fn do_work(&mut self) {
        self.base.do_work();
        if !self.base.is_active() {
            return;
        }
        let Some(net) = self.base.network() else {
            return;
        };
        if let Some(strategy) = &mut self.transfer {
            strategy.transfer(&self.filter, &self.actor, &net);
        }
    }

    /// Set active.
    pub fn set_active(&mut self, active: bool) {
        self.base.set_active(active);
    }

    /// Energy usage.
    #[must_use]
    pub fn energy_usage(&self) -> PumpkinFlux {
        self.base.energy_usage()
    }

    /// Set usage.
    pub fn set_energy_usage(&mut self, usage: PumpkinFlux) {
        self.base.set_energy_usage(usage);
    }
}

impl NetworkNode for ImporterNetworkNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.base.network()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        self.base.set_network(network);
    }
}

/// Exporter scheduled task.
struct ExporterTask {
    filter: String,
    last_result: Option<crate::transfer::ExporterResult>,
}

/// Exporter.
pub struct ExporterNetworkNode {
    base: AbstractNetworkNode,
    actor: NetworkNodeActor,
    tasks: Vec<ExporterTask>,
    transfer: Option<Box<dyn ExporterTransferStrategy>>,
    scheduling: Option<Box<dyn crate::transfer::SchedulingMode>>,
}

impl ExporterNetworkNode {
    /// Construct from config.
    #[must_use]
    pub fn new(config: &EnergyConfig) -> Self {
        Self::with_usage(config.usage.exporter)
    }

    /// Explicit usage.
    #[must_use]
    pub fn with_usage(energy_usage: PumpkinFlux) -> Self {
        Self {
            base: AbstractNetworkNode::new(energy_usage),
            actor: NetworkNodeActor::new("Exporter"),
            tasks: Vec::new(),
            transfer: None,
            scheduling: Some(Box::new(crate::transfer::DefaultSchedulingMode)),
        }
    }

    /// Strategy.
    pub fn set_transfer_strategy(&mut self, strategy: Box<dyn ExporterTransferStrategy>) {
        self.transfer = Some(strategy);
    }

    /// Scheduling.
    pub fn set_scheduling_mode(&mut self, mode: Box<dyn crate::transfer::SchedulingMode>) {
        self.scheduling = Some(mode);
    }

    /// Filter list.
    pub fn set_filters(&mut self, filters: Vec<String>) {
        let mut updated = Vec::new();
        for (i, filter) in filters.into_iter().enumerate() {
            let last = self
                .tasks
                .get(i)
                .filter(|t| t.filter == filter)
                .and_then(|t| t.last_result);
            updated.push(ExporterTask {
                filter,
                last_result: last,
            });
        }
        self.tasks = updated;
    }

    /// Last result for filter index.
    #[must_use]
    pub fn last_result(&self, filter_index: usize) -> Option<crate::transfer::ExporterResult> {
        self.tasks.get(filter_index).and_then(|t| t.last_result)
    }

    /// Tick.
    pub fn do_work(&mut self) {
        self.base.do_work();
        if !self.base.is_active() || self.base.network().is_none() {
            return;
        }
        // SchedulingMode::execute needs to run tasks; we inline default: first success wins.
        let Some(net) = self.base.network() else {
            return;
        };
        if let Some(strategy) = &mut self.transfer {
            for task in &mut self.tasks {
                let result = strategy.transfer(&task.filter, &self.actor, &net);
                task.last_result = Some(result);
                if result == crate::transfer::ExporterResult::Exported {
                    break;
                }
            }
        }
    }

    /// Set active.
    pub fn set_active(&mut self, active: bool) {
        self.base.set_active(active);
    }

    /// Energy usage.
    #[must_use]
    pub fn energy_usage(&self) -> PumpkinFlux {
        self.base.energy_usage()
    }

    /// Set usage.
    pub fn set_energy_usage(&mut self, usage: PumpkinFlux) {
        self.base.set_energy_usage(usage);
    }
}

impl NetworkNode for ExporterNetworkNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.base.network()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        self.base.set_network(network);
    }
}
