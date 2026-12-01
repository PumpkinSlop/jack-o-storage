//! Transfer helper, matching RS2 `TransferHelper`.

use jos_core::Action;
use jos_resource::Resource;

use crate::actor::Actor;
use crate::storage::Storage;

/// Where leftover extracted-but-not-inserted resources go.
pub enum TransferLeftover<'a, R: Resource> {
    /// Insert leftover back into the transfer source (sequential, no aliasing).
    ReturnToSource,
    /// Insert leftover into another storage.
    Other(&'a mut dyn Storage<R>),
    /// Panic if leftover remains (RS2 null leftover storage).
    Forbid,
}

/// Transfer `amount` of `resource` from `source` to `destination`.
pub struct TransferHelper;

impl TransferHelper {
    /// Simulate then execute a transfer.
    pub fn transfer<R: Resource>(
        resource: &R,
        amount: i64,
        actor: &dyn Actor,
        source: &mut dyn Storage<R>,
        destination: &mut dyn Storage<R>,
        leftover: TransferLeftover<'_, R>,
    ) -> i64 {
        let extracted_simulated = source.extract(resource, amount, Action::Simulate, actor);
        if extracted_simulated == 0 {
            return 0;
        }
        let inserted_simulated =
            destination.insert(resource, extracted_simulated, Action::Simulate, actor);
        if inserted_simulated == 0 {
            return 0;
        }
        let extracted = source.extract(resource, inserted_simulated, Action::Execute, actor);
        if extracted == 0 {
            return 0;
        }
        let inserted = destination.insert(resource, extracted, Action::Execute, actor);
        let remaining = extracted - inserted;
        if remaining > 0 {
            match leftover {
                TransferLeftover::ReturnToSource => {
                    Self::handle_leftover(resource, actor, source, remaining);
                }
                TransferLeftover::Other(fb) => {
                    Self::handle_leftover(resource, actor, fb, remaining);
                }
                TransferLeftover::Forbid => {
                    panic!(
                        "Destination storage did not accept resource from source storage, even after simulating"
                    );
                }
            }
        }
        inserted
    }

    /// Insert leftovers into `fallback`; remaining is voided.
    pub fn handle_leftover<R: Resource>(
        resource: &R,
        actor: &dyn Actor,
        fallback: &mut dyn Storage<R>,
        leftover: i64,
    ) {
        let leftover_inserted = fallback.insert(resource, leftover, Action::Execute, actor);
        let leftover_not_inserted = leftover - leftover_inserted;
        if leftover_not_inserted > 0 {
            // RS2 logs a warning; leftover is voided.
        }
    }
}
