//! Storage actors, matching RS2 `Actor`.

use std::any::TypeId;

/// Type key for an actor, matching Java `Class<? extends Actor>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorId(pub TypeId);

impl ActorId {
    /// Type id of `T`.
    #[must_use]
    pub fn of<T: 'static>() -> Self {
        Self(TypeId::of::<T>())
    }
}

/// Someone performing a storage operation.
pub trait Actor {
    /// Display name.
    fn name(&self) -> &str;
    /// Runtime type of this actor (RS2 `getClass()`).
    fn actor_id(&self) -> ActorId;
}

/// RS2 `Actor.EMPTY`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyActor;

impl Actor for EmptyActor {
    fn name(&self) -> &str {
        "Empty"
    }
    fn actor_id(&self) -> ActorId {
        ActorId::of::<Self>()
    }
}

impl Actor for str {
    fn name(&self) -> &str {
        self
    }
    fn actor_id(&self) -> ActorId {
        ActorId::of::<String>()
    }
}

impl Actor for String {
    fn name(&self) -> &str {
        self
    }
    fn actor_id(&self) -> ActorId {
        ActorId::of::<String>()
    }
}
