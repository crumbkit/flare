//! Unit tests of the cursors file: a save reads and parses the whole file
//! once, and a cursor that does not parse is refused when the file is read.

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

/// Writes `cursors.json` with `inbox` and `other` saved for [`SERVER`].
#[expect(
    clippy::disallowed_methods,
    reason = "a test writes the cursors file that an earlier command would have saved"
)]
fn put(home: &Path, inbox: &str, other: &str) -> PathBuf {
    let file = home.join("flare").join("cursors.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let content = serde_json::json!({
        "version": 1,
        "cursors": {SERVER: {"inbox": inbox, "other": other}},
    });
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

/// The one read of a save parses every cursor in the file, so a save over
/// a file that holds text that is not a cursor under another name is
/// refused and changes nothing; its twin, a file of cursors only, saves.
#[test]
fn cursors_save_reads_the_file_once() {
    let scratch = home("save");
    let env = state(&scratch);
    let file = put(&scratch, "fc1.AAAAAAAAAAE", "not a cursor");
    let before = std::fs::read(&file).unwrap();
    let refused = save(&env, &origin(), &name("inbox"), cursor("fc1.AAAAAAAAAAI")).unwrap_err();
    assert_eq!(refused.code().as_str(), "flare::state::unusable");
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
    put(&scratch, "fc1.AAAAAAAAAAE", "not a cursor");
    let refused = read(&env, &origin(), &name("inbox")).unwrap_err();
    assert_eq!(refused.code().as_str(), "flare::state::unusable");
    put(&scratch, "fc1.AAAAAAAAAAE", "fc1.AAAAAAAAAAI");
    assert_eq!(
        read(&env, &origin(), &name("inbox")).unwrap(),
        Some(cursor("fc1.AAAAAAAAAAE"))
    );
}
