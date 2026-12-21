//! Plan test 7 (threat 21): each limit answers its code, and the next
//! request is served.

use crate::api::Api;
use crate::fake_provider::TokenReply;
use crate::harness::{Call, Options, PAGE, Server, exchange, first_reply, limits, parse};
use crate::hosted::{Admits, Hosted};
use flare_server::Limits;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

async fn with_limits(edit: impl FnOnce(&mut Limits)) -> Server {
    Server::start_with(Options {
        limits: Some(limits(edit)),
        ..Options::default()
    })
    .await
}

async fn assert_next_request_served(server: &Server) {
    let reply = server.get("/up").send().await;
    assert_eq!(reply.status, 200, "the next request");
}

#[tokio::test]
async fn a_header_block_over_32_kib_answers_431_and_the_next_request_is_served() {
    let server = Server::start().await;
    let just_under = server
        .get("/up")
        .header("X-Filler", &"a".repeat(30 * 1024))
        .send()
        .await;
    assert_eq!(just_under.status, 200);
    let over = server
        .get("/up")
        .header("X-Filler", &"a".repeat(33 * 1024))
        .send()
        .await;
    assert_eq!(over.status, 431);
    assert_eq!(over.code().as_deref(), Some("request::headers_too_large"));
    assert_next_request_served(&server).await;
}

#[tokio::test]
async fn a_body_over_1_mib_answers_413_and_the_next_request_is_served() {
    let server = Server::start().await;
    server.seed_binding().await;
    let cookie = server.sign_in().await;
    let reply = server
        .request("POST", "/b/kitchen")
        .cookie(&cookie)
        .same_origin()
        .body(
            "application/x-www-form-urlencoded",
            vec![b'a'; 1024 * 1024 + 1],
        )
        .send()
        .await;
    assert_eq!(reply.status, 413);
    assert_eq!(reply.code().as_deref(), Some("request::body_too_large"));
    assert_next_request_served(&server).await;
}

#[tokio::test]
async fn a_body_that_arrives_too_slowly_answers_408_and_the_next_request_is_served() {
    let server = with_limits(|limits| limits.read_time = Duration::from_millis(300)).await;
    let cookie = server.sign_in().await;
    let call = server
        .request("POST", "/b/kitchen")
        .cookie(&cookie)
        .same_origin()
        .body("application/x-www-form-urlencoded", Vec::new());
    let mut head = String::from_utf8(call.bytes()).unwrap();
    head = head.replace("Content-Length: 0", "Content-Length: 100");
    let mut stream = TcpStream::connect(("127.0.0.1", server.port))
        .await
        .unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(b"token=abc").await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut raw))
        .await
        .unwrap()
        .unwrap();
    let reply = parse(&raw);
    assert_eq!(reply.status, 408);
    assert_eq!(reply.code().as_deref(), Some("request::slow"));
    assert_next_request_served(&server).await;
}

#[tokio::test]
async fn a_header_block_that_arrives_too_slowly_loses_its_connection_and_the_next_request_is_served()
 {
    let server = with_limits(|limits| limits.read_time = Duration::from_millis(300)).await;
    let mut stream = TcpStream::connect(("127.0.0.1", server.port))
        .await
        .unwrap();
    stream
        .write_all(b"GET /up HTTP/1.1\r\nHost: ")
        .await
        .unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut raw))
        .await
        .expect("the server closes the connection")
        .unwrap();
    assert_next_request_served(&server).await;
}

/// Departure 11: the connection past the limit waits in the accept queue,
/// and is served once the header timeout closes an idle connection.
#[tokio::test]
async fn a_connection_past_the_connections_limit_waits_until_an_idle_one_is_closed() {
    let server = with_limits(|limits| {
        limits.connections = 2;
        limits.read_time = Duration::from_millis(500);
    })
    .await;
    let mut idle = Vec::new();
    for _ in 0..2 {
        idle.push(
            TcpStream::connect(("127.0.0.1", server.port))
                .await
                .unwrap(),
        );
    }
    let started = std::time::Instant::now();
    let reply = tokio::time::timeout(Duration::from_secs(10), server.get("/up").send())
        .await
        .expect("the waiting connection is served");
    assert_eq!(reply.status, 200);
    assert!(
        started.elapsed() >= Duration::from_millis(400),
        "the third connection was served before an idle one closed, after {:?}",
        started.elapsed()
    );
    for mut stream in idle {
        let mut raw = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut raw))
            .await
            .expect("the server closes an idle connection")
            .unwrap();
        assert!(raw.is_empty(), "an idle connection gets no reply");
    }
}

#[tokio::test]
async fn a_request_past_the_in_work_limit_answers_503_and_the_next_request_is_served() {
    let server = with_limits(|limits| limits.in_work = 1).await;
    server.seed_page().await;
    let cookie = server.sign_in().await;
    let gate = Arc::new(Semaphore::new(0));
    *server.switches.hold.lock().unwrap() = Some(Arc::clone(&gate));
    let held = server
        .get(&format!("/pages/{PAGE}"))
        .cookie(&cookie)
        .bytes();
    let port = server.port;
    #[expect(
        clippy::disallowed_methods,
        reason = "the test awaits the request's task"
    )]
    let first = tokio::spawn(async move { exchange(port, &held).await });
    server.switches.held.notified().await;
    let busy = server.get("/up").send().await;
    assert_eq!(busy.status, 503);
    assert_eq!(busy.code().as_deref(), Some("server::busy"));
    gate.add_permits(1);
    assert_eq!(first.await.unwrap().status, 200);
    assert_next_request_served(&server).await;
}

#[tokio::test]
async fn a_request_past_its_deadline_answers_503_and_the_next_request_is_served() {
    let server = with_limits(|limits| limits.request_time = Duration::from_millis(300)).await;
    server.seed_page().await;
    let cookie = server.sign_in().await;
    let gate = Arc::new(Semaphore::new(0));
    *server.switches.hold.lock().unwrap() = Some(Arc::clone(&gate));
    let reply = server
        .get(&format!("/pages/{PAGE}"))
        .cookie(&cookie)
        .send()
        .await;
    assert_eq!(reply.status, 503);
    assert_eq!(reply.code().as_deref(), Some("server::deadline"));
    *server.switches.hold.lock().unwrap() = None;
    assert_next_request_served(&server).await;
    let page = server
        .get(&format!("/pages/{PAGE}"))
        .cookie(&cookie)
        .send()
        .await;
    assert_eq!(page.status, 200);
}

/// Opens a `POST` of `path` on `hosted` whose `content_type` body
/// promises 100 bytes and sends 7, and returns its connection.
async fn open_slow_body(hosted: &Hosted, path: &str, content_type: &str) -> TcpStream {
    let call = hosted
        .request("POST", path)
        .header("Origin", &hosted.origin)
        .header("Sec-Fetch-Site", "same-origin")
        .body(content_type, Vec::new());
    open_slow_call(hosted, call).await
}

/// Sends `call`, whose body is empty, as a request whose body promises
/// 100 bytes and sends 7, and returns its connection.
async fn open_slow_call(hosted: &Hosted, call: Call) -> TcpStream {
    let head = String::from_utf8(call.bytes())
        .unwrap()
        .replace("Content-Length: 0", "Content-Length: 100");
    let mut slow = TcpStream::connect(("127.0.0.1", hosted.port))
        .await
        .unwrap();
    slow.write_all(head.as_bytes()).await.unwrap();
    slow.write_all(b"choice=").await.unwrap();
    slow
}

/// The status of the reply that the server writes on `slow` once it has
/// closed the connection.
async fn answer_of(mut slow: TcpStream) -> u16 {
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), slow.read_to_end(&mut raw))
        .await
        .unwrap()
        .unwrap();
    parse(&raw).status
}

/// With one place to read a body of a route that needs no sign-in, a
/// request whose body is still arriving holds it. The next request with a
/// body to such a route answers 503 `server::busy` before its body is
/// read and sets no cookie, and a request with no body is served.
#[tokio::test]
async fn a_request_with_a_body_answers_503_while_every_body_read_place_is_taken() {
    let api = Api::start_with_limits(limits(|limits| {
        limits.open_body_reads = 1;
        limits.read_time = Duration::from_secs(2);
    }))
    .await;
    let hosted = &api.hosted;
    let form = "application/x-www-form-urlencoded";
    let slow = open_slow_body(hosted, "/flare/appearance", form).await;
    let next = first_reply(
        Duration::from_secs(1),
        |reply| reply.status == 503,
        || {
            hosted
                .request("POST", "/flare/appearance")
                .same_origin()
                .body(form, b"appearance=dark".to_vec())
                .send()
        },
    )
    .await;
    assert_eq!(
        (next.status, next.code().as_deref()),
        (503, Some("server::busy"))
    );
    assert_eq!(next.header("set-cookie"), None, "nothing was written");
    assert_eq!(hosted.get("/up").send().await.status, 200);
    assert_eq!(answer_of(slow).await, 408);
}

/// With the default limits, eight slow bodies go to each route that needs
/// no sign-in. Eight is the size of the signed-in group, so if these routes
/// read in that group they would take all of its places. The next post to
/// the route answers 503 `server::busy`, `flare::server::busy` under
/// `/api/`, and a signed-in share is still created, because the routes
/// that need a sign-in read bodies in places of their own.
#[tokio::test]
async fn slow_bodies_on_routes_that_need_no_sign_in_leave_the_signed_in_places_free() {
    for (path, content_type, whole, busy) in [
        (
            "/flare/appearance",
            "application/x-www-form-urlencoded",
            &b"appearance=dark"[..],
            "server::busy",
        ),
        (
            "/api/tokens/exchange",
            "application/json",
            &br#"{"code":"none","label":"test"}"#[..],
            "flare::server::busy",
        ),
    ] {
        let api = Api::start_with_limits(limits(|limits| {
            limits.read_time = Duration::from_secs(3);
        }))
        .await;
        let token = api.token_for("alice").await;
        let hosted = &api.hosted;
        let mut slow = Vec::new();
        for _ in 0..8 {
            slow.push(open_slow_body(hosted, path, content_type).await);
        }
        let next = first_reply(
            Duration::from_secs(1),
            |reply| reply.status == 503,
            || {
                hosted
                    .request("POST", path)
                    .same_origin()
                    .body(content_type, whole.to_vec())
                    .send()
            },
        )
        .await;
        assert_eq!(
            (next.status, next.code().as_deref()),
            (503, Some(busy)),
            "{path}"
        );
        api.share_markdown(&token, "Notes", "Text.\n", &["bob@example.com"])
            .await;
        drop(slow);
    }
}

/// With one place to read a body of a route that needs a sign-in, a share
/// creation whose body is still arriving holds it. The next share creation
/// answers 503 `flare::server::busy` before its body is read, and the slow
/// one answers 408 when the read time passes.
#[tokio::test]
async fn a_signed_in_body_answers_503_while_every_signed_in_body_read_place_is_taken() {
    let api = Api::start_with_limits(limits(|limits| {
        limits.body_reads = 1;
        limits.read_time = Duration::from_secs(2);
    }))
    .await;
    let token = api.token_for("alice").await;
    let json = "application/json";
    let slow = open_slow_call(
        &api.hosted,
        api.call("POST", "/api/shares", Some(&token))
            .body(json, Vec::new()),
    )
    .await;
    let share = serde_json::json!({
        "title": "Notes",
        "format": "markdown",
        "content": "Text.\n",
        "with": ["bob@example.com"],
        "re": [],
    })
    .to_string();
    let next = first_reply(
        Duration::from_secs(1),
        |reply| reply.status == 503,
        || {
            api.call("POST", "/api/shares", Some(&token))
                .body(json, share.clone().into_bytes())
                .send()
        },
    )
    .await;
    assert_eq!(
        (next.status, next.code().as_deref()),
        (503, Some("flare::server::busy"))
    );
    assert_eq!(answer_of(slow).await, 408);
}

/// Opens a `POST` of `path` on `hosted` whose `content_type` body promises
/// 100 bytes and sends 7, then asks `/up` until it is served, for at most
/// one second, while the body is still arriving. Returns the status and
/// code of the last `/up` and the status of the unfinished request's own
/// answer.
async fn up_while_a_body_arrives(
    hosted: &Hosted,
    path: &str,
    content_type: &str,
) -> ((u16, Option<String>), u16) {
    let slow = open_slow_body(hosted, path, content_type).await;
    let next = first_reply(
        Duration::from_secs(1),
        |reply| reply.status == 200,
        || hosted.get("/up").send(),
    )
    .await;
    ((next.status, next.code()), answer_of(slow).await)
}

/// With one in-work slot, a request to a route that needs no sign-in whose
/// body is still arriving lets the slot go, so the next request is served,
/// and the unfinished request answers 408 when the read time passes.
#[tokio::test]
async fn a_body_still_arriving_holds_no_in_work_slot_so_the_next_request_is_served() {
    let api = Api::start_with_limits(limits(|limits| {
        limits.in_work = 1;
        limits.read_time = Duration::from_secs(2);
    }))
    .await;
    for (path, content_type) in [
        ("/flare/appearance", "application/x-www-form-urlencoded"),
        ("/api/tokens/exchange", "application/json"),
    ] {
        let (next, slow) = up_while_a_body_arrives(&api.hosted, path, content_type).await;
        assert_eq!(
            next,
            (200, None),
            "the request that came while {path}'s body arrived"
        );
        assert_eq!(slow, 408, "{path}'s own answer");
    }
}

/// A client that reads none of a reply loses its connection once the
/// write time passes, and the rest of the reply is never sent. The page's
/// frame writes each quote of its template as six bytes, so its reply of
/// about 6 MiB is more than both sockets' buffers hold.
#[tokio::test]
async fn a_client_that_reads_none_of_a_reply_loses_its_connection_after_the_write_time() {
    let server = with_limits(|limits| limits.write_time = Duration::from_millis(300)).await;
    server
        .seed_page_with("quotes", &"\"".repeat(1_000_000), &["title"])
        .await;
    let cookie = server.sign_in().await;
    let call = server.get("/pages/quotes").cookie(&cookie);
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    let mut stream = socket
        .connect((std::net::Ipv4Addr::LOCALHOST, server.port).into())
        .await
        .unwrap();
    stream.write_all(&call.bytes()).await.unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "the client reads nothing on purpose for longer than the write time"
    )]
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut raw = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(30), stream.read_to_end(&mut raw))
        .await
        .expect("the connection ends");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("the reply's header block arrived");
    let reply = parse(&raw[..split + 4]);
    assert_eq!(reply.status, 200);
    let length: usize = reply.header("content-length").unwrap().parse().unwrap();
    assert!(length > 5 * 1024 * 1024, "the reply is {length} bytes");
    let sent = raw.len() - split - 4;
    assert!(sent < length, "the whole reply of {length} bytes was sent");
    assert_next_request_served(&server).await;
}

/// A hosted server that admits the allow-list, keeping to the limits that
/// `edit` sets.
async fn hosted_with(edit: impl FnOnce(&mut Limits)) -> Hosted {
    Hosted::start_with(Admits::AllowList, Some(limits(edit))).await
}

async fn assert_next_hosted_request_served(hosted: &Hosted) {
    let reply = hosted.get("/up").send().await;
    assert_eq!(reply.status, 200, "the next request");
}

#[tokio::test]
async fn a_hosted_header_block_over_32_kib_answers_431_and_the_next_request_is_served() {
    let hosted = Hosted::start().await;
    let just_under = hosted
        .get("/up")
        .header("X-Filler", &"a".repeat(30 * 1024))
        .send()
        .await;
    assert_eq!(just_under.status, 200);
    let over = hosted
        .get("/up")
        .header("X-Filler", &"a".repeat(33 * 1024))
        .send()
        .await;
    assert_eq!(over.status, 431);
    assert_eq!(over.code().as_deref(), Some("request::headers_too_large"));
    assert_next_hosted_request_served(&hosted).await;
}

#[tokio::test]
async fn a_form_body_over_its_limit_answers_413_and_the_next_request_is_served() {
    let hosted = Hosted::start().await;
    let form = "application/x-www-form-urlencoded";
    let whole = hosted
        .request("POST", "/flare/appearance")
        .same_origin()
        .body(form, b"appearance=dark".to_vec())
        .send()
        .await;
    assert_eq!(whole.status, 303, "{}", whole.body);
    let reply = hosted
        .request("POST", "/flare/appearance")
        .same_origin()
        // The form's limit is 6,208 bytes: three return paths of 2,048
        // bytes and 64 bytes for the rest.
        .body(form, vec![b'a'; 6209])
        .send()
        .await;
    assert_eq!(reply.status, 413);
    assert_eq!(reply.code().as_deref(), Some("request::body_too_large"));
    assert_next_hosted_request_served(&hosted).await;
}

#[tokio::test]
async fn a_hosted_form_body_that_arrives_too_slowly_answers_408_and_the_next_request_is_served() {
    let hosted = hosted_with(|limits| limits.read_time = Duration::from_millis(300)).await;
    let slow = open_slow_body(
        &hosted,
        "/flare/appearance",
        "application/x-www-form-urlencoded",
    )
    .await;
    assert_eq!(answer_of(slow).await, 408);
    assert_next_hosted_request_served(&hosted).await;
}

#[tokio::test]
async fn a_hosted_header_block_that_arrives_too_slowly_loses_its_connection_and_the_next_request_is_served()
 {
    let hosted = hosted_with(|limits| limits.read_time = Duration::from_millis(300)).await;
    let mut stream = TcpStream::connect(("127.0.0.1", hosted.port))
        .await
        .unwrap();
    stream
        .write_all(b"GET /up HTTP/1.1\r\nHost: ")
        .await
        .unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut raw))
        .await
        .expect("the server closes the connection")
        .unwrap();
    assert_next_hosted_request_served(&hosted).await;
}

/// The connection past the limit waits in the accept queue, and is served
/// once the header timeout closes an idle connection.
#[tokio::test]
async fn a_hosted_connection_past_the_connections_limit_waits_until_an_idle_one_is_closed() {
    let hosted = hosted_with(|limits| {
        limits.connections = 2;
        limits.read_time = Duration::from_millis(500);
    })
    .await;
    let mut idle = Vec::new();
    for _ in 0..2 {
        idle.push(
            TcpStream::connect(("127.0.0.1", hosted.port))
                .await
                .unwrap(),
        );
    }
    let started = std::time::Instant::now();
    let reply = tokio::time::timeout(Duration::from_secs(10), hosted.get("/up").send())
        .await
        .expect("the waiting connection is served");
    assert_eq!(reply.status, 200);
    assert!(
        started.elapsed() >= Duration::from_millis(400),
        "the third connection was served before an idle one closed, after {:?}",
        started.elapsed()
    );
    for mut stream in idle {
        let mut raw = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut raw))
            .await
            .expect("the server closes an idle connection")
            .unwrap();
        assert!(raw.is_empty(), "an idle connection gets no reply");
    }
}

/// A sign-in callback whose token request the fake provider holds keeps
/// its in-work slot until the provider answers.
#[tokio::test]
async fn a_hosted_request_past_the_in_work_limit_answers_503_and_the_next_request_is_served() {
    let hosted = hosted_with(|limits| limits.in_work = 1).await;
    let (_, location, kept) = hosted.start_sign_in().await;
    let query = hosted.fake.approve(&location);
    hosted.fake.token_reply(TokenReply::Hold);
    let held = hosted.callback(&query).cookie(&kept).bytes();
    let port = hosted.port;
    #[expect(
        clippy::disallowed_methods,
        reason = "the test awaits the request's task"
    )]
    let first = tokio::spawn(async move { exchange(port, &held).await });
    let busy = first_reply(
        Duration::from_secs(5),
        |reply| reply.status == 503,
        || hosted.get("/up").send(),
    )
    .await;
    assert_eq!(
        (busy.status, busy.code().as_deref()),
        (503, Some("server::busy"))
    );
    hosted.fake.token_reply(TokenReply::Normal);
    assert_eq!(first.await.unwrap().status, 303);
    assert_next_hosted_request_served(&hosted).await;
}

#[tokio::test]
async fn a_hosted_request_past_its_deadline_answers_503_and_the_next_request_is_served() {
    let hosted = hosted_with(|limits| limits.request_time = Duration::from_millis(300)).await;
    let (_, location, kept) = hosted.start_sign_in().await;
    let query = hosted.fake.approve(&location);
    hosted.fake.token_reply(TokenReply::Hold);
    let reply = hosted.callback(&query).cookie(&kept).send().await;
    assert_eq!(
        (reply.status, reply.code().as_deref()),
        (503, Some("server::deadline"))
    );
    hosted.fake.token_reply(TokenReply::Normal);
    assert_next_hosted_request_served(&hosted).await;
    let cookie = hosted.sign_in().await;
    assert_eq!(hosted.read_home(&cookie).await, 200);
}

/// A client that reads none of a reply loses its connection once the
/// write time passes, and the rest of the reply is never sent. The reading
/// page writes each quote of the share as six bytes, so its reply of more
/// than 1 MiB is more than both sockets' buffers hold.
#[tokio::test]
async fn a_hosted_client_that_reads_none_of_a_reply_loses_its_connection_after_the_write_time() {
    let api = Api::start_with_limits(limits(|limits| {
        limits.write_time = Duration::from_millis(300);
    }))
    .await;
    let token = api.token_for("alice").await;
    let id = api
        .share_markdown(&token, "Quotes", &"\"".repeat(250_000), &[])
        .await;
    let cookie = api.session("alice").await;
    let hosted = &api.hosted;
    let call = hosted.get(&format!("/s/{id}")).cookie(&cookie);
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    let mut stream = socket
        .connect((std::net::Ipv4Addr::LOCALHOST, hosted.port).into())
        .await
        .unwrap();
    stream.write_all(&call.bytes()).await.unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "the client reads nothing on purpose for longer than the write time"
    )]
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut raw = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(30), stream.read_to_end(&mut raw))
        .await
        .expect("the connection ends");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("the reply's header block arrived");
    let reply = parse(&raw[..split + 4]);
    assert_eq!(reply.status, 200);
    let length: usize = reply.header("content-length").unwrap().parse().unwrap();
    assert!(length > 1024 * 1024, "the reply is {length} bytes");
    let sent = raw.len() - split - 4;
    assert!(sent < length, "the whole reply of {length} bytes was sent");
    assert_next_hosted_request_served(hosted).await;
}
