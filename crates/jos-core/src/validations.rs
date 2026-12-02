//! Runtime argument checks, matching RS2 `CoreValidations`.
//!
//! Java throws `IllegalArgumentException` / `IllegalStateException` / NPE.
//! Rust panics with the same messages so ported tests stay equivalent.

use std::fmt::Debug;

/// Error type if a caller prefers `Result` over panic.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CoreValidationError {
    /// Value failed an equality check.
    #[error("{0}")]
    IllegalState(String),
    /// Value failed a range or presence check.
    #[error("{0}")]
    IllegalArgument(String),
    /// Value was unexpectedly missing.
    #[error("{0}")]
    Null(String),
}

/// Panic-based validations matching RS2 `CoreValidations`.
pub struct CoreValidations;

impl CoreValidations {
    /// Panic unless `a == b`.
    pub fn validate_equals<T: PartialEq + Debug>(a: Option<&T>, b: Option<&T>, message: &str) {
        if a != b {
            panic!("{message}");
        }
    }

    /// Panic unless `a == b` for `Copy` values wrapped as Option-like equality.
    pub fn validate_equals_val<T: PartialEq + Debug>(a: &T, b: &T, message: &str) {
        if a != b {
            panic!("{message}");
        }
    }

    /// Panic if `value` is `None`.
    pub fn validate_not_null<T>(value: Option<T>, message: &str) -> T {
        value.unwrap_or_else(|| panic!("{message}"))
    }

    /// Panic if `value` is `Some`.
    pub fn validate_null<T>(value: Option<&T>, message: &str) {
        if value.is_some() {
            panic!("{message}");
        }
    }

    /// Panic unless `value < 0`.
    pub fn validate_negative(value: i64, message: &str) {
        if value >= 0 {
            panic!("{message}");
        }
    }

    /// Panic if `value < 0`; returns `value` otherwise.
    pub fn validate_not_negative_i32(value: i32, message: &str) -> i32 {
        if value < 0 {
            panic!("{message}");
        }
        value
    }

    /// Panic if `value < 0`; returns `value` otherwise.
    pub fn validate_not_negative(value: i64, message: &str) -> i64 {
        if value < 0 {
            panic!("{message}");
        }
        value
    }

    /// Panic unless `value > 0`.
    pub fn validate_larger_than_zero(value: i64, message: &str) {
        if value <= 0 {
            panic!("{message}");
        }
    }

    /// `Ok(value)` when `value > 0`; otherwise an illegal-argument error.
    ///
    /// Plugin code should use this instead of [`Self::validate_larger_than_zero`]
    /// so a bad click cannot unwind the wasm store.
    pub fn try_larger_than_zero(value: i64, message: &str) -> Result<i64, CoreValidationError> {
        if value <= 0 {
            Err(CoreValidationError::IllegalArgument(message.to_string()))
        } else {
            Ok(value)
        }
    }

    /// Panic unless `collection` is empty.
    pub fn validate_empty<T>(collection: &[T], message: &str) {
        if !collection.is_empty() {
            panic!("{message}");
        }
    }

    /// Panic if `collection` is empty.
    pub fn validate_not_empty<T>(collection: &[T], message: &str) {
        if collection.is_empty() {
            panic!("{message}");
        }
    }

    /// Panic unless `collection` contains `value`.
    pub fn validate_contains<T: PartialEq>(collection: &[T], value: &T, message: &str) {
        if !collection.contains(value) {
            panic!("{message}");
        }
    }

    /// Panic if `collection` contains `value`.
    pub fn validate_not_contains<T: PartialEq>(collection: &[T], value: &T, message: &str) {
        if collection.contains(value) {
            panic!("{message}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_validate_equals() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_equals_val(&1, &2, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_equals::<i32>(None, Some(&2), "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_equals::<i32>(Some(&1), None, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_equals_val(&1, &1, "bla");
        CoreValidations::validate_equals::<i32>(None, None, "bla");
    }

    #[test]
    fn should_validate_null() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_null(Some(&"not null"), "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_null::<&str>(None, "bla");
    }

    #[test]
    fn should_validate_not_null() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_not_null::<&str>(None, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        assert_eq!(
            CoreValidations::validate_not_null(Some("not null"), "bla"),
            "not null"
        );
    }

    #[test]
    fn should_validate_not_negative_int() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_not_negative_i32(-1, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_not_negative_i32(0, "bla");
        CoreValidations::validate_not_negative_i32(1, "bla");
        assert_eq!(CoreValidations::validate_not_negative_i32(1, "test"), 1);
    }

    #[test]
    fn should_validate_not_negative_long() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_not_negative(-1, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_not_negative(0, "bla");
        CoreValidations::validate_not_negative(1, "bla");
        assert_eq!(CoreValidations::validate_not_negative(1, "test"), 1);
    }

    #[test]
    fn should_validate_negative() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_negative(0, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_negative(1, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_negative(-1, "bla");
        CoreValidations::validate_negative(-2, "bla");
    }

    #[test]
    fn should_validate_larger_than_zero() {
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_larger_than_zero(0, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_larger_than_zero(-1, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_larger_than_zero(1, "bla");
        CoreValidations::validate_larger_than_zero(2, "bla");

        assert!(CoreValidations::try_larger_than_zero(0, "bla").is_err());
        assert!(CoreValidations::try_larger_than_zero(-1, "bla").is_err());
        assert_eq!(CoreValidations::try_larger_than_zero(1, "bla").unwrap(), 1);
    }

    #[test]
    fn should_validate_not_empty() {
        let bad: Vec<i32> = vec![];
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_not_empty(&bad, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_not_empty(&[1], "bla");
    }

    #[test]
    fn should_validate_empty() {
        let bad = vec![1];
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_empty(&bad, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        let empty: Vec<i32> = vec![];
        CoreValidations::validate_empty(&empty, "bla");
    }

    #[test]
    fn should_validate_contains() {
        let bad = vec![1];
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_contains(&bad, &2, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_contains(&[1], &1, "bla");
    }

    #[test]
    fn should_validate_not_contains() {
        let bad = vec![1];
        let err = std::panic::catch_unwind(|| {
            CoreValidations::validate_not_contains(&bad, &1, "bla");
        })
        .unwrap_err();
        assert_eq!(err.downcast_ref::<String>().unwrap(), "bla");

        CoreValidations::validate_not_contains(&[1], &2, "bla");
    }
}
