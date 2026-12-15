//! `hosted.usage` and `hosted.admins`, which turn the usage page on.
//!
//! `hosted.usage` is `{"readers": "signed in"}`, which opens the page to
//! everyone who can sign in, or `{"readers": "admins"}`, which opens it
//! only to the people `hosted.admins` lists. Left out, the page is off and
//! `GET /flare/usage` answers the not-found page of any unknown path. The
//! page counts the stores, so it needs `hosted.stores`. An admit rule of
//! anyone admits every verified account, so on such a site the page needs
//! `"admins"`, as the share API there needs `hosted.creators` written out.
//!
//! `hosted.admins` lists the site's admins, 1 to 100 people of the
//! deployment's identifier kind: addresses under the email kind and
//! usernames under the username kind.

use super::HostedSection;
use flare_core::{IdentityKind, Person};
use flare_server::{MAX_ADMINS, UsageReaders};
use serde_json::Value;

/// The readers that the hosted section's `usage` names, checking its
/// `admins` as people of `kind`, for an admit rule that admits anyone when
/// `anyone` is set. `None` when the page is off.
///
/// # Errors
///
/// Returns the refusal, naming the key. No refusal repeats a value.
pub(super) fn usage(
    section: &HostedSection,
    anyone: bool,
    kind: IdentityKind,
) -> Result<Option<Box<UsageReaders>>, String> {
    let admins = section
        .admins
        .as_ref()
        .map(|value| admins_from(value, kind))
        .transpose()?;
    let Some(usage) = &section.usage else {
        return Ok(None);
    };
    if section.stores.is_none() {
        return Err(
            "hosted.usage needs hosted.stores, the table and bucket whose contents the usage page counts"
                .to_owned(),
        );
    }
    let readers = match usage {
        Value::Object(map) if map.len() == 1 => map.get("readers").and_then(Value::as_str),
        _ => None,
    };
    match (readers, admins) {
        (Some("signed in"), _) if anyone => Err(
            "an admit rule of anyone needs hosted.usage readers \"admins\", the people hosted.admins lists, because readers \"signed in\" would open the usage page to everyone the rule admits"
                .to_owned(),
        ),
        (Some("signed in"), _) => Ok(Some(Box::new(UsageReaders::SignedIn))),
        (Some("admins"), Some(admins)) => Ok(Some(Box::new(UsageReaders::Admins(admins)))),
        (Some("admins"), None) => Err(
            "hosted.usage with readers \"admins\" needs hosted.admins, the people who may see the usage page"
                .to_owned(),
        ),
        _ => Err(
            "hosted.usage must be {\"readers\": \"signed in\"} or {\"readers\": \"admins\"}"
                .to_owned(),
        ),
    }
}

/// The admins that `value` lists.
fn admins_from(value: &Value, kind: IdentityKind) -> Result<Vec<Person>, String> {
    let shape = match kind {
        IdentityKind::Email => "an email address such as \"ana@example.com\"",
        IdentityKind::Username => "a username such as \"ana\"",
    };
    let bad = || format!("hosted.admins must be a list of 1 to {MAX_ADMINS} people, each {shape}");
    let Value::Array(entries) = value else {
        return Err(bad());
    };
    if entries.is_empty() || entries.len() > MAX_ADMINS {
        return Err(bad());
    }
    entries
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .and_then(|text| kind.person(text).ok())
                .ok_or_else(bad)
        })
        .collect()
}

#[cfg(test)]
mod tests;
