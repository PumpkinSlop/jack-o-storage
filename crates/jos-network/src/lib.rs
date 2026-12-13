//! Storage network: graph, energy, controller, disk drive, importer, exporter, grid watcher.
//!
//! Ported from Refined Storage 2 `refinedstorage-network-api` and `refinedstorage-network`
//! (https://github.com/refinedmods/refinedstorage2).
//! Copyright (c) 2020-2026 Refined Mods, MIT.
//!
//! Autocrafting, wireless, security, relays, and fluids are deferred. Detector /
//! interface / constructor plugin wiring lives in `jos-pumpkin`.

mod energy;
mod graph;
mod grid;
mod node;
mod transfer;

pub use energy::{
    EnergyNetworkComponent, EnergyNetworkComponentImpl, EnergyProvider, EnergyStorage,
    EnergyStorageImpl,
};
pub use graph::{
    ConnectionProvider, Connections, ContainerHandle, GraphListener, GraphNetworkComponent,
    GraphNetworkComponentImpl, Network, NetworkBuilder, NetworkBuilderImpl, NetworkComponent,
    NetworkFactory, NetworkHandle, NetworkNode, SimpleContainer, StorageNetworkComponentImpl,
    TestConnectionProvider,
};
pub use grid::{
    GridExtractMode, GridInsertMode, GridNetworkNode, GridOperations, GridOperationsImpl,
    GridWatcher, GridWatcherManager, GridWatcherManagerImpl, RecordingGridWatcher,
};
pub use node::{
    AbstractNetworkNode, ControllerEnergyState, ControllerNetworkNode, DiskDriveNetworkNode,
    ExporterNetworkNode, ImporterNetworkNode, NetworkNodeActor,
};
pub use transfer::{
    DefaultSchedulingMode, ExporterResult, ExporterTransferStrategy, ExporterTransferStrategyImpl,
    ImporterSource, ImporterTransferStrategy, ImporterTransferStrategyImpl, RandomSchedulingMode,
    RoundRobinSchedulingMode, SchedulingMode,
};

/// Default network factory with graph, energy, and storage components.
#[must_use]
pub fn default_network_factory() -> NetworkFactory {
    NetworkFactory::standard()
}

#[cfg(test)]
mod tests;
