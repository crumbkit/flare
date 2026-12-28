//! The waits of the retry loop, and the limits on how often and for how
//! long one call tries again.
//!
//! A transaction conflict and a failed condition that makes the loop build
//! again both mean that another write went first. A call retries both
//! within one window of [`Policy::contention`], 5 seconds in the stores'
//! policy, counted from the call's first conflict or failed condition and
//! never past the call's deadline. The wait after either starts at
//! [`Policy::backoff`], doubles each time and never exceeds
//! [`Policy::contention_wait`], 400 milliseconds in the stores' policy.
//! Every write under one share checks the share's item, and every comment
//! and link moves one position counter, so writes at the same moment take
//! turns, and a time limit lets a queue of such writes drain where a count
//! of tries would not.
//!
//! Throttles count instead: a call meets at most [`Policy::throttles`] of
//! them, and neither a conflict nor a failed condition counts toward that
//! number. An S3 put that meets another put of the same object has its
//! own count, also capped at [`Policy::throttles`], with waits that start
//! at [`Policy::backoff`] and double each time. A put that keeps meeting
//! another put of its object therefore stops after 5 sends in the stores'
//! policy.
//!
//! This module owns flare-aws's clock: it is the only place that sleeps.

use super::{Busy, MAX_RESEND_WAIT, Policy, Resend};
use std::time::Duration;
use tokio::time::Instant;

/// Why the loop tries again after a send or a build that wrote nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    /// Another transaction held one of the items.
    Conflict,
    /// The table or an item was throttled.
    Throttled,
    /// Another put of the same S3 object was in flight.
    Taken,
    /// A condition failed because another write changed an item since the
    /// read, so a fresh attempt reads the store again.
    Changed,
}

impl From<Busy> for Cause {
    fn from(busy: Busy) -> Self {
        match busy {
            Busy::Conflict => Self::Conflict,
            Busy::Throttled => Self::Throttled,
            Busy::Taken => Self::Taken,
        }
    }
}

/// The present moment on flare-aws's clock.
fn now() -> Instant {
    Instant::from_std(crumbkit_clock::now())
}

/// Waits until `until`.
pub(crate) async fn pause_until(until: Instant) {
    let wait = until.saturating_duration_since(now());
    #[expect(
        clippy::disallowed_methods,
        reason = "retry/waits.rs is flare-aws's clock owner: it waits between attempts and before a resend"
    )]
    tokio::time::sleep(wait).await;
}

/// `first` doubled for each wait before wait `number`.
fn doubled(first: Duration, number: u32) -> Duration {
    first.saturating_mul(1_u32 << number.saturating_sub(1).min(10))
}

/// `full` with random jitter that keeps from half to all of it.
fn jittered(full: Duration) -> Duration {
    let mut byte = [0_u8; 1];
    let jitter = match aws_lc_rs::rand::fill(&mut byte) {
        Ok(()) => {
            let [value] = byte;
            value
        }
        Err(_) => u8::MAX,
    };
    full / 2 + (full / 2) * u32::from(jitter) / 255
}

/// Wait `number` of a series that starts at `first`: `first` doubled for
/// each earlier wait, with jitter.
pub(super) fn backoff(first: Duration, number: u32) -> Duration {
    jittered(doubled(first, number))
}

/// Waits the backoff before attempt `number` of a read that asks again,
/// such as a batch read whose keys DynamoDB left unprocessed.
pub(crate) async fn back_off(policy: &Policy, number: u32) {
    pause_until(now() + backoff(policy.backoff, number)).await;
}

/// The waits of one call, and the conflicts, failed conditions and
/// throttles it has met.
pub(super) struct Waits<'a> {
    policy: &'a Policy,
    /// The end of the call: the policy's deadline, or the request's when
    /// that comes first.
    pub(super) deadline: Instant,
    /// The wait before the next resend of a send that timed out.
    gap: Duration,
    /// How many resends came [`Resend::Soon`].
    soon: u32,
    /// How many throttles the call has met.
    throttles: u32,
    /// How many puts of a held S3 object the call has met.
    taken: u32,
    /// How many conflicts and failed conditions the call has met.
    contended: u32,
    /// When the call met its first conflict or failed condition.
    first_contended: Option<Instant>,
}

impl<'a> Waits<'a> {
    pub(super) fn new(policy: &'a Policy) -> Self {
        Self {
            policy,
            deadline: now() + flare_core::deadline::remaining(policy.deadline),
            gap: policy.resend_gap,
            soon: 0,
            throttles: 0,
            taken: 0,
            contended: 0,
            first_contended: None,
        }
    }

    /// Waits `wait`, or until the deadline when that comes first.
    async fn wait(&self, wait: Duration) {
        pause_until((now() + wait).min(self.deadline)).await;
    }

    /// Waits before the resend of a send whose outcome is unknown.
    pub(super) async fn resend(&mut self, resend: Resend) {
        let wait = match resend {
            Resend::Soon => {
                self.soon = self.soon.saturating_add(1);
                backoff(self.policy.backoff, self.soon)
            }
            Resend::AfterGap => {
                let longest = self.policy.resend_gap.saturating_mul(MAX_RESEND_WAIT);
                let wait = self.gap;
                self.gap = wait.saturating_mul(2).min(longest);
                wait
            }
        };
        self.wait(wait).await;
    }

    /// Counts one `cause` and waits before the next try, or answers
    /// `false` at once when the call may not try again.
    pub(super) async fn retry(&mut self, cause: Cause) -> bool {
        let wait = match cause {
            Cause::Conflict | Cause::Changed => self.after_contention(now()),
            Cause::Throttled => self.after_throttle(),
            Cause::Taken => self.after_taken(),
        };
        let Some(wait) = wait else {
            return false;
        };
        self.wait(wait).await;
        true
    }

    /// The wait after a throttle, or `None` once the call has met as many
    /// as the policy allows.
    fn after_throttle(&mut self) -> Option<Duration> {
        self.throttles = self.throttles.saturating_add(1);
        (self.throttles < self.policy.throttles)
            .then(|| backoff(self.policy.throttle, self.throttles))
    }

    /// The wait after a put of a held S3 object, or `None` once the call
    /// has met [`Policy::throttles`] of them.
    fn after_taken(&mut self) -> Option<Duration> {
        self.taken = self.taken.saturating_add(1);
        (self.taken < self.policy.throttles).then(|| backoff(self.policy.backoff, self.taken))
    }

    /// The wait after a conflict or a failed condition met at `at`, or
    /// `None` once the call has retried them for [`Policy::contention`] or
    /// its deadline has come. The wait never runs past either end.
    pub(super) fn after_contention(&mut self, at: Instant) -> Option<Duration> {
        let first = *self.first_contended.get_or_insert(at);
        let end = (first + self.policy.contention).min(self.deadline);
        if at >= end {
            return None;
        }
        self.contended = self.contended.saturating_add(1);
        let full = doubled(self.policy.backoff, self.contended).min(self.policy.contention_wait);
        Some(jittered(full).min(end - at))
    }
}

#[cfg(test)]
mod tests;
