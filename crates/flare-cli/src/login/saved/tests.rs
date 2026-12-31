use super::{
    MAX_BYTES, MAX_LABEL_BYTES, StateFile, label, load, read_capped, remember_label, store, write,
};
use crate::env::{Snapshot, Var};
use crate::origin::ServerOrigin;
use crate::{codes::Failed, cursors::tests::inbox};
use crumbkit::{Failure as _, Field, Recovery, Then};
use flare_core::{TokenId, TokenLabel};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[path = "../../../tests/support/scratch.rs"]
#[expect(
    dead_code,
    unreachable_pub,
    reason = "the scratch directory is shared test support, and these tests use part of it"
)]
mod scratch;

use scratch::{Scratch, mode};

/// A made-up token id that the tests save and read back.
const TEST_TOKEN_ID: &str = "0123456789abcdef0123456789abcdef";

/// The message and the fields of `failed`.
fn shown(failed: &Failed) -> (String, Vec<Field<'_>>) {
    (failed.to_string(), failed.fields())
}

/// A snapshot whose state home is `scratch`, and flare's directory in it.
fn state(scratch: &Scratch) -> (Snapshot, PathBuf) {
    let env = Snapshot::with_var(Var::XdgStateHome, scratch.path());
    (env, scratch.path().join("flare"))
}

/// Writes `bytes` to `file`, creating its directory first.
fn put(file: &std::path::Path, bytes: &[u8]) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    scratch::write(file, bytes);
}

/// The content of `labels.json` with `labels`.
fn labels_of(labels: BTreeMap<String, String>) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({"version": 1, "labels": labels})).unwrap()
}

/// `text` as a server's origin.
fn origin(text: &str) -> ServerOrigin {
    ServerOrigin::parse(text).unwrap()
}

/// `text` as a label.
fn good(text: &str) -> TokenLabel {
    TokenLabel::try_from(text).unwrap()
}

/// A saved login, for the tests that store one.
fn saved() -> super::Saved {
    super::Saved {
        server: origin("https://flare.example"),
        token_id: TokenId::try_from(TEST_TOKEN_ID).unwrap(),
        label: "label".to_owned(),
        owner: "owner@example.com".to_owned(),
    }
}

#[test]
fn a_login_file_longer_than_4096_bytes_is_refused_with_a_message_that_starts_with_its_path() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    put(&file, &vec![b' '; 4097]);
    let name = file.display().to_string();
    assert_eq!(
        shown(&load(&env).unwrap_err()),
        (
            format!("the saved login {name} could not be used: it is longer than 4096 bytes"),
            vec![Field::new("path", name.as_str())]
        )
    );
    scratch::write(&file, &vec![b' '; 4096]);
    assert_eq!(
        read_capped(StateFile::Login, &file).unwrap(),
        Some(" ".repeat(4096))
    );
    assert_eq!(MAX_BYTES, 4096);
}

#[test]
fn a_login_file_that_cannot_be_read_is_refused_with_a_message_that_starts_with_its_path() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    std::fs::create_dir_all(&file).unwrap();
    let name = file.display().to_string();
    assert_eq!(
        shown(&load(&env).unwrap_err()),
        (
            format!("the saved login {name} could not be used: Is a directory (os error 21)"),
            vec![Field::new("path", name.as_str())]
        )
    );
    std::fs::remove_dir(&file).unwrap();
    assert_eq!(load(&env).unwrap(), None);
}

#[test]
fn a_login_file_that_is_not_json_is_refused_with_a_message_that_starts_with_its_path() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    put(&file, b"not json");
    let name = file.display().to_string();
    assert_eq!(
        shown(&load(&env).unwrap_err()),
        (
            format!("the saved login {name} could not be used: expected ident at line 1 column 2"),
            vec![Field::new("path", name.as_str())]
        )
    );
}

#[test]
fn a_login_file_that_is_not_utf8_is_refused_with_a_message_that_starts_with_its_path() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    put(&file, &[b'{', 0xff, 0xfe, b'}']);
    let name = file.display().to_string();
    let refused = load(&env).unwrap_err();
    assert!(
        matches!(refused, Failed::StateFileRefused { .. }),
        "{refused:?}"
    );
    assert_eq!(
        shown(&refused),
        (
            format!("the saved login {name} could not be used: it is not UTF-8 text"),
            vec![Field::new("path", name.as_str())]
        )
    );
}

#[test]
fn a_login_file_longer_than_4096_bytes_that_is_not_utf8_is_refused_with_the_length_reason() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    put(&file, &[0xff; 4097]);
    let name = file.display().to_string();
    let refused = load(&env).unwrap_err();
    assert!(
        matches!(refused, Failed::StateFileRefused { .. }),
        "{refused:?}"
    );
    assert_eq!(
        shown(&refused),
        (
            format!("the saved login {name} could not be used: it is longer than 4096 bytes"),
            vec![Field::new("path", name.as_str())]
        )
    );
}

#[test]
fn a_labels_file_that_is_not_json_is_refused_as_the_login_labels_file_and_not_the_saved_login() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("labels.json");
    put(&file, b"not json");
    let name = file.display().to_string();
    let failed = label(&env, &origin("https://flare.example")).unwrap_err();
    assert_eq!(
        shown(&failed),
        (
            format!(
                "the login labels file {name} could not be used: expected ident at line 1 column 2"
            ),
            vec![Field::new("path", name.as_str())]
        )
    );
    assert!(!failed.to_string().contains("saved login"), "{failed}");
}

#[test]
fn a_labels_file_longer_than_64_kib_is_refused_with_a_message_that_starts_with_its_path() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("labels.json");
    put(&file, &vec![b' '; 64 * 1024 + 1]);
    let name = file.display().to_string();
    assert_eq!(
        shown(&label(&env, &origin("https://flare.example")).unwrap_err()),
        (
            format!(
                "the login labels file {name} could not be used: it is longer than 65536 bytes"
            ),
            vec![Field::new("path", name.as_str())]
        )
    );
}

#[test]
fn a_label_that_would_take_the_labels_file_past_64_kib_is_refused_with_its_path_and_the_file_kept()
{
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("labels.json");
    let empty = labels_of(BTreeMap::from([("a".to_owned(), String::new())])).len();
    let bytes = labels_of(BTreeMap::from([(
        "a".to_owned(),
        "x".repeat(usize::try_from(MAX_LABEL_BYTES).unwrap() - empty),
    )]));
    assert_eq!(u64::try_from(bytes.len()).unwrap(), MAX_LABEL_BYTES);
    put(&file, &bytes);
    let name = file.display().to_string();
    let refused =
        remember_label(&env, &origin("https://flare.example"), &good("label")).unwrap_err();
    assert_eq!(
        shown(&refused),
        (
            format!("the login labels file {name} could not be used: it would pass 65536 bytes"),
            vec![Field::new("path", name.as_str())]
        )
    );
    assert_eq!(
        refused.recovery(),
        Recovery::hint(format!(
            "write down the label of every server that {name} lists; then delete the file; then run `flare login <server> --label <its noted label>` once for each of those servers, and last for https://flare.example; a server you skip keeps its earlier token, which stays valid until it expires"
        ))
    );
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
}

#[test]
fn a_login_that_would_pass_4_kib_is_refused_with_a_check_of_the_server_and_nothing_written() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    let name = file.display().to_string();
    let long = super::Saved {
        owner: "x".repeat(5000),
        ..saved()
    };
    let refused = store(&env, &long).unwrap_err();
    assert_eq!(
        shown(&refused),
        (
            format!("the saved login {name} could not be used: it would pass 4096 bytes"),
            vec![Field::new("path", name.as_str())]
        )
    );
    assert_eq!(
        refused.recovery(),
        Recovery::hint(
            "ask the server's operator whether it runs flare; its answer to the sign-in is longer than a flare server's"
        )
    );
    assert!(!file.exists());
    store(&env, &saved()).unwrap();
    assert_eq!(load(&env).unwrap(), Some(saved()));
}

#[test]
fn a_state_directory_that_cannot_be_created_is_named_at_the_start_of_the_message() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    scratch::write(&flare, b"a file where flare wants a directory");
    let name = flare.display().to_string();
    let expected = (
        format!("the state directory {name} could not be created: File exists (os error 17)"),
        vec![Field::new("path", name.as_str())],
    );
    assert_eq!(shown(&store(&env, &saved()).unwrap_err()), expected);
    assert_eq!(
        shown(&write(&flare.join("labels.json"), StateFile::Labels, b"{}").unwrap_err()),
        expected
    );
    std::fs::remove_file(&flare).unwrap();
    store(&env, &saved()).unwrap();
    assert_eq!(mode(&flare.join("login.json")), 0o600);
    assert_eq!(load(&env).unwrap(), Some(saved()));
}

/// Reads `file` from `env`, as the command that needs it does.
fn read(file: StateFile, env: &Snapshot) -> Result<bool, Failed> {
    const SERVER: &str = "https://flare.example";
    match file {
        StateFile::Login => load(env).map(|login| login == Some(saved())),
        StateFile::Labels => label(env, &origin(SERVER)).map(|label| label == Some(good("label"))),
        StateFile::Cursors => crate::cursors::read(env, &origin(SERVER), &inbox())
            .map(|cursor| cursor.is_some_and(|cursor| cursor.to_string() == "fc1.AAAAAAAAAAE")),
    }
}

/// Each state file with its name, what a message calls it and its content.
fn files() -> [(StateFile, &'static str, &'static str, serde_json::Value); 3] {
    [
        (
            StateFile::Login,
            "login.json",
            "the saved login",
            serde_json::to_value(saved()).unwrap(),
        ),
        (
            StateFile::Labels,
            "labels.json",
            "the login labels file",
            serde_json::json!({"labels": {"https://flare.example": "label"}}),
        ),
        (
            StateFile::Cursors,
            "cursors.json",
            "the activity cursors file",
            serde_json::json!({"cursors": {"https://flare.example": {"inbox": "fc1.AAAAAAAAAAE"}}}),
        ),
    ]
}

#[test]
fn each_state_file_is_read_with_version_1_and_refused_with_version_2_or_with_no_version() {
    for (file, name, called, content) in files() {
        let scratch = Scratch::new();
        let (env, flare) = state(&scratch);
        let path = flare.join(name);
        let shown_path = path.display().to_string();
        let with = |version: serde_json::Value| {
            let mut content = content.clone();
            content["version"] = version;
            content.to_string()
        };
        put(&path, with(1.into()).as_bytes());
        assert!(read(file, &env).unwrap(), "{name}");

        put(&path, with(2.into()).as_bytes());
        let newer = read(file, &env).unwrap_err();
        assert_eq!(
            shown(&newer),
            (
                format!("{shown_path} has version 2, which this flare cannot read; upgrade flare"),
                vec![Field::new("path", shown_path.as_str())]
            )
        );
        assert_eq!(newer.code().as_str(), "flare::state::unusable");
        assert_eq!(
            newer.recovery(),
            Recovery::hint("upgrade flare to the version that wrote the file")
        );

        for none in [content.to_string(), with(0.into()), with("1".into())] {
            put(&path, none.as_bytes());
            let refused = read(file, &env).unwrap_err();
            assert_eq!(
                refused.to_string(),
                format!(
                    "{called} {shown_path} could not be used: it has no version that flare reads"
                )
            );
            assert_eq!(refused.code().as_str(), "flare::state::unusable");
            let repair = match file {
                StateFile::Login => {
                    crate::codes::sign_in::sign_in_or_built_in(None, crate::built_in::BUILT_IN)
                }
                StateFile::Labels => Recovery::hint(format!(
                    "write down the label of every server that {shown_path} lists; then delete the file; then run `flare login <server> --label <its noted label>` once for each of those servers, and last for https://flare.example; a server you skip keeps its earlier token, which stays valid until it expires"
                )),
                StateFile::Cursors => Recovery::after(format!("delete {shown_path}"), Then::Retry),
            };
            assert_eq!(refused.recovery(), repair, "{name}");
            assert!(refused.alternatives().is_empty(), "{name}");
        }
    }
}

#[test]
fn each_state_file_is_written_with_version_1_first() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    store(&env, &saved()).unwrap();
    remember_label(&env, &origin("https://flare.example"), &good("label")).unwrap();
    let cursor = flare_contract::Cursor::try_from("fc1.AAAAAAAAAAE").unwrap();
    crate::cursors::save(&env, &origin("https://flare.example"), &inbox(), cursor).unwrap();
    for (file, name, _, mut content) in files() {
        assert!(read(file, &env).unwrap(), "{name}");
        let text = std::fs::read_to_string(flare.join(name)).unwrap();
        assert!(text.starts_with("{\n  \"version\": 1,"), "{name}: {text}");
        content["version"] = 1.into();
        let written: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(written, content, "{name}");
    }
}

#[test]
fn a_saved_label_that_no_token_can_have_counts_as_none() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    put(
        &flare.join("labels.json"),
        &labels_of(BTreeMap::from([
            (
                "https://flare.example".to_owned(),
                "Jos\u{e9}\u{2019}s Mac".to_owned(),
            ),
            ("https://other.example".to_owned(), "work laptop".to_owned()),
        ])),
    );
    assert_eq!(label(&env, &origin("https://flare.example")).unwrap(), None);
    assert_eq!(
        label(&env, &origin("https://other.example")).unwrap(),
        Some(good("work laptop"))
    );
}

#[test]
fn a_label_change_waits_for_another_commands_lock_on_the_labels_file() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    std::fs::create_dir_all(&flare).unwrap();
    let held = crumbkit_durable::PathLock::acquire(
        &flare.join("labels.lock"),
        crumbkit_clock::now() + std::time::Duration::from_secs(1),
    )
    .unwrap();
    let changing = {
        let env = env.clone();
        std::thread::spawn(move || {
            remember_label(&env, &origin("https://flare.example"), &good("label"))
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        !flare.join("labels.json").exists(),
        "the label was written while another command held the lock"
    );
    drop(held);
    changing.join().unwrap().unwrap();
    assert_eq!(
        label(&env, &origin("https://flare.example")).unwrap(),
        Some(good("label"))
    );
}

#[test]
fn a_lock_held_past_the_wait_fails_as_busy_and_asks_for_the_command_again() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    std::fs::create_dir_all(&flare).unwrap();
    let _held = crumbkit_durable::PathLock::acquire(
        &flare.join("labels.lock"),
        crumbkit_clock::now() + std::time::Duration::from_secs(1),
    )
    .unwrap();
    let busy = remember_label(&env, &origin("https://flare.example"), &good("label")).unwrap_err();
    let labels = flare.join("labels.json");
    assert_eq!(busy.code().as_str(), "flare::state::busy");
    assert_eq!(
        busy.recovery(),
        Recovery::after("wait for the other flare command to finish", Then::Retry)
    );
    assert_eq!(
        busy.to_string(),
        format!(
            "another flare command is changing the login labels file {} and did not finish within 5 seconds",
            labels.display()
        )
    );
    assert!(!labels.exists());
}

#[test]
fn a_cursor_save_waits_for_another_commands_lock_on_the_cursors_file() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    std::fs::create_dir_all(&flare).unwrap();
    let held = crumbkit_durable::PathLock::acquire(
        &flare.join("cursors.lock"),
        crumbkit_clock::now() + std::time::Duration::from_secs(1),
    )
    .unwrap();
    let cursor = flare_contract::Cursor::try_from("fc1.AAAAAAAAAAE").unwrap();
    let saving = {
        let env = env.clone();
        std::thread::spawn(move || {
            crate::cursors::save(&env, &origin("https://flare.example"), &inbox(), cursor)
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        !flare.join("cursors.json").exists(),
        "the cursor was written while another command held the lock"
    );
    drop(held);
    saving.join().unwrap().unwrap();
    assert!(
        crate::cursors::read(&env, &origin("https://flare.example"), &inbox())
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_login_file_whose_token_id_is_not_one_is_refused_and_signing_in_repairs_it() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    for id in ["../../shares/3f9c0a17e2b44d6f8a1c5b7e9d20f4a6", "token", ""] {
        put(
            &file,
            serde_json::json!({
                "version": 1,
                "server": "https://flare.example",
                "token_id": id,
                "label": "label",
                "owner": "owner@example.com",
            })
            .to_string()
            .as_bytes(),
        );
        let refused = load(&env).unwrap_err();
        assert!(
            refused.to_string().starts_with(&format!(
                "the saved login {} could not be used: token id",
                file.display()
            )),
            "{id}: {refused}"
        );
        assert!(
            matches!(
                refused,
                Failed::StateFileRefused {
                    repair: crate::codes::StateRepair::SignIn,
                    ..
                }
            ),
            "{id}: {refused:?}"
        );
    }
}

#[test]
fn a_login_file_whose_server_is_not_an_origin_is_refused_and_signing_in_repairs_it() {
    let scratch = Scratch::new();
    let (env, flare) = state(&scratch);
    let file = flare.join("login.json");
    for server in [
        "http://flare.example",
        "https://user:pass@flare.example",
        "https://flare.example/path",
        "flare.example",
    ] {
        put(
            &file,
            serde_json::json!({
                "version": 1,
                "server": server,
                "token_id": TEST_TOKEN_ID,
                "label": "label",
                "owner": "owner@example.com",
            })
            .to_string()
            .as_bytes(),
        );
        let refused = load(&env).unwrap_err();
        assert!(
            refused.to_string().starts_with(&format!(
                "the saved login {} could not be used: the saved server is not an origin",
                file.display()
            )) && !refused.to_string().contains("user:pass"),
            "{server}: {refused}"
        );
        assert!(
            matches!(
                refused,
                Failed::StateFileRefused {
                    repair: crate::codes::StateRepair::SignIn,
                    ..
                }
            ),
            "{server}: {refused:?}"
        );
    }
}
