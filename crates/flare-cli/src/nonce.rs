//! A random nonce: 16 bytes from the operating system's random source, as
//! 32 lower-case hex digits. `flare login` sends one to the server, and a
//! new comment gets one as its key when the caller names none.

use aws_lc_rs::rand;

#[cfg(test)]
mod tests;

/// A nonce of 32 lower-case hex digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Nonce(String);

impl Nonce {
    /// A new nonce of 32 random hex digits.
    ///
    /// # Errors
    ///
    /// Returns [`NonceError::NoRandomness`] when the operating system gives
    /// no random bytes.
    pub(crate) fn new() -> Result<Self, NonceError> {
        let mut bytes = [0_u8; 16];
        rand::fill(&mut bytes).map_err(|_| NonceError::NoRandomness)?;
        Ok(Self(hex(&bytes)))
    }

    /// The nonce as text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why no nonce was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NonceError {
    /// The operating system gave no random bytes.
    #[error("the operating system gave no random bytes")]
    NoRandomness,
}

/// `bytes` as lower-case hex.
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        for nibble in [byte >> 4, byte & 0x0f] {
            text.push(char::from(
                DIGITS.get(usize::from(nibble)).copied().unwrap_or(b'0'),
            ));
        }
    }
    text
}
