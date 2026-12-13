//! Serde config for capacities and per-tick energy costs.
//!
//! Per-tick usage and disk sizes match RS2 `DefaultEnergyUsage` / `ItemStorageVariant`
//! (FE → PF). Controller capacity is 32_000 PF (live / glow), not RS2's 1000 FE.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::energy::PumpkinFlux;

/// Root energy / capacity configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EnergyConfig {
    /// Controller buffer.
    pub controller: ControllerConfig,
    /// Per-tick PF costs.
    pub usage: UsageConfig,
    /// Item disk capacities (resource units, not PF).
    pub disk: DiskConfig,
    /// Wireless / portable defaults (deferred features; kept for 1:1 RS2 data).
    pub wireless: WirelessConfig,
}

impl EnergyConfig {
    /// Built-in defaults (same as `config/energy.toml` in this repo).
    #[must_use]
    pub fn builtin() -> Self {
        Self::default()
    }

    /// Load from a TOML file. Missing keys fall back to [`Self::default`].
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path.as_ref())?;
        Self::from_toml_str(&text)
    }

    /// Parse TOML text.
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(text)?)
    }

    /// Try `config/energy.toml` then cwd-relative paths, else builtin defaults.
    #[must_use]
    pub fn load_or_default() -> Self {
        const CANDIDATES: &[&str] = &[
            "config/energy.toml",
            "../config/energy.toml",
            "../../config/energy.toml",
            "../../../config/energy.toml",
        ];
        for path in CANDIDATES {
            if let Ok(cfg) = Self::load_from_path(path) {
                return cfg;
            }
        }
        Self::builtin()
    }
}

/// Controller energy buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControllerConfig {
    /// Buffer capacity in PF (32_000; 10% nearly-off glow is tuned to this).
    pub capacity: PumpkinFlux,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            capacity: PumpkinFlux(32_000),
        }
    }
}

/// Per-tick PF costs. Field names match RS2 `DefaultEnergyUsage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageConfig {
    /// Cable.
    pub cable: PumpkinFlux,
    /// Importer.
    pub importer: PumpkinFlux,
    /// Exporter.
    pub exporter: PumpkinFlux,
    /// Interface.
    pub interface: PumpkinFlux,
    /// External storage.
    pub external_storage: PumpkinFlux,
    /// Detector.
    pub detector: PumpkinFlux,
    /// Grid.
    pub grid: PumpkinFlux,
    /// Pattern grid.
    pub pattern_grid: PumpkinFlux,
    /// Crafting grid.
    pub crafting_grid: PumpkinFlux,
    /// Disk drive base.
    pub disk_drive: PumpkinFlux,
    /// Disk drive extra per occupied slot.
    pub disk_drive_per_disk: PumpkinFlux,
    /// Disk interface base.
    pub disk_interface: PumpkinFlux,
    /// Disk interface extra per occupied slot.
    pub disk_interface_per_disk: PumpkinFlux,
    /// Constructor.
    pub constructor: PumpkinFlux,
    /// Destructor.
    pub destructor: PumpkinFlux,
    /// Storage monitor.
    pub storage_monitor: PumpkinFlux,
    /// Network receiver.
    pub network_receiver: PumpkinFlux,
    /// Network transmitter.
    pub network_transmitter: PumpkinFlux,
    /// Security manager.
    pub security_manager: PumpkinFlux,
    /// Relay input side.
    pub relay_input_network: PumpkinFlux,
    /// Relay output side.
    pub relay_output_network: PumpkinFlux,
    /// Autocrafter base.
    pub autocrafter: PumpkinFlux,
    /// Autocrafter extra per pattern.
    pub autocrafter_per_pattern: PumpkinFlux,
    /// Autocrafter manager.
    pub autocrafter_manager: PumpkinFlux,
    /// Autocrafting monitor.
    pub autocrafting_monitor: PumpkinFlux,
    /// 1k storage block.
    pub one_k_storage_block: PumpkinFlux,
    /// 4k storage block.
    pub four_k_storage_block: PumpkinFlux,
    /// 16k storage block.
    pub sixteen_k_storage_block: PumpkinFlux,
    /// 64k storage block.
    pub sixty_four_k_storage_block: PumpkinFlux,
    /// Creative storage block.
    pub creative_storage_block: PumpkinFlux,
    /// Speed upgrade.
    pub speed_upgrade: PumpkinFlux,
    /// Stack upgrade.
    pub stack_upgrade: PumpkinFlux,
    /// Fortune I.
    pub fortune_1_upgrade: PumpkinFlux,
    /// Fortune II.
    pub fortune_2_upgrade: PumpkinFlux,
    /// Fortune III.
    pub fortune_3_upgrade: PumpkinFlux,
    /// Silk touch upgrade.
    pub silk_touch_upgrade: PumpkinFlux,
    /// Regulator upgrade.
    pub regulator_upgrade: PumpkinFlux,
    /// Range upgrade.
    pub range_upgrade: PumpkinFlux,
    /// Creative range upgrade.
    pub creative_range_upgrade: PumpkinFlux,
    /// Autocrafting upgrade.
    pub autocrafting_upgrade: PumpkinFlux,
    /// Security card.
    pub security_card: PumpkinFlux,
    /// Fallback security card.
    pub fallback_security_card: PumpkinFlux,
    /// Wireless transmitter.
    pub wireless_transmitter: PumpkinFlux,
}

impl Default for UsageConfig {
    fn default() -> Self {
        Self {
            cable: PumpkinFlux(0),
            importer: PumpkinFlux(2),
            exporter: PumpkinFlux(2),
            interface: PumpkinFlux(4),
            external_storage: PumpkinFlux(6),
            detector: PumpkinFlux(2),
            grid: PumpkinFlux(10),
            pattern_grid: PumpkinFlux(14),
            crafting_grid: PumpkinFlux(14),
            disk_drive: PumpkinFlux(10),
            disk_drive_per_disk: PumpkinFlux(4),
            disk_interface: PumpkinFlux(6),
            disk_interface_per_disk: PumpkinFlux(4),
            constructor: PumpkinFlux(3),
            destructor: PumpkinFlux(3),
            storage_monitor: PumpkinFlux(4),
            network_receiver: PumpkinFlux(8),
            network_transmitter: PumpkinFlux(32),
            security_manager: PumpkinFlux(16),
            relay_input_network: PumpkinFlux(8),
            relay_output_network: PumpkinFlux(8),
            autocrafter: PumpkinFlux(4),
            autocrafter_per_pattern: PumpkinFlux(2),
            autocrafter_manager: PumpkinFlux(16),
            autocrafting_monitor: PumpkinFlux(16),
            one_k_storage_block: PumpkinFlux(2),
            four_k_storage_block: PumpkinFlux(4),
            sixteen_k_storage_block: PumpkinFlux(6),
            sixty_four_k_storage_block: PumpkinFlux(8),
            creative_storage_block: PumpkinFlux(16),
            speed_upgrade: PumpkinFlux(4),
            stack_upgrade: PumpkinFlux(16),
            fortune_1_upgrade: PumpkinFlux(10),
            fortune_2_upgrade: PumpkinFlux(12),
            fortune_3_upgrade: PumpkinFlux(14),
            silk_touch_upgrade: PumpkinFlux(16),
            regulator_upgrade: PumpkinFlux(16),
            range_upgrade: PumpkinFlux(8),
            creative_range_upgrade: PumpkinFlux(0),
            autocrafting_upgrade: PumpkinFlux(8),
            security_card: PumpkinFlux(2),
            fallback_security_card: PumpkinFlux(4),
            wireless_transmitter: PumpkinFlux(16),
        }
    }
}

/// Item storage disk capacities in resource units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskConfig {
    /// 1k disk.
    pub one_k: i64,
    /// 4k disk.
    pub four_k: i64,
    /// 16k disk.
    pub sixteen_k: i64,
    /// 64k disk.
    pub sixty_four_k: i64,
}

impl Default for DiskConfig {
    fn default() -> Self {
        Self {
            one_k: 1024,
            four_k: 1024 * 4,
            sixteen_k: 1024 * 4 * 4,
            sixty_four_k: 1024 * 4 * 4 * 4,
        }
    }
}

/// Wireless / portable energy values kept for later milestones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WirelessConfig {
    /// Wireless grid buffer.
    pub grid_capacity: PumpkinFlux,
    /// Cost to open a wireless grid.
    pub grid_open: PumpkinFlux,
    /// Cost to insert via wireless grid.
    pub grid_insert: PumpkinFlux,
    /// Cost to extract via wireless grid.
    pub grid_extract: PumpkinFlux,
    /// Wireless transmitter base range.
    pub transmitter_base_range: i32,
    /// Portable grid buffer.
    pub portable_grid_capacity: PumpkinFlux,
    /// Cost to open a portable grid.
    pub portable_grid_open: PumpkinFlux,
    /// Cost to insert via portable grid.
    pub portable_grid_insert: PumpkinFlux,
    /// Cost to extract via portable grid.
    pub portable_grid_extract: PumpkinFlux,
    /// Range added per range upgrade.
    pub range_upgrade_range: i32,
}

impl Default for WirelessConfig {
    fn default() -> Self {
        Self {
            grid_capacity: PumpkinFlux(1000),
            grid_open: PumpkinFlux(5),
            grid_insert: PumpkinFlux(5),
            grid_extract: PumpkinFlux(5),
            transmitter_base_range: 16,
            portable_grid_capacity: PumpkinFlux(1000),
            portable_grid_open: PumpkinFlux(5),
            portable_grid_insert: PumpkinFlux(5),
            portable_grid_extract: PumpkinFlux(5),
            range_upgrade_range: 8,
        }
    }
}

/// Config load error.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// Filesystem error.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// TOML parse error.
    #[error(transparent)]
    Toml(#[from] toml::de::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_controller_buffer_is_32000_pf() {
        assert_eq!(
            EnergyConfig::default().controller.capacity,
            PumpkinFlux(32_000)
        );
    }

    #[test]
    fn bundled_toml_matches_defaults() {
        let text = include_str!("../../../config/energy.toml");
        let cfg = EnergyConfig::from_toml_str(text).expect("parse bundled energy.toml");
        let def = EnergyConfig::default();
        assert_eq!(cfg.controller, def.controller);
        assert_eq!(cfg.usage, def.usage);
        assert_eq!(cfg.disk, def.disk);
    }

    #[test]
    fn disk_capacities_match_rs2_item_storage_variant() {
        let d = DiskConfig::default();
        assert_eq!(d.one_k, 1024);
        assert_eq!(d.four_k, 4096);
        assert_eq!(d.sixteen_k, 16384);
        assert_eq!(d.sixty_four_k, 65536);
    }
}
