//! The values that the share API reads from a request's query.

use super::super::Ctx;
use crate::schemas::Schemas;
use crate::sharing::Refusal;
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::ApiCode;
use flare_core::{PageStore, RecordStore, ShareVersion};

/// A number in the query between 1 and `max`, or `default` when absent.
pub(super) fn number<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    max: usize,
    default: usize,
) -> Result<usize, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    match ctx.query("limit") {
        None => Ok(default),
        Some(text) => text
            .parse::<usize>()
            .ok()
            .filter(|value| (1..=max).contains(value))
            .ok_or_else(|| ApiCode::BadQuery.into()),
    }
}

/// The share version that `version` in the query names, or `None` when
/// absent. A number that no version has, such as 0, answers as a version
/// above the latest does, and a value that is not a number is a bad query.
pub(super) fn version<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
) -> Result<Option<ShareVersion>, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    match ctx.query("version") {
        None => Ok(None),
        Some(text) => {
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(ApiCode::BadQuery.into());
            }
            text.parse::<u32>()
                .ok()
                .and_then(|number| ShareVersion::try_from(number).ok())
                .map(Some)
                .ok_or_else(|| ApiCode::ShareNotFound.into())
        }
    }
}

/// Every value of `name` in the query, decoded.
pub(super) fn every(ctx_uri: &http::Uri, name: &str) -> Vec<String> {
    let query = ctx_uri.query().unwrap_or_default();
    form_urlencoded::parse(query.as_bytes())
        .filter(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .collect()
}

/// The boolean that `name` in the query gives: `true` or `false`, and
/// `false` when absent. Any other value is a bad query.
pub(super) fn flag<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>, name: &str) -> Result<bool, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    match ctx.query(name).as_deref() {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(ApiCode::BadQuery.into()),
    }
}
