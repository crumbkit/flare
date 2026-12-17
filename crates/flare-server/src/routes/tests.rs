use super::{Found, Handler, Need, ROUTES, Sites, find};
use crate::handlers::ApiRoute;
use crate::site::SiteKind;
use flare_core::Access;
use http::Method;

#[test]
fn every_route_names_the_sites_that_serve_it() {
    for route in &ROUTES {
        assert!(
            route.sites.serves(SiteKind::Local) || route.sites.serves(SiteKind::Hosted),
            "{} {}",
            route.method,
            route.pattern
        );
    }
}

#[test]
fn no_get_route_writes_on_either_site() {
    for route in ROUTES.iter().filter(|route| route.method == Method::GET) {
        assert_ne!(route.access, Some(Access::Write), "{}", route.pattern);
        assert!(!route.handler.writes(), "{}", route.pattern);
    }
}

#[test]
fn no_board_write_serves_the_hosted_site_and_its_other_methods_are_api_routes_that_read_no_cookie()
{
    for route in &ROUTES {
        let writes = route.handler.writes() || route.access == Some(Access::Write);
        if writes {
            assert_eq!(
                route.sites,
                Sites::Local,
                "{} {}",
                route.method,
                route.pattern
            );
        }
        // The appearance form writes only a cookie in the reader's browser.
        let appearance = route.pattern == "/flare/appearance" && route.credential == Need::Nothing;
        // The no-access page's button posts a plain form to
        // `/s/<name>/access` with the session cookie. It is the one
        // hosted board write outside `/api/`, and `hosted::check` admits it
        // only from the site's own origin.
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
        if route.method != Method::GET
            && route.sites.serves(SiteKind::Hosted)
            && !appearance
            && !ask
            && !cli
        {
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
    assert!(ROUTES.iter().any(|route| route.handler.writes()));
}

#[test]
fn the_share_api_is_served_only_on_the_hosted_site() {
    for (method, path) in [
        (Method::POST, "/api/shares"),
        (Method::GET, "/api/shares"),
        (Method::GET, "/api/activity"),
        (Method::GET, "/api/search"),
        (Method::GET, "/api/search/fields"),
        (Method::POST, "/api/tokens/exchange"),
        (Method::GET, "/cli/login"),
    ] {
        assert!(
            matches!(find(&method, path, SiteKind::Hosted), Found::Route(..)),
            "{path}"
        );
        assert!(
            matches!(find(&method, path, SiteKind::Local), Found::Nothing),
            "{path}"
        );
    }
}

#[test]
fn the_hosted_site_serves_its_seven_routes_and_none_of_the_local_ones() {
    let hosted = [
        "/up",
        "/flare/style.css",
        "/",
        "/flare/",
        "/pages/home",
        "/auth/oidc/start",
        "/auth/oidc/callback",
    ];
    for path in hosted {
        assert!(
            matches!(find(&Method::GET, path, SiteKind::Hosted), Found::Route(..)),
            "{path}"
        );
    }
    for path in [
        "/b/kitchen",
        "/ready",
        "/launch",
        "/launch/probe",
        "/auth/oidc/finish",
    ] {
        assert!(
            matches!(find(&Method::GET, path, SiteKind::Hosted), Found::Nothing),
            "{path}"
        );
        assert!(
            matches!(find(&Method::GET, path, SiteKind::Local), Found::Route(..)),
            "{path}"
        );
    }
    for path in ["/b/kitchen", "/launch/codes"] {
        assert!(matches!(
            find(&Method::POST, path, SiteKind::Hosted),
            Found::Nothing
        ));
    }
    assert!(matches!(
        find(&Method::POST, "/pages/home", SiteKind::Hosted),
        Found::MethodNotAllowed
    ));
    for path in ["/auth/oidc/start", "/auth/oidc/callback"] {
        assert!(
            matches!(find(&Method::GET, path, SiteKind::Local), Found::Nothing),
            "{path}"
        );
    }
}

#[test]
fn a_share_id_followed_by_versions_finds_the_publish_route_and_names_the_id() {
    let found = find(
        &Method::POST,
        "/api/shares/abc123/versions",
        SiteKind::Hosted,
    );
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
                find(&Method::POST, path, SiteKind::Hosted),
                Found::Route(route, _) if route.pattern.ends_with("/versions")
            ),
            "{path}"
        );
    }
    assert!(matches!(
        find(
            &Method::PUT,
            "/api/shares/abc123/versions",
            SiteKind::Hosted
        ),
        Found::MethodNotAllowed
    ));
    assert!(matches!(
        find(
            &Method::POST,
            "/api/shares/abc123/versions",
            SiteKind::Local
        ),
        Found::Nothing
    ));
}

#[test]
fn only_the_comment_routes_activity_responses_the_inbox_seen_the_file_route_and_the_sharing_dialogs_routes_take_the_session_cookie()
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
    let found = find(&Method::GET, file, SiteKind::Hosted);
    assert!(
        matches!(found, Found::Route(route, "abc/versions/2/files/def") if route.handler == Handler::Api(ApiRoute::ShareFile) && route.credential == Need::TokenOrCookie),
        "{found:?}"
    );
    assert!(matches!(
        find(&Method::GET, "/api/shares/abc", SiteKind::Hosted),
        Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::OpenShare)
    ));
    for other in [
        "/api/shares/abc/versions/2/files",
        "/api/shares/abc/versions/2/files/def/more",
        "/api/shares/abc/versions//files/def",
        "/api/shares/abc/version/2/files/def",
    ] {
        assert!(
            !matches!(find(&Method::GET, other, SiteKind::Hosted), Found::Route(route, _) if route.handler == Handler::Api(ApiRoute::ShareFile)),
            "{other}"
        );
    }
    assert!(matches!(
        find(&Method::POST, file, SiteKind::Hosted),
        Found::MethodNotAllowed
    ));
    assert!(matches!(
        find(&Method::GET, file, SiteKind::Local),
        Found::Nothing
    ));
}

#[test]
fn a_share_id_followed_by_responses_finds_the_responses_route_and_a_share_id_alone_finds_the_share()
{
    let found = find(&Method::GET, "/api/shares/abc/responses", SiteKind::Hosted);
    assert!(
        matches!(found, Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::Responses)),
        "{found:?}"
    );
    for other in ["/api/shares//responses", "/api/shares/a/b/responses"] {
        assert!(
            !matches!(find(&Method::GET, other, SiteKind::Hosted), Found::Route(route, _) if route.handler == Handler::Api(ApiRoute::Responses)),
            "{other}"
        );
    }
    assert!(matches!(
        find(&Method::GET, "/api/shares/abc", SiteKind::Hosted),
        Found::Route(route, "abc") if route.handler == Handler::Api(ApiRoute::OpenShare)
    ));
    assert!(matches!(
        find(&Method::GET, "/api/shares/abc/responses", SiteKind::Local),
        Found::Nothing
    ));
}

#[test]
fn the_shared_by_me_page_is_a_hosted_get_that_needs_a_credential_and_the_local_site_has_none() {
    let Found::Route(route, _) = find(&Method::GET, "/mine", SiteKind::Hosted) else {
        panic!("the hosted site has no /mine route");
    };
    assert_eq!(route.handler, Handler::Mine);
    assert_eq!(route.credential, Need::Credential);
    assert!(!route.handler.writes());
    assert!(matches!(
        find(&Method::POST, "/mine", SiteKind::Hosted),
        Found::MethodNotAllowed
    ));
    assert!(matches!(
        find(&Method::GET, "/mine", SiteKind::Local),
        Found::Nothing
    ));
}

#[test]
fn the_usage_page_is_a_hosted_get_that_takes_a_session_or_a_json_token_and_the_local_site_has_none()
{
    let Found::Route(route, _) = find(&Method::GET, "/flare/usage", SiteKind::Hosted) else {
        panic!("the hosted site has no /flare/usage route");
    };
    assert_eq!(route.handler, Handler::Usage);
    assert_eq!(route.credential, Need::CookieOrJsonToken);
    assert!(!route.handler.writes());
    assert!(matches!(
        find(&Method::POST, "/flare/usage", SiteKind::Hosted),
        Found::MethodNotAllowed
    ));
    assert!(matches!(
        find(&Method::GET, "/flare/usage", SiteKind::Local),
        Found::Nothing
    ));
}

#[test]
fn the_appearance_form_posts_to_an_open_hosted_route_that_writes_nothing_on_the_board() {
    let Found::Route(route, _) = find(&Method::POST, "/flare/appearance", SiteKind::Hosted) else {
        panic!("the hosted site has no appearance route");
    };
    assert_eq!(route.handler, Handler::Appearance);
    assert_eq!(route.credential, Need::Nothing);
    assert_eq!(route.access, None);
    assert!(!route.handler.writes());
    assert!(matches!(
        find(&Method::GET, "/flare/appearance", SiteKind::Hosted),
        Found::MethodNotAllowed
    ));
    assert!(matches!(
        find(&Method::POST, "/flare/appearance", SiteKind::Local),
        Found::Nothing
    ));
}

#[test]
fn the_compare_page_is_a_hosted_get_below_a_share_and_the_reading_page_keeps_its_own_path() {
    let id = "0123456789abcdef0123456789abcdef";
    let (compare, read) = (format!("/s/{id}/compare"), format!("/s/{id}"));
    let Found::Route(route, name) = find(&Method::GET, &compare, SiteKind::Hosted) else {
        panic!("the hosted site has no compare route");
    };
    assert_eq!((route.handler, name), (Handler::Compare, id));
    assert_eq!(route.credential, Need::Credential);
    assert!(!route.handler.writes());
    let Found::Route(read, name) = find(&Method::GET, &read, SiteKind::Hosted) else {
        panic!("the hosted site has no reading route");
    };
    assert_eq!((read.handler, name), (Handler::Read, id));
    assert!(matches!(
        find(&Method::POST, &format!("/s/{id}/compare"), SiteKind::Hosted),
        Found::MethodNotAllowed
    ));
    assert!(matches!(
        find(&Method::GET, &format!("/s/{id}/compare"), SiteKind::Local),
        Found::Nothing
    ));
}

/// `tests/server/admit.rs` sends a request to each route that
/// `hosted_routes.txt` lists, as a person the admit rule does not name. A
/// new route fails this test until the file lists it.
#[test]
fn the_routes_that_the_admit_rule_is_tested_on_are_every_route_of_the_hosted_site() {
    let listed = include_str!("../../tests/support/hosted_routes.txt");
    let served: Vec<String> = ROUTES
        .iter()
        .filter(|route| route.sites.serves(SiteKind::Hosted))
        .map(|route| {
            let need = match route.credential {
                Need::Nothing => "open",
                Need::Credential | Need::Session => "session",
                Need::Bearer | Need::Token => "token",
                Need::TokenOrCookie => "token-or-cookie",
                Need::CookieOrJsonToken => "session-or-json-token",
            };
            format!("{} {} {need}", route.method, route.pattern)
        })
        .collect();
    assert_eq!(served, listed.lines().collect::<Vec<_>>());
}
