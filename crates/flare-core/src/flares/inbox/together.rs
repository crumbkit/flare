//! [`together`]: runs a list of futures a few at a time.
//!
//! Shortcut: this polls each group of futures in turn and starts the next
//! group only when every future of the group is done, so one slow read
//! holds back the group's other places. A pool that refills each place as
//! it frees, such as `futures-util`'s `buffered`, keeps every place busy;
//! it replaces this once one slow read is seen to cost an Inbox call
//! noticeable time, after an eval admits the crate.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

/// Runs `futures` at most `width` at once, a group of `width` after
/// another, and answers their outputs in the order of `futures`. A `width`
/// of 0 runs one at a time.
pub(super) async fn together<F: Future>(futures: Vec<F>, width: usize) -> Vec<F::Output> {
    let width = width.max(1);
    let mut outputs = Vec::with_capacity(futures.len());
    let mut rest = futures.into_iter();
    loop {
        let mut group: Vec<Pin<Box<F>>> = rest.by_ref().take(width).map(Box::pin).collect();
        if group.is_empty() {
            return outputs;
        }
        let mut done: Vec<Option<F::Output>> = group.iter().map(|_| None).collect();
        poll_fn(|context| {
            let mut pending = false;
            for (future, slot) in group.iter_mut().zip(done.iter_mut()) {
                if slot.is_some() {
                    continue;
                }
                match future.as_mut().poll(context) {
                    Poll::Ready(output) => *slot = Some(output),
                    Poll::Pending => pending = true,
                }
            }
            if pending {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        outputs.extend(done.into_iter().flatten());
    }
}

#[cfg(test)]
mod tests;
