//! Jack O'Storage PumpkinMC plugin.
//!
//! Registers v0.1 machines, items, block entities, and a server-built resource
//! pack against PumpkinSlop/Pumpkin plugin API v0.2 (`PLUGIN_API_VERSION` 12).
//! Shared PF energy lives in `modkit-core.wasm` (upstream IPC, `pf` module;
//! routes `modkit-energy.*`).
//! Companion protocol: config-phase `Registry` + play `Hello` →
//! `set-sees-plugin-block-ids`.

#![deny(missing_docs)]

pub mod content;
mod external;
#[macro_use]
pub mod global;
pub mod logic;
pub mod nbt;
pub mod pack;
mod pf;
pub mod png;
pub mod protocol;
pub mod recipes;
mod redstone;

mod plugin;

/// Plugin crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
