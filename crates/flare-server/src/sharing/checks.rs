//! The checks that a create and a new version apply to their body before
//! any store call. The `flare share --dry-run` command calls the same
//! functions, so a dry run refuses what the server would refuse.

use super::convert::content_error;
use flare_contract::{ApiCode, Format, ShareRequest, VersionRequest};
use flare_core::{DocumentText, FileId, HtmlFile, HtmlSize, ParseError, ShareTitle};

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

/// An HTML file that passed [`check_html`]: its bytes, held in `B`, and
/// their size, which the check proved is 1 to 4 MiB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedHtml<B> {
    bytes: B,
    size: HtmlSize,
}

impl<B> CheckedHtml<B> {
    /// The file's bytes.
    pub fn bytes(&self) -> &B {
        &self.bytes
    }

    /// The content of a version whose file is stored as `file`. The size
    /// is the one the check proved, so nothing is checked again.
    #[must_use]
    pub fn stored_as(&self, file: FileId) -> HtmlFile {
        HtmlFile::sized(file, self.size)
    }
}

/// The checks an HTML file passes before any store call: it is not empty,
/// at most [`MAX_HTML`](flare_core::MAX_HTML) bytes and valid UTF-8, in
/// that order. The server stores its bytes unchanged.
///
/// # Errors
///
/// Returns `flare::shares::invalid` for an empty file,
/// `flare::html::too_large` for a file over 4 MiB and `flare::html::not_utf8`
/// for any other text encoding.
pub fn check_html<B: AsRef<[u8]>>(bytes: B) -> Result<CheckedHtml<B>, BodyRefused> {
    let text = bytes.as_ref();
    let size = HtmlSize::new(text.len()).map_err(|error| match error {
        ParseError::Empty { .. } => BodyRefused {
            code: ApiCode::ShareInvalid,
            detail: Some("the HTML file is empty".to_owned()),
        },
        _ => BodyRefused {
            code: ApiCode::HtmlTooLarge,
            detail: None,
        },
    })?;
    if let Err(error) = std::str::from_utf8(text) {
        return Err(BodyRefused {
            code: ApiCode::HtmlNotUtf8,
            detail: Some(format!(
                "the file is not UTF-8 after byte {}",
                error.valid_up_to()
            )),
        });
    }
    Ok(CheckedHtml { bytes, size })
}

/// The checks a create of an HTML share applies before any store call: the
/// share part says `html` with no content, then the title, then the file.
///
/// # Errors
///
/// Returns the refusals of [`check_html`] and the title's of
/// [`check_share`].
pub fn check_html_share<B: AsRef<[u8]>>(
    request: &ShareRequest,
    bytes: B,
) -> Result<(ShareTitle, CheckedHtml<B>), BodyRefused> {
    check_html_part(request.format, &request.content)?;
    let title = ShareTitle::try_from(request.title.as_str()).map_err(|e| content_error(&e))?;
    Ok((title, check_html(bytes)?))
}

/// The checks a new HTML version applies before any store call.
///
/// # Errors
///
/// Returns the refusals of [`check_html`].
pub fn check_html_version<B: AsRef<[u8]>>(
    request: &VersionRequest,
    bytes: B,
) -> Result<CheckedHtml<B>, BodyRefused> {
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
