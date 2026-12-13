//! Host-free chest layout + external-storage tick merge.
//!
//! Grid insert is capped by simulated free slots so the network never accepts
//! more than the chest can hold. Tick merge uses cache/chest deltas vs last,
//! not whole-state overwrite.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use jos_core::Action;
use jos_resource::ResourceAmount;
use jos_storage::{Actor, Storage, StorageImpl};

/// Name → count. Zero counts are omitted.
pub type Amounts = BTreeMap<String, i64>;

/// Default vanilla chest slot count.
pub const VANILLA_CHEST_SLOTS: usize = 27;
/// Default max stack (most items).
pub const DEFAULT_MAX_STACK: i64 = 64;

/// One inventory slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestSlot {
    /// Item id when `count > 0`.
    pub item: Option<String>,
    /// Stack size.
    pub count: i64,
    /// Max stack for this slot's item (1 if empty).
    pub max_stack: i64,
    /// Filter-blocked: insert/extract/set_allowed skip it.
    pub blocked: bool,
}

impl ChestSlot {
    /// Empty allowed slot.
    #[must_use]
    pub fn empty(max_stack: i64) -> Self {
        Self {
            item: None,
            count: 0,
            max_stack: max_stack.max(1),
            blocked: false,
        }
    }
}

/// Slot-accurate chest used to cap insert and to fit a merged total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestSim {
    /// Slots in inventory order.
    pub slots: Vec<ChestSlot>,
    default_max: i64,
}

impl ChestSim {
    /// `slots` empty allowed slots, each stacking to `default_max`.
    #[must_use]
    pub fn empty(slots: usize, default_max: i64) -> Self {
        let default_max = default_max.max(1);
        Self {
            slots: vec![ChestSlot::empty(default_max); slots],
            default_max,
        }
    }

    /// Vanilla single chest (27 × 64).
    #[must_use]
    pub fn vanilla_chest() -> Self {
        Self::empty(VANILLA_CHEST_SLOTS, DEFAULT_MAX_STACK)
    }

    /// Allowed (non-blocked) totals.
    #[must_use]
    pub fn allowed_totals(&self) -> Amounts {
        let mut out = Amounts::new();
        for slot in &self.slots {
            if slot.blocked {
                continue;
            }
            if let Some(name) = &slot.item
                && slot.count > 0
            {
                *out.entry(name.clone()).or_insert(0) += slot.count;
            }
        }
        out
    }

    /// How many of `name` this layout can still take (fill then empty slots).
    #[must_use]
    pub fn room_for(&self, name: &str, amount: i64) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let mut clone = self.clone();
        amount - clone.insert(name, amount)
    }

    /// Place `amount` of `name`. Returns leftover that did not fit.
    pub fn insert(&mut self, name: &str, amount: i64) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let mut left = amount;
        for slot in &mut self.slots {
            if left == 0 {
                break;
            }
            if slot.blocked {
                continue;
            }
            if slot.item.as_deref() == Some(name) && slot.count > 0 {
                let room = (slot.max_stack - slot.count).max(0);
                let n = left.min(room);
                slot.count += n;
                left -= n;
            }
        }
        for slot in &mut self.slots {
            if left == 0 {
                break;
            }
            if slot.blocked || slot.count > 0 {
                continue;
            }
            let n = left.min(self.default_max);
            slot.item = Some(name.to_string());
            slot.count = n;
            slot.max_stack = self.default_max;
            left -= n;
        }
        left
    }

    /// Take up to `amount` of `name` from allowed slots. Returns taken.
    pub fn extract(&mut self, name: &str, amount: i64) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let mut need = amount;
        let mut got = 0i64;
        for slot in self.slots.iter_mut().rev() {
            if need == 0 {
                break;
            }
            if slot.blocked {
                continue;
            }
            if slot.item.as_deref() != Some(name) || slot.count <= 0 {
                continue;
            }
            let n = need.min(slot.count);
            slot.count -= n;
            need -= n;
            got += n;
            if slot.count == 0 {
                slot.item = None;
            }
        }
        got
    }

    /// Replace allowed contents with `want`. Blocked slots stay. Returns leftover.
    pub fn set_allowed(&mut self, want: &Amounts) -> Amounts {
        for slot in &mut self.slots {
            if !slot.blocked {
                *slot = ChestSlot::empty(self.default_max);
            }
        }
        let mut overflow = Amounts::new();
        for (name, amt) in want {
            if *amt <= 0 {
                continue;
            }
            let left = self.insert(name, *amt);
            if left > 0 {
                overflow.insert(name.clone(), left);
            }
        }
        overflow
    }
}

/// `cache + chest - last`, clamped at 0 per item.
///
/// cache Δ and chest Δ vs last; each side's delta applied to the other.
/// Extractions cannot go below zero (cannot take more than exists).
#[must_use]
pub fn reconcile_external(last: &Amounts, cache: &Amounts, chest: &Amounts) -> Amounts {
    let mut keys: Amounts = Amounts::new();
    for src in [last, cache, chest] {
        for k in src.keys() {
            keys.insert(k.clone(), 0);
        }
    }
    let mut out = Amounts::new();
    for k in keys.keys() {
        let n = amount_of(cache, k) + amount_of(chest, k) - amount_of(last, k);
        if n > 0 {
            out.insert(k.clone(), n);
        }
    }
    out
}

/// Fit `merged` into a clone of `layout`. Returns (fitted allowed totals, overflow).
#[must_use]
pub fn fit_into_chest(layout: &ChestSim, merged: &Amounts) -> (ChestSim, Amounts, Amounts) {
    let mut sim = layout.clone();
    let overflow = sim.set_allowed(merged);
    let fitted = sim.allowed_totals();
    (sim, fitted, overflow)
}

/// Count for `key`, or 0.
#[must_use]
pub fn amount_of(map: &Amounts, key: &str) -> i64 {
    map.get(key).copied().unwrap_or(0)
}

/// Sorted `(name, amount)` pairs with amount > 0.
#[must_use]
pub fn pairs_from_amounts(map: &Amounts) -> Vec<(String, i64)> {
    map.iter()
        .filter(|(_, a)| **a > 0)
        .map(|(n, a)| (n.clone(), *a))
        .collect()
}

/// Build amounts from pairs.
#[must_use]
pub fn amounts_from_pairs(items: &[(String, i64)]) -> Amounts {
    let mut out = Amounts::new();
    for (n, a) in items {
        if *a > 0 {
            *out.entry(n.clone()).or_insert(0) += *a;
        }
    }
    out
}

/// `Storage` that refuses insert beyond [`ChestSim`] free space.
pub struct ChestBoundStorage {
    inner: StorageImpl<String>,
    chest: Rc<RefCell<ChestSim>>,
}

impl ChestBoundStorage {
    /// Share `chest` so the tick can refresh layout from the world.
    #[must_use]
    pub fn new(chest: Rc<RefCell<ChestSim>>) -> Self {
        Self {
            inner: StorageImpl::new(),
            chest,
        }
    }
}

impl Storage<String> for ChestBoundStorage {
    fn extract(
        &mut self,
        resource: &String,
        amount: i64,
        action: Action,
        actor: &dyn Actor,
    ) -> i64 {
        ResourceAmount::validate(resource, amount);
        let sim_have = amount_of(&self.chest.borrow().allowed_totals(), resource);
        let inner_have = self
            .inner
            .get_all()
            .into_iter()
            .find(|ra| ra.resource == *resource)
            .map(|ra| ra.amount)
            .unwrap_or(0);
        let take = amount.min(sim_have.min(inner_have));
        if take <= 0 {
            return 0;
        }
        if action.is_execute() {
            self.chest.borrow_mut().extract(resource, take);
            self.inner.extract(resource, take, action, actor);
        }
        take
    }

    fn insert(&mut self, resource: &String, amount: i64, action: Action, actor: &dyn Actor) -> i64 {
        ResourceAmount::validate(resource, amount);
        let take = self.chest.borrow().room_for(resource, amount);
        if take <= 0 {
            return 0;
        }
        if action.is_execute() {
            let leftover = self.chest.borrow_mut().insert(resource, take);
            debug_assert_eq!(leftover, 0);
            let _ = leftover;
            self.inner.insert(resource, take, action, actor);
        }
        take
    }

    fn get_all(&self) -> Vec<ResourceAmount<String>> {
        self.inner.get_all()
    }

    fn get_stored(&self) -> i64 {
        self.inner.get_stored()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jos_storage::{
        CompositeStorage, CompositeStorageImpl, EmptyActor, ExternalStorage, NoopExternalListener,
        handle as storage_handle,
    };

    fn total(map: &Amounts) -> i64 {
        map.values().sum()
    }

    fn dirt(n: i64) -> Amounts {
        amounts_from_pairs(&[("minecraft:dirt".into(), n)])
    }

    fn count(map: &Amounts, name: &str) -> i64 {
        amount_of(map, name)
    }

    #[test]
    fn overflow_insert_caps_to_chest_and_routes_rest() {
        let sim = Rc::new(RefCell::new(ChestSim::empty(2, 64)));
        let bound = ChestBoundStorage::new(sim.clone());
        let ext = storage_handle(ExternalStorage::wrapping(
            storage_handle(bound),
            Box::new(NoopExternalListener),
        ));
        let disk = storage_handle(StorageImpl::new());
        let mut composite = CompositeStorageImpl::new();
        composite.add_source(ext.clone());
        composite.add_source(disk.clone());

        let inserted =
            composite.insert(&"minecraft:dirt".into(), 200, Action::Execute, &EmptyActor);
        assert_eq!(inserted, 200);
        let in_chest = count(&sim.borrow().allowed_totals(), "minecraft:dirt");
        let in_disk = disk.borrow().get_stored();
        assert_eq!(in_chest, 128);
        assert_eq!(in_disk, 72);
        assert_eq!(in_chest + in_disk, 200);
        assert_eq!(ext.borrow().get_stored(), 128);
    }

    #[test]
    fn overflow_insert_simulate_does_not_mutate() {
        let sim = Rc::new(RefCell::new(ChestSim::empty(2, 64)));
        let mut bound = ChestBoundStorage::new(sim.clone());
        let n = bound.insert(&"minecraft:dirt".into(), 200, Action::Simulate, &EmptyActor);
        assert_eq!(n, 128);
        assert_eq!(bound.get_stored(), 0);
        assert_eq!(sim.borrow().allowed_totals().len(), 0);
    }

    #[test]
    fn simultaneous_chest_add_and_grid_extract_conserves() {
        // last 10, hopper +3, grid −4 → 9.
        let last = dirt(10);
        let cache = dirt(6);
        let chest = dirt(13);
        let merged = reconcile_external(&last, &cache, &chest);
        assert_eq!(count(&merged, "minecraft:dirt"), 9);
        let extracted = count(&last, "minecraft:dirt") - count(&cache, "minecraft:dirt");
        let added = count(&chest, "minecraft:dirt") - count(&last, "minecraft:dirt");
        assert_eq!(extracted, 4);
        assert_eq!(added, 3);
        assert_eq!(total(&merged) + extracted - added, total(&last));
        let layout = ChestSim::empty(27, 64);
        let (_, fitted, overflow) = fit_into_chest(&layout, &merged);
        assert!(overflow.is_empty());
        assert_eq!(total(&fitted), 9);
    }

    #[test]
    fn simultaneous_chest_remove_and_grid_insert_conserves() {
        // last 10, hopper −3, grid +6 → 13.
        let last = dirt(10);
        let cache = dirt(16);
        let chest = dirt(7);
        let merged = reconcile_external(&last, &cache, &chest);
        assert_eq!(count(&merged, "minecraft:dirt"), 13);
        let inserted = count(&cache, "minecraft:dirt") - count(&last, "minecraft:dirt");
        let removed = count(&last, "minecraft:dirt") - count(&chest, "minecraft:dirt");
        assert_eq!(inserted, 6);
        assert_eq!(removed, 3);
        assert_eq!(total(&merged) - inserted + removed, total(&last));
        let layout = ChestSim::empty(27, 64);
        let (_, fitted, overflow) = fit_into_chest(&layout, &merged);
        assert!(overflow.is_empty());
        assert_eq!(total(&fitted), 13);
    }

    #[test]
    fn tick_overflow_fit_conserves() {
        // Uncapped cache vs 2-slot chest: fit 128, overflow 72.
        let last = Amounts::new();
        let cache = dirt(200);
        let chest = Amounts::new();
        let merged = reconcile_external(&last, &cache, &chest);
        assert_eq!(total(&merged), 200);
        let layout = ChestSim::empty(2, 64);
        let (_, fitted, overflow) = fit_into_chest(&layout, &merged);
        assert_eq!(total(&fitted), 128);
        assert_eq!(total(&overflow), 72);
        assert_eq!(total(&fitted) + total(&overflow), total(&merged));
    }

    #[test]
    fn blocked_slots_reduce_room() {
        let mut sim = ChestSim::empty(2, 64);
        sim.slots[0] = ChestSlot {
            item: Some("minecraft:stone".into()),
            count: 64,
            max_stack: 64,
            blocked: true,
        };
        assert_eq!(sim.room_for("minecraft:dirt", 200), 64);
        assert_eq!(sim.insert("minecraft:dirt", 200), 136);
        assert_eq!(count(&sim.allowed_totals(), "minecraft:dirt"), 64);
        assert_eq!(sim.slots[0].item.as_deref(), Some("minecraft:stone"));
    }
}
