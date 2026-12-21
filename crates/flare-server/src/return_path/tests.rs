use super::{ReturnPath, ReturnPathError};

#[test]
fn a_return_path_that_leaves_the_server_is_refused() {
    for path in [
        "//host", "/\\host", "http://x", "/a\nb", "/a\u{7f}", "", "a/b",
    ] {
        assert!(ReturnPath::try_from(path).is_err(), "{path:?}");
    }
}

#[test]
fn a_return_path_on_the_server_passes() {
    for path in ["/", "/b/name?x=1", "/b/name#part"] {
        assert!(ReturnPath::try_from(path).is_ok(), "{path:?}");
    }
}

#[test]
fn a_return_path_of_2048_bytes_passes_and_one_of_2049_bytes_is_too_long() {
    let longest = format!("/{}", "a".repeat(2047));
    assert_eq!(
        ReturnPath::try_from(longest.as_str()).unwrap().as_str(),
        longest
    );
    let too_long = format!("/{}", "a".repeat(2048));
    assert_eq!(
        ReturnPath::try_from(too_long.as_str()).unwrap_err(),
        ReturnPathError::TooLong
    );
}
