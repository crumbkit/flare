//! Unit tests of the token check against the admit rule, of the share
//! and version checks, of what an admin sees of a team's grant, and of the
//! get flare address a reading page links to.

use super::tokens::{digest, new_secret, token_text};
use super::{Api, Call, GetFlare, OwnedRefusal, ReadRefusal, Sharing, TokenCheck, admission};
use flare_auth_oidc::{Admit, AllowEntry, AllowList, DomainRule, WorkspaceDomain};
use flare_contract::{ApiCode, ExchangeRequest, Format, VersionRequest};
use flare_core::memory::MemoryTeamStore;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryFileStore, MemoryGrantStore, MemoryResponseStore,
    MemoryShareStore, MemoryTokenStore,
};
use flare_core::{
    Admission, AllAdmitted, ByIdentity, DocumentText, Email, FileBytes, FileId, FileStore as _,
    FlareTeams, Flares, Group, HtmlFile, IdentityKind, MailDomain, MediaType, NewFile, NewFlare,
    NewToken, Person, PersonId, Principal, PrincipalId, Role, ShareContent, ShareId, ShareTitle,
    TeamName, Timestamp, TokenId, TokenLabel,
};
use secrecy::{ExposeSecret as _, SecretString};

const NOW: Timestamp = Timestamp::from_secs(1_800_000_000);

fn email(text: &str) -> Email {
    Email::try_from(text).unwrap()
}

/// An admit rule that lists `addresses`.
fn listing(addresses: &[&str]) -> Admit {
    let entries = addresses
        .iter()
        .map(|address| {
            AllowEntry::new(
                email(address).into(),
                PrincipalId::try_from(*address).unwrap(),
            )
        })
        .collect();
    Admit::Emails(AllowList::new(entries).unwrap())
}

/// A token of `owner`: its id, its secret, the domain whose `domain` rule
/// admitted the owner if one did, and the token's text.
struct Minted {
    id: TokenId,
    secret: SecretString,
    owner: Email,
    domain: Option<MailDomain>,
    text: SecretString,
}

fn mint(id: &str, owner: &str) -> Minted {
    let id = TokenId::try_from(id).unwrap();
    let secret = new_secret().unwrap();
    let text = SecretString::from(token_text(&id, &secret));
    Minted {
        id,
        secret,
        owner: email(owner),
        domain: None,
        text,
    }
}

/// The share API over a token store that holds `tokens`, admitting the
/// people `admit` names, as a server started with that rule runs it.
async fn sharing(
    tokens: &[&Minted],
    admit: Admit,
) -> Sharing<
    MemoryShareStore,
    MemoryGrantStore,
    MemoryResponseStore,
    MemoryCommentStore,
    MemoryCursorStore,
    MemoryTokenStore,
    ByIdentity,
> {
    let store = MemoryTokenStore::default();
    for minted in tokens {
        let token = NewToken::new(
            minted.id.clone(),
            digest(&minted.secret),
            minted.owner.clone().into(),
            TokenLabel::try_from("test").unwrap(),
            NOW,
        )
        .with_admit_domain(minted.domain.clone());
        flare_core::contract::token_store::minted(&store, token)
            .await
            .unwrap();
    }
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    Sharing::new(flares, store, ByIdentity(IdentityKind::Email), admit)
}

fn owner_of(check: TokenCheck) -> Option<Email> {
    match check {
        TokenCheck::Principal(principal) => principal.email().cloned(),
        _ => None,
    }
}

#[tokio::test]
async fn a_token_whose_owner_left_the_admit_list_answers_sign_in_needed_and_a_listed_owner_still_signs_in()
 {
    let ana = mint("0123456789abcdef0123456789abcdef", "ana@example.org");
    let bob = mint("fedcba9876543210fedcba9876543210", "bob@example.org");
    let before = sharing(
        &[&ana, &bob],
        listing(&["ana@example.org", "bob@example.org"]),
    )
    .await;
    assert_eq!(
        owner_of(before.authenticate(&ana.text, NOW).await),
        Some(ana.owner.clone())
    );

    // The operator takes ana off the list and restarts the server.
    let after = sharing(&[&ana, &bob], listing(&["bob@example.org"])).await;
    assert!(matches!(
        after.authenticate(&ana.text, NOW).await,
        TokenCheck::Refused(ApiCode::SignInNeeded)
    ));
    // The admitted twin: bob, still on the list, signs in with his token.
    assert_eq!(
        owner_of(after.authenticate(&bob.text, NOW).await),
        Some(bob.owner.clone())
    );
}

#[tokio::test]
async fn a_tokens_principal_carries_the_domain_whose_rule_admitted_its_owner() {
    let domain = MailDomain::try_from("example.org").unwrap();
    let ana = Minted {
        domain: Some(domain.clone()),
        ..mint("0123456789abcdef0123456789abcdef", "ana@example.org")
    };
    let bob = mint("fedcba9876543210fedcba9876543210", "bob@example.org");
    let api = sharing(&[&ana, &bob], Admit::Anyone).await;
    let carried = |check: TokenCheck| match check {
        TokenCheck::Principal(principal) => Some(principal.admit_domain().cloned()),
        _ => None,
    };
    assert_eq!(
        carried(api.authenticate(&ana.text, NOW).await),
        Some(Some(domain))
    );
    // The twin without a domain signs in, and its principal has none.
    assert_eq!(carried(api.authenticate(&bob.text, NOW).await), Some(None));
}

#[tokio::test]
async fn an_admin_is_refused_a_new_version_and_the_owner_publishes_it() {
    let ana = Principal::with_email(
        email("ana@example.org").principal_id(),
        email("ana@example.org"),
    );
    let bob = Principal::with_email(
        email("bob@example.org").principal_id(),
        email("bob@example.org"),
    );
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let id = ShareId::try_from("0123456789abcdef0123456789abcdef").unwrap();
    let text = DocumentText::try_from("# Plan\n").unwrap();
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(text),
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    flares
        .shares()
        .grant(
            &ana,
            &id,
            &Person::from(email("bob@example.org")),
            Role::Admin,
            NOW,
        )
        .await
        .unwrap();
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        listing(&["ana@example.org", "bob@example.org"]),
    );
    let post = || {
        Call::Publish(
            id.clone(),
            VersionRequest {
                format: Format::Markdown,
                content: "# Plan 2\n".to_owned(),
            },
        )
    };
    let refused = api.run(&bob, post(), NOW).await.unwrap_err();
    assert_eq!(refused.code, ApiCode::ShareForbidden);
    let (status, _) = api.run(&ana, post(), NOW).await.unwrap();
    assert_eq!(status, 201);
}

fn share_request(title: &str, format: Format, content: &str) -> flare_contract::ShareRequest {
    flare_contract::ShareRequest {
        title: title.to_owned(),
        format,
        content: content.to_owned(),
        with: Vec::new(),
        re: Vec::new(),
    }
}

#[test]
fn the_share_checks_send_json_html_to_the_form_first_then_the_title_then_the_content() {
    let code = |request| super::check_share(&request).map(|_| ()).map_err(|e| e.code);
    assert_eq!(
        code(share_request("", Format::Html, "")),
        Err(ApiCode::HtmlNeedsForm)
    );
    assert_eq!(
        code(share_request("", Format::Markdown, "")),
        Err(ApiCode::ShareInvalid)
    );
    assert_eq!(
        code(share_request(
            "Plan",
            Format::Markdown,
            &"x".repeat(262_145)
        )),
        Err(ApiCode::ShareTooLarge)
    );
    assert_eq!(
        code(share_request("Plan", Format::Markdown, "# Plan\n")),
        Ok(())
    );
}

#[test]
fn the_version_checks_refuse_html_and_empty_content_and_admit_markdown() {
    let code = |format, content: &str| {
        super::check_version(&VersionRequest {
            format,
            content: content.to_owned(),
        })
        .map(|_| ())
        .map_err(|e| e.code)
    };
    assert_eq!(code(Format::Html, "<p>x</p>"), Err(ApiCode::HtmlNeedsForm));
    assert_eq!(code(Format::Markdown, ""), Err(ApiCode::ShareInvalid));
    assert_eq!(code(Format::Markdown, "# Plan\n"), Ok(()));
}

#[tokio::test]
async fn a_share_admin_outside_a_team_sees_its_grant_as_a_placeholder_in_the_list_and_the_reading_view()
 {
    let person =
        |address: &str| Principal::with_email(email(address).principal_id(), email(address));
    let (ana, bob) = (person("ana@example.org"), person("bob@example.org"));
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .with_teams(FlareTeams::new(
        MemoryTeamStore::new(),
        flare_core::memory::sequential_team_bits,
    ));
    let design = TeamName::try_from("design").unwrap();
    flares.create_team(&ana, design.clone(), NOW).await.unwrap();
    let id = ShareId::try_from("0123456789abcdef0123456789abcdef").unwrap();
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        Vec::new(),
        Vec::new(),
    )
    .with_groups(vec![Group::Team(design)]);
    flares.share(&ana, new, NOW).await.unwrap();
    flares
        .shares()
        .grant(
            &ana,
            &id,
            &Person::from(email("bob@example.org")),
            Role::Admin,
            NOW,
        )
        .await
        .unwrap();
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        listing(&["ana@example.org", "bob@example.org"]),
    );
    let grantees = |answer: Option<String>| -> Vec<String> {
        let list: serde_json::Value = serde_json::from_str(&answer.unwrap()).unwrap();
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["kind"] == "team")
            .map(|entry| entry["grantee"].as_str().unwrap().to_owned())
            .collect()
    };
    let call = || Call::ListGrants(id.clone());
    let (_, by_admin) = api.run(&bob, call(), NOW).await.unwrap();
    let everyone = |answer: &Option<String>| -> serde_json::Value {
        let list: serde_json::Value = serde_json::from_str(answer.as_deref().unwrap()).unwrap();
        list["everyone"].clone()
    };
    // Only the owner learns whether everyone signed in can be chosen.
    assert_eq!(everyone(&by_admin), serde_json::Value::Null);
    assert_eq!(grantees(by_admin), vec!["team:*".to_owned()]);
    let (_, by_owner) = api.run(&ana, call(), NOW).await.unwrap();
    assert_eq!(
        everyone(&by_owner),
        serde_json::json!({"kind": "available", "audience": "admitted"})
    );
    assert_eq!(grantees(by_owner), vec!["team:design".to_owned()]);
    let read_by_admin = api.read(&bob, id.as_str(), None, NOW).await.unwrap();
    assert_eq!(
        read_by_admin.with,
        Some(vec!["bob@example.org".to_owned(), "team:*".to_owned()])
    );
    let read_by_owner = api.read(&ana, id.as_str(), None, NOW).await.unwrap();
    assert_eq!(
        read_by_owner.with,
        Some(vec!["bob@example.org".to_owned(), "team:design".to_owned()])
    );
}

#[tokio::test]
async fn the_document_route_and_the_reading_page_admit_an_admin_a_reader_and_the_owner_and_no_stranger()
 {
    let person =
        |address: &str| Principal::with_email(email(address).principal_id(), email(address));
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let ana = person("ana@example.org");
    let id = ShareId::try_from("0123456789abcdef0123456789abcdef").unwrap();
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    for (address, role) in [
        ("bob@example.org", Role::Admin),
        ("cy@example.org", Role::Reader),
    ] {
        flares
            .shares()
            .grant(&ana, &id, &Person::from(email(address)), role, NOW)
            .await
            .unwrap();
    }
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        Admit::Anyone,
    );
    for (address, opens) in [
        ("ana@example.org", true),
        ("bob@example.org", true),
        ("cy@example.org", true),
        ("dee@example.org", false),
    ] {
        let who = person(address);
        let document = Api::document(&api, &who, &id, None).await;
        let reading = api.read(&who, id.as_str(), None, NOW).await;
        assert_eq!(
            (document.is_ok(), reading.is_ok()),
            (opens, opens),
            "{address}"
        );
        match document {
            Ok(document) => {
                assert_eq!(document.title(), "Plan");
                assert_eq!(document.version(), first());
            }
            Err(refusal) => {
                assert_eq!(refusal, ReadRefusal::NotFound, "{address}");
                assert_eq!(reading.err(), Some(ReadRefusal::NotFound), "{address}");
            }
        }
    }
}

/// A share store that counts `owned_by` reads, and fails them while
/// `fail_owned` is set. Every other call passes through.
#[derive(Debug, Default, Clone)]
struct Counting {
    inner: std::sync::Arc<MemoryShareStore>,
    owned_reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    fail_owned: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl flare_core::ShareStore for Counting {
    async fn create(
        &self,
        new: flare_core::NewShare,
    ) -> Result<flare_core::Share, flare_core::ShareStoreError> {
        self.inner.create(new).await
    }
    async fn get(&self, id: &ShareId) -> Result<flare_core::Share, flare_core::ShareStoreError> {
        self.inner.get(id).await
    }
    async fn publish(
        &self,
        id: &ShareId,
        version: flare_core::NewVersion,
    ) -> Result<flare_core::ShareVersion, flare_core::ShareStoreError> {
        self.inner.publish(id, version).await
    }
    async fn version(
        &self,
        id: &ShareId,
        number: flare_core::ShareVersion,
    ) -> Result<flare_core::SharedVersion, flare_core::ShareStoreError> {
        self.inner.version(id, number).await
    }
    async fn owned_by(
        &self,
        owner: &PersonId,
    ) -> Result<flare_core::Listing<flare_core::Share>, flare_core::ShareStoreError> {
        use std::sync::atomic::Ordering;
        self.owned_reads.fetch_add(1, Ordering::SeqCst);
        if self.fail_owned.load(Ordering::SeqCst) {
            return Err(flare_core::ShareStoreError::Unavailable);
        }
        self.inner.owned_by(owner).await
    }
}

const GET_FLARE: &str = "https://example.com/flare";

fn person(address: &str) -> Principal {
    Principal::with_email(email(address).principal_id(), email(address))
}

/// Shares a Markdown flare titled `title` as `owner`, granted to `with`,
/// and returns its id.
async fn share_as(
    flares: &Flares<
        Counting,
        MemoryGrantStore,
        MemoryResponseStore,
        MemoryCommentStore,
        MemoryCursorStore,
    >,
    owner: &str,
    id: &str,
    with: &[&str],
) -> ShareId {
    let id = ShareId::try_from(id).unwrap();
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        with.iter().map(|address| email(address).into()).collect(),
        Vec::new(),
    );
    flares.share(&person(owner), new, NOW).await.unwrap();
    id
}

/// A share API where ana shared one flare with bob, its id and the store,
/// linking to `get_flare` when given.
async fn badged(
    get_flare: Option<&str>,
) -> (
    Sharing<
        Counting,
        MemoryGrantStore,
        MemoryResponseStore,
        MemoryCommentStore,
        MemoryCursorStore,
        MemoryTokenStore,
        ByIdentity,
    >,
    ShareId,
    Counting,
) {
    let store = Counting::default();
    let flares = Flares::new(
        store.clone(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let id = share_as(
        &flares,
        "ana@example.org",
        "0123456789abcdef0123456789abcdef",
        &["bob@example.org"],
    )
    .await;
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        listing(&["ana@example.org", "bob@example.org"]),
    );
    let api = match get_flare {
        Some(text) => api.with_get_flare(GetFlare::try_from(text).unwrap()),
        None => api,
    };
    (api, id, store)
}

fn owned_reads(store: &Counting) -> usize {
    store.owned_reads.load(std::sync::atomic::Ordering::SeqCst)
}

#[tokio::test]
async fn a_reader_who_has_never_shared_gets_the_get_flare_address() {
    let (api, id, _) = badged(Some(GET_FLARE)).await;
    let bob = person("bob@example.org");
    let reading = api.read(&bob, id.as_str(), None, NOW).await.unwrap();
    assert_eq!(reading.badge.as_deref(), Some(GET_FLARE));
}

#[tokio::test]
async fn a_reader_who_owns_a_share_gets_no_get_flare_address() {
    let (api, id, _) = badged(Some(GET_FLARE)).await;
    let bob = person("bob@example.org");
    api.run(
        &bob,
        Call::Create(share_request("Mine", Format::Markdown, "# Mine\n")),
        NOW,
    )
    .await
    .unwrap();
    let reading = api.read(&bob, id.as_str(), None, NOW).await.unwrap();
    assert_eq!(reading.badge, None);
}

#[tokio::test]
async fn the_owner_gets_no_get_flare_address_and_their_shares_are_not_read() {
    let (api, id, store) = badged(Some(GET_FLARE)).await;
    let ana = person("ana@example.org");
    let reading = api.read(&ana, id.as_str(), None, NOW).await.unwrap();
    assert!(reading.own);
    assert_eq!(reading.badge, None);
    assert_eq!(owned_reads(&store), 0);
    // The reader twin: bob's read does list his shares.
    api.read(&person("bob@example.org"), id.as_str(), None, NOW)
        .await
        .unwrap();
    assert_eq!(owned_reads(&store), 1);
}

#[tokio::test]
async fn a_site_with_no_get_flare_address_gives_no_reader_one_and_reads_no_shares() {
    let (api, id, store) = badged(None).await;
    let reading = api
        .read(&person("bob@example.org"), id.as_str(), None, NOW)
        .await
        .unwrap();
    assert_eq!(reading.badge, None);
    assert_eq!(owned_reads(&store), 0);
}

#[tokio::test]
async fn a_store_that_cannot_list_the_readers_shares_still_gives_the_page_with_no_address() {
    let (api, id, store) = badged(Some(GET_FLARE)).await;
    store
        .fail_owned
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let reading = api
        .read(&person("bob@example.org"), id.as_str(), None, NOW)
        .await
        .unwrap();
    assert_eq!(reading.badge, None);
    assert_eq!(reading.title, "Plan");
    store
        .fail_owned
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let reading = api
        .read(&person("bob@example.org"), id.as_str(), None, NOW)
        .await
        .unwrap();
    assert_eq!(reading.badge.as_deref(), Some(GET_FLARE));
}

#[test]
fn a_get_flare_address_must_be_an_https_url_with_a_host() {
    for refused in [
        "http://example.com/flare",
        "/flare",
        "example.com/flare",
        "not a url",
        "https://",
        "https:///flare",
        "https://user:secret@example.com/flare",
        "javascript:alert(1)",
        "",
    ] {
        assert!(GetFlare::try_from(refused).is_err(), "{refused}");
    }
    for admitted in [
        "https://example.com",
        "https://example.com/flare",
        "https://example.com/flare?from=page#get",
    ] {
        assert!(GetFlare::try_from(admitted).is_ok(), "{admitted}");
    }
    assert_eq!(
        GetFlare::try_from(GET_FLARE).unwrap().as_str(),
        "https://example.com/flare"
    );
}

#[test]
fn an_html_file_must_be_non_empty_at_most_4_mib_and_utf8_and_the_check_names_the_first_fault() {
    let code = |bytes: &[u8]| super::check_html(bytes).map(|_| ()).map_err(|e| e.code);
    assert_eq!(code(b"<p>x</p>"), Ok(()));
    assert_eq!(code("<p>caf\u{e9}</p>".as_bytes()), Ok(()));
    assert_eq!(code(b""), Err(ApiCode::ShareInvalid));
    assert_eq!(code(&vec![b'x'; 4 * 1024 * 1024]), Ok(()));
    assert_eq!(
        code(&vec![b'x'; 4 * 1024 * 1024 + 1]),
        Err(ApiCode::HtmlTooLarge)
    );
    assert_eq!(code(&[b'<', 0xff, 0xfe]), Err(ApiCode::HtmlNotUtf8));
    let mut wide = vec![0xff; 4 * 1024 * 1024 + 1];
    wide[0] = b'<';
    assert_eq!(code(&wide), Err(ApiCode::HtmlTooLarge));
}

#[test]
fn check_html_returns_the_file_the_upload_takes() {
    let page: &[u8] = b"<p>caf\xc3\xa9</p>";
    let checked = super::check_html(page).unwrap();
    assert_eq!(*checked.bytes(), page);
    let file = flare_core::FileId::from_random([3; 16]);
    let stored = checked.stored_as(file.clone());
    assert_eq!(stored.file(), &file);
    assert_eq!(stored.size(), page.len());
    let request = share_request("Page", Format::Html, "");
    let (title, from_share) = super::check_html_share(&request, page).unwrap();
    assert_eq!(title.as_str(), "Page");
    assert_eq!(from_share, checked);
    // The twin: a file the check refuses gives no checked file.
    assert!(super::check_html(&b""[..]).is_err());
}

#[test]
fn an_html_form_names_the_format_html_with_no_content_then_the_title_then_the_file() {
    let code = |request: flare_contract::ShareRequest, bytes: &[u8]| {
        super::check_html_share(&request, bytes)
            .map(|_| ())
            .map_err(|e| e.code)
    };
    let page = b"<p>x</p>";
    assert_eq!(code(share_request("Page", Format::Html, ""), page), Ok(()));
    assert_eq!(
        code(share_request("Page", Format::Markdown, ""), page),
        Err(ApiCode::BadBody)
    );
    assert_eq!(
        code(share_request("Page", Format::Html, "# text"), page),
        Err(ApiCode::BadBody)
    );
    assert_eq!(
        code(share_request("", Format::Html, ""), page),
        Err(ApiCode::ShareInvalid)
    );
    assert_eq!(
        code(share_request("Page", Format::Html, ""), b""),
        Err(ApiCode::ShareInvalid)
    );
    let version = |format, bytes: &[u8]| {
        super::check_html_version(
            &VersionRequest {
                format,
                content: String::new(),
            },
            bytes,
        )
        .map(|_| ())
        .map_err(|e| e.code)
    };
    assert_eq!(version(Format::Html, page), Ok(()));
    assert_eq!(version(Format::Markdown, page), Err(ApiCode::BadBody));
}

#[tokio::test]
async fn the_owners_page_lists_their_flares_with_the_total_and_a_principal_with_no_person_is_not_found()
 {
    let (api, id, _) = badged(None).await;
    let ana = person("ana@example.org");
    let owned = api.owned(&ana, None).await.unwrap();
    assert_eq!(owned.total, 1);
    assert_eq!(owned.next, None);
    let row = &owned.rows[0];
    assert_eq!(row.id, id.as_str());
    assert_eq!(row.version, 1);
    assert!(!row.html);
    assert_eq!(row.shared, NOW.as_secs());
    let nameless = Principal::new(PrincipalId::try_from("service-7").unwrap());
    assert_eq!(
        api.owned(&nameless, None).await.unwrap_err(),
        OwnedRefusal::NotFound
    );
}

#[tokio::test]
async fn a_cursor_of_the_shared_with_me_list_or_a_malformed_one_is_refused_and_a_mine_cursor_is_read()
 {
    let (api, _, _) = badged(None).await;
    let ana = person("ana@example.org");
    let with_me = flare_contract::ShareCursor::from_hex(
        flare_contract::ListScope::WithMe,
        1,
        "0123456789abcdef0123456789abcdef",
    )
    .unwrap()
    .to_string();
    for cursor in [with_me.as_str(), "not-a-cursor"] {
        assert_eq!(
            api.owned(&ana, Some(cursor)).await.unwrap_err(),
            OwnedRefusal::BadCursor,
            "{cursor}"
        );
    }
    let mine = flare_contract::ShareCursor::from_hex(
        flare_contract::ListScope::Mine,
        NOW.as_secs() + 1,
        "ffffffffffffffffffffffffffffffff",
    )
    .unwrap()
    .to_string();
    let owned = api.owned(&ana, Some(&mine)).await.unwrap();
    assert_eq!((owned.total, owned.rows.len()), (1, 1));
}

#[tokio::test]
async fn the_content_host_reads_an_html_file_for_a_reader_the_admit_rule_names_and_not_for_its_owner_whom_it_does_not()
 {
    let ana = person("ana@example.org");
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let id = ShareId::try_from("0123456789abcdef0123456789abcdef").unwrap();
    let page = FileId::from_random([4; 16]);
    let html = ShareContent::Html(HtmlFile::new(page.clone(), 8).unwrap());
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        html,
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    let bob = Person::from(email("bob@example.org"));
    flares
        .shares()
        .grant(&ana, &id, &bob, Role::Reader, NOW)
        .await
        .unwrap();
    let files = MemoryFileStore::new();
    let media = MediaType::try_from("text/html").unwrap();
    let bytes = FileBytes::try_from(b"<p>x</p>".to_vec()).unwrap();
    files
        .put(NewFile::new(id.clone(), page, media, bytes))
        .await
        .unwrap();
    // The operator takes ana, the owner, off the list.
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        listing(&["bob@example.org"]),
    )
    .with_files(files);
    assert_eq!(
        api.html(&ana, &id, first()).await.unwrap_err(),
        ReadRefusal::NotFound
    );
    // The admitted twin: bob, a reader on the list, gets the file.
    let read = api
        .html(&person("bob@example.org"), &id, first())
        .await
        .unwrap();
    assert_eq!(read.bytes().as_bytes(), b"<p>x</p>");
}

/// A person named by the username `name`, whose verified email is
/// `address`.
fn username(name: &str, address: &str) -> Principal {
    Principal::with_person(
        PrincipalId::try_from(name).unwrap(),
        IdentityKind::Username.person(name).unwrap(),
        Some(email(address)),
    )
}

#[tokio::test]
async fn a_login_code_of_a_username_buys_a_token_when_the_list_names_its_email_and_none_when_it_does_not()
 {
    let api = Sharing::new(
        Flares::new(
            MemoryShareStore::new(),
            MemoryGrantStore::new(),
            MemoryResponseStore::new(),
            MemoryCommentStore::new(),
            MemoryCursorStore::new(),
            AllAdmitted,
        )
        .with_identity(IdentityKind::Username),
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Username),
        listing(&["ana@example.org"]),
    );
    let exchanged = |code: SecretString| {
        let request = ExchangeRequest {
            code: code.expose_secret().to_owned(),
            label: "laptop".to_owned(),
        };
        api.exchange(request, NOW)
    };
    // The list names ana only by the email kept beside her username.
    let ana = api
        .issue_code(&username("ana", "ana@example.org"), 49_152, None, NOW)
        .await
        .unwrap();
    let (status, _) = exchanged(ana).await.unwrap();
    assert_eq!(status, 201);
    // The refused twin: rita's email is not on the list.
    let rita = api
        .issue_code(&username("rita", "rita@example.org"), 49_152, None, NOW)
        .await
        .unwrap();
    let refused = exchanged(rita).await.unwrap_err();
    assert_eq!(refused.code, ApiCode::CodeRefused);
}

#[tokio::test]
async fn the_admit_rule_refuses_a_principal_with_no_person_and_admits_a_listed_one() {
    let api = sharing(&[], listing(&["ana@example.org"])).await;
    let nameless = Principal::new(PrincipalId::try_from("service-7").unwrap());
    assert!(matches!(
        api.admits(&nameless),
        Err(flare_auth_oidc::AdmitRefusal::NotListed)
    ));
    let ana = email("ana@example.org");
    assert!(
        api.admits(&Principal::with_email(ana.principal_id(), ana))
            .is_ok()
    );
}

#[test]
fn every_admit_rule_maps_to_an_admission_and_none_falls_back_to_anyone() {
    let domain = WorkspaceDomain::try_from("example.com").unwrap();
    let cases = [
        (listing(&["ana@example.com"]), Admission::Listed),
        (
            Admit::Domain(DomainRule::new(domain)),
            Admission::Domain(MailDomain::try_from("example.com").unwrap()),
        ),
    ];
    for (admit, expected) in cases {
        assert_eq!(admission(&admit), expected, "{admit:?}");
    }
}

#[test]
fn the_rule_that_admits_everyone_signed_in_maps_to_anyone() {
    assert_eq!(admission(&Admit::Anyone), Admission::Anyone);
}

/// The first version's number.
fn first() -> flare_core::ShareVersion {
    flare_core::ShareVersion::try_from(1).unwrap()
}
