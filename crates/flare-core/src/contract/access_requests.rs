//! The [`AccessRequests`] contract suite. Every function writes the
//! requests it needs, so the caller passes a new, empty store. Every read
//! names the moment it reads at, so expiry needs no clock.

use super::{Clause, RunTogether, Violation, ensure, fixture, unexpected};
use crate::{
    ACCESS_REQUEST_LIFE, AccessRequest, AccessRequests, Asked, MAX_LISTED_REQUESTS, PrincipalId,
    ShareId, Timestamp,
};

/// The people that the suite uses: two owners and three requesters.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct AccessFixture {
    ana: PrincipalId,
    bo: PrincipalId,
    jo: PrincipalId,
    lee: PrincipalId,
    sam: PrincipalId,
}

impl AccessFixture {
    /// The standard fixture.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by
    /// its type, which means this crate is broken.
    pub fn standard() -> Result<Self, Violation> {
        let id = |text: &str| fixture(PrincipalId::try_from(text));
        Ok(Self {
            ana: id("ana@example.org")?,
            bo: id("bo@example.org")?,
            jo: id("jo@example.org")?,
            lee: id("lee@example.org")?,
            sam: id("sam@example.org")?,
        })
    }
}

fn flare(tag: u16) -> ShareId {
    let [high, low] = tag.to_be_bytes();
    let mut bytes = [9; 16];
    bytes[0] = high;
    bytes[1] = low;
    ShareId::from_random(bytes)
}

/// The requester `p<tag>@example.org`, so a clause can ask as many people
/// as it needs without reaching one person's limit for a day.
fn person(tag: u16) -> Result<PrincipalId, Violation> {
    fixture(PrincipalId::try_from(
        format!("p{tag}@example.org").as_str(),
    ))
}

/// The length of a day, in seconds.
const DAY: u64 = 24 * 60 * 60;

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

fn request(
    flare: ShareId,
    owner: &PrincipalId,
    requester: &PrincipalId,
    asked: u64,
) -> AccessRequest {
    AccessRequest::new(flare, owner.clone(), requester.clone(), at(asked))
}

/// An ask stores the request, which reads back by its flare and requester,
/// in its flare's list and in its owner's list.
///
/// # Errors
///
/// Returns [`Clause::AnAskReadsBack`] otherwise.
pub async fn an_ask_reads_back<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
) -> Result<(), Violation> {
    let before = unexpected(store.get(&flare(1), &people.jo, at(100)).await)?;
    let asked = request(flare(1), &people.ana, &people.jo, 100);
    let answer = unexpected(store.ask(asked.clone()).await)?;
    let got = unexpected(store.get(&flare(1), &people.jo, at(101)).await)?;
    let on_flare = unexpected(store.on_flare(&flare(1), &people.ana, at(101)).await)?;
    let of_owner = unexpected(store.of_owner(&people.ana, at(101)).await)?;
    ensure(
        before.is_none()
            && answer == Asked::Sent(asked.clone())
            && got.as_ref() == Some(&asked)
            && on_flare.items == [asked.clone()]
            && !on_flare.more
            && of_owner.items == [asked.clone()]
            && !of_owner.more,
        Clause::AnAskReadsBack,
        || format!("{before:?}, {answer:?}, {got:?}, {on_flare:?}, {of_owner:?}"),
    )
}

/// A second ask of one person on one flare while the first lives writes
/// nothing and answers the first, and the lists hold the first once.
///
/// # Errors
///
/// Returns [`Clause::ARepeatAskWritesNothing`] otherwise.
pub async fn a_repeat_ask_writes_nothing<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
) -> Result<(), Violation> {
    let first = request(flare(1), &people.ana, &people.jo, 100);
    unexpected(store.ask(first.clone()).await)?;
    let later = 100 + ACCESS_REQUEST_LIFE - 1;
    let again = unexpected(
        store
            .ask(request(flare(1), &people.ana, &people.jo, later))
            .await,
    )?;
    let got = unexpected(store.get(&flare(1), &people.jo, at(later)).await)?;
    let of_owner = unexpected(store.of_owner(&people.ana, at(later)).await)?;
    ensure(
        again == Asked::AlreadySent(first.clone())
            && got.as_ref() == Some(&first)
            && of_owner.items == [first.clone()],
        Clause::ARepeatAskWritesNothing,
        || format!("{again:?}, {got:?}, {of_owner:?}"),
    )
}

/// A request is gone from every read at its expiry, and an ask from then
/// on stores a new request that each list holds once.
///
/// # Errors
///
/// Returns [`Clause::AnExpiredRequestIsGone`] otherwise.
pub async fn an_expired_request_is_gone<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
) -> Result<(), Violation> {
    let first = request(flare(1), &people.ana, &people.jo, 100);
    unexpected(store.ask(first.clone()).await)?;
    let expiry = 100 + ACCESS_REQUEST_LIFE;
    let living = unexpected(store.get(&flare(1), &people.jo, at(expiry - 1)).await)?;
    let gone = unexpected(store.get(&flare(1), &people.jo, at(expiry)).await)?;
    let flare_gone = unexpected(store.on_flare(&flare(1), &people.ana, at(expiry)).await)?;
    let owner_gone = unexpected(store.of_owner(&people.ana, at(expiry)).await)?;
    let second = request(flare(1), &people.ana, &people.jo, expiry + 5);
    let answer = unexpected(store.ask(second.clone()).await)?;
    let on_flare = unexpected(store.on_flare(&flare(1), &people.ana, at(expiry + 6)).await)?;
    let of_owner = unexpected(store.of_owner(&people.ana, at(expiry + 6)).await)?;
    ensure(
        living.as_ref() == Some(&first)
            && gone.is_none()
            && flare_gone.items.is_empty()
            && owner_gone.items.is_empty()
            && answer == Asked::Sent(second.clone())
            && on_flare.items == [second.clone()]
            && of_owner.items == [second.clone()],
        Clause::AnExpiredRequestIsGone,
        || format!("{living:?}, {gone:?}, {answer:?}, {on_flare:?}, {of_owner:?}"),
    )
}

/// Requests of two people, on two flares or of two owners do not meet,
/// and each list holds its requests newest first.
///
/// # Errors
///
/// Returns [`Clause::RequestsAreKeptApart`] otherwise.
pub async fn requests_are_kept_apart<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
) -> Result<(), Violation> {
    let jo_one = request(flare(1), &people.ana, &people.jo, 100);
    let lee_one = request(flare(1), &people.ana, &people.lee, 200);
    let jo_two = request(flare(2), &people.ana, &people.jo, 300);
    let sam_three = request(flare(3), &people.bo, &people.sam, 400);
    for one in [&jo_one, &lee_one, &jo_two, &sam_three] {
        unexpected(store.ask(one.clone()).await)?;
    }
    let now = at(500);
    let one = unexpected(store.on_flare(&flare(1), &people.ana, now).await)?;
    let two = unexpected(store.on_flare(&flare(2), &people.ana, now).await)?;
    let three_of_ana = unexpected(store.on_flare(&flare(3), &people.ana, now).await)?;
    let ana = unexpected(store.of_owner(&people.ana, now).await)?;
    let bo = unexpected(store.of_owner(&people.bo, now).await)?;
    let jo = unexpected(store.of_owner(&people.jo, now).await)?;
    let missing = unexpected(store.get(&flare(2), &people.lee, now).await)?;
    ensure(
        one.items == [lee_one.clone(), jo_one.clone()]
            && two.items == [jo_two.clone()]
            && three_of_ana.items.is_empty()
            && ana.items == [jo_two.clone(), lee_one.clone(), jo_one.clone()]
            && bo.items == [sam_three.clone()]
            && jo.items.is_empty()
            && missing.is_none(),
        Clause::RequestsAreKeptApart,
        || format!("{one:?}, {two:?}, {three_of_ana:?}, {ana:?}, {bo:?}, {jo:?}, {missing:?}"),
    )
}

/// A list holds at most [`MAX_LISTED_REQUESTS`], the newest, and says
/// that more exist; a list of exactly that many says none do. Each request
/// is by another person, so no person reaches the day's limit.
///
/// # Errors
///
/// Returns [`Clause::AListHoldsTheNewestHundred`] otherwise.
pub async fn a_list_holds_the_newest_hundred<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
) -> Result<(), Violation> {
    let count = u16::try_from(MAX_LISTED_REQUESTS).unwrap_or(u16::MAX);
    for tag in 0..count {
        let asked = 1_000 + u64::from(tag);
        unexpected(
            store
                .ask(request(flare(tag), &people.ana, &person(tag)?, asked))
                .await,
        )?;
    }
    let now = at(5_000);
    let full = unexpected(store.of_owner(&people.ana, now).await)?;
    unexpected(
        store
            .ask(request(flare(count), &people.ana, &person(count)?, 2_000))
            .await,
    )?;
    let over = unexpected(store.of_owner(&people.ana, now).await)?;
    let newest = over.items.first().map(|one| one.asked);
    let oldest = over.items.last().map(|one| one.asked);
    ensure(
        full.items.len() == MAX_LISTED_REQUESTS
            && !full.more
            && over.items.len() == MAX_LISTED_REQUESTS
            && over.more
            && newest == Some(at(2_000))
            && oldest == Some(at(1_001)),
        Clause::AListHoldsTheNewestHundred,
        || {
            format!(
                "{} then {}, {newest:?} to {oldest:?}",
                full.items.len(),
                over.items.len()
            )
        },
    )
}

/// Two asks of one person on one flare that run together store one
/// request: one answers sent, the other answers already sent with it, and
/// the owner's list holds it once. The pair runs on eight flares, because
/// one run can miss a narrow race.
///
/// # Errors
///
/// Returns [`Clause::ConcurrentAsksStoreOneRequest`] otherwise.
pub async fn concurrent_asks_store_one_request<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
    runner: &impl RunTogether,
) -> Result<(), Violation> {
    for round in 1..=8 {
        let one = request(flare(round), &people.ana, &people.jo, 100);
        let two = request(flare(round), &people.ana, &people.jo, 101);
        let answers = runner
            .run_together(|| store.ask(one.clone()), || store.ask(two.clone()))
            .await;
        let (first, second) = unexpected(answers.ok_or("a concurrent ask panicked"))?;
        let (first, second) = (unexpected(first)?, unexpected(second)?);
        let sent = [&first, &second]
            .iter()
            .filter(|answer| matches!(answer, Asked::Sent(_)))
            .count();
        let held = unexpected(store.on_flare(&flare(round), &people.ana, at(200)).await)?;
        ensure(
            sent == 1
                && first.request().is_some()
                && first.request() == second.request()
                && held.items.len() == 1
                && held.items.first() == first.request(),
            Clause::ConcurrentAsksStoreOneRequest,
            || format!("round {round}: {first:?}, {second:?}, {held:?}"),
        )?;
    }
    let owner = unexpected(store.of_owner(&people.ana, at(200)).await)?;
    ensure(
        owner.items.len() == 8,
        Clause::ConcurrentAsksStoreOneRequest,
        || format!("the owner's list holds {} requests", owner.items.len()),
    )
}

/// Asks every request of `asks` in turn and answers how many were sent.
async fn sent_of<A: AccessRequests>(
    store: &A,
    asks: impl IntoIterator<Item = AccessRequest>,
) -> Result<usize, Violation> {
    let mut sent = 0;
    for one in asks {
        if matches!(unexpected(store.ask(one).await)?, Asked::Sent(_)) {
            sent += 1;
        }
    }
    Ok(sent)
}

/// Whether `answer` is the day's limit.
fn limited(answer: &Asked) -> bool {
    matches!(answer, Asked::LimitReached)
}

/// A person who made `limit` new requests in one UTC day gets limit
/// reached for the next and nothing is written, a repeat on a flare with a
/// live request still answers the first, another person can ask, and on
/// the next UTC day the person can ask again. Two asks of one person on
/// two flares that run together at one below the limit store one. The
/// caller builds the store with that day limit, at least 2.
///
/// # Errors
///
/// Returns [`Clause::TheDailyLimitHolds`] otherwise.
pub async fn the_daily_limit_holds<A: AccessRequests>(
    store: &A,
    people: &AccessFixture,
    limit: u16,
    runner: &impl RunTogether,
) -> Result<(), Violation> {
    let clause = Clause::TheDailyLimitHolds;
    let jo = |tag: u16, asked: u64| request(flare(tag), &people.ana, &people.jo, asked);
    let first = jo(1, 101);
    let sent = sent_of(store, (1..=limit).map(|tag| jo(tag, 100 + u64::from(tag)))).await?;
    let over = unexpected(store.ask(jo(limit + 1, 200)).await)?;
    let missing = unexpected(store.get(&flare(limit + 1), &people.jo, at(201)).await)?;
    let repeat = unexpected(store.ask(jo(1, 300)).await)?;
    let lee = unexpected(
        store
            .ask(request(flare(limit + 1), &people.ana, &people.lee, 400))
            .await,
    )?;
    let tomorrow = unexpected(store.ask(jo(limit + 1, DAY + 10)).await)?;
    let held = unexpected(store.of_owner(&people.ana, at(DAY + 20)).await)?;
    ensure(
        sent == usize::from(limit)
            && limited(&over)
            && missing.is_none()
            && repeat == Asked::AlreadySent(first)
            && matches!(lee, Asked::Sent(_))
            && matches!(tomorrow, Asked::Sent(_))
            && held.items.len() == usize::from(limit) + 2,
        clause,
        || {
            format!(
                "sent {sent}, over {over:?}, repeat {repeat:?}, lee {lee:?}, tomorrow {tomorrow:?}, held {}",
                held.items.len()
            )
        },
    )?;
    let day = 3 * DAY;
    let base = 100;
    let before = sent_of(
        store,
        (1..limit).map(|tag| jo(base + tag, day + u64::from(tag))),
    )
    .await?;
    let (left, right) = (jo(base + limit, day + 500), jo(base + limit + 1, day + 501));
    let answers = runner
        .run_together(|| store.ask(left), || store.ask(right))
        .await;
    let (one, two) = unexpected(answers.ok_or("a concurrent ask panicked"))?;
    let (one, two) = (unexpected(one)?, unexpected(two)?);
    let both = [&one, &two];
    let sent_together = both
        .iter()
        .filter(|answer| matches!(answer, Asked::Sent(_)))
        .count();
    let refused = both.iter().filter(|answer| limited(answer)).count();
    ensure(
        before == usize::from(limit) - 1 && sent_together == 1 && refused == 1,
        clause,
        || format!("before {before}, together {one:?} and {two:?}"),
    )
}
