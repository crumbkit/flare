use super::{Found, Handler, Need, ROUTES, find};
use crate::handlers::ApiRoute;
use http::Method;

#[test]
fn every_route_with_another_method_than_get_is_an_api_route_that_reads_no_cookie_or_a_named_form() {
    for route in &ROUTES {
        // The appearance form writes only a cookie in the reader's browser.
        let appearance = route.pattern == "/flare/appearance" && route.credential == Need::Nothing;
        // The no-access page's button posts a plain form to
        // `/s/<name>/access` with the session cookie. It writes an access
        // request, and `hosted::check` admits it only from the site's own
        // origin.
        let ask = route.method == Method::POST
            && route.pattern == "/s/<name>/access"
            && route.handler == Handler::Ask
            && route.credential == Need::Credential;
        // The `/cli/login` confirmation page's form posts with the session
        // cookie. It writes a login code, and `hosted::check` admits it
        // only from the site's own origin.
        let cli = route.method == Method::POST
            && route.pattern == "/cli/login"
            && route.handler == Handler::Api(ApiRoute::CliAnswer)
            && route.credential == Need::Nothing;
        if route.method != Method::GET && !appearance && !ask && !cli {
            assert!(
                route.pattern.starts_with("/api/"),
                "{} {}",
                route.method,
                route.pattern
            );
            let exchange = route.pattern == "/api/tokens/exchange";
            // The sharing dialog writes grants and forgets past recipients
            // from the reading page.
            let page = route.pattern.starts_with("/api/comments")
                || route.pattern.starts_with("/api/seen/")
                || route.pattern.starts_with("/api/grants/")
                || route.pattern.starts_with("/api/recipients/");
            assert!(
                route.credential == Need::Token
                    || (exchange && route.credential == Need::Nothing)
                    || (page && route.credential == Need::TokenOrCookie),
                "{} {}",
                route.method,
                route.pattern
            );
        }
    }
}

#[test]
fn the_site_serves_its_open_routes_its_pages_and_the_share_api_and_no_page_route() {
    for (method, path) in [
        (Method::GET, "/up"),
        (Method::GET, "/ready"),
        (Method::GET, "/flare/style.css"),
        (Method::GET, "/"),
        (Method::GET, "/inbox"),
        (Method::GET, "/auth/oidc/start"),
        (Method::GET, "/auth/oidc/callback"),
        (Method::POST, "/api/shares"),
        (Method::GET, "/api/shares"),
        (Method::GET, "/api/activity"),
        (Method::GET, "/api/search"),
        (Method::GET, "/api/search/fields"),
        (Method::POST, "/api/tokens/exchange"),
        (Method::GET, "/cli/login"),
    ] {
        assert!(
            matches!(find(&method, path), Found::Route(..)),
            "{method} {path}"
        );
    }
    for (method, path) in [
        (Method::GET, "/flare/"),
        (Method::GET, "/pages/home"),
        (Method::GET, "/b/kitchen"),
        (Method::POST, "/b/kitchen"),
        (Method::GET, "/launch"),
        (Method::GET, "/launch/probe"),
        (Method::POST, "/launch/codes"),
        (Method::GET, "/auth/oidc/finish"),
    ] {
        assert!(
            matches!(find(&method, path), Found::Nothing),
            "{method} {path}"
        );
    }
}

#[test]
fn a_share_id_followed_by_versions_finds_the_publish_route_and_names_the_id() {
    let found = find(&Method::POST, "/api/shares/abc123/versions");
    let Found::Route(route, name) = found else {
        panic!("no route: {found:?}");
    };
    assert_eq!(route.pattern, "/api/shares/<name>/versions");
    assert_eq!(name, "abc123");
}

#[test]
fn the_publish_route_takes_one_segment_for_the_id_and_only_post() {
    for path in ["/api/shares//versions", "/api/shares/a/b/versions"] {
        assert!(
            !matches!(
                find(&Method::POST, path),
                Found::Route(route, _) if route.pattern.ends_with("/versions")
            ),
            "{path}"
        );
    }
    assert!(matches!(
        find(&Method::PUT, "/api/shares/abc123/versions"),
        Found::MethodNotAllowed
    ));
}

#[test]
fn only_the_comment_routes_activity_responses_the_inbox_seen_the_document_and_file_routes_and_the_sharing_dialogs_routes_take_the_session_cookie()
 {
    let mut taking: Vec<(String, &str)> = ROUTES
        .iter()
        .filter(|route| route.credential == Need::TokenOrCookie)
        .map(|route| (route.method.to_string(), route.pattern))
        .collect();
    taking.sort();
    assert_eq!(
        taking,
        [
            ("DELETE".to_owned(), "/api/comments/<name>"),
            ("DELETE".to_owned(), "/api/grants/<name>"),
            ("DELETE".to_owned(), "/api/recipients/<name>"),
            ("GET".to_owned(), "/api/activity"),
            ("GET".to_owned(), "/api/comments"),
            ("GET".to_owned(), "/api/grants/<name>"),
            ("GET".to_owned(), "/api/inbox"),
            ("GET".to_owned(), "/api/recipients"),
            ("GET".to_owned(), "/api/shares/<name>/document"),
            ("GET".to_owned(), "/api/shares/<name>/responses"),
            (
                "GET".to_owned(),
                "/api/shares/<name>/versions/<n>/files/<file>"
            ),
            ("GET".to_owned(), "/api/teams"),
            ("PATCH".to_owned(), "/api/comments/<name>"),
            ("POST".to_owned(), "/api/comments"),
            ("POST".to_owned(), "/api/grants/<name>"),
            ("PUT".to_owned(), "/api/seen/<name>"),
        ]
    );
}

#[test]
fn a_file_path_finds_the_file_route_and_names_the_rest_of_the_path_and_a_share_path_still_finds_the_share()
 {
    let file = "/api/shares/abc/versions/2/files/def";
    let found = find(&Method::GET, file);
    assert!(
        matches!(found, Found::Route(route, "abc/versions/2/files/def") if route.handler == Handler::Api(ApiRoute::ShareFile) && route.credential == Need::TokenOrCookie),
        "{found:?}"
    );
    assert!(matches!(
        find(&Method::GET, "/api/shares/abc"),
        Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::OpenShare)
    ));
    for other in [
        "/api/shares/abc/versions/2/files",
        "/api/shares/abc/versions/2/files/def/more",
        "/api/shares/abc/versions//files/def",
        "/api/shares/abc/version/2/files/def",
    ] {
        assert!(
            !matches!(find(&Method::GET, other), Found::Route(route, _) if route.handler == Handler::Api(ApiRoute::ShareFile)),
            "{other}"
        );
    }
    assert!(matches!(find(&Method::POST, file), Found::MethodNotAllowed));
}

#[test]
fn a_share_id_followed_by_responses_finds_the_responses_route_and_a_share_id_alone_finds_the_share()
{
    let found = find(&Method::GET, "/api/shares/abc/responses");
    assert!(
        matches!(found, Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::Responses)),
        "{found:?}"
    );
    for other in ["/api/shares//responses", "/api/shares/a/b/responses"] {
        assert!(
            !matches!(find(&Method::GET, other), Found::Route(route, _) if route.handler == Handler::Api(ApiRoute::Responses)),
            "{other}"
        );
    }
    assert!(matches!(
        find(&Method::GET, "/api/shares/abc"),
        Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::OpenShare)
    ));
}

#[test]
fn the_shared_by_me_page_is_a_get_that_needs_a_credential() {
    let Found::Route(route, _) = find(&Method::GET, "/mine") else {
        panic!("the hosted site has no /mine route");
    };
    assert_eq!(route.handler, Handler::Mine);
    assert_eq!(route.credential, Need::Credential);
    assert!(matches!(
        find(&Method::POST, "/mine"),
        Found::MethodNotAllowed
    ));
}

#[test]
fn the_usage_page_is_a_get_that_takes_a_session_or_a_json_token() {
    let Found::Route(route, _) = find(&Method::GET, "/flare/usage") else {
        panic!("the hosted site has no /flare/usage route");
    };
    assert_eq!(route.handler, Handler::Usage);
    assert_eq!(route.credential, Need::CookieOrJsonToken);
    assert!(matches!(
        find(&Method::POST, "/flare/usage"),
        Found::MethodNotAllowed
    ));
}

#[test]
fn the_appearance_form_posts_to_an_open_route() {
    let Found::Route(route, _) = find(&Method::POST, "/flare/appearance") else {
        panic!("the hosted site has no appearance route");
    };
    assert_eq!(route.handler, Handler::Appearance);
    assert_eq!(route.credential, Need::Nothing);
    assert!(matches!(
        find(&Method::GET, "/flare/appearance"),
        Found::MethodNotAllowed
    ));
}

#[test]
fn the_compare_page_is_a_get_below_a_share_and_the_reading_page_keeps_its_own_path() {
    let id = "0123456789abcdef0123456789abcdef";
    let (compare, read) = (format!("/s/{id}/compare"), format!("/s/{id}"));
    let Found::Route(route, name) = find(&Method::GET, &compare) else {
        panic!("the hosted site has no compare route");
    };
    assert_eq!((route.handler, name), (Handler::Compare, id));
    assert_eq!(route.credential, Need::Credential);
    let Found::Route(read, name) = find(&Method::GET, &read) else {
        panic!("the hosted site has no reading route");
    };
    assert_eq!((read.handler, name), (Handler::Read, id));
    assert!(matches!(
        find(&Method::POST, &format!("/s/{id}/compare")),
        Found::MethodNotAllowed
    ));
}

/// `tests/server/admit.rs` sends a request to each route that
/// `hosted_routes.txt` lists, as a person the admit rule does not name. A
/// new route fails this test until the file lists it.
#[test]
fn the_routes_that_the_admit_rule_is_tested_on_are_every_route_of_the_site() {
    let listed = include_str!("../../tests/support/hosted_routes.txt");
    let served: Vec<String> = ROUTES
        .iter()
        .map(|route| {
            let need = match route.credential {
                Need::Nothing => "open",
                Need::Credential => "session",
                Need::Token => "token",
                Need::TokenOrCookie => "token-or-cookie",
                Need::CookieOrJsonToken => "session-or-json-token",
            };
            format!("{} {} {need}", route.method, route.pattern)
        })
        .collect();
    assert_eq!(served, listed.lines().collect::<Vec<_>>());
}

#[test]
fn a_share_id_followed_by_document_finds_the_document_route_and_takes_one_segment_for_the_id() {
    let found = find(&Method::GET, "/api/shares/abc/document");
    assert!(
        matches!(found, Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::Document) && route.credential == Need::TokenOrCookie),
        "{found:?}"
    );
    for other in ["/api/shares//document", "/api/shares/a/b/document"] {
        assert!(
            !matches!(find(&Method::GET, other), Found::Route(route, _) if route.handler == Handler::Api(ApiRoute::Document)),
            "{other}"
        );
    }
    assert!(matches!(
        find(&Method::POST, "/api/shares/abc/document"),
        Found::MethodNotAllowed
    ));
}
