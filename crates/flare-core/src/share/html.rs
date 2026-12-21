//! The content of an uploaded HTML share: one file in the file store.

use crate::error::{ParseError, Subject};
use crate::file::FileId;

/// The longest HTML file, in bytes: 4 MiB, which equals
/// [`MAX_UPLOAD_BYTES`](crate::MAX_UPLOAD_BYTES). The file is stored in the
/// file store, because a table item holds at most 400 KB, and a 4 MiB page
/// fits under the 6 MB reply that Lambda behind API Gateway sends.
pub const MAX_HTML: usize = 4 * 1024 * 1024;

/// The size of an HTML file that passed its check: 1 to [`MAX_HTML`]
/// bytes. A caller that checks a file once keeps this value, so building
/// the [`HtmlFile`] with [`HtmlFile::sized`] checks nothing again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HtmlSize(u32);

impl HtmlSize {
    /// The size of a file of `size` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::Empty`] for 0 bytes and [`ParseError::TooLong`]
    /// for more than [`MAX_HTML`].
    pub fn new(size: usize) -> Result<Self, ParseError> {
        let subject = Subject::HtmlFile;
        if size == 0 {
            return Err(ParseError::Empty { subject });
        }
        u32::try_from(size)
            .ok()
            .filter(|size| usize::try_from(*size).is_ok_and(|size| size <= MAX_HTML))
            .map(Self)
            .ok_or(ParseError::TooLong {
                subject,
                max: MAX_HTML,
            })
    }

    /// The size in bytes.
    #[must_use]
    pub fn get(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// The HTML file that one version of an `html` share holds: the id of the
/// stored file, which holds the bytes as uploaded, and its size in bytes
/// (1 to [`MAX_HTML`]). Nothing in this type reads or rewrites the bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HtmlFile {
    file: FileId,
    size: HtmlSize,
}

impl HtmlFile {
    /// The file `file` of `size` bytes.
    ///
    /// # Errors
    ///
    /// Returns the refusals of [`HtmlSize::new`].
    pub fn new(file: FileId, size: usize) -> Result<Self, ParseError> {
        HtmlSize::new(size).map(|size| Self::sized(file, size))
    }

    /// The file `file` of a size that has passed its check.
    #[must_use]
    pub fn sized(file: FileId, size: HtmlSize) -> Self {
        Self { file, size }
    }

    /// The stored file.
    #[must_use]
    pub fn file(&self) -> &FileId {
        &self.file
    }

    /// The file's size in bytes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.size.get()
    }
}
