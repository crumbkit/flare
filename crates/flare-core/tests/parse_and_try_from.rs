//! Every text type of flare-core parses through `FromStr`, and its
//! `TryFrom<&str>` gives the same result.
#![cfg(test)]

use flare_core::{Email, ParseError, Person, ShareId};

/// Checks that `str::parse` and `TryFrom<&str>` agree on each text.
fn agree<T>(texts: &[&str])
where
    T: std::str::FromStr<Err = ParseError>
        + for<'a> TryFrom<&'a str, Error = ParseError>
        + PartialEq
        + std::fmt::Debug,
{
    for &text in texts {
        assert_eq!(text.parse::<T>(), T::try_from(text), "{text:?}");
    }
}

#[test]
fn an_email_a_person_and_a_share_id_parse_as_they_convert_from_a_str() {
    let texts = [
        "alice@example.com",
        "Alice",
        "",
        "a,b@x.com",
        "team:x",
        "no space",
    ];
    agree::<Email>(&texts);
    agree::<Person>(&texts);
    agree::<ShareId>(&texts);
}
