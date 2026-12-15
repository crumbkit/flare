//! [`Slot`], the in-work slot a request holds while its handler runs.
//!
//! [`Limits::in_work`](crate::Limits) bounds the requests in work at once,
//! and a request that finds no slot free answers 503 `server::busy`. A
//! handler that only waits for work another task does, such as the usage
//! page's first count, lets its slot go for the wait, so waiting readers
//! never take the slots every other page needs. The slot goes back when the
//! request answers, whether or not the handler let it go first.

use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Semaphore;

/// One slot of the in-work semaphore, which [`Slot::release`] or the end
/// of the request gives back, once.
#[derive(Debug)]
pub(crate) struct Slot<'a> {
    slots: &'a Semaphore,
    held: AtomicBool,
}

impl<'a> Slot<'a> {
    /// A free slot of `slots`, or `None` when every slot is in work.
    pub(crate) fn take(slots: &'a Semaphore) -> Option<Self> {
        slots.try_acquire().ok()?.forget();
        Some(Self {
            slots,
            held: AtomicBool::new(true),
        })
    }

    /// Gives the slot back for another request, if this request still
    /// holds it.
    pub(crate) fn release(&self) {
        if self.held.swap(false, Ordering::AcqRel) {
            self.slots.add_permits(1);
        }
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests;
