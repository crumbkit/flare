//! An uploaded HTML share: the multipart upload, the reading page that
//! frames it, and the content host that serves the file to the frame. Each
//! refusal also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use serde_json::{Value, json};
use std::time::Duration;

const BOUNDARY: &str = "flare-test-html";
const PAGE: &str = "<!doctype html><title>Plan</title><script>document.title = 'ran';</script>\n";

/// A form with an HTML share whose `html` part is `page`.
fn form(page: &[u8]) -> Vec<u8> {
    let share = json!({
        "title": "Plan",
        "format": "html",
        "content": "",
        "with": ["bob@example.com"],
        "re": [],
    });
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n{share}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(page);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn upload(api: &Api, token: &str, body: Vec<u8>) -> Reply {
    api.call("POST", "/api/shares", Some(token))
        .body(&format!("multipart/form-data; boundary={BOUNDARY}"), body)
        .send()
        .await
}

/// The path of the framed view in the reading page `body`.
fn frame_src(body: &str) -> String {
    let frame = body.find("<iframe").expect("the page frames the file");
    let start = frame
        + body[frame..]
            .find("src=\"")
            .expect("the frame has a source")
        + 5;
    let end = start + body[start..].find('"').unwrap();
    body[start..end].replace("&amp;", "&")
}

/// Alice's HTML share for bob: the share's id and the frame's address on
/// the content host.
async fn shared(api: &Api) -> (String, String) {
    let token = api.token_for("alice").await;
    let reply = upload(api, &token, form(PAGE.as_bytes())).await;
    assert_eq!(reply.status, 201, "{}", reply.body);
    let shared: Value = serde_json::from_str(&reply.body).unwrap();
    let id = shared["share"]["id"].as_str().unwrap().to_owned();
    let bob = api.session("bob").await;
    let page = api.browser("GET", &format!("/s/{id}"), &bob).send().await;
    assert_eq!(page.status, 200, "{}", page.body);
    (id, frame_src(&page.body))
}

fn content_path(src: &str) -> String {
    let at = src.find("/v/").expect("the frame names a view token");
    src[at..].to_owned()
}

fn content_host(api: &Api) -> String {
    format!("content.localhost:{}", api.hosted.port)
}

/// A request to the content host as a browser's frame makes it.
fn framed(api: &Api, path: &str) -> crate::harness::Call {
    api.hosted
        .request("GET", path)
        .host(&content_host(api))
        .header("Sec-Fetch-Dest", "iframe")
}

/// The features that the content host's `Permissions-Policy` denies to
/// the uploaded page and to any frame inside it.
const DENIED_FEATURES: [&str; 26] = [
    "accelerometer",
    "autoplay",
    "bluetooth",
    "camera",
    "clipboard-read",
    "clipboard-write",
    "display-capture",
    "encrypted-media",
    "fullscreen",
    "geolocation",
    "gyroscope",
    "hid",
    "local-fonts",
    "magnetometer",
    "microphone",
    "midi",
    "payment",
    "picture-in-picture",
    "publickey-credentials-get",
    "screen-wake-lock",
    "serial",
    "storage-access",
    "sync-xhr",
    "usb",
    "web-share",
    "window-management",
];

/// Checks the headers every content reply carries, whatever its status:
/// `content_type`, the policy that `csp_start` begins, no cache, no
/// referrer, no browser feature, no DNS prefetching, its own browsing
/// context group, no load by another origin, HSTS, and no frame refusal,
/// cookie or CORS header.
fn assert_content_headers(api: &Api, reply: &Reply, content_type: &str, csp_start: &str) {
    assert_eq!(reply.header("content-type"), Some(content_type));
    assert_eq!(reply.header("x-dns-prefetch-control"), Some("off"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    assert_eq!(reply.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(
        reply.header("cross-origin-opener-policy"),
        Some("same-origin")
    );
    assert_eq!(
        reply.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(
        reply.header("strict-transport-security"),
        Some("max-age=63072000")
    );
    let permissions = reply.header("permissions-policy").unwrap();
    let denied: Vec<String> = DENIED_FEATURES
        .iter()
        .map(|feature| format!("{feature}=()"))
        .collect();
    assert_eq!(permissions, denied.join(", "));
    assert_eq!(reply.header("x-frame-options"), None);
    assert_eq!(reply.header("set-cookie"), None);
    assert_eq!(reply.header("access-control-allow-origin"), None);
    let csp = reply.header("content-security-policy").unwrap();
    assert!(csp.starts_with(csp_start), "{csp}");
    assert!(
        csp.ends_with(&format!(
            "frame-ancestors http://localhost:{}",
            api.hosted.port
        )),
        "{csp}"
    );
}

/// The start of the policy of a refusal that the frame shows.
const REFUSAL_POLICY: &str = "default-src 'none'; sandbox;";

#[tokio::test]
async fn a_reader_sees_the_uploaded_page_in_a_sandboxed_frame_and_the_content_host_serves_it() {
    let api = Api::start_with_content_host().await;
    let (id, src) = shared(&api).await;
    let bob = api.session("bob").await;
    let page = api.browser("GET", &format!("/s/{id}"), &bob).send().await;
    assert!(
        page.body.contains("sandbox=\"allow-scripts\""),
        "{}",
        page.body
    );
    assert!(page.body.contains("referrerpolicy=\"no-referrer\""));
    let policy = page.header("content-security-policy").unwrap();
    assert!(
        policy.contains(&format!(
            "frame-src http://content.localhost:{}",
            api.hosted.port
        )),
        "{policy}"
    );
    let served = framed(&api, &content_path(&src)).send().await;
    assert_eq!(served.status, 200, "{}", served.body);
    assert_eq!(served.body, PAGE);
    assert_content_headers(
        &api,
        &served,
        "text/html; charset=utf-8",
        "sandbox allow-scripts; default-src 'none'",
    );
    let csp = served.header("content-security-policy").unwrap();
    assert!(csp.contains("connect-src 'none'"));
}

/// An uploaded page is served with DNS prefetching off, beside the sources
/// its policy and the frame's sandbox refuse. Its policy names no `webrtc`
/// directive, which no current browser knows.
#[tokio::test]
async fn an_uploaded_page_is_served_with_dns_prefetching_off() {
    let api = Api::start_with_content_host().await;
    let (_, src) = shared(&api).await;
    let served = framed(&api, &content_path(&src)).send().await;
    assert_eq!(served.status, 200, "{}", served.body);
    assert_eq!(served.header("x-dns-prefetch-control"), Some("off"));
    let csp = served.header("content-security-policy").unwrap();
    for directive in [
        "default-src 'none'",
        "connect-src 'none'",
        "frame-src 'none'",
        "worker-src 'none'",
    ] {
        assert!(csp.contains(directive), "{directive} in {csp}");
    }
    assert!(!csp.contains("webrtc"), "{csp}");
}

/// Another site cannot load a content address as an image, a script or a
/// fetch while its view token lives: every content reply, the page and each
/// refusal, says only its own origin may load it.
#[tokio::test]
async fn a_content_reply_carries_cross_origin_resource_policy_same_origin() {
    let api = Api::start_with_content_host().await;
    let (_, src) = shared(&api).await;
    let path = content_path(&src);
    let served = framed(&api, &path).send().await;
    assert_eq!(served.status, 200, "{}", served.body);
    let bare = api
        .hosted
        .request("GET", &path)
        .host(&content_host(&api))
        .send()
        .await;
    assert_eq!(bare.status, 403);
    let unknown = framed(&api, "/other").send().await;
    assert_eq!(unknown.status, 404);
    for reply in [&served, &bare, &unknown] {
        assert_eq!(
            reply.header("cross-origin-resource-policy"),
            Some("same-origin"),
            "{}",
            reply.status
        );
    }
}

/// The twin: the reading page that frames the file keeps flare's own
/// headers, so it still refuses to be framed, and it sends no
/// Cross-Origin-Embedder-Policy.
#[tokio::test]
async fn the_reading_page_of_an_html_share_keeps_its_own_headers() {
    let api = Api::start_with_content_host().await;
    let (id, _) = shared(&api).await;
    let bob = api.session("bob").await;
    let page = api.browser("GET", &format!("/s/{id}"), &bob).send().await;
    assert_eq!(page.status, 200, "{}", page.body);
    for (name, value) in [
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
        ("referrer-policy", "same-origin"),
        ("x-frame-options", "DENY"),
        ("x-content-type-options", "nosniff"),
    ] {
        assert_eq!(page.header(name), Some(value), "{name}");
    }
    assert_eq!(page.header("permissions-policy"), None);
    // Browsers would apply the content host's Cross-Origin-Resource-Policy
    // to the frame if the reading page sent an embedder policy.
    assert_eq!(page.header("cross-origin-embedder-policy"), None);
}

#[tokio::test]
async fn the_content_host_refuses_an_address_opened_outside_a_frame_with_not_framed() {
    let api = Api::start_with_content_host().await;
    let (_, src) = shared(&api).await;
    let path = content_path(&src);
    let bare = api
        .hosted
        .request("GET", &path)
        .host(&content_host(&api))
        .send()
        .await;
    assert_eq!(bare.status, 403);
    assert_eq!(bare.code().as_deref(), Some("content::not_framed"));
    assert_eq!(framed(&api, &path).send().await.status, 200);
}

#[tokio::test]
async fn a_view_token_expires_after_its_lifetime_with_a_410() {
    let api = Api::start_with_content_host().await;
    let (_, src) = shared(&api).await;
    let path = content_path(&src);
    api.hosted.time.advance(Duration::from_secs(300));
    assert_eq!(framed(&api, &path).send().await.status, 200);
    api.hosted.time.advance(Duration::from_secs(400));
    let gone = framed(&api, &path).send().await;
    assert_eq!(gone.status, 410);
    assert_content_headers(&api, &gone, "text/plain; charset=utf-8", REFUSAL_POLICY);
}

#[tokio::test]
async fn a_forged_token_and_an_unknown_path_get_a_plain_404() {
    let api = Api::start_with_content_host().await;
    let (_, src) = shared(&api).await;
    let path = content_path(&src);
    let forged = format!("{}x", path);
    for bad in [forged.as_str(), "/v/1.not-a-token", "/other", "/"] {
        let reply = framed(&api, bad).send().await;
        assert_eq!(reply.status, 404, "{bad}");
        assert_content_headers(&api, &reply, "text/plain; charset=utf-8", REFUSAL_POLICY);
    }
    assert_eq!(framed(&api, &path).send().await.status, 200);
}

#[tokio::test]
async fn the_content_host_serves_nothing_but_the_view_route_and_other_hosts_get_403() {
    let api = Api::start_with_content_host().await;
    let (id, _) = shared(&api).await;
    let own = api
        .hosted
        .request("GET", &format!("/s/{id}"))
        .host(&content_host(&api))
        .send()
        .await;
    assert_eq!(own.status, 404);
    let foreign = api
        .hosted
        .request("GET", "/v/x")
        .host("evil.localhost")
        .header("Sec-Fetch-Dest", "iframe")
        .send()
        .await;
    assert_eq!(foreign.status, 403);
    assert_eq!(foreign.code().as_deref(), Some("request::host"));
}

#[tokio::test]
async fn a_token_stops_opening_once_the_viewer_loses_the_share() {
    let api = Api::start_with_content_host().await;
    let (id, src) = shared(&api).await;
    let path = content_path(&src);
    assert_eq!(framed(&api, &path).send().await.status, 200);
    let alice = api.token_for("alice").await;
    let (status, revoked) = api
        .json(
            "DELETE",
            &format!("/api/grants/{id}"),
            Some(&alice),
            json!({"with": ["bob@example.com"]}),
        )
        .await;
    assert_eq!(status, 200, "{revoked}");
    assert_eq!(framed(&api, &path).send().await.status, 404);
}

#[tokio::test]
async fn an_html_upload_without_a_content_host_is_refused_and_stores_nothing() {
    let api = Api::start().await;
    let token = api.token_for("alice").await;
    let reply = upload(&api, &token, form(PAGE.as_bytes())).await;
    assert_eq!(reply.status, 422, "{}", reply.body);
    assert_eq!(
        reply.code().as_deref(),
        Some("flare::html::no_content_host")
    );
    let (_, listed) = api
        .read("GET", "/api/shares?scope=mine", Some(&token))
        .await;
    assert_eq!(listed["items"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn a_file_that_is_not_utf8_or_is_over_4_mib_is_refused_and_one_at_4_mib_is_stored() {
    let api = Api::start_with_content_host().await;
    let token = api.token_for("alice").await;
    let bad = upload(&api, &token, form(&[0xff, 0xfe, b'<'])).await;
    assert_eq!(bad.status, 422, "{}", bad.body);
    assert_eq!(bad.code().as_deref(), Some("flare::html::not_utf8"));
    let big = upload(&api, &token, form(&vec![b'a'; flare_core::MAX_HTML + 1])).await;
    assert_eq!(big.status, 413, "{}", big.body);
    assert_eq!(big.code().as_deref(), Some("flare::html::too_large"));
    let exact = upload(&api, &token, form(&vec![b'a'; flare_core::MAX_HTML])).await;
    assert_eq!(exact.status, 201, "{}", exact.body);
}

#[tokio::test]
async fn html_sent_as_json_is_refused_as_needing_a_form() {
    let api = Api::start_with_content_host().await;
    let token = api.token_for("alice").await;
    let (status, body) = api
        .json(
            "POST",
            "/api/shares",
            Some(&token),
            json!({"title": "Plan", "format": "html", "content": "<p>x</p>", "with": [], "re": []}),
        )
        .await;
    assert_eq!(status, 415, "{body}");
    assert_eq!(body["code"], "flare::html::needs_form");
}

#[tokio::test]
async fn a_new_version_of_an_html_share_replaces_the_file_and_a_markdown_version_is_refused() {
    let api = Api::start_with_content_host().await;
    let (id, _) = shared(&api).await;
    let alice = api.token_for("alice").await;
    let share = json!({"format": "html", "content": ""});
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n{share}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(b"<p>second</p>");
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let second = api
        .call("POST", &format!("/api/shares/{id}/versions"), Some(&alice))
        .body(&format!("multipart/form-data; boundary={BOUNDARY}"), body)
        .send()
        .await;
    assert_eq!(second.status, 201, "{}", second.body);
    let bob = api.session("bob").await;
    let page = api.browser("GET", &format!("/s/{id}"), &bob).send().await;
    let served = framed(&api, &content_path(&frame_src(&page.body)))
        .send()
        .await;
    assert_eq!(served.body, "<p>second</p>");
    let (status, refused) = api
        .json(
            "POST",
            &format!("/api/shares/{id}/versions"),
            Some(&alice),
            json!({"format": "markdown", "content": "# Not html"}),
        )
        .await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(refused["code"], "flare::versions::kind_changed");
}

/// The uploaded page of the journey that holds a plain link, a link with
/// `target="_blank"` and a `download` link, each to `outside`, and a
/// `download` link to a `data:` address. A browser ignores `download` on a
/// link to another origin and follows it as a navigation, so only the
/// `data:` link asks for a download that the sandbox alone refuses.
fn links_page(outside: &str) -> String {
    format!(
        "<!doctype html><title>Links</title><p>The links page draws its own text.</p>\n<p><a id=\"plain\" href=\"{outside}/?data=link\">A plain link</a></p>\n<p><a id=\"blank\" href=\"{outside}/?data=blank\" target=\"_blank\">A new window</a></p>\n<p><a id=\"download\" href=\"data:text/plain,probe\" download=\"probe.txt\">A download</a></p>\n<p><a id=\"download-outside\" href=\"{outside}/?data=download\" download=\"probe.txt\">A download from elsewhere</a></p>\n"
    )
}

/// The uploaded page of the journey whose `<meta http-equiv="refresh">`
/// asks the browser to load `outside` at once.
fn refresh_page(outside: &str) -> String {
    format!(
        "<!doctype html><title>Refresh</title><meta http-equiv=\"refresh\" content=\"0; url={outside}/?data=refresh\"><p>The refresh page draws its own text.</p>\n"
    )
}

/// The id of the HTML share that alice uploads with `page` for bob.
async fn uploaded(api: &Api, token: &str, page: &[u8]) -> String {
    let reply = upload(api, token, form(page)).await;
    assert_eq!(reply.status, 201, "{}", reply.body);
    let shared: Value = serde_json::from_str(&reply.body).unwrap();
    shared["share"]["id"].as_str().unwrap().to_owned()
}

/// The journey of `ui/flare/tests/acceptance/html.spec.ts`: alice uploads the
/// Compliance page that `flightdeck compliance build` wrote and the two
/// pages that try to leave the frame without a script, bob's session
/// stands for his sign-in in the browser, and Chromium and WebKit draw the
/// pages in the frame with no policy violation. `FLARE_HTML_JOURNEY` names
/// the `ui/flare` directory; with it unset the test only checks that the
/// reading page frames the uploaded file.
#[tokio::test(flavor = "multi_thread")]
async fn a_flightdeck_compliance_file_draws_in_the_frame_in_a_browser() {
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let ui = std::env::var_os("FLARE_HTML_JOURNEY");
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ui/flare/tests/fixtures/compliance/compliance.html");
    let file = std::fs::read(&fixture).unwrap();
    let api = Api::start_with_content_host().await;
    let token = api.token_for("alice").await;
    let id = uploaded(&api, &token, &file).await;
    // An origin that is neither the site nor the content host. The server
    // listens on its port, so a request that reached it would show.
    let outside = format!("http://elsewhere.localhost:{}", api.hosted.port);
    let links = uploaded(&api, &token, links_page(&outside).as_bytes()).await;
    let refresh = uploaded(&api, &token, refresh_page(&outside).as_bytes()).await;
    let bob = api.session("bob").await;
    let page = api.browser("GET", &format!("/s/{id}"), &bob).send().await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("<iframe"), "{}", page.body);
    let Some(ui) = ui else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/html.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &bob)
            .env("FLARE_JOURNEY_SHARE", &id)
            .env("FLARE_JOURNEY_LINKS", &links)
            .env("FLARE_JOURNEY_REFRESH", &refresh)
            .env("FLARE_JOURNEY_OUTSIDE", &outside)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the HTML journey failed: {status}");
}
