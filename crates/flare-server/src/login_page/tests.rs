use super::{LoginPage, LoginPages, PAGE_LIFE, PageFailure, TAKEN};
use crate::content::ViewKeys;
use crate::content::token::{seal_with, split};
use flare_core::memory::MemorySealingKeys;
use flare_core::{KEY_GRACE, KEY_ROTATE_AFTER, KeyBytes, SealingKeys, Timestamp};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// A time well after 1970, so a page drawn at it is not "ahead".
const NOW: u64 = 2_000_000_000;

/// The digest of the session that draws [`page`].
const SESSION: [u8; 32] = [7; 32];

fn page() -> LoginPage {
    LoginPage {
        session: SESSION,
        port: 52_100,
        state: crate::sharing::LoginState::try_from("s".repeat(32).as_str()).unwrap(),
        code: "KPWD7RQM".to_owned(),
    }
}

/// Two instances that share one key store, as two servers of one site do.
fn pair() -> (LoginPages, LoginPages, Arc<MemorySealingKeys>) {
    let keys = Arc::new(MemorySealingKeys::new());
    let one: Arc<dyn ViewKeys> = Arc::new(Shared(Arc::clone(&keys)));
    let instance = |keys: Arc<dyn ViewKeys>| LoginPages {
        keys,
        taken: Mutex::new(VecDeque::new()),
    };
    (instance(Arc::clone(&one)), instance(one), keys)
}

struct Shared(Arc<MemorySealingKeys>);

impl SealingKeys for Shared {
    async fn current(
        &self,
        fresh: KeyBytes,
        now: Timestamp,
    ) -> Result<flare_core::SealingKey, flare_core::SealingKeysError> {
        SealingKeys::current(&*self.0, fresh, now).await
    }

    async fn get(
        &self,
        id: flare_core::KeyId,
        now: Timestamp,
    ) -> Result<Option<flare_core::SealingKey>, flare_core::SealingKeysError> {
        SealingKeys::get(&*self.0, id, now).await
    }

    async fn rotate(
        &self,
        fresh: KeyBytes,
        now: Timestamp,
    ) -> Result<flare_core::SealingKey, flare_core::SealingKeysError> {
        SealingKeys::rotate(&*self.0, fresh, now).await
    }
}

#[tokio::test]
async fn a_page_drawn_on_one_instance_is_taken_on_another() {
    let (drawer, answerer, _) = pair();
    let text = drawer.seal(&page(), NOW).await.unwrap();
    assert_eq!(answerer.take(&text, &SESSION, NOW + 10).await, Ok(page()));
}

#[tokio::test]
async fn an_instance_refuses_a_page_it_already_took() {
    let (drawer, _, _) = pair();
    let text = drawer.seal(&page(), NOW).await.unwrap();
    assert!(drawer.take(&text, &SESSION, NOW).await.is_ok());
    assert_eq!(
        drawer.take(&text, &SESSION, NOW + 1).await,
        Err(PageFailure::Spent)
    );
}

#[tokio::test]
async fn a_page_works_until_its_five_minutes_pass() {
    let (pages, _, _) = pair();
    let text = pages.seal(&page(), NOW).await.unwrap();
    assert!(pages.open(&text, NOW + PAGE_LIFE - 1).await.is_ok());
    assert_eq!(
        pages.open(&text, NOW + PAGE_LIFE).await,
        Err(PageFailure::Spent)
    );
}

#[tokio::test]
async fn a_page_drawn_more_than_a_minute_ahead_is_refused() {
    let (pages, _, _) = pair();
    let ahead = pages.seal(&page(), NOW + 61).await.unwrap();
    assert_eq!(pages.open(&ahead, NOW).await, Err(PageFailure::Spent));
    let near = pages.seal(&page(), NOW + 60).await.unwrap();
    assert!(pages.open(&near, NOW).await.is_ok());
}

#[tokio::test]
async fn a_changed_token_does_not_open() {
    let (pages, _, _) = pair();
    let text = pages.seal(&page(), NOW).await.unwrap();
    // One character in the middle of the sealed bytes changes.
    let middle = text.len() / 2;
    let swapped = if &text[middle..=middle] == "A" {
        "B"
    } else {
        "A"
    };
    let changed = format!("{}{swapped}{}", &text[..middle], &text[middle + 1..]);
    assert_eq!(pages.open(&changed, NOW).await, Err(PageFailure::Spent));
    assert_eq!(pages.open("", NOW).await, Err(PageFailure::Spent));
    assert_eq!(pages.open("1.", NOW).await, Err(PageFailure::Spent));
    assert_eq!(pages.open("9.AAAA", NOW).await, Err(PageFailure::Spent));
}

#[tokio::test]
async fn a_token_sealed_for_another_purpose_does_not_open() {
    let (pages, _, keys) = pair();
    let text = pages.seal(&page(), NOW).await.unwrap();
    let (id, _) = split(&text).unwrap();
    let key = SealingKeys::get(
        &*keys,
        flare_core::KeyId::new(id).unwrap(),
        Timestamp::from_secs(NOW),
    )
    .await
    .unwrap()
    .unwrap();
    // Sealed under the view tokens' label: the seal fails.
    let plain = json!({"t": "cli-login-page", "s": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc", "p": 52100, "a": "ssssssssssssssss", "c": "K", "i": NOW});
    let view = seal_with(&key, b"flare-view-v1", plain.to_string().into_bytes()).unwrap();
    assert_eq!(pages.open(&view, NOW).await, Err(PageFailure::Spent));
    // Sealed under the page label with another purpose: the purpose fails.
    let other = json!({"t": "view", "s": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc", "p": 52100, "a": "ssssssssssssssss", "c": "K", "i": NOW});
    let named = seal_with(
        &key,
        b"flare-cli-login-page-v1",
        other.to_string().into_bytes(),
    )
    .unwrap();
    assert_eq!(pages.open(&named, NOW).await, Err(PageFailure::Spent));
    // The same plain text with the right purpose opens, so the two above
    // fail only for their label and purpose.
    let right = seal_with(
        &key,
        b"flare-cli-login-page-v1",
        plain.to_string().into_bytes(),
    )
    .unwrap();
    assert!(pages.open(&right, NOW).await.is_ok());
}

#[tokio::test]
async fn a_page_drawn_just_before_a_rotation_still_works() {
    let (drawer, answerer, keys) = pair();
    // Key 1 is written 10 seconds short of being due at NOW.
    SealingKeys::current(
        &*keys,
        KeyBytes::new([1; 32]),
        Timestamp::from_secs(NOW - KEY_ROTATE_AFTER + 10),
    )
    .await
    .unwrap();
    let text = drawer.seal(&page(), NOW).await.unwrap();
    // Another page drawn a minute later rotates to key 2.
    let later = drawer.seal(&page(), NOW + 60).await.unwrap();
    assert_ne!(split(&text).unwrap().0, split(&later).unwrap().0);
    // Key 1 stays readable for an hour after key 2, so the first page works.
    assert_eq!(answerer.take(&text, &SESSION, NOW + 120).await, Ok(page()));
}

#[tokio::test]
async fn a_page_under_a_key_the_store_no_longer_reads_gets_the_expired_answer() {
    let (pages, _, keys) = pair();
    let old = SealingKeys::current(&*keys, KeyBytes::new([1; 32]), Timestamp::from_secs(0))
        .await
        .unwrap();
    SealingKeys::rotate(
        &*keys,
        KeyBytes::new([2; 32]),
        Timestamp::from_secs(KEY_ROTATE_AFTER),
    )
    .await
    .unwrap();
    let now = KEY_ROTATE_AFTER + KEY_GRACE;
    let plain = json!({"t": "cli-login-page", "s": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc", "p": 52100, "a": "ssssssssssssssss", "c": "K", "i": now});
    let text = seal_with(
        &old,
        b"flare-cli-login-page-v1",
        plain.to_string().into_bytes(),
    )
    .unwrap();
    assert_eq!(pages.open(&text, now).await, Err(PageFailure::Spent));
    assert_eq!(
        pages.open(&text, now - 1).await.map(|page| page.port),
        Ok(52_100)
    );
}

#[tokio::test]
async fn an_instance_remembers_at_most_its_bound_of_taken_pages() {
    let (pages, _, _) = pair();
    for at in 0..=TAKEN {
        let text = pages.seal(&page(), NOW + at as u64 / 1000).await.unwrap();
        pages
            .take(&text, &SESSION, NOW + at as u64 / 1000)
            .await
            .unwrap();
    }
    assert_eq!(flare_core::lock::recovered(&pages.taken).len(), TAKEN);
}

#[tokio::test]
async fn a_key_id_spelt_with_a_leading_zero_does_not_open_or_take_the_page_again() {
    let (pages, _, _) = pair();
    let text = pages.seal(&page(), NOW).await.unwrap();
    let respelt = format!("0{text}");
    assert_eq!(pages.open(&respelt, NOW).await, Err(PageFailure::Spent));
    assert!(pages.take(&text, &SESSION, NOW).await.is_ok());
    assert_eq!(
        pages.take(&respelt, &SESSION, NOW).await,
        Err(PageFailure::Spent)
    );
}

#[tokio::test]
async fn a_post_from_another_session_does_not_use_up_the_page() {
    let (pages, _, _) = pair();
    let text = pages.seal(&page(), NOW).await.unwrap();
    assert_eq!(
        pages.take(&text, &[8; 32], NOW).await,
        Err(PageFailure::Spent)
    );
    assert_eq!(pages.take(&text, &SESSION, NOW).await, Ok(page()));
}
