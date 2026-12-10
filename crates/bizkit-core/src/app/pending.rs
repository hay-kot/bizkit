//! A count of tasks that were accepted and have not finished.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts pending tasks against a limit.
#[derive(Debug, Default)]
pub(super) struct PendingWork(Arc<AtomicUsize>);

/// Holds one slot. The slot frees when the guard drops.
#[derive(Debug)]
pub(super) struct PendingSlot(Arc<AtomicUsize>);

impl PendingWork {
    /// Takes a slot, or `None` when `limit` slots are in use.
    pub(super) fn try_acquire(&self, limit: usize) -> Option<PendingSlot> {
        let taken = self
            .0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < limit).then_some(count + 1)
            })
            .is_ok();
        taken.then(|| PendingSlot(Arc::clone(&self.0)))
    }
}

impl Drop for PendingSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_counter_refuses_until_a_slot_frees() {
        let pending = PendingWork::default();
        let first = pending.try_acquire(2);
        let second = pending.try_acquire(2);
        assert!(first.is_some() && second.is_some(), "two fit");
        assert!(pending.try_acquire(2).is_none(), "the third does not");
        drop(first);
        assert!(pending.try_acquire(2).is_some(), "a freed slot is reusable");
    }
}
