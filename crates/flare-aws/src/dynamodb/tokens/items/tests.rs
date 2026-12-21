//! Unit tests of the `admit_domain` attribute of the login code and token
//! items.

use super::{code_from, code_item, token_from, token_item};
use crate::dynamodb::items::{ItemKind, Malformed, attr, number, text};
use flare_core::{
    Digest, Email, LoginCode, MailDomain, NewToken, Person, Timestamp, TokenId, TokenLabel,
};

fn owner() -> Person {
    Email::try_from("ana@example.com").unwrap().into()
}

fn domain() -> MailDomain {
    MailDomain::try_from("example.com").unwrap()
}

fn code(domain: Option<MailDomain>) -> LoginCode {
    LoginCode::new(
        Digest::from_bytes([1; 32]),
        owner(),
        4000,
        Timestamp::from_secs(10),
    )
    .with_admit_domain(domain)
}

fn id() -> TokenId {
    TokenId::from_random([2; 16])
}

fn token(domain: Option<MailDomain>) -> NewToken {
    NewToken::new(
        id(),
        Digest::from_bytes([3; 32]),
        owner(),
        TokenLabel::try_from("laptop").unwrap(),
        Timestamp::from_secs(10),
    )
    .with_admit_domain(domain)
}

/// The values that no `admit_domain` attribute may hold.
fn refused() -> [aws_sdk_dynamodb::types::AttributeValue; 3] {
    [number(7), text("no-dot"), text("exa mple.com")]
}

#[test]
fn a_code_item_writes_its_admit_domain_and_its_use_gives_it_back() {
    let made = code(Some(domain()));
    let item = code_item(&made);
    assert_eq!(item.get(attr::ADMIT_DOMAIN), Some(&text("example.com")));
    let used = code_from(&item).map(|held| held.used());
    assert_eq!(used, Ok(made.used()));
    assert_eq!(used.map(|used| used.admit_domain), Ok(Some(domain())));
}

#[test]
fn a_code_item_without_an_admit_domain_reads_as_made_under_no_domain_rule() {
    let item = code_item(&code(None));
    assert!(!item.contains_key(attr::ADMIT_DOMAIN));
    assert_eq!(code_from(&item).map(|held| held.admit_domain), Ok(None));
}

#[test]
fn a_code_item_whose_admit_domain_is_not_a_text_domain_is_malformed() {
    for value in refused() {
        let mut item = code_item(&code(None));
        item.insert(attr::ADMIT_DOMAIN.to_owned(), value);
        assert_eq!(code_from(&item).map(|_| ()), Err(Malformed(ItemKind::Code)));
    }
}

#[test]
fn a_token_item_writes_its_admit_domain_and_reads_it_back() {
    let stored = token(Some(domain())).stored();
    let item = token_item(&stored);
    assert_eq!(item.get(attr::ADMIT_DOMAIN), Some(&text("example.com")));
    assert_eq!(token_from(&item, &id()), Ok(stored));
}

#[test]
fn a_token_item_without_an_admit_domain_reads_as_made_under_no_domain_rule() {
    let item = token_item(&token(None).stored());
    assert!(!item.contains_key(attr::ADMIT_DOMAIN));
    let read = token_from(&item, &id());
    assert_eq!(read.as_ref().map(|token| token.admit_domain()), Ok(None));
}

#[test]
fn a_token_item_whose_admit_domain_is_not_a_text_domain_is_malformed() {
    for value in refused() {
        let mut item = token_item(&token(None).stored());
        item.insert(attr::ADMIT_DOMAIN.to_owned(), value);
        assert_eq!(
            token_from(&item, &id()).map(|_| ()),
            Err(Malformed(ItemKind::Token))
        );
    }
}

#[test]
fn a_code_whose_used_by_does_not_parse_is_malformed() {
    let mut item = code_item(&code(None));
    item.insert(attr::USED_BY.to_owned(), text("not a mark"));
    assert_eq!(code_from(&item).map(|_| ()), Err(Malformed(ItemKind::Code)));
}

#[test]
fn a_code_spent_by_a_use_reads_the_mark_that_use_wrote() {
    let mark = crate::dynamodb::items::Rev::from_bytes([3; 16]);
    let mut item = code_item(&code(None));
    item.insert(attr::USED_BY.to_owned(), text(mark.as_str()));
    assert_eq!(code_from(&item).map(|held| held.used_by), Ok(Some(mark)));
}
