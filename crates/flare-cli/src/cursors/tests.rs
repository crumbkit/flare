//! Unit tests of the cursors file: a save reads and parses the whole file
//! once, and a cursor that does not parse, or a value of the wrong JSON
//! type, is refused when the file is read with a message that names no
//! part of it.

use super::{read, save};
use crate::env::{Snapshot, Var};
use crate::origin::ServerOrigin;
use crumbkit::Failure as _;
use flare_contract::Cursor;
use flare_core::CursorName;

use std::io::Write as _;
use std::path::{Path, PathBuf};

const SERVER: &str = "https://flare.example";

/// A new, empty state home for the test `test`.
fn home(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("flare-cursors-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A snapshot whose state home is `home`.
fn state(home: &Path) -> Snapshot {
    Snapshot::with_var(Var::XdgStateHome, home)
}

/// A saved value that is not a cursor, whose every piece of four
/// characters is unlike the words of any message.
const BAD: &str = "zq7#xv9!kw";

/// Writes `cursors.json` with `inbox` and `other` saved for [`SERVER`].
fn put(home: &Path, inbox: &str, other: &str) -> PathBuf {
    put_names(home, serde_json::json!({"inbox": inbox, "other": other}))
}

/// Writes `cursors.json` with `names` saved for [`SERVER`].
fn put_names(home: &Path, names: serde_json::Value) -> PathBuf {
    put_content(
        home,
        serde_json::json!({
            "version": 1,
            "cursors": {SERVER: names},
        }),
    )
}

/// Writes `cursors.json` with `content`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test writes the cursors file that an earlier command would have saved"
)]
fn put_content(home: &Path, content: serde_json::Value) -> PathBuf {
    let file = home.join("flare").join("cursors.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::File::create(&file)
        .unwrap()
        .write_all(&serde_json::to_vec_pretty(&content).unwrap())
        .unwrap();
    file
}

fn origin() -> ServerOrigin {
    ServerOrigin::parse(SERVER).unwrap()
}

fn name(text: &str) -> CursorName {
    CursorName::try_from(text).unwrap()
}

/// The cursor name that the state file tests save under.
pub(crate) fn inbox() -> CursorName {
    name("inbox")
}

fn cursor(text: &str) -> Cursor {
    Cursor::try_from(text).unwrap()
}

/// Checks that `refused` is `flare::state::unusable` and that its message
/// holds no four characters in a row of `bad`.
fn refused_without(refused: &crate::codes::Failed, bad: &str) {
    assert_eq!(refused.code().as_str(), "flare::state::unusable");
    let message = refused.to_string();
    let chars: Vec<char> = bad.chars().collect();
    for piece in chars.windows(4) {
        let piece: String = piece.iter().collect();
        assert!(!message.contains(&piece), "{piece:?} in {message}");
    }
}

/// The one read of a save parses every cursor in the file, so a save over
/// a file that holds text that is not a cursor under another name is
/// refused and changes nothing; its twin, a file of cursors only, saves.
#[test]
fn a_save_over_a_file_with_a_bad_cursor_under_another_name_writes_nothing() {
    let scratch = home("save");
    let env = state(&scratch);
    let file = put(&scratch, "fc1.AAAAAAAAAAE", BAD);
    let before = std::fs::read(&file).unwrap();
    let refused = save(&env, &origin(), &name("inbox"), cursor("fc1.AAAAAAAAAAI")).unwrap_err();
    refused_without(&refused, BAD);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    put(&scratch, "fc1.AAAAAAAAAAE", "fc1.AAAAAAAAAAE");
    save(&env, &origin(), &name("inbox"), cursor("fc1.AAAAAAAAAAI")).unwrap();
    assert_eq!(
        read(&env, &origin(), &name("inbox")).unwrap(),
        Some(cursor("fc1.AAAAAAAAAAI"))
    );
}

#[test]
fn a_saved_cursor_that_does_not_parse_is_refused_at_read() {
    let scratch = home("read");
    let env = state(&scratch);
    put(&scratch, "fc1.AAAAAAAAAAE", BAD);
    let refused = read(&env, &origin(), &name("inbox")).unwrap_err();
    refused_without(&refused, BAD);
    put(&scratch, "fc1.AAAAAAAAAAE", "fc1.AAAAAAAAAAI");
    assert_eq!(
        read(&env, &origin(), &name("inbox")).unwrap(),
        Some(cursor("fc1.AAAAAAAAAAE"))
    );
}

/// A value that is not a cursor under the very name a read or a save asks
/// for is refused, and the message names no part of it.
#[test]
fn a_bad_cursor_under_the_name_asked_for_is_refused_without_its_text() {
    let scratch = home("asked");
    let env = state(&scratch);
    let file = put(&scratch, BAD, "fc1.AAAAAAAAAAE");
    let before = std::fs::read(&file).unwrap();
    refused_without(&read(&env, &origin(), &name("inbox")).unwrap_err(), BAD);
    let refused = save(&env, &origin(), &name("inbox"), cursor("fc1.AAAAAAAAAAI")).unwrap_err();
    refused_without(&refused, BAD);
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// A saved name that is not a cursor name is refused by a read and a save,
/// and the message names no part of it.
#[test]
fn a_bad_cursor_name_is_refused_without_its_text() {
    let bad_name = "Zq7#Xv9!Kw";
    let scratch = home("bad-name");
    let env = state(&scratch);
    put_names(&scratch, serde_json::json!({bad_name: "fc1.AAAAAAAAAAE"}));
    refused_without(
        &read(&env, &origin(), &name("inbox")).unwrap_err(),
        bad_name,
    );
    let refused = save(&env, &origin(), &name("inbox"), cursor("fc1.AAAAAAAAAAI")).unwrap_err();
    refused_without(&refused, bad_name);
}

/// Checks that a read of a cursors file of `content` is refused with a
/// message that ends with `problem` and names no part of `bad`, and that
/// a save over it is refused the same way.
fn refused_as(name: &str, content: serde_json::Value, bad: &str, problem: &str) {
    let scratch = home(name);
    let env = state(&scratch);
    let file = put_content(&scratch, content);
    let before = std::fs::read(&file).unwrap();
    let refused = read(&env, &origin(), &inbox()).unwrap_err();
    refused_without(&refused, bad);
    assert!(refused.to_string().ends_with(problem), "{refused}");
    let refused = save(&env, &origin(), &inbox(), cursor("fc1.AAAAAAAAAAI")).unwrap_err();
    refused_without(&refused, bad);
    assert!(refused.to_string().ends_with(problem), "{refused}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// A string where a server's map of named cursors belongs is refused with
/// a sentence that names the cursors field and quotes nothing.
#[test]
fn a_string_where_a_map_of_cursors_belongs_is_refused_without_its_text() {
    refused_as(
        "string-for-map",
        serde_json::json!({"version": 1, "cursors": {SERVER: BAD}}),
        BAD,
        "a server in its cursors field does not hold a map of names to cursors",
    );
}

/// A number where a cursor belongs is refused with a sentence that names
/// the cursors field and quotes nothing.
#[test]
fn a_number_where_a_cursor_belongs_is_refused_without_its_text() {
    refused_as(
        "number-for-cursor",
        serde_json::json!({"version": 1, "cursors": {SERVER: {"inbox": 739_154_862}}}),
        "739154862",
        "a cursor in its cursors field is not text",
    );
}

/// A cursors field that is not a map is refused with a sentence that names
/// the field and quotes nothing.
#[test]
fn a_cursors_field_that_is_not_a_map_is_refused_without_its_text() {
    refused_as(
        "string-for-cursors",
        serde_json::json!({"version": 1, "cursors": BAD}),
        BAD,
        "its cursors field is not a map of server origins to named cursors",
    );
}

/// A field other than `cursors` is refused, and the message names no part
/// of the field's name.
#[test]
fn a_field_other_than_cursors_is_refused_without_its_name() {
    refused_as(
        "other-field",
        serde_json::json!({"version": 1, "cursors": {}, BAD: 1}),
        BAD,
        "it holds a field other than cursors",
    );
}
