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
use serde::Deserialize;
use serde::de::IgnoredAny;

/// `hosted.usage` as the file gives it. Any other value is kept as
/// [`UsageSection::Other`], so the refusal names the key in flare's own
/// words and repeats no value.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum UsageSection {
    /// `{"readers": ...}`.
    Readers(ReadersSection),
    /// Anything else.
    Other(IgnoredAny),
}

/// `{"readers": ...}`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReadersSection {
    readers: Readers,
}

/// Who may see the usage page, as the file names them.
#[derive(Deserialize)]
enum Readers {
    /// Everyone who can sign in.
    #[serde(rename = "signed in")]
    SignedIn,
    /// The people that `hosted.admins` lists.
    #[serde(rename = "admins")]
    Admins,
}

/// `hosted.admins` as the file gives it: a list of texts, or anything
/// else, which is refused naming the key.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum AdminsSection {
    /// A list of texts.
    List(Vec<String>),
    /// Anything else.
    Other(IgnoredAny),
}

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
        UsageSection::Readers(ReadersSection { readers }) => Some(readers),
        UsageSection::Other(_) => None,
    };
    match (readers, admins) {
        (Some(Readers::SignedIn), _) if anyone => Err(
            "hosted.usage readers \"signed in\" would show the usage page to anyone, because admit is anyone; set readers to \"admins\"."
                .to_owned(),
        ),
        (Some(Readers::SignedIn), _) => Ok(Some(Box::new(UsageReaders::SignedIn))),
        (Some(Readers::Admins), Some(admins)) => Ok(Some(Box::new(UsageReaders::Admins(admins)))),
        (Some(Readers::Admins), None) => Err(
            "hosted.usage with readers \"admins\" needs hosted.admins, the people who may see the usage page"
                .to_owned(),
        ),
        (None, _) => Err(
            "hosted.usage must be {\"readers\": \"signed in\"} or {\"readers\": \"admins\"}"
                .to_owned(),
        ),
    }
}

/// The admins that `section` lists.
fn admins_from(section: &AdminsSection, kind: IdentityKind) -> Result<Vec<Person>, String> {
    let shape = match kind {
        IdentityKind::Email => "an email address such as \"ana@example.com\"",
        IdentityKind::Username => "a username such as \"ana\"",
    };
    let bad = || format!("hosted.admins must be a list of 1 to {MAX_ADMINS} people, each {shape}");
    let AdminsSection::List(entries) = section else {
        return Err(bad());
    };
    if entries.is_empty() || entries.len() > MAX_ADMINS {
        return Err(bad());
    }
    entries
        .iter()
        .map(|entry| kind.person(entry.as_str()).map_err(|_| bad()))
        .collect()
}

#[cfg(test)]
mod tests;
