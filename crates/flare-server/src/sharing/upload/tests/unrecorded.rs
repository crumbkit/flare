//! Every kind of create logs the people that the granter's list of past
//! recipients could not record: a share sent as JSON, one with images and
//! one sent as an HTML file.

use super::super::super::{Api, Call, Sharing};
use super::super::Upload;
use super::stores::Files;
use super::{ANA, BOB, Captured, T0, admit, create_html, parts, person, showing, stores};
use crate::clock::SystemClock;
use flare_contract::{Format, ShareRequest};
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemoryTokenStore,
};
use flare_core::{
    AllAdmitted, ByIdentity, Flares, IdentityKind, PastRecipient, Person, PrincipalId,
    RecipientStore, RecipientStoreError, Timestamp,
};

/// A list of past recipients that refuses every record.
#[derive(Debug, Clone, Copy, Default)]
struct Unrecording;

impl RecipientStore for Unrecording {
    async fn record(
        &self,
        _granter: &PrincipalId,
        _recipient: &Person,
        _at: Timestamp,
    ) -> Result<(), RecipientStoreError> {
        Err(RecipientStoreError::Unavailable)
    }

    async fn list(
        &self,
        _granter: &PrincipalId,
    ) -> Result<Vec<PastRecipient>, RecipientStoreError> {
        Ok(Vec::new())
    }

    async fn forget(
        &self,
        _granter: &PrincipalId,
        _recipient: &Person,
    ) -> Result<bool, RecipientStoreError> {
        Ok(false)
    }
}

/// The share API over memory stores whose list of past recipients refuses
/// every record.
fn site() -> impl Api {
    let (shares, files): (_, Files) = stores();
    let flares = Flares::new(
        shares,
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .with_recipients(Unrecording);
    Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        admit(),
    )
    .with_files(files)
}

/// A share of `content` in `format`, granted to Bob.
fn to_bob(format: Format, content: String) -> ShareRequest {
    ShareRequest {
        title: "Notes".to_owned(),
        format,
        content,
        with: vec![BOB.to_owned()],
        re: Vec::new(),
    }
}

/// Runs `create` under a subscriber that keeps the log, and answers the
/// warnings it wrote.
async fn warnings_of(create: impl std::future::Future<Output = u16>) -> Vec<String> {
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    assert_eq!(create.await, 201);
    log.text()
        .lines()
        .filter(|line| line.contains("WARN"))
        .map(str::to_owned)
        .collect()
}

/// Checks that `warnings` is one line that counts one person and names
/// no one.
fn one_unrecorded(warnings: &[String]) {
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("unrecorded=1"), "{warnings:?}");
    for private in [ANA, BOB, "Notes"] {
        assert!(!warnings[0].contains(private), "{private} in {warnings:?}");
    }
}

async fn status_of(site: &impl Api, upload: Upload) -> u16 {
    let uploaded = site
        .upload(&person(ANA), upload, Timestamp::from_secs(T0), &SystemClock)
        .await;
    uploaded.answer.unwrap().0
}

#[tokio::test(flavor = "current_thread")]
async fn a_share_with_an_image_logs_the_recipient_store_failure() {
    let site = site();
    let paths = ["a.png"];
    let request = to_bob(Format::Markdown, showing(&paths));
    let upload = Upload::Create(request, parts(&paths));
    one_unrecorded(&warnings_of(status_of(&site, upload)).await);
}

#[tokio::test(flavor = "current_thread")]
async fn a_share_of_an_html_file_logs_the_recipient_store_failure() {
    let site = site();
    let Upload::CreateHtml(mut request, file) = create_html() else {
        panic!("create_html builds an HTML upload");
    };
    request.with = vec![BOB.to_owned()];
    let upload = Upload::CreateHtml(request, file);
    one_unrecorded(&warnings_of(status_of(&site, upload)).await);
}

#[tokio::test(flavor = "current_thread")]
async fn a_share_sent_as_json_logs_the_recipient_store_failure_once_as_before() {
    let site = site();
    let request = to_bob(Format::Markdown, "# Notes".to_owned());
    let create = async {
        let answer = site
            .run(
                &person(ANA),
                Call::Create(request),
                Timestamp::from_secs(T0),
            )
            .await;
        answer.unwrap().0
    };
    one_unrecorded(&warnings_of(create).await);
}
