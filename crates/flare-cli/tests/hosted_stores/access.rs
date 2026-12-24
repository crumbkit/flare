//! The production flow of an access request on the built `flare serve`
//! with `hosted.no_access = "ask_owner"` and the DynamoDB and S3
//! stand-ins: a signed-in person without access gets the no-access page,
//! presses its button, the request lands in the table, and the owner lists
//! it with `flare requests` and `GET /api/access-requests`.

use crate::api::Fakes as _;
use crate::hosted::{ASKER, Rig, kinds, told};
use crate::run::write;
use crate::stand_in::dynamodb_client;
use crate::tls_provider::EMAIL;
use reqwest::header::{COOKIE, LOCATION};
use reqwest::{Client, redirect};
use serde_json::Value;

const TITLE: &str = "Hiring plan";

#[test]
fn a_person_without_access_asks_on_the_no_access_page_and_the_owner_lists_the_request() {
    let rig = Rig::asking_owner();
    let _server = rig.serve();
    let login = rig.login();
    login.assert_ok();
    assert!(login.stdout.contains(EMAIL), "{}", login.all());
    let item = rig.home.keychain_item().expect("the login saved a token");
    let (_, token) = item.split_once(' ').unwrap();

    let file = rig.home.path().join("plan.md");
    write(&file, &format!("# {TITLE}\n\nOnly the owner reads this.\n"));
    let shared = rig
        .home
        .sharing(&["share", file.to_str().unwrap(), "--json"]);
    shared.assert_ok();
    let shared: Value = serde_json::from_str(shared.stdout.trim()).unwrap();
    let id = shared["data"]["id"]
        .as_str()
        .expect("a share id")
        .to_owned();
    let path = format!("/s/{id}");

    let browser = Client::builder()
        .redirect(redirect::Policy::none())
        .build()
        .unwrap();
    rig.runtime.block_on(async {
        let session = rig.sign_in(ASKER, &path).await;
        let read = |session: String| {
            let (rig, browser, path) = (&rig, &browser, &path);
            async move {
                let response = rig
                    .get(browser, path, Some((COOKIE.as_str(), &session)))
                    .await
                    .unwrap();
                (told(&response), response.text().await.unwrap())
            }
        };

        let (said, before) = read(session.clone()).await;
        assert!(said.starts_with("403 "), "{said}");
        assert!(
            before.contains("Ask the owner for access</button>"),
            "{said} has no button that asks the owner"
        );
        assert!(
            before.contains(&format!("action=\"{path}/access\"")),
            "{said} has no form that posts to {path}/access"
        );
        assert!(!before.contains(TITLE), "{said} names the title");
        assert!(!before.contains(EMAIL), "{said} names the owner");

        let asked = rig
            .post_form(&browser, &format!("{path}/access"), &session)
            .await
            .unwrap();
        assert_eq!(asked.status(), 303, "{}", told(&asked));
        let back = asked
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok());
        assert_eq!(back, Some(path.as_str()));

        let (said, after) = read(session.clone()).await;
        assert!(said.starts_with("403 "), "{said}");
        assert!(
            after.contains("Your request for access was sent on"),
            "{said} does not say that the request was sent"
        );
        assert!(
            !after.contains("Ask the owner for access"),
            "{said} still offers to ask the owner"
        );

        // The table holds the flare's item and the owner's item.
        let table = dynamodb_client()
            .scan()
            .table_name(&rig.table)
            .send()
            .await
            .unwrap();
        let requests: Vec<_> = table
            .items()
            .iter()
            .filter(|item| {
                item.get("pk")
                    .and_then(|pk| pk.as_s().ok())
                    .is_some_and(|pk| pk.starts_with("ASK#") || pk.starts_with("ASKOF#"))
            })
            .cloned()
            .collect();
        assert_eq!(requests.len(), 2, "{}", kinds(table.items()));
        assert!(
            requests.iter().all(|item| item
                .values()
                .filter_map(|value| value.as_s().ok())
                .any(|text| text.contains(ASKER))),
            "a request item does not name {ASKER}"
        );

        let listed = rig
            .get(
                &browser,
                "/api/access-requests",
                Some(("authorization", &format!("Bearer {token}"))),
            )
            .await
            .unwrap();
        assert_eq!(listed.status(), 200, "{}", told(&listed));
        let listed: Value = serde_json::from_str(&listed.text().await.unwrap()).unwrap();
        assert_eq!(listed["items"][0]["requester"], ASKER, "{listed}");
        assert_eq!(listed["items"][0]["flare"], id.as_str(), "{listed}");
        assert_eq!(listed["items"][0]["title"], TITLE, "{listed}");
        assert_eq!(listed["more"], false, "{listed}");
    });

    let requests = rig.home.sharing(&["requests", "--json"]);
    requests.assert_ok();
    let document: Value = serde_json::from_str(&requests.stdout).unwrap();
    assert_eq!(document["data"][0]["requester"], ASKER, "{document}");
    assert_eq!(
        document["data"][0]["grant"],
        format!("flare grant {id} --with {ASKER}").as_str(),
        "{document}"
    );
    let text = rig.home.sharing(&["requests"]);
    text.assert_ok();
    assert!(
        text.stdout
            .starts_with("1 live request on flares you own.\n\n"),
        "{}",
        text.all()
    );
}

/// The names on the "Asked for access" line of a reading page.
fn asked_line(page: &str) -> Vec<String> {
    let start = "<div class=\"asked\"><b>Asked for access</b><span>";
    let Some((_, rest)) = page.split_once(start) else {
        return Vec::new();
    };
    let names = rest.split_once("</span>").map_or("", |(names, _)| names);
    names.split(", ").map(str::to_owned).collect()
}

#[test]
fn past_a_thousand_requests_the_page_the_api_and_flare_requests_name_the_newest_hundred_from_the_requester_who_sorts_last()
 {
    use aws_sdk_dynamodb::types::{AttributeValue, PutRequest, WriteRequest};
    use std::collections::HashMap;
    const COUNT: u64 = 1_200;

    let rig = Rig::asking_owner();
    let _server = rig.serve();
    rig.login().assert_ok();
    let item = rig.home.keychain_item().expect("the login saved a token");
    let (_, token) = item.split_once(' ').unwrap();
    let file = rig.home.path().join("plan.md");
    write(&file, &format!("# {TITLE}\n\nMany people ask for this.\n"));
    let shared = rig
        .home
        .sharing(&["share", file.to_str().unwrap(), "--json"]);
    shared.assert_ok();
    let shared: Value = serde_json::from_str(shared.stdout.trim()).unwrap();
    let id = shared["data"]["id"].as_str().unwrap().to_owned();
    let path = format!("/s/{id}");
    let browser = Client::builder()
        .redirect(redirect::Policy::none())
        .build()
        .unwrap();

    rig.runtime.block_on(async {
        // One real request through the page gives the two request items
        // that the server writes, beside the requester's count of the day; 1,200 copies of them, each for another person and
        // each newer than the real one, are written beside them. p1199
        // sorts last by requester and asked last.
        let session = rig.sign_in(ASKER, &path).await;
        let asked = rig
            .post_form(&browser, &format!("{path}/access"), &session)
            .await
            .unwrap();
        assert_eq!(asked.status(), 303, "{}", told(&asked));
        let client = dynamodb_client();
        let scanned = client.scan().table_name(&rig.table).send().await.unwrap();
        let text = |item: &HashMap<String, AttributeValue>, name: &str| {
            item[name].as_s().unwrap().to_owned()
        };
        let real: Vec<HashMap<String, AttributeValue>> = scanned
            .items()
            .iter()
            .filter(|item| {
                let pk = text(item, "pk");
                pk.starts_with("ASK#") || pk.starts_with("ASKOF#")
            })
            .cloned()
            .collect();
        assert_eq!(real.len(), 2, "{}", kinds(scanned.items()));
        let created: u64 = real[0]["created"].as_n().unwrap().parse().unwrap();
        let mut puts = Vec::new();
        for number in 0..COUNT {
            let requester = format!("p{number:04}@example.com");
            let at = created + 1 + number;
            for template in &real {
                let mut copy = template.clone();
                let pk = text(template, "pk");
                let sk = if pk.starts_with("ASKOF#") {
                    format!("A#{:020}#{id}#{requester}", u64::MAX - at)
                } else {
                    format!("R#{requester}")
                };
                copy.insert("sk".to_owned(), AttributeValue::S(sk));
                copy.insert("principal".to_owned(), AttributeValue::S(requester.clone()));
                copy.insert("created".to_owned(), AttributeValue::N(at.to_string()));
                copy.insert(
                    "expires_at".to_owned(),
                    AttributeValue::N((at + 30 * 24 * 60 * 60).to_string()),
                );
                puts.push(
                    WriteRequest::builder()
                        .put_request(PutRequest::builder().set_item(Some(copy)).build().unwrap())
                        .build(),
                );
            }
        }
        for batch in puts.chunks(25) {
            let mut left = Some(HashMap::from([(rig.table.clone(), batch.to_vec())]));
            while let Some(requests) = left.filter(|requests| !requests.is_empty()) {
                let written = client
                    .batch_write_item()
                    .set_request_items(Some(requests))
                    .send()
                    .await
                    .unwrap();
                left = written.unprocessed_items;
            }
        }

        // GET /api/access-requests lists the 100 newest copies, p1199 to
        // p1100, and says more exist.
        let listed = rig
            .get(
                &browser,
                "/api/access-requests",
                Some(("authorization", &format!("Bearer {token}"))),
            )
            .await
            .unwrap();
        assert_eq!(listed.status(), 200, "{}", told(&listed));
        let listed: Value = serde_json::from_str(&listed.text().await.unwrap()).unwrap();
        let rows = listed["items"].as_array().unwrap();
        assert_eq!(rows.len(), 100, "{listed}");
        assert_eq!(rows[0]["requester"], "p1199@example.com");
        assert_eq!(rows[99]["requester"], "p1100@example.com");
        assert_eq!(listed["more"], true);

        // The owner's reading page names the same 100, newest first.
        let owner = rig.sign_in(EMAIL, &path).await;
        let read = rig
            .get(&browser, &path, Some((COOKIE.as_str(), &owner)))
            .await
            .unwrap();
        assert_eq!(read.status(), 200, "{}", told(&read));
        let names = asked_line(&read.text().await.unwrap());
        let wanted: Vec<String> = (1_100..1_200)
            .rev()
            .map(|n| format!("p{n:04}@example.com"))
            .collect();
        assert_eq!(names, wanted);
    });

    // flare requests prints the same 100 and says older ones are not shown.
    let requests = rig.home.sharing(&["requests", "--json"]);
    requests.assert_ok();
    let document: Value = serde_json::from_str(&requests.stdout).unwrap();
    let rows = document["data"].as_array().unwrap();
    assert_eq!(rows.len(), 100, "{document}");
    assert_eq!(rows[0]["requester"], "p1199@example.com");
    assert_eq!(rows[99]["requester"], "p1100@example.com");
    assert_eq!(document["summary"]["more"], true);
    let text = rig.home.sharing(&["requests"]);
    text.assert_ok();
    assert!(
        text.stdout.starts_with(
            "The 100 newest live requests on flares you own. Older ones are not shown.\n\n"
        ),
        "{}",
        text.all()
    );
}

#[test]
fn a_provider_address_with_a_comma_is_refused_at_sign_in_and_nothing_is_stored_for_it() {
    use reqwest::header::SET_COOKIE;
    const COMMA: &str = "everyone,a@corp.example";
    const PLAIN: &str = "carol@corp.example";
    let rig = Rig::admitting_anyone();
    let _server = rig.serve();
    rig.runtime.block_on(async {
        // The address names `everyone` once `flare grant --with` splits it,
        // so sign-in refuses it with the refusal page and sets no session.
        let refused = rig.sign_in_reply(COMMA, "/inbox").await;
        let said = told(&refused);
        assert_eq!(refused.status(), 403, "{said}");
        let set: Vec<String> = refused
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_owned())
            .collect();
        assert!(
            !set.iter()
                .any(|cookie| cookie.starts_with("__Host-flare_session=")),
            "{said} sets a session cookie"
        );
        // The reply's URL holds the provider's code and the sign-in state,
        // and reqwest puts the URL in a body error.
        let refusal = refused
            .text()
            .await
            .map_err(reqwest::Error::without_url)
            .unwrap();
        assert!(
            refusal.contains("The sign-in was refused"),
            "{said} does not say that the sign-in was refused"
        );

        // A plain address signs in, and its session names it in the table.
        let session = rig.sign_in(PLAIN, "/inbox").await;
        assert!(
            session.starts_with("__Host-flare_session="),
            "the sign-in set another cookie than the session"
        );
        let scanned = dynamodb_client()
            .scan()
            .table_name(&rig.table)
            .send()
            .await
            .unwrap();
        let texts: Vec<String> = scanned
            .items()
            .iter()
            .flat_map(|item| item.values())
            .filter_map(|value| value.as_s().ok().cloned())
            .collect();
        assert!(scanned.last_evaluated_key().is_none());
        assert!(
            texts.iter().any(|text| text.contains(PLAIN)),
            "no item names {PLAIN}: {}",
            kinds(scanned.items())
        );
        assert!(
            !texts.iter().any(|text| text.contains(COMMA)),
            "an item names {COMMA}: {}",
            kinds(scanned.items())
        );
    });
}
