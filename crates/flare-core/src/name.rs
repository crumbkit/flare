//! The short validated names of pages, slots, fields and principals.

use crate::error::{ParseError, Subject};

/// Checks the length and the characters of a name.
fn check_name(
    subject: Subject,
    text: &str,
    max: usize,
    first_ok: fn(char) -> bool,
    rest_ok: fn(char) -> bool,
    rule: &'static str,
) -> Result<(), ParseError> {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return Err(ParseError::Empty { subject });
    };
    if text.len() > max {
        return Err(ParseError::TooLong { subject, max });
    }
    if first_ok(first) && chars.all(rest_ok) {
        Ok(())
    } else {
        Err(ParseError::Malformed { subject, rule })
    }
}

fn label_start(character: char) -> bool {
    character.is_ascii_lowercase() || character.is_ascii_digit()
}

fn label_rest(character: char) -> bool {
    label_start(character) || character == '-'
}

fn check_label(subject: Subject, text: &str) -> Result<(), ParseError> {
    check_name(
        subject,
        text,
        64,
        label_start,
        label_rest,
        "lower-case letters, digits and hyphens, starting with a letter or digit",
    )
}

fn check_page(text: &str) -> Result<(), ParseError> {
    check_label(Subject::PageName, text)
}

fn check_slot(text: &str) -> Result<(), ParseError> {
    check_name(
        Subject::SlotName,
        text,
        32,
        |character| character.is_ascii_lowercase(),
        |character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        },
        "lower-case letters, digits and underscores, starting with a letter",
    )
}

fn check_field(text: &str) -> Result<(), ParseError> {
    check_name(
        Subject::FieldName,
        text,
        64,
        |character| character != '$' && !character.is_control(),
        |character| !character.is_control(),
        "a name without control characters that does not start with a dollar sign",
    )
}

fn check_principal(text: &str) -> Result<(), ParseError> {
    check_name(
        Subject::PrincipalId,
        text,
        256,
        |character| character.is_ascii_graphic(),
        |character| character.is_ascii_graphic(),
        "printable ASCII without spaces",
    )
}

/// The name of a page: `[a-z0-9][a-z0-9-]{0,63}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageName(String);
crumbkit_value::text_type!(pub PageName, ParseError, check_page);

/// The name of a slot: `[a-z][a-z0-9_]{0,31}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotName(String);
crumbkit_value::text_type!(pub SlotName, ParseError, check_slot);

/// The name of a top-level record field: 1 to 64 bytes with no control
/// character that never start with `$`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldName(String);
crumbkit_value::text_type!(pub FieldName, ParseError, check_field);

/// The id of a principal: 1 to 256 printable ASCII bytes without spaces.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PrincipalId(String);
crumbkit_value::text_type!(pub PrincipalId, ParseError, check_principal);

impl PrincipalId {
    /// The id of a group, `team:<name>` or `everyone`, which the group's
    /// own type has already checked: at most 45 bytes of lowercase letters,
    /// digits, dashes and one colon.
    pub(crate) fn of_group(text: String) -> Self {
        Self(text)
    }
}

#[cfg(test)]
mod tests;
