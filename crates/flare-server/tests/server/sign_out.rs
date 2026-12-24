//! An operator's sign-out of one person, run with flare-core's `sign_out`
//! on the stores a site serves from. Afterwards the person's session gets
//! what a browser with no session gets, their token gets 401
//! `flare::tokens::sign_in_needed`, and a login code issued before the
//! sign-out buys no token, under a `domain`, an `anyone` and an `emails`
//! rule, on a site that names people by address and on one that names them
//! by username. Another person's session and token keep working. A code
//! issuance or an exchange that the site admitted before the sign-out and
//! that writes after it writes nothing.
//!
//! CI's logs are public, so a failure here prints a path, a status and a
//! code, and never a cookie, a code, a token or a reply's body.

use crate::admit::{Held, Kept, Serving};
use crate::api::cli_query;
use crate::domain_rule::{domain, signed_in};
use crate::harness::{Call, Reply, limits, page_form, parse};
use crate::hosted::Hosted;
use flare_auth_oidc::{Admit, AllowEntry, AllowList};
use flare_core::{Email, Person, PrincipalId, SignOutClock, Timestamp, TokenStore as _, sign_out};
use flare_server::Clock as _;
use serde_json::json;
use std::time::{Duration, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const SIGN_IN_NEEDED: (u16, Option<&str>) = (401, Some("flare::tokens::sign_in_needed"));
const CODE_REFUSED: (u16, Option<&str>) = (403, Some("flare::tokens::code_refused"));

/// The rule that lists `names` at example.com, each under an entry id of
/// its own that is not the address.
fn listing(names: &[&str]) -> Admit {
    let entries = names
        .iter()
        .map(|name| {
            let id = PrincipalId::try_from(format!("{name}-entry").as_str()).unwrap();
            AllowEntry::new(email(name).into(), id)
        })
        .collect();
    Admit::Emails(AllowList::new(entries).unwrap())
}

fn email(name: &str) -> Email {
    Email::try_from(format!("{name}@example.com").as_str()).unwrap()
}

/// The site's two clocks, which the sign-out's wait moves on together.
struct SiteClock<'a> {
    kept: &'a Kept,
    site: &'a Hosted,
}

impl SignOutClock for SiteClock<'_> {
    fn now(&self) -> Timestamp {
        let wall = self.site.time.wall();
        Timestamp::from_secs(wall.duration_since(UNIX_EPOCH).unwrap().as_secs())
    }

    async fn wait(&self, seconds: u64) {
        self.site.time.advance(Duration::from_secs(seconds));
        self.kept.clock.advance(Duration::from_secs(seconds));
    }
}

/// Signs `person` out of `site` and checks that the run ended `sessions`
/// sessions.
async fn signed_out(kept: &Kept, site: &Hosted, person: &Person, sessions: usize) {
    let clock = SiteClock { kept, site };
    let done = sign_out(&*kept.sessions, &*kept.tokens, person, &clock)
        .await
        .unwrap();
    assert_eq!(done.sessions_ended(), sessions, "sessions ended");
}

/// A status and a code, borrowed to compare with a constant.
fn answer(reply: &Reply) -> (u16, Option<String>) {
    (reply.status, reply.code())
}

fn borrowed(answer: &(u16, Option<String>)) -> (u16, Option<&str>) {
    (answer.0, answer.1.as_deref())
}

/// What `site` answers `held`'s session on `/mine` and `/api/inbox`, and
/// its token on the owner's share list.
async fn answers(site: &Hosted, held: &Held) -> [(u16, Option<String>); 3] {
    let mine = site.get("/mine").cookie(&held.cookie).send().await;
    let inbox = site
        .get("/api/inbox")
        .cookie(&held.cookie)
        .same_origin()
        .send()
        .await;
    let shares = site
        .get("/api/shares?scope=mine")
        .bearer(&held.token)
        .send()
        .await;
    [answer(&mine), answer(&inbox), answer(&shares)]
}

/// The exchange of `code` for a token labelled `after`.
fn exchange_call(site: &Hosted, code: &str) -> Call {
    let body = json!({"code": code, "label": "after"}).to_string();
    site.request("POST", "/api/tokens/exchange")
        .body("application/json", body.into_bytes())
}

/// What `site` answers a browser with no session on `/mine` and
/// `/api/inbox`.
async fn unsigned(site: &Hosted) -> [(u16, Option<String>); 2] {
    let mine = site.get("/mine").send().await;
    let inbox = site.get("/api/inbox").same_origin().send().await;
    [answer(&mine), answer(&inbox)]
}

/// Sends all of `call` but its last 5 bytes, and answers the open
/// connection and the rest.
async fn begun(site: &Hosted, call: &Call) -> (TcpStream, Vec<u8>) {
    let whole = call.bytes();
    let (first, rest) = whole.split_at(whole.len() - 5);
    let mut stream = TcpStream::connect(("127.0.0.1", site.port)).await.unwrap();
    stream.write_all(first).await.unwrap();
    (stream, rest.to_vec())
}

/// Sends `rest` on `stream` and reads the reply.
async fn finished(mut stream: TcpStream, rest: &[u8]) -> Reply {
    stream.write_all(rest).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    parse(&raw)
}

/// Signs `name` in on `site`, by username when `usernames` is set.
async fn signed_in_as(
    kept: &Kept,
    site: &Hosted,
    name: &str,
    hd: Option<&str>,
    usernames: bool,
) -> Held {
    if usernames {
        let username = name.to_owned();
        kept.fake.edit_claims(move |claims| {
            claims.insert("preferred_username".into(), json!(username));
        });
    }
    signed_in(kept, site, name, hd).await
}

#[tokio::test]
async fn a_signed_out_person_is_asked_to_sign_in_everywhere_on_an_address_or_a_username_site_and_another_person_is_not()
 {
    let rules = [
        ("domain", domain("example.com"), Some("example.com")),
        ("anyone", Admit::Anyone, None),
        ("emails", listing(&["alice", "bob"]), None),
    ];
    for usernames in [false, true] {
        for (name, rule, hd) in &rules {
            let name = format!("{name}, usernames {usernames}");
            let kept = Kept::new().await;
            let serving = Serving {
                usernames,
                ..Serving::default()
            };
            let site = kept.serve_as(rule.clone(), serving).await;
            let alice = signed_in_as(&kept, &site, "alice", *hd, usernames).await;
            let bob = signed_in_as(&kept, &site, "bob", *hd, usernames).await;
            let before = answers(&site, &alice).await.map(|answer| answer.0);
            assert_eq!(before, [200, 200, 200], "{name}: alice before");
            let person = if usernames {
                Person::try_from("alice").unwrap()
            } else {
                Person::from(email("alice"))
            };

            signed_out(&kept, &site, &person, 1).await;

            let [mine, inbox, shares] = answers(&site, &alice).await;
            let [no_session_mine, no_session_inbox] = unsigned(&site).await;
            assert_eq!(mine, no_session_mine, "{name}: alice's /mine after");
            assert_eq!(inbox, no_session_inbox, "{name}: alice's /api/inbox after");
            assert_eq!(
                borrowed(&shares),
                SIGN_IN_NEEDED,
                "{name}: alice's token after"
            );
            let exchange = answer(&exchange_call(&site, &alice.code).send().await);
            assert_eq!(
                borrowed(&exchange),
                CODE_REFUSED,
                "{name}: alice's code after"
            );
            let [mine, inbox, shares] = answers(&site, &bob).await;
            assert_eq!(
                [mine.0, inbox.0, shares.0],
                [200, 200, 200],
                "{name}: bob after"
            );
        }
    }
}

#[tokio::test]
async fn a_code_issued_before_the_sign_out_and_exchanged_with_a_body_that_arrives_after_it_buys_no_token()
 {
    let kept = Kept::new().await;
    let site = kept.serve_under(Admit::Anyone).await;
    let alice = signed_in(&kept, &site, "alice", None).await;
    let (stream, rest) = begun(&site, &exchange_call(&site, &alice.code)).await;

    signed_out(&kept, &site, &Person::from(email("alice")), 1).await;

    let reply = finished(stream, &rest).await;
    assert_eq!(borrowed(&answer(&reply)), CODE_REFUSED, "the slow exchange");
    let unrevoked = kept.tokens.active_of(&Person::from(email("alice"))).await;
    assert_eq!(unrevoked, Ok(Vec::new()), "alice's unrevoked tokens");
}

#[tokio::test]
async fn a_code_issuance_that_checked_its_session_before_the_sign_out_and_writes_after_it_is_refused()
 {
    let kept = Kept::new().await;
    let site = kept.serve_under(Admit::Anyone).await;
    let cookie = site.sign_in_as("alice").await;
    let page = site
        .request("GET", &format!("/cli/login?{}", cli_query()))
        .cookie(&cookie)
        .send()
        .await;
    assert_eq!(page.status, 200, "the confirmation page's status");
    let mut pairs = page_form(&page);
    pairs.push(("answer".to_owned(), "allow".to_owned()));
    let allow = site
        .request("POST", "/cli/login")
        .cookie(&cookie)
        .browser_post_under(page.header("referrer-policy"))
        .form(&pairs);
    kept.issue_hold.arm();
    #[expect(
        clippy::disallowed_methods,
        reason = "the test awaits the Allow's task"
    )]
    let allowed = tokio::spawn(async move { allow.send().await });
    kept.issue_hold.arrived().await;

    signed_out(&kept, &site, &Person::from(email("alice")), 1).await;
    kept.issue_hold.release();

    let reply = allowed.await.unwrap();
    assert_eq!(borrowed(&answer(&reply)), SIGN_IN_NEEDED, "the held Allow");
    let codes = kept.tokens.codes_of(&Person::from(email("alice"))).await;
    assert_eq!(codes, Ok(Vec::new()), "alice's codes");
}

#[tokio::test]
async fn an_exchange_whose_token_write_is_held_past_the_sign_out_is_refused_under_a_five_minute_request_limit()
 {
    let kept = Kept::new().await;
    let serving = Serving {
        limits: Some(limits(|limits| {
            limits.request_time = Duration::from_secs(300);
        })),
        ..Serving::default()
    };
    let site = kept.serve_as(Admit::Anyone, serving).await;
    let alice = signed_in(&kept, &site, "alice", None).await;
    kept.hold.arm();
    let call = exchange_call(&site, &alice.code);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test awaits the exchange's task"
    )]
    let exchange = tokio::spawn(async move { call.send().await });
    kept.hold.arrived().await;

    signed_out(&kept, &site, &Person::from(email("alice")), 1).await;
    kept.hold.release();

    let reply = exchange.await.unwrap();
    assert_eq!(borrowed(&answer(&reply)), CODE_REFUSED, "the held exchange");
    let unrevoked = kept.tokens.active_of(&Person::from(email("alice"))).await;
    assert_eq!(unrevoked, Ok(Vec::new()), "alice's unrevoked tokens");
}
