//! Resource identity and amount, matching RS2 `ResourceKey` / `ResourceAmount`.

use std::fmt::Debug;
use std::hash::Hash;

use jos_core::CoreValidations;

/// Marker for a resource identity.
///
/// RS2 uses an empty `ResourceKey` interface. Any `Clone + Eq + Hash` type
/// works here (item id, later fluid id, test enums).
pub trait Resource: Clone + Eq + Hash + Debug + 'static {}

impl<T> Resource for T where T: Clone + Eq + Hash + Debug + 'static {}

/// A resource plus a strictly positive amount.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResourceAmount<R: Resource> {
    /// Resource identity.
    pub resource: R,
    /// Amount, always > 0.
    pub amount: i64,
}

impl<R: Resource> ResourceAmount<R> {
    /// Construct, panicking if `amount <= 0`.
    #[must_use]
    pub fn new(resource: R, amount: i64) -> Self {
        Self::validate(&resource, amount);
        Self { resource, amount }
    }

    /// RS2 `ResourceAmount.validate`.
    pub fn validate(_resource: &R, amount: i64) {
        CoreValidations::validate_larger_than_zero(amount, "Amount must be larger than 0");
    }
}
