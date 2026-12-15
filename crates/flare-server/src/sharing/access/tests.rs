//! Unit tests of who sees an access request: the owner's reading view and
//! request list hold it, and an admin's hold nothing. The share API's HTTP
//! routes cannot grant the admin role, so the server tests cover the
//! reader and the requester and these cover the admin.

use super::super::{Api, Call, Sharing};
use flare_auth_oidc::{Admit, Reach};
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryCursorStore, MemoryGrantStore,
    MemoryResponseStore, MemoryShareStore, MemoryTokenStore,
};
use flare_core::{
    AllAdmitted, ByIdentity, DocumentText, Email, Flares, IdentityKind, NewFlare, Person,
    Principal, Role, ShareContent, ShareId, ShareTitle, Timestamp,
};

const NOW: Timestamp = Timestamp::from_secs(1_800_000_000);
const ID: &str = "0123456789abcdef0123456789abcdef";

fn person(address: &str) -> Principal {
    let email = Email::try_from(address).unwrap();
    Principal::with_email(email.principal_id(), email)
}

/// The requesters each caller's `GET /api/access-requests` lists.
async fn listed(api: &impl Api, who: &Principal) -> Vec<String> {
    let (_, body) = api.run(who, Call::AccessRequests, NOW).await.unwrap();
    let list: serde_json::Value = serde_json::from_str(&body.unwrap()).unwrap();
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["requester"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn an_admin_sees_no_request_that_the_owner_sees() {
    let (ana, bob, carol) = (
        person("ana@example.org"),
        person("bob@example.org"),
        person("carol@example.org"),
    );
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let id = ShareId::try_from(ID).unwrap();
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    let bob_person = Person::from(Email::try_from("bob@example.org").unwrap());
    flares
        .shares()
        .grant(&ana, &id, &bob_person, Role::Admin, NOW)
        .await
        .unwrap();
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        Admit::Anyone(Reach::Everything),
    )
    .with_access_requests(MemoryAccessRequests::new());
    api.ask(&carol, ID, NOW).await.unwrap();
    let by_owner = api.read(&ana, ID, None, NOW).await.unwrap();
    assert_eq!(by_owner.asked, vec!["carol@example.org".to_owned()]);
    assert_eq!(
        listed(&api, &ana).await,
        vec!["carol@example.org".to_owned()]
    );
    let by_admin = api.read(&bob, ID, None, NOW).await.unwrap();
    assert!(by_admin.asked.is_empty(), "{:?}", by_admin.asked);
    assert!(listed(&api, &bob).await.is_empty());
}

/// The grant commands the owner's `GET /api/access-requests` lists.
async fn grant_lines(api: &impl Api, who: &Principal) -> Vec<String> {
    let (_, body) = api.run(who, Call::AccessRequests, NOW).await.unwrap();
    let list: serde_json::Value = serde_json::from_str(&body.unwrap()).unwrap();
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["grant"].as_str().unwrap().to_owned())
        .collect()
}

/// Runs `line` through `sh -c` in a fresh directory whose `flare` is a stub
/// that prints each of its arguments on its own line. Returns the
/// arguments the stub got and the names of the files in the directory
/// afterwards, other than the stub.
#[expect(
    clippy::disallowed_methods,
    reason = "the test writes a stub program and runs the grant line through a shell, as an owner would paste it"
)]
fn run_in_shell(line: &str, name: &str) -> (Vec<String>, Vec<String>) {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!(
        "flare-grant-{name}-{}-{}",
        std::process::id(),
        line.len()
    ));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("flare");
    std::fs::write(&stub, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let ran = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(line)
        .current_dir(&dir)
        .env("PATH", path)
        .output()
        .unwrap();
    let printed = String::from_utf8(ran.stdout).unwrap();
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|file| file != "bin")
        .collect();
    files.sort();
    std::fs::remove_dir_all(&dir).unwrap();
    (printed.lines().map(str::to_owned).collect(), files)
}

/// The share API of a flare `ID` that ana owns.
async fn owned_by_ana() -> (impl Api, Principal) {
    owned_by_ana_with(MemoryAccessRequests::new()).await
}

/// The share API of a flare `ID` that ana owns, keeping access requests
/// in `access`.
async fn owned_by_ana_with(access: MemoryAccessRequests) -> (impl Api, Principal) {
    let ana = person("ana@example.org");
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let new = NewFlare::new(
        ShareId::try_from(ID).unwrap(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        Admit::Anyone(Reach::Everything),
    )
    .with_access_requests(access);
    (api, ana)
}

#[tokio::test]
async fn a_grant_line_runs_flare_grant_with_a_hostile_address_as_one_argument_and_nothing_else() {
    for (name, address) in [
        // Addresses are stored in lower case, so each one is already lower
        // case; `>pwned` makes a file wherever a shell runs it.
        ("backtick", "a`>pwned`|x@x.example"),
        ("quote", "o'brien$(>pwned)@x.example"),
    ] {
        let (api, ana) = owned_by_ana().await;
        api.ask(&person(address), ID, NOW).await.unwrap();
        let lines = grant_lines(&api, &ana).await;
        assert_eq!(lines.len(), 1, "{name}: {lines:?}");
        let (arguments, files) = run_in_shell(&lines[0], name);
        assert_eq!(
            arguments,
            vec!["grant", ID, "--with", address],
            "{name}: {}",
            lines[0]
        );
        assert!(files.is_empty(), "{name}: {} made {files:?}", lines[0]);
    }
}

#[tokio::test]
async fn a_plain_address_prints_in_the_grant_line_without_quotes() {
    let (api, ana) = owned_by_ana().await;
    api.ask(&person("carol@example.org"), ID, NOW)
        .await
        .unwrap();
    let lines = grant_lines(&api, &ana).await;
    assert_eq!(
        lines,
        vec![format!("flare grant {ID} --with carol@example.org")]
    );
    let (arguments, _) = run_in_shell(&lines[0], "plain");
    assert_eq!(arguments, vec!["grant", ID, "--with", "carol@example.org"]);
}

#[tokio::test]
async fn a_stored_request_whose_requester_holds_a_comma_is_listed_with_no_grant_line() {
    use flare_core::{AccessRequest, AccessRequests as _, PrincipalId};
    // `flare grant --with` splits its value on commas, so no line can grant
    // such a requester alone. Sign-in no longer admits such an address, so
    // only a request stored before that can name one.
    for (name, requester) in [
        ("everyone", "everyone,a@corp.example"),
        ("team", "team:x,a@corp.example"),
        ("braces", "{a,b}|>pwned;x${ifs}@x.example"),
    ] {
        let access = MemoryAccessRequests::new();
        access
            .ask(AccessRequest::new(
                ShareId::try_from(ID).unwrap(),
                PrincipalId::try_from("ana@example.org").unwrap(),
                PrincipalId::try_from(requester).unwrap(),
                NOW,
            ))
            .await
            .unwrap();
        let (api, ana) = owned_by_ana_with(access).await;
        assert_eq!(
            listed(&api, &ana).await,
            vec![requester.to_owned()],
            "{name}"
        );
        assert_eq!(grant_lines(&api, &ana).await, vec![String::new()], "{name}");
    }
}
