//! The usage page on the hosted site: `GET /flare/usage`, off unless the
//! deployment turns it on, and then open to everyone signed in or only to
//! its admins. Each refusal test also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use flare_contract::UsageReport;
use flare_core::{Budget, Person, Usage, UsageCounts, UsageError, Weeks};
use flare_server::{UsagePage, UsageReaders};

async fn usage(api: &Api, cookie: &str) -> Reply {
    api.hosted.get("/flare/usage").cookie(cookie).send().await
}

async fn usage_json(api: &Api, cookie: &str) -> UsageReport {
    let reply = api
        .hosted
        .get("/flare/usage")
        .cookie(cookie)
        .header("accept", "application/json")
        .send()
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.header("content-type"), Some("application/json"));
    serde_json::from_str(&reply.body).unwrap()
}

fn admins(names: &[&str]) -> UsageReaders {
    UsageReaders::Admins(
        names
            .iter()
            .map(|name| Person::try_from(format!("{name}@example.com").as_str()).unwrap())
            .collect(),
    )
}

#[tokio::test]
async fn an_off_page_answers_the_unknown_path_page_signed_in_or_not() {
    let api = Api::start().await;
    let unknown = api.hosted.get("/flare/nothing-here").send().await;
    let signed_out = api.hosted.get("/flare/usage").send().await;
    assert_eq!(signed_out.status, 404, "{}", signed_out.body);
    assert!(signed_out.body.contains("request::not_found"));
    assert_eq!(signed_out.body, unknown.body);
    let alice = api.session("alice").await;
    let signed_in = usage(&api, &alice).await;
    assert_eq!(signed_in.status, 404, "{}", signed_in.body);
    assert!(signed_in.body.contains("request::not_found"));
    let on = Api::start_with_usage(UsageReaders::SignedIn).await;
    let alice = on.session("alice").await;
    assert_eq!(usage(&on, &alice).await.status, 200);
}

#[tokio::test]
async fn a_browser_with_no_session_is_asked_to_sign_in_and_a_signed_in_one_sees_the_page() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let signed_out = api.hosted.get("/flare/usage").send().await;
    assert_eq!(signed_out.status, 401, "{}", signed_out.body);
    assert!(!signed_out.body.contains("<h1>Usage</h1>"));
    let bob = api.session("bob").await;
    let page = usage(&api, &bob).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("<h1>Usage</h1>"));
    assert!(!page.body.contains("<script"));
}

#[tokio::test]
async fn under_admins_a_signed_in_person_who_is_not_an_admin_gets_403_and_an_admin_sees_the_page() {
    let api = Api::start_with_usage(admins(&["carol"])).await;
    let bob = api.session("bob").await;
    let refused = usage(&api, &bob).await;
    assert_eq!(refused.status, 403, "{}", refused.body);
    assert!(refused.body.contains("usage::admins_only"));
    assert!(
        refused
            .body
            .contains("Only this site&#39;s admins can see the usage page.")
            || refused
                .body
                .contains("Only this site's admins can see the usage page.")
    );
    assert!(!refused.body.contains("<h1>Usage</h1>"));
    let as_json = api
        .hosted
        .get("/flare/usage")
        .cookie(&bob)
        .header("accept", "application/json")
        .send()
        .await;
    assert_eq!(as_json.status, 403);
    assert!(as_json.body.contains("usage::admins_only"));
    let carol = api.session("carol").await;
    assert_eq!(usage(&api, &carol).await.status, 200);
}

#[tokio::test]
async fn the_page_and_its_json_carry_the_same_numbers_and_name_no_one() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let first = api
        .share_markdown(
            &alice,
            "Quarterly secrets",
            "# One\n",
            &["dave@example.com"],
        )
        .await;
    api.share_markdown(&alice, "Hiring plan", "# Two\n", &["everyone"])
        .await;
    let third = api
        .share_markdown(&bob, "Incident notes", "# Three\n", &[])
        .await;
    let carol = api.session("carol").await;
    let report = usage_json(&api, &carol).await;
    assert_eq!(
        (
            report.documents,
            report.versions_published,
            report.people_who_shared
        ),
        (3, 3, 2)
    );
    assert_eq!(report.shared_with_everyone, 1);
    assert_eq!(report.weeks.len(), 12);
    let page = usage(&api, &carol).await.body;
    assert!(page.contains("<b>3</b><span>Documents</span>"), "{page}");
    assert!(page.contains("<b>2</b><span>People who have shared a document</span>"));
    assert!(page.contains("<b>1</b><span>Documents shared with everyone signed in</span>"));
    let raw = serde_json::to_string(&report).unwrap();
    for secret in [
        "alice",
        "bob",
        "dave",
        "Quarterly secrets",
        "Hiring plan",
        "Incident notes",
        first.as_str(),
        third.as_str(),
    ] {
        assert!(!page.contains(secret), "the page names {secret}");
        assert!(!raw.contains(secret), "the JSON names {secret}");
    }
}

#[tokio::test]
async fn a_count_within_15_minutes_shows_the_kept_result() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let carol = api.session("carol").await;
    assert_eq!(usage_json(&api, &carol).await.documents, 0);
    api.own("alice", 2).await;
    assert_eq!(usage_json(&api, &carol).await.documents, 0);
}

/// A counter whose every count fails.
#[derive(Debug, Clone, Copy)]
struct Broken;

impl UsageCounts for Broken {
    async fn count(&self, _weeks: &Weeks, _budget: &Budget) -> Result<Usage, UsageError> {
        Err(UsageError::Unavailable)
    }
}

#[tokio::test]
async fn a_failed_count_with_no_earlier_result_answers_503_with_a_retry_link() {
    let api =
        Api::start_with(|app| app.with_usage(UsagePage::new(Broken, UsageReaders::SignedIn))).await;
    let alice = api.session("alice").await;
    let failed = usage(&api, &alice).await;
    assert_eq!(failed.status, 503, "{}", failed.body);
    assert!(failed.body.contains("usage::unavailable"));
    assert!(
        failed
            .body
            .contains("The usage counts could not be read. Try again.")
    );
    assert!(failed.body.contains("href=\"/flare/usage\""));
}
