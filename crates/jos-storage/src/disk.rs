//! Item storage disks 1k/4k/16k/64k. Capacities come from [`jos_core::EnergyConfig`].

use jos_core::EnergyConfig;
use jos_resource::Resource;

use crate::composite::{handle, StorageHandle};
use crate::limited::LimitedStorageImpl;
use crate::storage::StorageImpl;

/// RS2 `ItemStorageVariant` without creative (deferred) and without fluids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemStorageVariant {
    /// 1k (default 1024).
    OneK,
    /// 4k (default 4096).
    FourK,
    /// 16k (default 16384).
    SixteenK,
    /// 64k (default 65536).
    SixtyFourK,
}

impl ItemStorageVariant {
    /// Serialized name matching RS2 (`1k`, `4k`, …).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::OneK => "1k",
            Self::FourK => "4k",
            Self::SixteenK => "16k",
            Self::SixtyFourK => "64k",
        }
    }

    /// Capacity from config.
    #[must_use]
    pub fn capacity(self, config: &EnergyConfig) -> i64 {
        match self {
            Self::OneK => config.disk.one_k,
            Self::FourK => config.disk.four_k,
            Self::SixteenK => config.disk.sixteen_k,
            Self::SixtyFourK => config.disk.sixty_four_k,
        }
    }

    /// Idle PF cost of the matching storage *block* (disk itself has no idle cost).
    #[must_use]
    pub fn block_energy_usage(self, config: &EnergyConfig) -> jos_core::PumpkinFlux {
        match self {
            Self::OneK => config.usage.one_k_storage_block,
            Self::FourK => config.usage.four_k_storage_block,
            Self::SixteenK => config.usage.sixteen_k_storage_block,
            Self::SixtyFourK => config.usage.sixty_four_k_storage_block,
        }
    }
}

/// Factory for item disks.
pub struct ItemStorageDisk;

impl ItemStorageDisk {
    /// New empty disk of `variant` using `config` capacities.
    #[must_use]
    pub fn create<R: Resource>(
        variant: ItemStorageVariant,
        config: &EnergyConfig,
    ) -> StorageHandle<R> {
        handle(LimitedStorageImpl::new(
            handle(StorageImpl::new()),
            variant.capacity(config),
        ))
    }

    /// Disk using builtin RS2-default capacities.
    #[must_use]
    pub fn create_default<R: Resource>(variant: ItemStorageVariant) -> StorageHandle<R> {
        Self::create(variant, &EnergyConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::EmptyActor;
    use crate::test_resource::TestResource::A;
    use jos_core::Action;

    #[test]
    fn disk_capacities_match_rs2() {
        let cfg = EnergyConfig::default();
        assert_eq!(ItemStorageVariant::OneK.capacity(&cfg), 1024);
        assert_eq!(ItemStorageVariant::FourK.capacity(&cfg), 4096);
        assert_eq!(ItemStorageVariant::SixteenK.capacity(&cfg), 16384);
        assert_eq!(ItemStorageVariant::SixtyFourK.capacity(&cfg), 65536);
    }

    #[test]
    fn one_k_disk_rejects_overflow() {
        let disk = ItemStorageDisk::create_default::<crate::test_resource::TestResource>(
            ItemStorageVariant::OneK,
        );
        let actor = EmptyActor;
        let inserted = disk.borrow_mut().insert(&A, 2000, Action::Execute, &actor);
        assert_eq!(inserted, 1024);
        assert_eq!(disk.borrow().get_stored(), 1024);
        let more = disk.borrow_mut().insert(&A, 1, Action::Execute, &actor);
        assert_eq!(more, 0);
    }
}
