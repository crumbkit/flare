//! The one module that spawns tasks and waits on timers (SVC-1, BASE-11).
//!
//! [`Tasks`] owns the task of each connection and the sweeper's task.
//! [`Background`] owns each task that must finish even when the request
//! that started it is dropped: the usage page's count, whose [`Background`]
//! the usage page holds. [`Listeners::serve`](crate::Listeners::serve)
//! drains the connections, then aborts what remains of them, the sweeper
//! and every background task, and waits for each to end before it returns,
//! so no task outlives `serve`. A request runs inside its connection's
//! task; [`caught`] turns a panic in it into an error that the caller
//! answers with 500, so the connection and the server keep serving.
//! [`blocking`] runs CPU-bound work, an image's strip and decode, on a
//! blocking thread; that work cannot be aborted, and ends by itself within
//! its own limits. [`Stall`] times how long a connection's writes make no
//! progress.

use std::any::Any;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::{Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::Instant as TokioInstant;

/// The server's tasks.
#[derive(Debug, Default)]
pub(crate) struct Tasks {
    set: JoinSet<()>,
}

impl Tasks {
    /// Starts `task` and keeps it until it ends or is aborted.
    pub(crate) fn spawn(&mut self, task: impl Future<Output = ()> + Send + 'static) {
        self.set.spawn(task);
    }

    /// Waits for one task to end. Never resolves while there is none, so a
    /// `select!` can poll it safely.
    pub(crate) async fn reap(&mut self) {
        if self.set.join_next().await.is_none() {
            std::future::pending::<()>().await;
        }
    }

    /// Waits for every task to end, for at most `limit`, then aborts the
    /// rest and waits for them to end.
    pub(crate) async fn finish(mut self, limit: Duration) {
        let all = async { while self.set.join_next().await.is_some() {} };
        if within(limit, all).await.is_none() {
            self.set.abort_all();
            while self.set.join_next().await.is_some() {}
        }
    }

    /// Aborts every task and waits for each to end.
    pub(crate) async fn abort(mut self) {
        self.set.abort_all();
        while self.set.join_next().await.is_some() {}
    }
}

/// Resolves once `every` has passed, again and again: the sweeper's beat.
pub(crate) async fn tick(every: Duration) {
    tokio::time::sleep_until(TokioInstant::now() + every).await;
}

/// Resolves when `deadline` passes, and never without one.
pub(crate) async fn until(deadline: Option<std::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(TokioInstant::from_std(deadline)).await,
        None => std::future::pending().await,
    }
}

/// Runs `work` on a blocking thread and waits for it; `None` when the
/// work panicked. A request dropped while it waits leaves the work to end
/// by itself.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the task owner; a blocking thread cannot be aborted, so the work bounds itself"
    )]
    let handle = tokio::task::spawn_blocking(work);
    handle.await.ok()
}

/// Tasks that no request owns, so each runs to its end even when the
/// request that started it is dropped. [`Background::abort`] ends them;
/// `serve` calls it, through the app, before it returns.
#[derive(Debug, Default)]
pub(crate) struct Background {
    set: Mutex<JoinSet<()>>,
}

impl Background {
    /// Starts `work` and keeps it until it ends or is aborted. The tasks
    /// that have ended are dropped first, so the set holds only those that
    /// still run.
    pub(crate) fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        while set.try_join_next().is_some() {}
        set.spawn(work);
    }

    /// Aborts every task and waits for each to end. A task started later
    /// is kept as usual.
    pub(crate) async fn abort(&self) {
        let mut set = std::mem::take(&mut *self.set.lock().unwrap_or_else(PoisonError::into_inner));
        set.abort_all();
        while set.join_next().await.is_some() {}
    }
}

/// Runs `future` for at most `limit`; `None` when the limit passed first.
pub(crate) async fn within<F: Future>(limit: Duration, future: F) -> Option<F::Output> {
    tokio::time::timeout(limit, future).await.ok()
}

/// A panic caught while a request ran.
#[derive(Debug)]
pub(crate) struct Panicked;

/// Runs `future` and turns a panic in it into [`Panicked`]. The request's
/// tables are behind mutexes whose poisoning each table answers as
/// unavailable, so state after a caught panic is never read as good.
pub(crate) fn caught<F: Future>(future: F) -> impl Future<Output = Result<F::Output, Panicked>> {
    Caught {
        inner: Box::pin(future),
    }
}

struct Caught<F> {
    inner: Pin<Box<F>>,
}

impl<F: Future> Future for Caught<F> {
    type Output = Result<F::Output, Panicked>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let inner = &mut self.inner;
        match catch_unwind(AssertUnwindSafe(|| inner.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(payload) => {
                drop::<Box<dyn Any + Send>>(payload);
                Poll::Ready(Err(Panicked))
            }
        }
    }
}

/// How long a run of writes that make no progress has lasted. A write
/// that cannot go on calls [`Stall::poll_passed`], which starts the timer
/// and is `true` once `limit` has passed; a write that goes on calls
/// [`Stall::progressed`], which stops it.
#[derive(Debug)]
pub(crate) struct Stall {
    limit: Duration,
    timer: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl Stall {
    /// A stall timer that passes after `limit` with no progress.
    pub(crate) fn new(limit: Duration) -> Self {
        Self { limit, timer: None }
    }

    /// Whether the writes have made no progress for the limit, starting the
    /// timer when it is not running. While it has not passed, the task is
    /// woken when it does.
    pub(crate) fn poll_passed(&mut self, cx: &mut Context<'_>) -> bool {
        let limit = self.limit;
        let timer = self
            .timer
            .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(TokioInstant::now() + limit)));
        timer.as_mut().poll(cx).is_ready()
    }

    /// Stops the timer: a write went on.
    pub(crate) fn progressed(&mut self) {
        self.timer = None;
    }
}
