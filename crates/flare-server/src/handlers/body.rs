//! Reading a request's body: the group of places its read takes, its size
//! limit and its read time.

use super::Ctx;
use crate::problem::{Code, Problem};
use crate::sign_in::HostedSignIn;
use crate::tasks;
use flare_auth_oidc::Clock as OidcClock;
use http_body_util::{BodyExt as _, LengthLimitError, Limited};
use hyper::body::{Bytes, Incoming};

/// Who may send a body to a route, which decides the group of places its
/// read takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Senders {
    /// A route that has checked its caller's sign-in before it reads: the
    /// places of [`Limits::body_reads`](crate::Limits).
    SignedIn,
    /// A route that needs no sign-in: the places of
    /// [`Limits::open_body_reads`](crate::Limits).
    Anyone,
}

/// Reads the body of a route that `senders` may call through the 1 MiB
/// limit within the read time.
pub(crate) async fn read_body<K: OidcClock, H: HostedSignIn<K>>(
    ctx: &Ctx<'_, K, H>,
    body: Incoming,
    senders: Senders,
) -> Result<Bytes, Problem> {
    read_limited(
        ctx,
        body,
        (ctx.shared.limits.body_bytes, Code::BodyTooLarge),
        senders,
    )
    .await
}

/// Reads a request body of at most `most` bytes, as [`read_body`] does,
/// and answers a larger one with `too_large`. The request takes one of the
/// places of its `senders`' group, lets its in-work slot go
/// while the body arrives, and takes a slot again once it has, so a body
/// that arrives slowly keeps no request in work out. With no place free it
/// answers 503 `server::busy` before it reads the body, and with every
/// slot in work once the body has arrived it answers the same.
pub(crate) async fn read_limited<K: OidcClock, H: HostedSignIn<K>>(
    ctx: &Ctx<'_, K, H>,
    body: Incoming,
    (most, too_large): (usize, Code),
    senders: Senders,
) -> Result<Bytes, Problem> {
    let limits = &ctx.shared.limits;
    let places = match senders {
        Senders::SignedIn => &ctx.shared.body_reads,
        Senders::Anyone => &ctx.shared.open_body_reads,
    };
    let Ok(_reading) = places.try_acquire() else {
        return Err(Code::ServerBusy.into());
    };
    ctx.slot.release();
    let collected = tasks::within(limits.read_time, Limited::new(body, most).collect())
        .await
        .ok_or(Code::Slow)?;
    let bytes = match collected {
        Ok(collected) => collected.to_bytes(),
        Err(error) if error.is::<LengthLimitError>() => return Err(too_large.into()),
        Err(_) => return Err(Code::BadBody.into()),
    };
    if !ctx.slot.retake() {
        return Err(Code::ServerBusy.into());
    }
    Ok(bytes)
}
