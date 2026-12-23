//! An operator's sign-out of one person, run with flare-core's `sign_out`
//! on the stores a site serves from. Afterwards the person's session gets
//! what a browser with no session gets, their token gets 401
//! `flare::tokens::sign_in_needed`, and a login code issued before the
//! sign-out buys no token, under a `domain`, an `anyone` and an `emails`
//! rule. Another person's session and token keep working.
//!
//! CI's logs are public, so a failure here prints a path, a status and a
//! code, and never a cookie, a code, a token or a reply's body.

use crate::admit::{Held, Kept};
use crate::domain_rule::{domain, signed_in};
use crate::hosted::Hosted;
use flare_auth_oidc::{Admit, AllowEntry, AllowList};
use flare_core::{Email, Person, SignOutClock, Timestamp, sign_out};
use flare_server::Clock as _;
use serde_json::json;
use std::time::{Duration, UNIX_EPOCH};

/// The rule that lists `names` at example.com.
fn listing(names: &[&str]) -> Admit {
    let entries = names
        .iter()
        .map(|name| {
            let email = email(name);
            let id = email.principal_id();
            AllowEntry::new(email.into(), id)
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
    [mine, inbox, shares].map(|reply| (reply.status, reply.code()))
}

/// What `site` answers an exchange of `held`'s login code, which no test
/// used before.
async fn exchanged(site: &Hosted, held: &Held) -> (u16, Option<String>) {
    let body = json!({"code": held.code, "label": "after"}).to_string();
    let reply = site
        .request("POST", "/api/tokens/exchange")
        .body("application/json", body.into_bytes())
        .send()
        .await;
    (reply.status, reply.code())
}

/// What `site` answers a browser with no session on `/mine` and
/// `/api/inbox`.
async fn unsigned(site: &Hosted) -> [(u16, Option<String>); 2] {
    let mine = site.get("/mine").send().await;
    let inbox = site.get("/api/inbox").same_origin().send().await;
    [mine, inbox].map(|reply| (reply.status, reply.code()))
}

#[tokio::test]
async fn a_signed_out_person_is_asked_to_sign_in_everywhere_and_another_person_is_not() {
    let sign_in_needed = (401, Some("flare::tokens::sign_in_needed".to_owned()));
    let code_refused = (403, Some("flare::tokens::code_refused".to_owned()));
    let rules = [
        ("domain", domain("example.com"), Some("example.com")),
        ("anyone", Admit::Anyone, None),
        ("emails", listing(&["alice", "bob"]), None),
    ];
    for (name, rule, hd) in rules {
        let kept = Kept::new().await;
        let site = kept.serve_under(rule.clone()).await;
        let alice = signed_in(&kept, &site, "alice", hd).await;
        let bob = signed_in(&kept, &site, "bob", hd).await;
        let before = answers(&site, &alice).await.map(|answer| answer.0);
        assert_eq!(before, [200, 200, 200], "{name}: alice before");
        let person = Person::from(email("alice"));
        let clock = SiteClock {
            kept: &kept,
            site: &site,
        };

        let done = sign_out(
            &*kept.sessions,
            &*kept.tokens,
            &person,
            rule.session_id(&person).as_ref(),
            &clock,
        )
        .await
        .unwrap();

        assert_eq!(done.sessions_ended(), 1, "{name}: sessions ended");
        assert_eq!(done.tokens_revoked(), 1, "{name}: tokens revoked");
        let [mine, inbox, shares] = answers(&site, &alice).await;
        let [no_session_mine, no_session_inbox] = unsigned(&site).await;
        assert_eq!(mine, no_session_mine, "{name}: alice's /mine after");
        assert_eq!(inbox, no_session_inbox, "{name}: alice's /api/inbox after");
        assert_eq!(shares, sign_in_needed, "{name}: alice's token after");
        let exchange = exchanged(&site, &alice).await;
        assert_eq!(exchange, code_refused, "{name}: alice's code after");
        let [mine, inbox, shares] = answers(&site, &bob).await;
        assert_eq!(
            [mine.0, inbox.0, shares.0],
            [200, 200, 200],
            "{name}: bob after"
        );
    }
}
