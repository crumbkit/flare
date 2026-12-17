use super::{CODE_ALPHABET, new_code, origin, waiting_lines};

fn origin_text(server: &str) -> Option<String> {
    origin(server).ok().map(String::from)
}

#[test]
fn an_https_server_or_a_loopback_http_server_gives_its_origin() {
    assert_eq!(
        origin_text("https://flare.example.org"),
        Some("https://flare.example.org".to_owned())
    );
    assert_eq!(
        origin_text("https://flare.example.org:8443/"),
        Some("https://flare.example.org:8443".to_owned())
    );
    assert_eq!(
        origin_text("http://127.0.0.1:4000"),
        Some("http://127.0.0.1:4000".to_owned())
    );
    assert_eq!(
        origin_text("http://localhost:4000"),
        Some("http://localhost:4000".to_owned())
    );
}

#[test]
fn a_server_that_could_leak_the_token_or_names_more_than_an_origin_is_refused() {
    for refused in [
        "http://flare.example.org",
        "ftp://flare.example.org",
        "https://user:pass@flare.example.org",
        "https://flare.example.org/path",
        "https://flare.example.org/?q=1",
        "https://flare.example.org/#top",
        "flare.example.org",
    ] {
        assert!(origin(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_new_code_is_two_groups_of_4_characters_with_no_look_alikes() {
    for _ in 0..200 {
        let code = new_code().unwrap();
        let (first, second) = code.split_once('-').expect("a dash");
        assert_eq!((first.len(), second.len()), (4, 4), "{code}");
        assert!(
            first
                .bytes()
                .chain(second.bytes())
                .all(|byte| CODE_ALPHABET.contains(&byte)),
            "{code}"
        );
    }
    for look_alike in [b'0', b'O', b'1', b'I', b'L'] {
        assert!(!CODE_ALPHABET.contains(&look_alike));
    }
}

#[test]
fn the_waiting_lines_name_the_server_the_code_and_the_wait() {
    let server = origin("https://flare.example.com").unwrap();
    assert_eq!(
        waiting_lines(&server, "KPWD-7RQM"),
        [
            "Opening your browser to sign in to https://flare.example.com.".to_owned(),
            "Sign in in the browser if asked. On the confirmation page, press Allow only if its code matches KPWD-7RQM.".to_owned(),
            "Waiting up to 5 minutes. Press Ctrl-C to stop.".to_owned(),
        ]
    );
}
