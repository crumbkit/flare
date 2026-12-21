//! The clap value parser that builds one of flare-core's typed names, such
//! as a comment key or a team name, from the command line. clap refuses a
//! malformed value naming its argument, with exit code 2, before flare
//! signs in or sends a request.

use flare_core::ParseError;

/// Parses `text` as `T`, for an argument's `value_parser`.
pub(super) fn typed<T>(text: &str) -> Result<T, ParseError>
where
    T: for<'text> TryFrom<&'text str, Error = ParseError>,
{
    T::try_from(text)
}
