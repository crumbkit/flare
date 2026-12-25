//! Reading a file within a limit. Every file the flare command reads in
//! whole, other than the saved login and the other state files that
//! `login/saved.rs` reads, is read here (BASE-34).
//!
//! [`bytes`] and [`text`] read at most the limit and refuse a longer file
//! with [`Error::Longer`]. [`up_to`] reads at most the limit and one byte
//! more, for a caller whose own check of the bytes refuses a longer file
//! with its own words.

use std::io::Read as _;
use std::path::Path;

/// Why a bounded read failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    /// The file could not be opened or read. A missing file keeps the
    /// `NotFound` kind.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The file holds more than `limit` bytes.
    #[error("it is longer than {limit} bytes")]
    Longer {
        /// The most bytes the read takes.
        limit: u64,
    },
}

/// The bytes of the file at `path`: at most `limit` and one byte more, so
/// that the caller sees a longer file as longer.
///
/// # Errors
///
/// Returns the error of opening or reading the file.
pub(crate) fn up_to(path: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The bytes of the file at `path`, which holds at most `limit` bytes.
///
/// # Errors
///
/// Returns [`Error::Io`] when the file cannot be read, and
/// [`Error::Longer`] for a file of more than `limit` bytes.
pub(crate) fn bytes(path: &Path, limit: u64) -> Result<Vec<u8>, Error> {
    let bytes = up_to(path, limit)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err(Error::Longer { limit });
    }
    Ok(bytes)
}

/// The UTF-8 text of the file at `path`, which holds at most `limit`
/// bytes.
///
/// # Errors
///
/// Returns the errors of [`bytes`], and [`Error::Io`] of the kind
/// `InvalidData` for text that is not UTF-8.
pub(crate) fn text(path: &Path, limit: u64) -> Result<String, Error> {
    String::from_utf8(bytes(path, limit)?).map_err(|_| {
        Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        ))
    })
}

#[cfg(test)]
mod tests;
