//! Pumpkin Flux (PF) energy unit.
//!
//! RS2 Forge Energy (FE) values map 1:1 onto PF.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};

/// Energy quantity in Pumpkin Flux (PF).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct PumpkinFlux(pub i64);

impl PumpkinFlux {
    /// Zero PF.
    pub const ZERO: Self = Self(0);
    /// Saturating max (matches Java `Long.MAX_VALUE` overflow guard).
    pub const MAX: Self = Self(i64::MAX);

    /// Construct from a raw PF count.
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    /// Raw PF count.
    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }

    /// True when this is zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Saturating add, matching RS2 energy-network overflow to `Long.MAX_VALUE`.
    #[must_use]
    pub const fn saturating_add(self, other: Self) -> Self {
        match self.0.checked_add(other.0) {
            Some(v) if v >= 0 => Self(v),
            _ => Self::MAX,
        }
    }
}

impl fmt::Display for PumpkinFlux {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} PF", self.0)
    }
}

impl From<i64> for PumpkinFlux {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<PumpkinFlux> for i64 {
    fn from(value: PumpkinFlux) -> Self {
        value.0
    }
}

impl Add for PumpkinFlux {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl AddAssign for PumpkinFlux {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for PumpkinFlux {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl SubAssign for PumpkinFlux {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}
