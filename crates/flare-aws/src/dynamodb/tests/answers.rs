//! A table of what every store answers to each way a write can fail, and
//! to each answer of the retry loop, kept in `answers.txt` so a change to
//! how a store reads a failure shows in its diff.

use crate::dynamodb::cancel::Classified;
use crate::dynamodb::items::{Item, attr, text};
use crate::dynamodb::retry::{Busy, Final, Resend, Sent};
use crate::dynamodb::transact::ItemRole;
use crate::dynamodb::{
    access, comments, cursors, grants, identity, recipients, responses, sealing, seen, sessions,
    shares, teams, teams_kind, tokens,
};
use flare_core::Role;
use std::fmt::{Debug, Write};

/// Every role an item of a transaction can have.
const ROLES: [ItemRole; 41] = [
    ItemRole::AdminCheck,
    ItemRole::GrantItem,
    ItemRole::ShareItem,
    ItemRole::CodeItem,
    ItemRole::CodeFence,
    ItemRole::SessionFence,
    ItemRole::TokenItem,
    ItemRole::PairItem,
    ItemRole::TeamItem,
    ItemRole::MemberItem,
    ItemRole::SessionGuard,
    ItemRole::SealingKeyItem,
    ItemRole::CommentItem,
    ItemRole::CommentPointer,
    ItemRole::CommentKeySlot,
    ItemRole::CursorItem,
    ItemRole::IndexMarker,
    ItemRole::IdentityMarker,
    ItemRole::TeamsMarker,
    ItemRole::SeenMarker,
    ItemRole::RecipientItem,
    ItemRole::AccessRequestItem,
    ItemRole::GrantCount,
    ItemRole::ShareCount,
    ItemRole::LabelSlot,
    ItemRole::OldToken,
    ItemRole::Sequence,
    ItemRole::OldSealingKey,
    ItemRole::OldSession,
    ItemRole::CommentCount,
    ItemRole::CommentAuthorCount,
    ItemRole::AccessRequestDay,
    ItemRole::CursorCount,
    ItemRole::EvictedRecipient,
    ItemRole::Version,
    ItemRole::OwnerEntry,
    ItemRole::GranteeEntry,
    ItemRole::LinkItem,
    ItemRole::SessionItem,
    ItemRole::SessionLink,
    ItemRole::CommentEvent,
    ItemRole::IndexEntry,
    ItemRole::AccessRequestEntry,
];

/// A grant item as a failed condition returns it: with `role`, or with
/// none.
fn grant_item(role: Option<&str>) -> Item {
    role.map(|role| (attr::ROLE.to_owned(), text(role)))
        .into_iter()
        .collect()
}

/// The old items a failed condition can come with: none, and each old
/// grant item that a grant reads.
fn olds() -> [(&'static str, Option<Item>); 4] {
    [
        ("", None),
        (", old admin", Some(grant_item(Some("admin")))),
        (", old reader", Some(grant_item(Some("reader")))),
        (", old without role", Some(grant_item(None))),
    ]
}

/// The failures other than a failed condition, with their labels.
fn others() -> Vec<(String, Classified)> {
    let mut others = Vec::new();
    for busy in [Busy::Conflict, Busy::Throttled] {
        others.push((format!("Busy({busy:?})"), Classified::Busy(busy)));
    }
    for resend in [Resend::Soon, Resend::AfterGap] {
        others.push((format!("Unknown({resend:?})"), Classified::Unknown(resend)));
    }
    others.push((
        "Unavailable".to_owned(),
        Classified::Unavailable("ValidationException".to_owned()),
    ));
    others
}

/// Writes `answers` under `name`, with the inputs that give one answer on
/// one line. The answer most inputs give comes last, as every other input.
fn write(table: &mut String, name: &str, answers: Vec<(String, String)>) {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (label, given) in answers {
        match groups.iter_mut().find(|(held, _)| *held == given) {
            Some((_, labels)) => labels.push(label),
            None => groups.push((given, vec![label])),
        }
    }
    let most = groups
        .iter()
        .enumerate()
        .max_by_key(|(at, (_, labels))| (labels.len(), usize::MAX - at))
        .map(|(at, _)| at);
    let most = most.map(|at| groups.remove(at));
    writeln!(table, "{name}").unwrap();
    for (given, labels) in groups {
        writeln!(table, "  {given} <- {}", labels.join(", ")).unwrap();
    }
    if let Some((given, _)) = most {
        writeln!(table, "  {given} <- every other input").unwrap();
    }
}

/// Writes what a send's reading of a failure gives for every failure. A
/// failed condition whose answer does not depend on the old item is one
/// input.
fn sends<T: Debug, R: Debug>(
    table: &mut String,
    name: &str,
    read: impl Fn(Classified) -> Sent<T, R>,
) {
    let mut answers = Vec::new();
    for role in ROLES {
        let given: Vec<(String, String)> = olds()
            .into_iter()
            .map(|(label, old)| {
                let answer = read(Classified::Conflict { role, old });
                (format!("Conflict({role:?}{label})"), format!("{answer:?}"))
            })
            .collect();
        if given.iter().all(|(_, answer)| *answer == given[0].1) {
            answers.push((format!("Conflict({role:?})"), given[0].1.clone()));
        } else {
            answers.extend(given);
        }
    }
    for (label, failure) in others() {
        answers.push((label, format!("{:?}", read(failure))));
    }
    write(table, name, answers);
}

/// Writes what a store gives for each answer of the loop.
fn finals<R: Debug + Copy>(
    table: &mut String,
    name: &str,
    refused: R,
    read: impl Fn(Final<(), R>) -> Result<(), R>,
) {
    let inputs = [
        ("Done".to_owned(), Final::Done(())),
        (format!("Refused({refused:?})"), Final::Refused(refused)),
        ("Unavailable".to_owned(), Final::Unavailable),
    ];
    let answers = inputs
        .into_iter()
        .map(|(label, answer)| (label, format!("{:?}", read(answer))))
        .collect();
    write(table, name, answers);
}

fn answers() -> String {
    let mut table = String::new();
    let t = &mut table;
    sends(t, "access::ask_failed", access::ask_failed);
    sends(t, "comments::add_failed", comments::add_failed::<()>);
    sends(t, "comments::change_failed", comments::change_failed::<()>);
    sends(t, "cursors::failed", cursors::failed::<()>);
    for expected in [None, Some(Role::Reader), Some(Role::Admin)] {
        for folded in [false, true] {
            let name = format!("grants::refusal(expected {expected:?}, folded {folded})");
            sends(t, &name, |failed| {
                grants::refusal::<()>(failed, expected, folded)
            });
        }
    }
    sends(t, "identity::failed", identity::failed::<()>);
    sends(
        t,
        "recipients::record_failed",
        recipients::record_failed::<()>,
    );
    sends(t, "recipients::forget_failed", recipients::forget_failed);
    sends(t, "responses::failed", responses::failed::<()>);
    sends(
        t,
        "responses::index::failed",
        responses::index::failed::<()>,
    );
    sends(t, "sealing::failed", sealing::failed::<()>);
    sends(t, "seen::failed", seen::failed::<()>);
    sends(t, "sessions::refusal", sessions::refusal::<()>);
    sends(t, "shares::create_failed", shares::create_failed::<()>);
    sends(t, "shares::publish_failed", shares::publish_failed::<()>);
    for creating in [false, true] {
        let name = format!("teams::refusal(creating {creating})");
        sends(t, &name, |failed| teams::refusal::<()>(failed, creating));
    }
    sends(t, "teams_kind::failed", teams_kind::failed::<()>);
    sends(t, "tokens::issue_failed", tokens::issue_failed::<()>);
    sends(t, "tokens::use_failed", tokens::use_failed::<()>);
    sends(t, "tokens::create_failed", tokens::create_failed::<()>);
    sends(t, "tokens::revoke_failed", tokens::revoke_failed::<()>);
    finals(
        t,
        "comments",
        flare_core::CommentStoreError::TooMany,
        |answer: Final<(), flare_core::CommentStoreError>| {
            answer.result(flare_core::CommentStoreError::Unavailable)
        },
    );
    finals(
        t,
        "grants",
        flare_core::GrantStoreError::TooMany,
        |answer: Final<(), flare_core::GrantStoreError>| {
            answer.result(flare_core::GrantStoreError::Unavailable)
        },
    );
    finals(
        t,
        "sessions",
        flare_core::SessionStoreError::Full,
        |answer: Final<(), flare_core::SessionStoreError>| {
            answer.result(flare_core::SessionStoreError::Unavailable)
        },
    );
    finals(
        t,
        "shares",
        flare_core::ShareStoreError::IdTaken,
        |answer: Final<(), flare_core::ShareStoreError>| {
            answer.result(flare_core::ShareStoreError::Unavailable)
        },
    );
    finals(
        t,
        "teams",
        flare_core::TeamStoreError::Taken,
        |answer: Final<(), flare_core::TeamStoreError>| {
            answer.result(flare_core::TeamStoreError::Unavailable)
        },
    );
    finals(
        t,
        "tokens",
        flare_core::TokenStoreError::Taken,
        |answer: Final<(), flare_core::TokenStoreError>| {
            answer.result(flare_core::TokenStoreError::Unavailable)
        },
    );
    table
}

#[test]
fn each_store_answers_each_classified_and_final_value_as_before() {
    let table = answers();
    assert!(
        table == include_str!("answers.txt"),
        "the stores' answers differ from answers.txt; they are now:\n{table}"
    );
}
