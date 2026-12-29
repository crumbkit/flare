//! The algorithms a proxy may sign its tokens with, and the keys of its
//! key set that they use.

use super::config::ProxyConfigError;
use crate::keys::KeyRule;

/// An algorithm a proxy may sign its tokens with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProxyAlgorithm {
    /// RSASSA-PKCS1-v1_5 with SHA-256.
    Rs256,
    /// ECDSA on P-256 with SHA-256.
    Es256,
}

impl std::str::FromStr for ProxyAlgorithm {
    type Err = ProxyConfigError;

    /// Admits `RS256` and `ES256`, exactly as written.
    fn from_str(text: &str) -> Result<Self, ProxyConfigError> {
        match text {
            "RS256" => Ok(Self::Rs256),
            "ES256" => Ok(Self::Es256),
            _ => Err(ProxyConfigError::Algorithm),
        }
    }
}
flare_core::try_from_str!(ProxyAlgorithm);

/// The algorithms a token's header may name: RS256, ES256 or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyAlgorithms {
    rs256: bool,
    es256: bool,
}

impl ProxyAlgorithms {
    /// The algorithms listed. A repeated one counts once.
    ///
    /// # Errors
    ///
    /// Returns [`ProxyConfigError::Algorithm`] when the list is empty.
    pub fn new(listed: &[ProxyAlgorithm]) -> Result<Self, ProxyConfigError> {
        if listed.is_empty() {
            return Err(ProxyConfigError::Algorithm);
        }
        Ok(Self {
            rs256: listed.contains(&ProxyAlgorithm::Rs256),
            es256: listed.contains(&ProxyAlgorithm::Es256),
        })
    }

    /// Whether `algorithm` is one of these.
    #[must_use]
    pub const fn lists(&self, algorithm: ProxyAlgorithm) -> bool {
        match algorithm {
            ProxyAlgorithm::Rs256 => self.rs256,
            ProxyAlgorithm::Es256 => self.es256,
        }
    }

    /// The keys of the key set that these algorithms use, at most 20.
    pub(crate) fn key_rule(self) -> KeyRule {
        KeyRule {
            rs256: self.rs256,
            es256: self.es256,
            max_keys: Some(MAX_KEYS),
            keeps_held_keys: true,
        }
    }
}

/// The most keys the proxy's key set may hold.
const MAX_KEYS: usize = 20;

#[cfg(test)]
mod tests;
