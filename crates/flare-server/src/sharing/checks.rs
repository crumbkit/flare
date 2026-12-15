//! The checks that a create and a new version apply to their body before
//! any store call. The `flare share --dry-run` command calls the same
//! functions, so a dry run refuses what the server would refuse.

use super::convert::content_error;
use flare_contract::{ApiCode, Format, ShareRequest, VersionRequest};
use flare_core::{DocumentText, MAX_HTML, ShareTitle};

/// Why a share's body fails the checks of [`check_share`] or
/// [`check_version`]: the code the API answers with, and its detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyRefused {
    /// The code, such as `flare::shares::too_large`.
    pub code: ApiCode,
    /// What is wrong, when the code alone does not say.
    pub detail: Option<String>,
}

/// The checks a create applies to its body before any store call: the
/// format, then the title, then the content.
///
/// # Errors
///
/// Returns `flare::html::needs_form` for HTML,
/// `flare::shares::too_large` for content over 256 KiB, and
/// `flare::shares::invalid` with a detail for any other title or content
/// that its type refuses.
pub fn check_share(request: &ShareRequest) -> Result<(ShareTitle, DocumentText), BodyRefused> {
    served(request.format)?;
    let title = ShareTitle::try_from(request.title.as_str()).map_err(|e| content_error(&e))?;
    let text = DocumentText::try_from(request.content.as_str()).map_err(|e| content_error(&e))?;
    Ok((title, text))
}

/// The checks a new version applies to its body before any store call:
/// the format, then the content.
///
/// # Errors
///
/// Returns the refusals of [`check_share`] other than the title's.
pub fn check_version(request: &VersionRequest) -> Result<DocumentText, BodyRefused> {
    served(request.format)?;
    DocumentText::try_from(request.content.as_str()).map_err(|e| content_error(&e))
}

/// Refuses a format that a JSON body cannot carry: an HTML share is sent as
/// a multipart form with its file in the `html` part.
fn served(format: Format) -> Result<(), BodyRefused> {
    match format {
        Format::Markdown => Ok(()),
        Format::Html => Err(BodyRefused {
            code: ApiCode::HtmlNeedsForm,
            detail: None,
        }),
    }
}

/// The checks an HTML file passes before any store call: it is not empty,
/// at most [`MAX_HTML`] bytes and valid UTF-8, in that order. The server
/// stores its bytes unchanged.
///
/// # Errors
///
/// Returns `flare::shares::invalid` for an empty file,
/// `flare::html::too_large` for a file over 4 MiB and `flare::html::not_utf8`
/// for any other text encoding.
pub fn check_html(bytes: &[u8]) -> Result<(), BodyRefused> {
    let refused = |code, detail: Option<&str>| BodyRefused {
        code,
        detail: detail.map(str::to_owned),
    };
    if bytes.is_empty() {
        return Err(refused(
            ApiCode::ShareInvalid,
            Some("the HTML file is empty"),
        ));
    }
    if bytes.len() > MAX_HTML {
        return Err(refused(ApiCode::HtmlTooLarge, None));
    }
    match std::str::from_utf8(bytes) {
        Ok(_) => Ok(()),
        Err(error) => Err(BodyRefused {
            code: ApiCode::HtmlNotUtf8,
            detail: Some(format!(
                "the file is not UTF-8 after byte {}",
                error.valid_up_to()
            )),
        }),
    }
}

/// The checks a create of an HTML share applies before any store call: the
/// share part says `html` with no content, then the title, then the file.
///
/// # Errors
///
/// Returns the refusals of [`check_html`] and the title's of
/// [`check_share`].
pub fn check_html_share(request: &ShareRequest, bytes: &[u8]) -> Result<ShareTitle, BodyRefused> {
    check_html_part(request.format, &request.content)?;
    let title = ShareTitle::try_from(request.title.as_str()).map_err(|e| content_error(&e))?;
    check_html(bytes)?;
    Ok(title)
}

/// The checks a new HTML version applies before any store call.
///
/// # Errors
///
/// Returns the refusals of [`check_html`].
pub fn check_html_version(request: &VersionRequest, bytes: &[u8]) -> Result<(), BodyRefused> {
    check_html_part(request.format, &request.content)?;
    check_html(bytes)
}

/// The share part of an HTML form says `html` and holds no Markdown.
fn check_html_part(format: Format, content: &str) -> Result<(), BodyRefused> {
    if format == Format::Html && content.is_empty() {
        return Ok(());
    }
    Err(BodyRefused {
        code: ApiCode::BadBody,
        detail: Some(
            "a form with an html part names the format html and an empty content".to_owned(),
        ),
    })
}
