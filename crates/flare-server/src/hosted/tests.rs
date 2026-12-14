use crate::problem::Code;
use crate::secret::HOSTED_SESSION_COOKIE as SESSION;
use crate::site::PublicOrigin;
use flare_core::Credential;
use http::header::COOKIE;
use http::{HeaderMap, HeaderValue, Method};
use secrecy::ExposeSecret as _;

/// The checks with the usage page on.
fn check(
    origin: &PublicOrigin,
    session: &str,
    method: &Method,
    path: &str,
    headers: &HeaderMap,
) -> Result<Option<Credential>, Code> {
    super::check(origin, session, method, path, headers, true)
}

const AUTHORITY: &str = "flare.example.com";
const ORIGIN_TEXT: &str = "https://flare.example.com";

fn public() -> PublicOrigin {
    PublicOrigin::try_from(ORIGIN_TEXT).unwrap()
}

fn headers(pairs: &[(&str, &[u8])]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.append(
            http::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_bytes(value).unwrap(),
        );
    }
    map
}

fn secret_of(credential: Option<Credential>) -> Option<String> {
    match credential {
        Some(Credential::Session(secret)) => Some(secret.expose_secret().to_owned()),
        _ => None,
    }
}

#[test]
fn the_checks_read_no_peer_or_forwarded_header_so_a_request_from_any_address_passes() {
    let map = headers(&[
        ("host", AUTHORITY.as_bytes()),
        ("x-forwarded-for", b"192.0.2.1"),
        ("x-forwarded-host", b"evil.example"),
        ("forwarded", b"for=192.0.2.1;host=evil.example"),
    ]);
    assert_eq!(
        check(&public(), SESSION, &Method::GET, "/pages/home", &map).map(secret_of),
        Ok(None)
    );
}

#[test]
fn the_host_is_checked_before_the_origin_and_the_origin_before_the_credential() {
    let everything_wrong = headers(&[
        ("host", b"evil.example"),
        ("origin", b"https://evil.example"),
        ("authorization", b"Bearer x"),
    ]);
    assert_eq!(
        check(
            &public(),
            SESSION,
            &Method::POST,
            "/pages/home",
            &everything_wrong
        )
        .map(secret_of),
        Err(Code::Host)
    );
    let origin_and_credential_wrong = headers(&[
        ("host", AUTHORITY.as_bytes()),
        ("origin", b"https://evil.example"),
        ("authorization", b"Bearer x"),
    ]);
    assert_eq!(
        check(
            &public(),
            SESSION,
            &Method::POST,
            "/pages/home",
            &origin_and_credential_wrong
        )
        .map(secret_of),
        Err(Code::Origin)
    );
    let credential_wrong = headers(&[
        ("host", AUTHORITY.as_bytes()),
        ("origin", ORIGIN_TEXT.as_bytes()),
        ("sec-fetch-site", b"same-origin"),
        ("authorization", b"Bearer x"),
    ]);
    assert_eq!(
        check(
            &public(),
            SESSION,
            &Method::POST,
            "/pages/home",
            &credential_wrong
        )
        .map(secret_of),
        Err(Code::BadCredential)
    );
    let right = headers(&[
        ("host", AUTHORITY.as_bytes()),
        ("origin", ORIGIN_TEXT.as_bytes()),
        ("sec-fetch-site", b"same-origin"),
        ("cookie", b"__Host-flare_session=abc"),
    ]);
    assert_eq!(
        check(&public(), SESSION, &Method::POST, "/pages/home", &right).map(secret_of),
        Ok(Some("abc".to_owned()))
    );
}

#[test]
fn a_get_or_head_needs_no_origin_and_any_other_method_does() {
    let bare = headers(&[("host", AUTHORITY.as_bytes())]);
    for method in [Method::GET, Method::HEAD] {
        assert_eq!(
            check(&public(), SESSION, &method, "/pages/home", &bare).map(secret_of),
            Ok(None)
        );
    }
    for method in [Method::POST, Method::PUT, Method::DELETE, Method::PATCH] {
        assert_eq!(
            check(&public(), SESSION, &method, "/pages/home", &bare).map(secret_of),
            Err(Code::Origin),
            "{method}"
        );
    }
}

#[test]
fn the_session_cookie_is_read_from_any_cookie_header_beside_unparseable_pairs() {
    let map = headers(&[
        ("host", AUTHORITY.as_bytes()),
        (COOKIE.as_str(), b"theme=caf\xc3\xa9; bare; =x"),
        (
            COOKIE.as_str(),
            b"other=1;__Host-flare_session=tok-en_1  ; z=\xff",
        ),
    ]);
    assert_eq!(
        check(&public(), SESSION, &Method::GET, "/pages/home", &map).map(secret_of),
        Ok(Some("tok-en_1".to_owned()))
    );
}

#[test]
fn a_bearer_token_on_the_usage_page_is_its_credential_only_when_the_request_asks_for_json() {
    let bearer = |accept: &'static [u8]| {
        headers(&[
            ("host", AUTHORITY.as_bytes()),
            ("authorization", b"Bearer flare_abc"),
            ("accept", accept),
        ])
    };
    let json = check(
        &public(),
        SESSION,
        &Method::GET,
        "/flare/usage",
        &bearer(b"application/json"),
    );
    assert!(
        matches!(json, Ok(Some(Credential::Bearer(ref token))) if token.expose_secret() == "flare_abc")
    );
    let off = super::check(
        &public(),
        SESSION,
        &Method::GET,
        "/flare/usage",
        &bearer(b"application/json"),
        false,
    );
    assert!(matches!(off, Err(Code::BadCredential)), "{off:?}");
    for (path, accept) in [
        ("/flare/usage", b"text/html".as_slice()),
        ("/mine", b"application/json".as_slice()),
    ] {
        let refused = check(&public(), SESSION, &Method::GET, path, &{
            let mut map = bearer(b"");
            map.insert("accept", HeaderValue::from_bytes(accept).unwrap());
            map
        });
        assert!(
            matches!(refused, Err(Code::BadCredential)),
            "{path} {accept:?}"
        );
    }
}
