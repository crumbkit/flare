//! Unit tests of the bounded file reads: each read stops at its limit, and
//! a file one byte longer is refused or seen as longer.

use super::{Error, bytes, text, up_to};
use std::io::Write as _;
use std::path::PathBuf;

/// A file of `length` bytes of `a`, in a folder for the test `test`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test writes the file that the bounded read opens"
)]
fn file(test: &str, length: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("flare-bounded-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("file");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&vec![b'a'; length])
        .unwrap();
    path
}

#[test]
fn bounded_reads_at_most_the_limit_and_refuses_one_byte_more() {
    let path = file("over", 17);
    assert!(matches!(bytes(&path, 16), Err(Error::Longer { limit: 16 })));
    let refused = text(&path, 16).unwrap_err();
    assert_eq!(refused.to_string(), "it is longer than 16 bytes");
    assert_eq!(up_to(&path, 16).unwrap().len(), 17);
    assert_eq!(up_to(&file("much-over", 64), 16).unwrap().len(), 17);
}

#[test]
fn bounded_reads_a_file_of_exactly_the_limit_whole() {
    let path = file("at", 16);
    assert_eq!(bytes(&path, 16).unwrap(), vec![b'a'; 16]);
    assert_eq!(text(&path, 16).unwrap(), "a".repeat(16));
    assert_eq!(up_to(&path, 16).unwrap().len(), 16);
}

#[test]
fn a_bounded_read_of_a_missing_file_keeps_the_not_found_kind() {
    let missing = std::env::temp_dir().join(format!("flare-bounded-{}-none", std::process::id()));
    let Err(Error::Io(error)) = text(&missing, 16) else {
        panic!("a missing file was read");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}
