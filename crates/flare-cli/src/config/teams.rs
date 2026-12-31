//! `hosted.teams`, which says where the share API's teams come from.
//!
//! Left out, or `"stored"`, flare keeps the teams in its own table, and
//! people create and change them with `flare teams`. `{"file": "<path>"}`
//! reads them from a teams document at an absolute path, and
//! `{"object": "teams/<name>"}` reads it from that object in the stores
//! bucket. The deployment's own sync job writes the document, such as from
//! its directory, and flare only reads it: every team change then answers
//! `flare::teams::managed_elsewhere`.

use super::object::Object;
use flare_aws::TeamsObjectKey;
use serde::Deserialize;
use serde::de::IgnoredAny;
use std::path::PathBuf;

/// `hosted.teams` as the file gives it. Any other value is kept as
/// [`TeamsSection::Other`], so the refusal names the key in flare's own
/// words and repeats no value.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum TeamsSection {
    /// `"stored"`.
    Stored(StoredWord),
    /// `{"file": "<path>"}`.
    File(Object<FileSection>),
    /// `{"object": "teams/<name>"}`.
    Object(Object<ObjectSection>),
    /// Anything else.
    Other(IgnoredAny),
}

/// The word `"stored"`.
#[derive(Deserialize)]
pub(crate) enum StoredWord {
    #[serde(rename = "stored")]
    Stored,
}

/// `{"file": "<path>"}`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileSection {
    file: String,
}

/// `{"object": "teams/<name>"}`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ObjectSection {
    object: String,
}

/// Where the share API's teams come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TeamsSource {
    /// flare's own table.
    Stored,
    /// The teams document at this absolute path.
    File(PathBuf),
    /// The teams document at this key of the stores bucket.
    Object(TeamsObjectKey),
}

/// The source that `section`, the value of `hosted.teams`, names.
///
/// # Errors
///
/// Returns the refusal, naming `hosted.teams`.
pub(crate) fn teams(section: Option<&TeamsSection>) -> Result<TeamsSource, String> {
    match section {
        None | Some(TeamsSection::Stored(StoredWord::Stored)) => Ok(TeamsSource::Stored),
        Some(TeamsSection::File(Object(FileSection { file }))) => {
            let path = PathBuf::from(file);
            if path.is_absolute() {
                Ok(TeamsSource::File(path))
            } else {
                Err("hosted.teams.file must be an absolute path".to_owned())
            }
        }
        Some(TeamsSection::Object(Object(ObjectSection { object }))) => {
            TeamsObjectKey::try_from(object.as_str())
                .map(TeamsSource::Object)
                .map_err(|error| format!("hosted.teams.object is not valid: {error}"))
        }
        Some(TeamsSection::Other(_)) => Err(
            "hosted.teams must be \"stored\", {\"file\": \"<absolute path>\"} or {\"object\": \"teams/<name>\"}, where the object is in the stores bucket".to_owned(),
        ),
    }
}
