//! Every refusal the server gives before, inside or around a route under
//! `/api/` is a problem document whose code the published schema lists.
//! Each test sends one refusal to each kind of route that can meet it.

use crate::faulty::{FaultyRecipients, FaultyShares, FaultyTokens, Stuck};
use crate::harness::{Call, Reply, Server, exchange, first_reply, limits, parse};
use crate::hosted::{Admits, Hosted, SESSION};
use aws_lc_rs::digest::{SHA256, digest};
use flare_auth_oidc::{Admit, Reach};
use flare_contract::{ApiCode, ProblemDocument};
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySealingKeys,
};
use flare_core::{
    CreatorList, Digest, Email, Flares, NewToken, Timestamp, TokenId, TokenLabel, TokenStore as _,
};
use flare_server::{Limits, Sharing};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const SCHEMA: &str = include_str!("../../../../schema/flare-api.schema.json");

/// The secret half of alice's token.
const SECRET: &str = "0123456789012345678901234567890123456789abc";

/// How a route takes its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Takes {
    Nothing,
    Json,
    Form,
}

/// One kind of route under `/api/`.
#[derive(Debug, Clone, Copy)]
struct Route {
    method: &'static str,
    path: &'static str,
    takes: Takes,
    /// Whether it reads the request's credential at all.
    credential: bool,
    /// Whether it takes the session cookie of one of the site's pages.
    cookie: bool,
}

const fn route(method: &'static str, path: &'static str, takes: Takes) -> Route {
    Route {
        method,
        path,
        takes,
        credential: true,
        cookie: false,
    }
}

/// One route of each kind: a read and a write with a token, an upload, the
/// file route, a read and a write that also take a cookie, and the code
/// exchange, which takes no credential.
const ROUTES: [Route; 7] = [
    route("GET", "/api/shares", Takes::Nothing),
    route("POST", "/api/shares", Takes::Json),
    route("POST", "/api/shares", Takes::Form),
    route(
        "GET",
        "/api/shares/00000000000000000000000000/versions/1/files/00000000000000000000000000000000",
        Takes::Nothing,
    ),
    Route {
        cookie: true,
        ..route("GET", "/api/activity", Takes::Nothing)
    },
    Route {
        cookie: true,
        ..route("POST", "/api/comments", Takes::Json)
    },
    Route {
        credential: false,
        ..route("POST", "/api/tokens/exchange", Takes::Json)
    },
];

/// The routes that read a body.
fn with_a_body() -> impl Iterator<Item = Route> {
    ROUTES
        .into_iter()
        .filter(|route| route.takes != Takes::Nothing)
}

impl Route {
    /// A request for the route with alice's token and an empty body.
    fn call(self, hosted: &Hosted) -> Call {
        let call = self.bare(hosted);
        if self.credential {
            call.bearer(&token())
        } else {
            call
        }
    }

    /// The same request with no credential.
    fn bare(self, hosted: &Hosted) -> Call {
        let call = hosted.request(self.method, self.path);
        match self.takes {
            Takes::Nothing => call,
            Takes::Json => call.body("application/json", Vec::new()),
            Takes::Form => call.body("multipart/form-data; boundary=edge", Vec::new()),
        }
    }

    /// The same request whose body starts after `head` replaces its
    /// `Content-Length` line, and goes on with `body`.
    fn raw(self, hosted: &Hosted, head: &str, body: &str) -> Vec<u8> {
        let text = String::from_utf8(self.call(hosted).bytes()).unwrap();
        assert!(text.contains("Content-Length: 0\r\n"), "{text}");
        format!("{}{body}", text.replace("Content-Length: 0", head)).into_bytes()
    }
}

fn token_id() -> TokenId {
    TokenId::from_random([7; 16])
}

/// The text of alice's token, which [`start`] keeps in the token store.
fn token() -> String {
    format!("flare_{}_{SECRET}", token_id().as_str())
}

/// The hosted site with `limits` and the share API, whose token store
/// holds alice's token and is `stuck`.
async fn start(limits: Limits, stuck: Stuck) -> Hosted {
    let alice = Email::try_from("alice@example.com").unwrap();
    let hash: [u8; 32] = digest(&SHA256, SECRET.as_bytes())
        .as_ref()
        .try_into()
        .unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let tokens = FaultyTokens {
        stuck,
        ..FaultyTokens::default()
    };
    let kept = NewToken::new(
        token_id(),
        Digest::from_bytes(hash),
        alice.clone().into(),
        TokenLabel::try_from("test").unwrap(),
        Timestamp::from_secs(now),
    )
    .with_email(Some(alice.clone()));
    tokens.inner.create(kept).await.unwrap();
    let flares = Flares::new(
        FaultyShares::default(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        CreatorList::only(vec![alice.into()]),
    );
    let sharing = Sharing::new(
        flares,
        tokens,
        FaultyRecipients::default(),
        Admit::Anyone(Reach::Everything),
    );
    Hosted::start_attached(Admits::AllowList, Some(limits), |app| {
        app.with_sharing(sharing)
            .with_sealing_keys(MemorySealingKeys::new())
    })
    .await
}

/// The hosted site with the default limits and a token store that answers.
async fn started() -> Hosted {
    start(Limits::default(), Stuck::No).await
}

/// Asserts that `reply` is the problem document of `code`, and that the
/// published schema lists the code.
fn assert_refused(reply: &Reply, code: ApiCode, what: &str) {
    assert_eq!(reply.status, code.status(), "{what}: {}", reply.body);
    assert_eq!(
        reply.header("content-type"),
        Some("application/problem+json"),
        "{what}"
    );
    let problem: ProblemDocument = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(problem.code, code.text(), "{what}");
    assert_eq!(problem.title, code.title(), "{what}");
    assert!(problem.recovery.is_some(), "{what}");
    let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
    let listed = schema["$defs"]["ApiCode"]["oneOf"].as_array().unwrap();
    assert!(
        listed.iter().any(|entry| entry["const"] == problem.code),
        "{what}: the schema does not list {}",
        problem.code
    );
}

#[tokio::test]
async fn an_unknown_api_path_and_a_method_that_no_route_takes_have_codes_of_the_schema() {
    let hosted = started().await;
    for path in ["/api/nothing", "/api/"] {
        let reply = hosted.get(path).send().await;
        assert_refused(&reply, ApiCode::NotFound, path);
    }
    for route in ROUTES {
        let reply = hosted.request("OPTIONS", route.path).send().await;
        assert_refused(&reply, ApiCode::MethodNotAllowed, route.path);
    }
}

#[tokio::test]
async fn each_api_route_of_a_site_without_the_share_api_answers_the_schemas_not_found() {
    let hosted = Hosted::start_without_share_api().await;
    for route in ROUTES {
        let reply = route.call(&hosted).send().await;
        assert_refused(&reply, ApiCode::NotFound, &format!("{route:?}"));
    }
    let local = Server::start().await;
    for route in ROUTES {
        let reply = local.get(route.path).send().await;
        assert_refused(&reply, ApiCode::NotFound, &format!("local {route:?}"));
    }
}

#[tokio::test]
async fn each_api_route_refuses_another_host_with_a_code_of_the_schema() {
    let hosted = started().await;
    for route in ROUTES {
        let reply = route
            .call(&hosted)
            .host("elsewhere.example.com")
            .send()
            .await;
        assert_refused(&reply, ApiCode::WrongHost, &format!("{route:?}"));
    }
    let local = Server::start().await;
    let reply = local.get("/api/shares").host("localhost").send().await;
    assert_refused(&reply, ApiCode::WrongHost, "the local site");
}

#[tokio::test]
async fn each_api_route_refuses_another_sites_request_with_a_code_of_the_schema() {
    let hosted = started().await;
    for route in ROUTES.into_iter().filter(|route| route.credential) {
        for (name, value) in [
            ("Sec-Fetch-Site", "cross-site"),
            ("Sec-Fetch-Dest", "iframe"),
        ] {
            let reply = route.call(&hosted).header(name, value).send().await;
            let what = format!("{route:?} with {name}: {value}");
            assert_refused(&reply, ApiCode::WrongOrigin, &what);
        }
    }
    for route in ROUTES.into_iter().filter(|route| route.cookie) {
        let cookie = format!("{SESSION}=abc");
        let reply = route.bare(&hosted).cookie(&cookie).send().await;
        assert_refused(
            &reply,
            ApiCode::WrongOrigin,
            &format!("{route:?} by cookie"),
        );
    }
}

#[tokio::test]
async fn each_api_route_refuses_a_malformed_or_repeated_credential_with_a_code_of_the_schema() {
    let hosted = started().await;
    for route in ROUTES {
        let basic = route.bare(&hosted).header("Authorization", "Basic YTpi");
        let twice = route.bare(&hosted).bearer("one").bearer("two");
        for (call, what) in [(basic, "not a bearer"), (twice, "two bearers")] {
            let reply = call.send().await;
            let what = format!("{route:?}: {what}");
            assert_refused(&reply, ApiCode::BadCredential, &what);
        }
    }
    for route in ROUTES.into_iter().filter(|route| route.cookie) {
        let cookies = format!("{SESSION}=one; {SESSION}=two");
        let reply = route
            .bare(&hosted)
            .cookie(&cookies)
            .same_origin()
            .send()
            .await;
        let what = format!("{route:?}: two cookies");
        assert_refused(&reply, ApiCode::BadCredential, &what);
    }
}

#[tokio::test]
async fn each_api_route_refuses_headers_over_32_kib_with_a_code_of_the_schema() {
    let hosted = started().await;
    for route in ROUTES {
        let reply = route
            .call(&hosted)
            .header("X-Filler", &"a".repeat(33 * 1024))
            .send()
            .await;
        assert_refused(&reply, ApiCode::HeadersTooLarge, &format!("{route:?}"));
    }
}

#[tokio::test]
async fn each_api_route_that_reads_a_body_refuses_a_larger_one_with_the_code_of_its_own_limit() {
    let hosted = started().await;
    for route in with_a_body() {
        let (bytes, code) = match route.takes {
            Takes::Form => (
                flare_core::MAX_UPLOAD_BYTES + 64 * 1024 + 1,
                ApiCode::UploadTooLarge,
            ),
            _ => (1024 * 1024 + 1, ApiCode::BodyTooLarge),
        };
        let mut raw = route.raw(&hosted, &format!("Content-Length: {bytes}"), "");
        raw.resize(raw.len() + bytes, b'a');
        let reply = exchange(hosted.port, &raw).await;
        assert_refused(&reply, code, &format!("{route:?}"));
    }
}

#[tokio::test]
async fn each_api_route_that_reads_a_body_refuses_a_slow_one_and_names_the_time_it_had() {
    let limits = limits(|limits| limits.read_time = Duration::from_millis(500));
    let hosted = start(limits, Stuck::No).await;
    for route in with_a_body() {
        let raw = route.raw(&hosted, "Content-Length: 100", "{");
        let reply = exchange(hosted.port, &raw).await;
        assert_refused(&reply, ApiCode::SlowBody, &format!("{route:?}"));
        assert!(
            reply.body.contains("longer than 10 seconds"),
            "{}",
            reply.body
        );
    }
}

#[tokio::test]
async fn each_api_route_that_reads_a_body_refuses_a_broken_one_with_a_code_of_the_schema() {
    let hosted = started().await;
    for route in with_a_body() {
        let raw = route.raw(&hosted, "Transfer-Encoding: chunked", "zz\r\n");
        let reply = exchange(hosted.port, &raw).await;
        assert_refused(&reply, ApiCode::UnreadableBody, &format!("{route:?}"));
    }
}

#[tokio::test]
async fn each_api_route_of_a_busy_server_answers_a_code_of_the_schema() {
    let hosted = start(limits(|limits| limits.in_work = 0), Stuck::No).await;
    for route in ROUTES {
        let reply = route.call(&hosted).send().await;
        assert_refused(&reply, ApiCode::ServerBusy, &format!("{route:?}"));
    }
}

#[tokio::test]
async fn each_api_route_past_its_deadline_or_whose_handler_panics_answers_a_code_of_the_schema() {
    let short = limits(|limits| limits.request_time = Duration::from_millis(300));
    let slow = start(short, Stuck::Waits).await;
    let broken = start(Limits::default(), Stuck::Panics).await;
    // The exchange reads its code from the store only for a code of the
    // right shape.
    let code = serde_json::json!({"code": SECRET, "label": "test"})
        .to_string()
        .into_bytes();
    for route in ROUTES {
        for (hosted, expected) in [
            (&slow, ApiCode::ServerDeadline),
            (&broken, ApiCode::ServerFault),
        ] {
            let call = if route.credential {
                route.call(hosted)
            } else {
                hosted
                    .request(route.method, route.path)
                    .body("application/json", code.clone())
            };
            let reply = call.send().await;
            assert_refused(&reply, expected, &format!("{route:?}"));
        }
    }
}

#[tokio::test]
async fn a_page_outside_the_api_keeps_its_own_codes() {
    let hosted = started().await;
    let reply = hosted
        .get("/nothing")
        .header("Accept", "application/json")
        .send()
        .await;
    assert_eq!(reply.status, 404);
    assert_eq!(reply.code().as_deref(), Some("request::not_found"));
    let reply = hosted.get("/inbox").bearer("one").send().await;
    assert_eq!(reply.status, 401);
    assert_eq!(reply.code().as_deref(), Some("auth::bad_credential"));
    let busy =
        Hosted::start_with(Admits::AllowList, Some(limits(|limits| limits.in_work = 0))).await;
    let reply = busy.get("/up").send().await;
    assert_eq!(reply.code().as_deref(), Some("server::busy"));
}

#[tokio::test]
async fn a_panicking_handler_answers_500_and_the_server_keeps_serving() {
    let hosted = start(Limits::default(), Stuck::Panics).await;
    let route = ROUTES[0];
    let reply = route.call(&hosted).send().await;
    assert_refused(&reply, ApiCode::ServerFault, &format!("{route:?}"));
    assert_eq!(hosted.get("/up").send().await.status, 200);
    let cookie = hosted.sign_in().await;
    assert_eq!(hosted.read_home(&cookie).await, 200);
}

/// How long a test asks again for an answer to change.
const TWO_SECONDS: Duration = Duration::from_secs(2);

/// With one in-work slot, a token exchange whose body is still arriving
/// lets the slot go, and a second exchange takes it and waits on the token
/// store. When the first body has arrived, no slot is free, so the first
/// exchange answers `flare::server::busy` at once, without reaching the
/// token store, which would have held it until its deadline.
#[tokio::test]
async fn a_body_that_arrives_while_every_slot_is_in_work_answers_busy_before_any_store_call() {
    let short = limits(|limits| {
        limits.in_work = 1;
        limits.request_time = Duration::from_secs(3);
    });
    let hosted = start(short, Stuck::Waits).await;
    let code = serde_json::json!({"code": SECRET, "label": "test"})
        .to_string()
        .into_bytes();
    let exchange_call = || {
        hosted
            .request("POST", "/api/tokens/exchange")
            .body("application/json", code.clone())
    };
    let whole = exchange_call().bytes();
    let (first, rest) = whole.split_at(whole.len() - 5);
    let mut slow = TcpStream::connect(("127.0.0.1", hosted.port))
        .await
        .unwrap();
    slow.write_all(first).await.unwrap();
    assert!(
        first_reply(
            TWO_SECONDS,
            |reply| reply.status == 200,
            || hosted.get("/up").send()
        )
        .await
        .status
            == 200,
        "the unfinished exchange lets its slot go"
    );
    let holder = async {
        let reply = exchange_call().send().await;
        (reply, Instant::now())
    };
    let finish = async {
        let held = first_reply(
            TWO_SECONDS,
            |reply| reply.status == 503,
            || hosted.get("/up").send(),
        )
        .await;
        assert_eq!(held.status, 503, "the second exchange holds the slot");
        slow.write_all(rest).await.unwrap();
        let mut raw = Vec::new();
        slow.read_to_end(&mut raw).await.unwrap();
        (parse(&raw), Instant::now())
    };
    let ((held, held_done), (answer, answered)) = tokio::join!(holder, finish);
    assert_refused(
        &answer,
        ApiCode::ServerBusy,
        "the exchange whose body arrived",
    );
    assert!(
        answered < held_done,
        "it answered before the holder's deadline"
    );
    assert_refused(
        &held,
        ApiCode::ServerDeadline,
        "the exchange that held the slot",
    );
}
