//! Shared Pumpkin Flux via the `modkit-energy` library plugin.
//!
//! Call names match [`pumpkin_modkit::energy`]: `create` / `get` / `give` / `take` /
//! `remove`. Transport is upstream IPC so pumpkin-dynamics (and any other generator)
//! writes the same store the Controller reads.

use pumpkin_modkit::chunk::BlockPos as EnergyPos;
use pumpkin_modkit::energy::{self, Buffer};
use pumpkin_plugin_api::world::{BlockPos, World};

pub use pumpkin_modkit::energy::PLUGIN_ID;

/// `pumpkin_modkit::energy` position for a plugin-api block pos.
#[must_use]
pub fn pos(p: BlockPos) -> EnergyPos {
    EnergyPos::new(p.x, p.y, p.z)
}

/// Controller buffer: insert and extract rates equal capacity so a neighbouring
/// Stirling Dynamo can `push_to_neighbours` into it, and the network can drain it.
#[must_use]
pub fn controller_buffer(capacity: i64) -> Buffer {
    Buffer::new(capacity, capacity, capacity)
}

/// Creates (or re-rates) the buffer at `at`.
pub fn create(world: World, at: BlockPos, capacity: i64) -> Result<Buffer, String> {
    energy::create(world, pos(at), controller_buffer(capacity))
}

/// Buffer at `at`, if any.
#[must_use]
pub fn get(world: World, at: BlockPos) -> Option<Buffer> {
    energy::get(world, pos(at))
}

/// Same as [`get`] when the world UUID is already known.
#[must_use]
pub fn get_at(world: &str, at: BlockPos) -> Option<Buffer> {
    energy::get_at(world, pos(at))
}

/// World UUID string used as the energy map key (must match pumpkin-dynamics).
#[must_use]
pub fn world_id(world: &World) -> String {
    energy::world_id(world)
}

/// Adds PF; returns what fitted.
pub fn give(world: World, at: BlockPos, amount: i64) -> i64 {
    energy::give(world, pos(at), amount)
}

/// Takes PF; returns what was taken.
pub fn take(world: World, at: BlockPos, amount: i64) -> i64 {
    energy::take(world, pos(at), amount)
}

/// Drops the buffer (call on break). `modkit-energy` also cleans up on break.
pub fn remove(world: World, at: BlockPos) {
    energy::remove(world, pos(at));
}

#[cfg(test)]
mod tests {
    use super::*;
    use pumpkin_plugin_api::world::BlockPos;

    #[test]
    fn controller_buffer_is_a_receiver_for_dynamos() {
        let b = controller_buffer(32_000);
        assert!(b.is_receiver());
        assert_eq!(b.capacity, 32_000);
        assert_eq!(b.max_insert, 32_000);
        assert_eq!(b.max_extract, 32_000);
        assert_eq!(b.stored, 0);
        assert_eq!(b.accepts(100), 100);
    }

    #[test]
    fn pos_copies_xyz() {
        let p = pos(BlockPos { x: 1, y: 64, z: -3 });
        assert_eq!((p.x, p.y, p.z), (1, 64, -3));
    }
}
