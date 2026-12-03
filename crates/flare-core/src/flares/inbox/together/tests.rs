use super::together;
use crate::contract::block_on;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

/// A future that is pending on its first poll, counting how many of its
/// kind run at once.
async fn counted(value: usize, running: &AtomicUsize, most: &AtomicUsize) -> usize {
    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
    most.fetch_max(now, Ordering::SeqCst);
    let mut first = true;
    std::future::poll_fn(|context| {
        if first {
            first = false;
            context.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    running.fetch_sub(1, Ordering::SeqCst);
    value
}

#[test]
fn together_answers_every_output_in_order_and_runs_at_most_width_at_once() {
    let running = AtomicUsize::new(0);
    let most = AtomicUsize::new(0);
    let futures: Vec<_> = (0..40)
        .map(|value| counted(value, &running, &most))
        .collect();
    let outputs = block_on(together(futures, 16));
    assert_eq!(outputs, (0..40).collect::<Vec<_>>());
    assert_eq!(most.load(Ordering::SeqCst), 16);
}

#[test]
fn together_with_no_futures_answers_none() {
    let none: Vec<std::future::Ready<u8>> = Vec::new();
    assert!(block_on(together(none, 16)).is_empty());
}
