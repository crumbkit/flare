//! The bodies of the past recipient routes: `GET /api/recipients`, the
//! caller's own list of people they shared with, and
//! `DELETE /api/recipients/{person}`, which forgets one of them.

use crate::groups::Audience;
use crate::problem::SentCode;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One person the caller shared with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecipientEntry {
    /// The person's identifier on this deployment: an email address or a
    /// username.
    pub person: String,
    /// When the caller last shared a flare with them, in RFC 3339 UTC.
    pub last_shared: String,
    /// How many times the caller has shared a flare with them.
    pub shares: u32,
}

/// `GET /api/recipients`: the people in the caller's own list whose
/// identifier contains `q`, most recently shared first, then most shared.
/// The list holds at most 200 people, and an answer at most `limit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecipientList {
    /// The people, most recently shared first.
    pub items: Vec<RecipientEntry>,
}

/// The answer to `DELETE /api/recipients/{person}`. Forgetting a person
/// changes no grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecipientForgotten {
    /// The person's identifier.
    pub person: String,
    /// Whether the caller's list held them. A repeat answers false.
    pub forgotten: bool,
}

/// What the share's owner may choose about everyone signed in, which
/// `GET /api/grants/{id}` adds for the owner alone: an object tagged by
/// `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum EveryoneChoice {
    /// This deployment lets the owner grant the share to everyone signed
    /// in.
    Available {
        /// The audience an everyone grant would record: a mail domain,
        /// `admitted` for the deployment's email list, or `signed-in`.
        #[schemars(with = "Audience")]
        audience: String,
    },
    /// This deployment refuses an everyone grant.
    Refused {
        /// The code of the refusal that an everyone grant would get, such
        /// as `flare::grants::everyone_unbounded`.
        #[schemars(with = "SentCode")]
        code: String,
    },
}
