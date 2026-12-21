use super::{Classified, Failure, Reason, classify};
use crate::dynamodb::retry::{Busy, Resend};
use crate::dynamodb::transact::ItemRole;
use aws_sdk_dynamodb::types::AttributeValue;
use std::collections::HashMap;

const GRANT_ROLES: [ItemRole; 4] = [
    ItemRole::AdminCheck,
    ItemRole::GrantItem,
    ItemRole::GranteeEntry,
    ItemRole::GrantCount,
];

fn reason(code: &str) -> Reason {
    Reason {
        code: Some(code.to_owned()),
        old: None,
    }
}

fn failed_with_old(role: &str) -> Reason {
    let item = HashMap::from([("role".to_owned(), AttributeValue::S(role.to_owned()))]);
    Reason {
        code: Some("ConditionalCheckFailed".to_owned()),
        old: Some(item),
    }
}

fn cancelled(codes: [&str; 4]) -> Failure {
    Failure::Cancelled(codes.map(reason).to_vec())
}

#[test]
fn a_failed_admin_check_comes_before_a_failed_grant_item_and_count() {
    let failure = cancelled([
        "ConditionalCheckFailed",
        "ConditionalCheckFailed",
        "None",
        "ConditionalCheckFailed",
    ]);
    assert!(matches!(
        classify(&GRANT_ROLES, failure),
        Classified::Conflict {
            role: ItemRole::AdminCheck,
            ..
        }
    ));
}

#[test]
fn a_failed_grant_item_comes_before_a_failed_count_and_keeps_its_old_item() {
    let failure = Failure::Cancelled(vec![
        reason("None"),
        failed_with_old("admin"),
        reason("None"),
        reason("ConditionalCheckFailed"),
    ]);
    let Classified::Conflict { role, old } = classify(&GRANT_ROLES, failure) else {
        panic!("a failed grant item is a conflict");
    };
    assert_eq!(role, ItemRole::GrantItem);
    assert_eq!(
        old.and_then(|item| item.get("role").cloned()),
        Some(AttributeValue::S("admin".to_owned()))
    );
}

#[test]
fn a_failed_count_alone_is_a_conflict_on_the_count() {
    let failure = cancelled(["None", "None", "None", "ConditionalCheckFailed"]);
    assert!(matches!(
        classify(&GRANT_ROLES, failure),
        Classified::Conflict {
            role: ItemRole::GrantCount,
            old: None
        }
    ));
}

#[test]
fn a_condition_failure_comes_before_a_transaction_conflict() {
    let failure = cancelled([
        "TransactionConflict",
        "None",
        "None",
        "ConditionalCheckFailed",
    ]);
    assert!(matches!(
        classify(&GRANT_ROLES, failure),
        Classified::Conflict {
            role: ItemRole::GrantCount,
            ..
        }
    ));
}

#[test]
fn a_conflict_or_a_throttle_is_busy_and_a_throttle_comes_before_a_conflict() {
    for (first, second, busy) in [
        ("None", "TransactionConflict", Busy::Conflict),
        ("None", "ThrottlingError", Busy::Throttled),
        ("None", "ProvisionedThroughputExceeded", Busy::Throttled),
        ("TransactionConflict", "ThrottlingError", Busy::Throttled),
        ("ThrottlingError", "TransactionConflict", Busy::Throttled),
    ] {
        let failure = cancelled([first, second, "None", "None"]);
        assert_eq!(classify(&GRANT_ROLES, failure), Classified::Busy(busy));
    }
    assert_eq!(
        classify(&GRANT_ROLES, Failure::Throttled),
        Classified::Busy(Busy::Throttled)
    );
}

#[test]
fn a_transaction_in_progress_a_lost_answer_or_a_server_error_is_an_unknown_outcome() {
    for (failure, resend) in [
        (Failure::InProgress, Resend::Soon),
        (Failure::Lost, Resend::AfterGap),
        (Failure::Disconnected, Resend::Soon),
        (Failure::ServerError, Resend::Soon),
    ] {
        assert_eq!(classify(&GRANT_ROLES, failure), Classified::Unknown(resend));
    }
}

#[test]
fn any_other_reason_is_unavailable_and_names_its_code() {
    let failure = cancelled(["None", "ValidationError", "None", "None"]);
    assert_eq!(
        classify(&GRANT_ROLES, failure),
        Classified::Unavailable("ValidationError".to_owned())
    );
    assert_eq!(
        classify(
            &GRANT_ROLES,
            Failure::Refused("ResourceNotFoundException".to_owned())
        ),
        Classified::Unavailable("ResourceNotFoundException".to_owned())
    );
}

#[test]
fn reasons_that_do_not_match_the_items_are_unavailable() {
    let failure = Failure::Cancelled(vec![reason("ConditionalCheckFailed")]);
    assert!(matches!(
        classify(&GRANT_ROLES, failure),
        Classified::Unavailable(_)
    ));
}

#[test]
fn a_cancellation_with_no_failed_reason_is_unavailable() {
    let failure = cancelled(["None", "None", "None", "None"]);
    assert!(matches!(
        classify(&GRANT_ROLES, failure),
        Classified::Unavailable(_)
    ));
}

#[test]
fn a_failed_condition_is_read_by_the_store_with_its_role_and_old_item() {
    let old: HashMap<String, AttributeValue> =
        HashMap::from([("role".to_owned(), AttributeValue::S("admin".to_owned()))]);
    let failed = Classified::Conflict {
        role: ItemRole::GrantItem,
        old: Some(old.clone()),
    };
    let sent: crate::dynamodb::retry::Sent<(), &str> = failed.sent(|role, held| {
        assert_eq!(role, ItemRole::GrantItem);
        assert_eq!(held, Some(old));
        crate::dynamodb::retry::Sent::Refused("changed")
    });
    assert_eq!(sent, crate::dynamodb::retry::Sent::Refused("changed"));
}

#[test]
fn a_busy_unknown_or_unavailable_failure_answers_the_loop_without_the_store() {
    use crate::dynamodb::retry::Sent;
    let cases = [
        (
            Classified::Busy(Busy::Throttled),
            Sent::Busy(Busy::Throttled),
        ),
        (Classified::Busy(Busy::Conflict), Sent::Busy(Busy::Conflict)),
        (
            Classified::Unknown(Resend::Soon),
            Sent::Unknown(Resend::Soon),
        ),
        (
            Classified::Unknown(Resend::AfterGap),
            Sent::Unknown(Resend::AfterGap),
        ),
        (Classified::Unavailable("x".to_owned()), Sent::Unavailable),
    ];
    for (failed, expected) in cases {
        let sent: Sent<(), ()> = failed.sent(|_, _| panic!("no condition failed"));
        assert_eq!(sent, expected);
    }
}
