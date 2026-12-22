//! The retry loop that every write runs, generic over the attempt it
//! retries.
//!
//! An attempt is built from a fresh read, then sent with a token. A send
//! whose outcome is unknown is sent again with the same token, so a request
//! that DynamoDB already applied is answered as a replay and not applied
//! twice. The loop keeps one token until an answer settles it:
//!
//! | Answer to a send | What the loop concludes | What it does |
//! | --- | --- | --- |
//! | Success, also as a replay | The token's write is applied | Answers the call |
//! | A failed condition | The token's write is not applied, because a token whose write was applied is answered as a replay | Answers the refusal, or builds again with a new token |
//! | A 5xx status, a connection that failed, or the token is still in progress | The write may be applied | Sends the token again after a short wait |
//! | No answer before a timeout, or a failure that the SDK does not name | The write may be applied | Sends the token again after [`Policy::resend_gap`] |
//! | A throttle or a transaction conflict on the first send | Nothing is written | Builds again with a new token |
//! | The same after a send whose outcome is unknown | This send wrote nothing, and the earlier one may have | Reads, and sends the same token again when the read finds no match |
//! | Any other refusal, such as of the credentials | This send wrote nothing | Answers unavailable, after a read when an earlier outcome is unknown |
//!
//! A wait doubles from one resend to the next. A short wait and the wait of a
//! conflict start at [`Policy::backoff`], the wait of a throttle starts at
//! [`Policy::throttle`], and the wait after a timeout starts at the gap and
//! stops growing at [`MAX_RESEND_WAIT`] times the gap. A call meets at most
//! [`Policy::cancellations`] throttles, conflicts and cancellations, and one
//! deadline bounds the whole call, so a token is never sent again after the
//! 10 minutes that DynamoDB keeps it. When the tries or the deadline end
//! with the outcome unknown, the loop settles it with a consistent read: a
//! match is success, and anything else is unavailable, which for a write
//! means the outcome is unknown.
//!
//! One deadline bounds the whole call: the policy's own, or what remains
//! of the deadline of the request that the call serves when that comes
//! first (SVC-7). [`bounded`] gives a single read the same bound.
//!
//! This module owns flare-aws's clock: it is the only place that sleeps.

use aws_sdk_dynamodb::error::SdkError;
use std::future::Future;
use std::time::Duration;
use tokio::time::{Instant, timeout};

/// Sends `call` for at most what remains of the request's deadline, and
/// at most [`Policy::STORE`]'s deadline. A call that runs out of time
/// answers the SDK's timeout error, which its caller logs and answers as
/// any other timeout.
pub(crate) async fn bounded<T, E, R>(
    call: impl Future<Output = Result<T, SdkError<E, R>>>,
) -> Result<T, SdkError<E, R>> {
    let limit = flare_core::deadline::remaining(Policy::STORE.deadline);
    match timeout(limit, call).await {
        Ok(answer) => answer,
        Err(_) => Err(SdkError::timeout_error(
            "the request that the call serves ran out of time",
        )),
    }
}

/// The durations and counts of the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Policy {
    /// How long one store call may retry, from its start.
    pub(crate) deadline: Duration,
    /// How long the first resend of a token waits after its unknown answer.
    pub(crate) resend_gap: Duration,
    /// How many cancellations, conflicts and throttles a call meets before
    /// it gives up.
    pub(crate) cancellations: u32,
    /// The first wait after a cancellation or a conflict, and before a resend
    /// that comes [`Resend::Soon`]. Each later wait doubles it.
    pub(crate) backoff: Duration,
    /// The first wait after a throttle. Each later wait doubles it.
    pub(crate) throttle: Duration,
}

impl Policy {
    /// The policy of the stores: a deadline of 20 seconds, a first resend 6
    /// seconds after a send that timed out, and at most 5 attempts. A
    /// throttled write first waits up to 1 second, as the AWS SDK does.
    pub(crate) const STORE: Self = Self {
        deadline: Duration::from_secs(20),
        resend_gap: Duration::from_secs(6),
        cancellations: 5,
        backoff: Duration::from_millis(25),
        throttle: Duration::from_secs(1),
    };
}

/// The longest wait before a resend, as a multiple of
/// [`Policy::resend_gap`].
pub(crate) const MAX_RESEND_WAIT: u32 = 4;

/// A `ClientRequestToken`: 128 random bits as 32 hexadecimal characters.
/// One token belongs to one built attempt and every resend of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token(String);

impl Token {
    /// A new random token, or `None` when the system has no randomness.
    pub(crate) fn fresh() -> Option<Self> {
        crate::dynamodb::random_hex().map(Self)
    }

    /// The token as text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why a send wrote nothing although its conditions did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Busy {
    /// Another transaction held one of the items.
    Conflict,
    /// The table or an item was throttled.
    Throttled,
}

/// When a send whose outcome is unknown is sent again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resend {
    /// After a short wait, because the store answered with an error, the
    /// connection failed, or the store is still working on the first send.
    Soon,
    /// After [`Policy::resend_gap`], because no answer came in time or the
    /// failure is not one that the loop knows.
    AfterGap,
}

/// The answer to one build or one send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sent<T, R> {
    /// The write was applied, or the read answered the call.
    Done(T),
    /// The store refused the call, and nothing was written.
    Refused(R),
    /// The token's write was not applied, and a fresh attempt may succeed.
    Again,
    /// This send wrote nothing. An earlier send of the same token may have.
    Busy(Busy),
    /// The write may have been applied.
    Unknown(Resend),
    /// Nothing was written and the store cannot answer.
    Unavailable,
}

/// What a consistent read says about an attempt whose outcome is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Settled<T> {
    /// The store holds what the attempt wrote.
    Matches(T),
    /// The store holds something else.
    Differs,
    /// The read failed.
    Unavailable,
}

/// The answer of a whole call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Final<T, R> {
    /// The write was applied.
    Done(T),
    /// The store refused the call, and nothing was written.
    Refused(R),
    /// The store cannot answer. After a write the outcome is unknown.
    Unavailable,
}

impl<T, R> Final<T, R> {
    /// The store's result: the applied write's answer, the store's refusal,
    /// or `unavailable` when the store cannot answer.
    pub(crate) fn result(self, unavailable: R) -> Result<T, R> {
        match self {
            Self::Done(done) => Ok(done),
            Self::Refused(refused) => Err(refused),
            Self::Unavailable => Err(unavailable),
        }
    }
}

/// One kind of write that the loop retries.
pub(crate) trait Attempt: Sync {
    /// What a send needs: the request and what the settling read compares.
    type Built: Send + Sync;
    /// The answer of an applied write.
    type Done: Send;
    /// The store's refusal.
    type Refused: Send;

    /// Reads what the write depends on and builds the request. A read can
    /// also answer the call, such as a share that does not exist.
    fn build(
        &self,
    ) -> impl Future<Output = Result<Self::Built, Sent<Self::Done, Self::Refused>>> + Send;

    /// Sends the built request with `token`.
    fn send(
        &self,
        built: &Self::Built,
        token: &Token,
    ) -> impl Future<Output = Sent<Self::Done, Self::Refused>> + Send;

    /// Reads, with a consistent read, whether the store holds what `built`
    /// writes.
    fn settle(&self, built: &Self::Built) -> impl Future<Output = Settled<Self::Done>> + Send;
}

/// Waits until `until`.
async fn pause(until: Instant) {
    let wait = until.saturating_duration_since(Instant::from_std(flare_core::clock::instant()));
    #[expect(
        clippy::disallowed_methods,
        reason = "retry.rs is flare-aws's clock owner: it waits between attempts and before a resend"
    )]
    tokio::time::sleep(wait).await;
}

/// Wait `number` of a series that starts at `first`: `first` doubled for
/// each earlier wait, with random jitter that keeps from half to all of it.
fn backoff(first: Duration, number: u32) -> Duration {
    let full = first.saturating_mul(1_u32 << number.saturating_sub(1).min(10));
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

/// Waits the backoff before attempt `number` of a read that asks again,
/// such as a batch read whose keys DynamoDB left unprocessed.
pub(crate) async fn back_off(policy: &Policy, number: u32) {
    pause(Instant::from_std(flare_core::clock::instant()) + backoff(policy.backoff, number)).await;
}

/// The waits of one call, and the cancellations, conflicts and throttles it
/// has met.
struct Waits<'a> {
    policy: &'a Policy,
    deadline: Instant,
    /// The wait before the next resend of a send that timed out.
    gap: Duration,
    /// How many resends came [`Resend::Soon`].
    soon: u32,
    /// How many cancellations, conflicts and throttles the call has met.
    cancellations: u32,
}

impl<'a> Waits<'a> {
    fn new(policy: &'a Policy) -> Self {
        Self {
            policy,
            deadline: Instant::from_std(flare_core::clock::instant())
                + flare_core::deadline::remaining(policy.deadline),
            gap: policy.resend_gap,
            soon: 0,
            cancellations: 0,
        }
    }

    /// Waits `wait`, or until the deadline when that comes first.
    async fn wait(&self, wait: Duration) {
        pause((Instant::from_std(flare_core::clock::instant()) + wait).min(self.deadline)).await;
    }

    /// Waits before the resend of a send whose outcome is unknown.
    async fn resend(&mut self, resend: Resend) {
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

    /// Counts one cancellation and waits before the next try, or answers
    /// `false` at once when the call has met as many as the policy allows.
    async fn retry(&mut self, busy: Busy) -> bool {
        self.cancellations = self.cancellations.saturating_add(1);
        if self.cancellations >= self.policy.cancellations {
            return false;
        }
        let first = match busy {
            Busy::Conflict => self.policy.backoff,
            Busy::Throttled => self.policy.throttle,
        };
        self.wait(backoff(first, self.cancellations)).await;
        true
    }
}

/// What a series of sends with one token ended in.
enum Answer<T, R> {
    /// The call is answered.
    Final(Final<T, R>),
    /// Nothing of the attempt was written, so the loop builds a fresh one
    /// after the wait that the reason needs.
    Again(Busy),
}

/// Settles an unknown outcome, and answers `otherwise` when the store holds
/// something else.
async fn settle_or<A: Attempt>(
    policy: &Policy,
    attempt: &A,
    built: &A::Built,
    otherwise: Answer<A::Done, A::Refused>,
) -> Answer<A::Done, A::Refused> {
    match timeout(policy.resend_gap, attempt.settle(built)).await {
        Ok(Settled::Matches(done)) => Answer::Final(Final::Done(done)),
        Ok(Settled::Differs) => otherwise,
        Ok(Settled::Unavailable) | Err(_) => Answer::Final(Final::Unavailable),
    }
}

/// Sends `built` with one token until an answer settles it, the tries end
/// or the deadline comes.
async fn send_until_answered<A: Attempt>(
    policy: &Policy,
    attempt: &A,
    built: &A::Built,
    waits: &mut Waits<'_>,
) -> Answer<A::Done, A::Refused> {
    let Some(token) = Token::fresh() else {
        return Answer::Final(Final::Unavailable);
    };
    let mut unknown = false;
    loop {
        let remaining = waits
            .deadline
            .saturating_duration_since(Instant::from_std(flare_core::clock::instant()));
        if remaining.is_zero() {
            break;
        }
        let Ok(sent) = timeout(remaining, attempt.send(built, &token)).await else {
            unknown = true;
            break;
        };
        match sent {
            Sent::Done(done) => return Answer::Final(Final::Done(done)),
            Sent::Unknown(resend) => {
                unknown = true;
                waits.resend(resend).await;
            }
            Sent::Refused(refused) => return Answer::Final(Final::Refused(refused)),
            Sent::Again if unknown => {
                return settle_or(policy, attempt, built, Answer::Again(Busy::Conflict)).await;
            }
            Sent::Again => return Answer::Again(Busy::Conflict),
            Sent::Busy(busy) if unknown => {
                // The read can only show that the earlier send was applied.
                // When it finds no match, that send may still be applied, so
                // only an answer to the same token settles it.
                let settled = timeout(policy.resend_gap, attempt.settle(built)).await;
                if let Ok(Settled::Matches(done)) = settled {
                    return Answer::Final(Final::Done(done));
                }
                if !waits.retry(busy).await {
                    return Answer::Final(Final::Unavailable);
                }
            }
            Sent::Busy(busy) => return Answer::Again(busy),
            Sent::Unavailable if unknown => {
                let unavailable = Answer::Final(Final::Unavailable);
                return settle_or(policy, attempt, built, unavailable).await;
            }
            Sent::Unavailable => return Answer::Final(Final::Unavailable),
        }
    }
    if unknown {
        settle_or(policy, attempt, built, Answer::Final(Final::Unavailable)).await
    } else {
        Answer::Final(Final::Unavailable)
    }
}

/// Runs `attempt` under `policy` and answers the call.
pub(crate) async fn run<A: Attempt>(policy: &Policy, attempt: &A) -> Final<A::Done, A::Refused> {
    let mut waits = Waits::new(policy);
    loop {
        let remaining = waits
            .deadline
            .saturating_duration_since(Instant::from_std(flare_core::clock::instant()));
        let answer = match timeout(remaining, attempt.build()).await {
            Err(_) => return Final::Unavailable,
            Ok(Ok(built)) => send_until_answered(policy, attempt, &built, &mut waits).await,
            Ok(Err(Sent::Done(done))) => return Final::Done(done),
            Ok(Err(Sent::Refused(refused))) => return Final::Refused(refused),
            Ok(Err(Sent::Again)) => Answer::Again(Busy::Conflict),
            Ok(Err(Sent::Busy(busy))) => Answer::Again(busy),
            Ok(Err(Sent::Unknown(_) | Sent::Unavailable)) => return Final::Unavailable,
        };
        match answer {
            Answer::Final(answer) => return answer,
            Answer::Again(busy) => {
                if !waits.retry(busy).await {
                    return Final::Unavailable;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
