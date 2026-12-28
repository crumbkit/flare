use super::guarded;
use crate::dynamodb::items::{attr, text};
use crate::dynamodb::keys::Key;
use crate::dynamodb::transact::key_map;
use crate::dynamodb::transact::{ItemRole, Transaction, put};
use flare_core::ShareId;

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn one_put() -> Transaction {
    let mut item = key_map(&Key::seen(
        &flare_core::PersonId::try_from("ana@example.com").unwrap(),
        &id(1),
    ));
    item.insert(attr::POSITION.to_owned(), text("1"));
    let mut transaction = Transaction::default();
    transaction.push(ItemRole::SeenMarker, put("t", item, None).unwrap());
    transaction
}

#[test]
fn a_guarded_transaction_checks_each_share_once_before_its_own_items() {
    let guarded = guarded("t", &[&id(1), &id(2), &id(1)], one_put()).unwrap();
    assert_eq!(
        guarded.roles,
        vec![
            ItemRole::LiveShare,
            ItemRole::LiveShare,
            ItemRole::SeenMarker
        ]
    );
    let check = guarded.items[0].condition_check().unwrap();
    assert_eq!(
        check.condition_expression(),
        "attribute_exists(pk) AND attribute_not_exists(#d)"
    );
    assert_eq!(
        check
            .expression_attribute_names()
            .unwrap()
            .get("#d")
            .map(String::as_str),
        Some("deleting")
    );
    let pk = check.key().get("pk").unwrap().as_s().unwrap();
    assert_eq!(pk, &format!("SHARE#{}", id(1).as_str()));
    assert_eq!(check.key().get("sk").unwrap().as_s().unwrap(), "META");
}
