//! Energy storage in Pumpkin Flux, matching RS2 `energy` package.

use jos_core::{Action, CoreValidations, EnergyConfig, PumpkinFlux};

/// Buffer that can receive/extract PF.
pub trait EnergyStorage {
    /// Stored PF.
    fn stored(&self) -> PumpkinFlux;
    /// Capacity PF.
    fn capacity(&self) -> PumpkinFlux;
    /// Receive. Returns amount received.
    fn receive(&mut self, amount: PumpkinFlux, action: Action) -> PumpkinFlux;
    /// Extract. Returns amount extracted.
    fn extract(&mut self, amount: PumpkinFlux, action: Action) -> PumpkinFlux;
}

/// In-memory energy buffer (RS2 `EnergyStorageImpl`).
#[derive(Debug, Clone)]
pub struct EnergyStorageImpl {
    capacity: PumpkinFlux,
    stored: PumpkinFlux,
}

impl EnergyStorageImpl {
    /// Capacity must be non-negative.
    #[must_use]
    pub fn new(capacity: PumpkinFlux) -> Self {
        CoreValidations::validate_not_negative(capacity.get(), "Capacity must be non-negative");
        Self {
            capacity,
            stored: PumpkinFlux::ZERO,
        }
    }

    /// Controller buffer from config (default 32_000 PF).
    #[must_use]
    pub fn controller(config: &EnergyConfig) -> Self {
        Self::new(config.controller.capacity)
    }
}

impl EnergyStorage for EnergyStorageImpl {
    fn stored(&self) -> PumpkinFlux {
        self.stored
    }
    fn capacity(&self) -> PumpkinFlux {
        self.capacity
    }
    fn receive(&mut self, amount: PumpkinFlux, action: Action) -> PumpkinFlux {
        let space = PumpkinFlux(self.capacity.get() - self.stored.get());
        let max_receive = PumpkinFlux(amount.get().min(space.get()));
        if max_receive.get() > 0 && action.is_execute() {
            self.stored = PumpkinFlux(self.stored.get() + max_receive.get());
        }
        max_receive
    }
    fn extract(&mut self, amount: PumpkinFlux, action: Action) -> PumpkinFlux {
        let max_extract = PumpkinFlux(self.stored.get().min(amount.get()));
        if max_extract.get() > 0 && action.is_execute() {
            self.stored = PumpkinFlux(self.stored.get() - max_extract.get());
        }
        max_extract
    }
}

/// Something that can provide energy to the network.
pub trait EnergyProvider {
    /// Stored.
    fn stored(&self) -> PumpkinFlux;
    /// Capacity.
    fn capacity(&self) -> PumpkinFlux;
    /// Extract (execute). Interior-mutable so it can live behind `Rc<dyn EnergyProvider>`.
    fn extract(&self, amount: PumpkinFlux) -> PumpkinFlux;
    /// Nested contains (relays; deferred).
    fn contains(&self, _other: &dyn EnergyProvider) -> bool {
        false
    }
}

/// Network energy component.
pub trait EnergyNetworkComponent: EnergyProvider {
    /// Called when a provider is added.
    fn add_provider(&mut self, provider: std::rc::Rc<dyn EnergyProvider>);
    /// Called when a provider is removed.
    fn remove_provider(&mut self, provider: &std::rc::Rc<dyn EnergyProvider>);
}

/// Aggregates energy providers.
#[derive(Default)]
pub struct EnergyNetworkComponentImpl {
    providers: Vec<std::rc::Rc<dyn EnergyProvider>>,
}

impl EnergyNetworkComponentImpl {
    /// Empty.
    #[must_use]
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }
}

impl EnergyProvider for EnergyNetworkComponentImpl {
    fn stored(&self) -> PumpkinFlux {
        let mut stored = 0i64;
        for p in &self.providers {
            let add = p.stored().get();
            if stored.checked_add(add).is_none() || stored + add < 0 {
                return PumpkinFlux::MAX;
            }
            stored += add;
        }
        PumpkinFlux(stored)
    }

    fn capacity(&self) -> PumpkinFlux {
        let mut capacity = 0i64;
        for p in &self.providers {
            let add = p.capacity().get();
            if capacity.checked_add(add).is_none() || capacity + add < 0 {
                return PumpkinFlux::MAX;
            }
            capacity += add;
        }
        PumpkinFlux(capacity)
    }

    fn extract(&self, amount: PumpkinFlux) -> PumpkinFlux {
        let mut extracted = 0i64;
        for p in &self.providers {
            extracted += p.extract(PumpkinFlux(amount.get() - extracted)).get();
            if extracted == amount.get() {
                break;
            }
        }
        PumpkinFlux(extracted)
    }

    fn contains(&self, energy_provider: &dyn EnergyProvider) -> bool {
        for p in &self.providers {
            if p.contains(energy_provider) {
                return true;
            }
        }
        false
    }
}

impl EnergyNetworkComponent for EnergyNetworkComponentImpl {
    fn add_provider(&mut self, provider: std::rc::Rc<dyn EnergyProvider>) {
        self.providers.push(provider);
    }
    fn remove_provider(&mut self, provider: &std::rc::Rc<dyn EnergyProvider>) {
        self.providers.retain(|p| !std::rc::Rc::ptr_eq(p, provider));
    }
}
