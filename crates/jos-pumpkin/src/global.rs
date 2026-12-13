//! Process-wide plugin state that survives across guest tasks (copy of `pumpkin_modkit::global`).
//!
//! On `wasm32-wasip3` every exported async call (event, command, tick) runs as its own
//! component-model thread, so `std::thread_local!` hands each call a fresh, empty copy and
//! anything stored during `on_load` is invisible to later events. A plugin instance is
//! single-threaded and tasks only interleave at `await` points, so one global is both sound and
//! what plugin authors expect. Native builds (unit tests) keep real `thread_local!` so parallel
//! tests stay isolated.

use std::cell::UnsafeCell;

/// A lazily initialised global holding `T`, shared by all guest tasks of one wasm instance.
///
/// Only constructed for wasm targets by [`global_state!`]; the `Sync` impl relies on a wasm
/// instance never running two threads of plugin code at once.
pub struct Global<T> {
    cell: UnsafeCell<Option<T>>,
    init: fn() -> T,
}

// SAFETY: a wasm32 plugin instance has one linear memory driven by one thread at a time; guest
// tasks only switch at `await`, never preemptively.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    /// Creates the global; `init` runs on first use.
    pub const fn new(init: fn() -> T) -> Self {
        Self {
            cell: UnsafeCell::new(None),
            init,
        }
    }

    /// Runs `f` with the value (same shape as `LocalKey::with`).
    pub fn with<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        // SAFETY: see the `Sync` impl. The Option is written once, before any shared reference
        // is handed out; `init` must not touch this same global.
        let slot = unsafe { &mut *self.cell.get() };
        if slot.is_none() {
            *slot = Some((self.init)());
        }
        let value = slot.as_ref().expect("initialised above");
        f(value)
    }
}

/// Declares plugin state usable as `NAME.with(|s| ...)` — a true global on wasm, a
/// `thread_local!` elsewhere (so parallel unit tests do not share it).
///
/// ```ignore
/// jos_pumpkin::global_state! {
///     static STATE: RefCell<MyState> = RefCell::new(MyState::default());
/// }
/// ```
#[macro_export]
macro_rules! global_state {
    ($($(#[$meta:meta])* $vis:vis static $name:ident: $ty:ty = $init:expr;)+) => {$(
        #[cfg(target_family = "wasm")]
        $(#[$meta])*
        $vis static $name: $crate::global::Global<$ty> = $crate::global::Global::new(|| $init);
        #[cfg(not(target_family = "wasm"))]
        ::std::thread_local! {
            $(#[$meta])*
            $vis static $name: $ty = $init;
        }
    )+};
}

#[cfg(test)]
mod tests {
    use super::Global;
    use std::cell::Cell;

    static COUNTER: Global<Cell<u32>> = Global::new(|| Cell::new(7));

    #[test]
    fn global_initialises_once_and_persists() {
        assert_eq!(COUNTER.with(Cell::get), 7);
        COUNTER.with(|c| c.set(9));
        assert_eq!(COUNTER.with(Cell::get), 9);
    }
}
