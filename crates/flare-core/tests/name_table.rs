//! The input table of the four name types of flare-core: each row gives
//! the input and either acceptance or the exact refusal text. Every way
//! that builds a name from text gives the same result for each row.
#![cfg(test)]

use flare_core::{FieldName, PageName, ParseError, PrincipalId, SlotName};
use std::fmt::Display;

/// Checks each row through `TryFrom<&str>`, and that an accepted name
/// gives back its text through `as_str` and `Display`.
fn check<T>(rows: Vec<(String, Option<&'static str>)>, as_str: fn(&T) -> &str)
where
    T: for<'a> TryFrom<&'a str, Error = ParseError> + Display,
{
    let name = std::any::type_name::<T>();
    for (input, refusal) in rows {
        match (T::try_from(input.as_str()), refusal) {
            (Ok(value), None) => {
                assert_eq!(as_str(&value), input, "{name} as_str {input:?}");
                assert_eq!(value.to_string(), input, "{name} Display {input:?}");
            }
            (Err(error), Some(refusal)) => {
                assert_eq!(error.to_string(), refusal, "{name} {input:?}");
            }
            (Ok(_), Some(refusal)) => {
                panic!("{name} accepted {input:?}; the table says {refusal:?}")
            }
            (Err(error), None) => {
                panic!("{name} refused {input:?} with {error:?}; the table accepts it")
            }
        }
    }
}

#[test]
fn a_page_name_gives_each_row_of_its_table() {
    check(page_name_rows(), PageName::as_str);
}

#[test]
fn a_slot_name_gives_each_row_of_its_table() {
    check(slot_name_rows(), SlotName::as_str);
}

#[test]
fn a_field_name_gives_each_row_of_its_table() {
    check(field_name_rows(), FieldName::as_str);
}

#[test]
fn a_principal_id_gives_each_row_of_its_table() {
    check(principal_id_rows(), PrincipalId::as_str);
}

/// The refusal of a page name that breaks its spelling rule.
const PAGE_NAME_RULE: &str =
    "page name must be lower-case letters, digits and hyphens, starting with a letter or digit";

/// The refusal of a slot name that breaks its spelling rule.
const SLOT_NAME_RULE: &str =
    "slot name must be lower-case letters, digits and underscores, starting with a letter";

/// The refusal of a field name that breaks its spelling rule.
const FIELD_NAME_RULE: &str =
    "field name must be a name without control characters that does not start with a dollar sign";

/// The refusal of a principal id that breaks its spelling rule.
const PRINCIPAL_ID_RULE: &str = "principal id must be printable ASCII without spaces";

/// Every row of [`PageName`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn page_name_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some("page name is empty")),
        ("a".repeat(64), None),
        ("a".repeat(65), Some("page name is longer than 64 bytes")),
        ("a!b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a\"b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a#b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a$b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a%b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a&b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a'b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a(b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a)b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a*b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a+b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a,b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a-b".to_owned(), None),
        ("a.b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a/b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a:b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a;b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a<b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a=b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a>b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a?b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a@b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a[b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a\\b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a]b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a^b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a_b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a`b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a{b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a|b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a}b".to_owned(), Some(PAGE_NAME_RULE)),
        ("a~b".to_owned(), Some(PAGE_NAME_RULE)),
        ("Abc".to_owned(), Some(PAGE_NAME_RULE)),
        ("ABC".to_owned(), Some(PAGE_NAME_RULE)),
        ("\u{e9}".to_owned(), Some(PAGE_NAME_RULE)),
        ("caf\u{e9}".to_owned(), Some(PAGE_NAME_RULE)),
        ("\0".to_owned(), Some(PAGE_NAME_RULE)),
        ("a\0b".to_owned(), Some(PAGE_NAME_RULE)),
        ("-ab".to_owned(), Some(PAGE_NAME_RULE)),
        ("..".to_owned(), Some(PAGE_NAME_RULE)),
        ("../a".to_owned(), Some(PAGE_NAME_RULE)),
        ("...".to_owned(), Some(PAGE_NAME_RULE)),
    ]
}

/// Every row of [`SlotName`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn slot_name_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some("slot name is empty")),
        ("a".repeat(32), None),
        ("a".repeat(33), Some("slot name is longer than 32 bytes")),
        ("a!b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a\"b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a#b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a$b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a%b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a&b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a'b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a(b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a)b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a*b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a+b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a,b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a-b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a.b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a/b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a:b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a;b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a<b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a=b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a>b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a?b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a@b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a[b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a\\b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a]b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a^b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a_b".to_owned(), None),
        ("a`b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a{b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a|b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a}b".to_owned(), Some(SLOT_NAME_RULE)),
        ("a~b".to_owned(), Some(SLOT_NAME_RULE)),
        ("Abc".to_owned(), Some(SLOT_NAME_RULE)),
        ("ABC".to_owned(), Some(SLOT_NAME_RULE)),
        ("\u{e9}".to_owned(), Some(SLOT_NAME_RULE)),
        ("caf\u{e9}".to_owned(), Some(SLOT_NAME_RULE)),
        ("\0".to_owned(), Some(SLOT_NAME_RULE)),
        ("a\0b".to_owned(), Some(SLOT_NAME_RULE)),
        ("-ab".to_owned(), Some(SLOT_NAME_RULE)),
        ("..".to_owned(), Some(SLOT_NAME_RULE)),
        ("../a".to_owned(), Some(SLOT_NAME_RULE)),
        ("...".to_owned(), Some(SLOT_NAME_RULE)),
    ]
}

/// Every row of [`FieldName`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn field_name_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some("field name is empty")),
        ("f".repeat(64), None),
        ("f".repeat(65), Some("field name is longer than 64 bytes")),
        ("a!b".to_owned(), None),
        ("a\"b".to_owned(), None),
        ("a#b".to_owned(), None),
        ("a$b".to_owned(), None),
        ("a%b".to_owned(), None),
        ("a&b".to_owned(), None),
        ("a'b".to_owned(), None),
        ("a(b".to_owned(), None),
        ("a)b".to_owned(), None),
        ("a*b".to_owned(), None),
        ("a+b".to_owned(), None),
        ("a,b".to_owned(), None),
        ("a-b".to_owned(), None),
        ("a.b".to_owned(), None),
        ("a/b".to_owned(), None),
        ("a:b".to_owned(), None),
        ("a;b".to_owned(), None),
        ("a<b".to_owned(), None),
        ("a=b".to_owned(), None),
        ("a>b".to_owned(), None),
        ("a?b".to_owned(), None),
        ("a@b".to_owned(), None),
        ("a[b".to_owned(), None),
        ("a\\b".to_owned(), None),
        ("a]b".to_owned(), None),
        ("a^b".to_owned(), None),
        ("a_b".to_owned(), None),
        ("a`b".to_owned(), None),
        ("a{b".to_owned(), None),
        ("a|b".to_owned(), None),
        ("a}b".to_owned(), None),
        ("a~b".to_owned(), None),
        ("Abc".to_owned(), None),
        ("ABC".to_owned(), None),
        ("\u{e9}".to_owned(), None),
        ("caf\u{e9}".to_owned(), None),
        ("\0".to_owned(), Some(FIELD_NAME_RULE)),
        ("a\0b".to_owned(), Some(FIELD_NAME_RULE)),
        ("-ab".to_owned(), None),
        ("..".to_owned(), None),
        ("../a".to_owned(), None),
        ("...".to_owned(), None),
        ("$a".to_owned(), Some(FIELD_NAME_RULE)),
    ]
}

/// Every row of [`PrincipalId`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn principal_id_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some("principal id is empty")),
        ("p".repeat(256), None),
        (
            "p".repeat(257),
            Some("principal id is longer than 256 bytes"),
        ),
        ("a!b".to_owned(), None),
        ("a\"b".to_owned(), None),
        ("a#b".to_owned(), None),
        ("a$b".to_owned(), None),
        ("a%b".to_owned(), None),
        ("a&b".to_owned(), None),
        ("a'b".to_owned(), None),
        ("a(b".to_owned(), None),
        ("a)b".to_owned(), None),
        ("a*b".to_owned(), None),
        ("a+b".to_owned(), None),
        ("a,b".to_owned(), None),
        ("a-b".to_owned(), None),
        ("a.b".to_owned(), None),
        ("a/b".to_owned(), None),
        ("a:b".to_owned(), None),
        ("a;b".to_owned(), None),
        ("a<b".to_owned(), None),
        ("a=b".to_owned(), None),
        ("a>b".to_owned(), None),
        ("a?b".to_owned(), None),
        ("a@b".to_owned(), None),
        ("a[b".to_owned(), None),
        ("a\\b".to_owned(), None),
        ("a]b".to_owned(), None),
        ("a^b".to_owned(), None),
        ("a_b".to_owned(), None),
        ("a`b".to_owned(), None),
        ("a{b".to_owned(), None),
        ("a|b".to_owned(), None),
        ("a}b".to_owned(), None),
        ("a~b".to_owned(), None),
        ("Abc".to_owned(), None),
        ("ABC".to_owned(), None),
        ("\u{e9}".to_owned(), Some(PRINCIPAL_ID_RULE)),
        ("caf\u{e9}".to_owned(), Some(PRINCIPAL_ID_RULE)),
        ("\0".to_owned(), Some(PRINCIPAL_ID_RULE)),
        ("a\0b".to_owned(), Some(PRINCIPAL_ID_RULE)),
        ("-ab".to_owned(), None),
        ("..".to_owned(), None),
        ("../a".to_owned(), None),
        ("...".to_owned(), None),
    ]
}
