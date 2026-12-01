//! Importer / exporter transfer strategies and scheduling.

use jos_core::Action;
use jos_resource::Filter;
use jos_storage::{Actor, Storage, StorageHandle, TransferHelper};

use crate::graph::{NetworkHandle, StorageNetworkComponentImpl};

/// Scheduling mode (RS2 `SchedulingMode`).
pub trait SchedulingMode {
    /// Run tasks until one succeeds (implementation-defined order).
    fn execute(&mut self, tasks: &mut [Box<dyn FnMut() -> bool>]);
}

/// First-success-wins.
pub struct DefaultSchedulingMode;

impl SchedulingMode for DefaultSchedulingMode {
    fn execute(&mut self, tasks: &mut [Box<dyn FnMut() -> bool>]) {
        for task in tasks {
            if task() {
                return;
            }
        }
    }
}

/// Round-robin.
pub struct RoundRobinSchedulingMode {
    index: usize,
}

impl RoundRobinSchedulingMode {
    /// Start at `index`.
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self { index }
    }
}

impl SchedulingMode for RoundRobinSchedulingMode {
    fn execute(&mut self, tasks: &mut [Box<dyn FnMut() -> bool>]) {
        if tasks.is_empty() {
            return;
        }
        let start = self.index % tasks.len();
        for i in start..tasks.len() {
            if tasks[i]() {
                self.index = (self.index + 1) % tasks.len();
                return;
            }
        }
        self.index = 0;
    }
}

/// Random (caller supplies shuffle).
pub struct RandomSchedulingMode<F> {
    shuffle: F,
}

impl<F: FnMut(&mut [Box<dyn FnMut() -> bool>])> RandomSchedulingMode<F> {
    /// Construct.
    pub fn new(shuffle: F) -> Self {
        Self { shuffle }
    }
}

impl<F: FnMut(&mut [Box<dyn FnMut() -> bool>])> SchedulingMode for RandomSchedulingMode<F> {
    fn execute(&mut self, tasks: &mut [Box<dyn FnMut() -> bool>]) {
        if tasks.is_empty() {
            return;
        }
        (self.shuffle)(tasks);
        for task in tasks {
            if task() {
                return;
            }
        }
    }
}

/// External inventory the importer pulls from.
pub trait ImporterSource {
    /// Resource keys currently visible (order matters).
    fn resources(&self) -> Vec<String>;
    /// Extract from this source.
    fn extract(&mut self, resource: &str, amount: i64, action: Action, actor: &dyn Actor) -> i64;
    /// Insert leftover back.
    fn insert(&mut self, resource: &str, amount: i64, action: Action, actor: &dyn Actor) -> i64;
}

/// Importer transfer.
pub trait ImporterTransferStrategy {
    /// Transfer matching filter into the network. Returns whether anything moved.
    fn transfer(
        &mut self,
        filter: &Filter<String>,
        actor: &dyn Actor,
        network: &NetworkHandle,
    ) -> bool;
}

/// Default importer strategy.
pub struct ImporterTransferStrategyImpl {
    source: StorageHandle<String>,
    transfer_quota: i64,
}

impl ImporterTransferStrategyImpl {
    /// Quota per tick (per resource identity, matching RS2 ToLongFunction).
    #[must_use]
    pub fn new(source: StorageHandle<String>, transfer_quota: i64) -> Self {
        Self {
            source,
            transfer_quota,
        }
    }
}

impl ImporterTransferStrategy for ImporterTransferStrategyImpl {
    fn transfer(
        &mut self,
        filter: &Filter<String>,
        actor: &dyn Actor,
        network: &NetworkHandle,
    ) -> bool {
        let mut total = 0i64;
        let mut transfer_quota = 0i64;
        let mut working: Option<String> = None;
        let resources: Vec<String> = self
            .source
            .borrow()
            .get_all()
            .into_iter()
            .map(|ra| ra.resource)
            .collect();
        for resource in resources {
            if let Some(ref working_resource) = working {
                if working_resource == &resource {
                    total += self.do_transfer(network, actor, transfer_quota, total, &resource);
                }
            } else if filter.is_allowed(&resource) {
                transfer_quota = self.transfer_quota;
                let transferred = if transfer_quota > 0 {
                    self.do_transfer(network, actor, transfer_quota, total, &resource)
                } else {
                    0
                };
                if transferred > 0 {
                    working = Some(resource);
                }
                total += transferred;
            }
            if total >= transfer_quota && transfer_quota != 0 {
                break;
            }
        }
        total > 0
    }
}

impl ImporterTransferStrategyImpl {
    fn do_transfer(
        &mut self,
        network: &NetworkHandle,
        actor: &dyn Actor,
        transfer_quota: i64,
        total: i64,
        resource: &str,
    ) -> i64 {
        let amount = transfer_quota - total;
        let mut source = self.source.clone();
        network.with_component_mut(|storage: &mut StorageNetworkComponentImpl| {
            TransferHelper::transfer(
                &resource.to_string(),
                amount,
                actor,
                &mut source,
                storage,
                jos_storage::TransferLeftover::ReturnToSource,
            )
        })
    }
}

/// Exporter result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExporterResult {
    /// Exported.
    Exported,
    /// Destination rejected.
    DestinationDoesNotAccept,
    /// Resource missing in network.
    ResourceMissing,
    /// Quota skipped.
    Skipped,
}

/// Exporter transfer.
pub trait ExporterTransferStrategy {
    /// Transfer one filter resource.
    fn transfer(
        &mut self,
        resource: &str,
        actor: &dyn Actor,
        network: &NetworkHandle,
    ) -> ExporterResult;
}

/// Default exporter strategy.
pub struct ExporterTransferStrategyImpl {
    destination: StorageHandle<String>,
    transfer_quota: i64,
}

impl ExporterTransferStrategyImpl {
    /// Construct.
    #[must_use]
    pub fn new(destination: StorageHandle<String>, transfer_quota: i64) -> Self {
        Self {
            destination,
            transfer_quota,
        }
    }
}

impl ExporterTransferStrategy for ExporterTransferStrategyImpl {
    fn transfer(
        &mut self,
        resource: &str,
        actor: &dyn Actor,
        network: &NetworkHandle,
    ) -> ExporterResult {
        let amount = self.transfer_quota;
        if amount <= 0 {
            return ExporterResult::Skipped;
        }
        let key = resource.to_string();
        network.with_component_mut(|storage: &mut StorageNetworkComponentImpl| {
            let extracted_sim = storage.extract(&key, amount, Action::Simulate, actor);
            if extracted_sim == 0 {
                return ExporterResult::ResourceMissing;
            }
            let inserted_sim =
                self.destination
                    .borrow_mut()
                    .insert(&key, extracted_sim, Action::Simulate, actor);
            if inserted_sim <= 0 {
                return ExporterResult::DestinationDoesNotAccept;
            }
            let extracted = storage.extract(&key, inserted_sim, Action::Execute, actor);
            if extracted == 0 {
                return ExporterResult::ResourceMissing;
            }
            let inserted =
                self.destination
                    .borrow_mut()
                    .insert(&key, extracted, Action::Execute, actor);
            let leftover = extracted - inserted;
            if leftover > 0 {
                TransferHelper::handle_leftover(&key, actor, storage, leftover);
            }
            ExporterResult::Exported
        })
    }
}
