use super::cross_site;
use crate::problem::Code;
use http::HeaderMap;

fn fetch(dest: &str, site: &str, mode: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("sec-fetch-dest", dest.parse().unwrap());
    headers.insert("sec-fetch-site", site.parse().unwrap());
    headers.insert("sec-fetch-mode", mode.parse().unwrap());
    headers
}

#[test]
fn a_credentialed_request_for_a_frame_is_refused_and_one_without_a_credential_is_not() {
    for dest in ["iframe", "frame", "IFRAME"] {
        let headers = fetch(dest, "same-origin", "navigate");
        assert_eq!(cross_site(&headers, true), Err(Code::Framed), "{dest}");
        assert_eq!(cross_site(&headers, false), Ok(()), "{dest}");
    }
}

#[test]
fn a_credentialed_top_level_navigation_is_admitted() {
    assert_eq!(
        cross_site(&fetch("document", "cross-site", "navigate"), true),
        Ok(())
    );
    assert_eq!(
        cross_site(&fetch("document", "same-origin", "navigate"), true),
        Ok(())
    );
    assert_eq!(
        cross_site(&fetch("image", "cross-site", "no-cors"), true),
        Err(Code::CrossSite)
    );
}
