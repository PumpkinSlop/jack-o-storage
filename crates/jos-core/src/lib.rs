//! Core types for Jack O'Storage.
//!
//! Ported from Refined Storage 2 `refinedstorage-core-api`
//! (https://github.com/refinedmods/refinedstorage2).
//! Copyright (c) 2020-2026 Refined Mods, MIT.

#![deny(missing_docs)]

mod action;
mod component;
mod config;
mod energy;
mod validations;

pub use action::Action;
pub use component::{ComponentAccessor, ComponentMap, ComponentMapFactory};
pub use config::{ControllerConfig, DiskConfig, EnergyConfig, UsageConfig, WirelessConfig};
pub use energy::PumpkinFlux;
pub use validations::{CoreValidationError, CoreValidations};
