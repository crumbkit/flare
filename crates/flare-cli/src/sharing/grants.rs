//! `flare revoke` and `flare grants`: end a share's grants and list them.

use super::{body, session, share_id};
use crate::cli::{GrantsArgs, RevokeArgs};
use crate::codes::Failed;
use crate::documents::{GrantRow, RevokedOut};
use crate::env::Snapshot;
use crumbkit::Listing;
use flare_contract::{GrantEntry, GrantRole, GrantState, GranteeKind, RevokeRequest, Revoked};
use reqwest::Method;
use serde::Deserialize;

/// The part of `GET /api/grants/{id}` that `flare grants` prints. The
/// command reads only the grants, so the owner's everyone choice, which it
/// never prints, cannot fail the listing against an older or a newer
/// server.
#[derive(Deserialize)]
struct ListedGrants {
    /// The grants, oldest first.
    items: Vec<GrantEntry>,
}

/// Runs `flare revoke`.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn revoke(args: &RevokeArgs, env: &Snapshot) -> Result<RevokedOut, Failed> {
    let api = session(env)?;
    let id = share_id(&api, &args.id)?;
    let request = RevokeRequest {
        with: args.with.clone(),
    };
    let target = format!("/api/grants/{}", id.as_str());
    let answer: Option<Revoked> = api.send(Method::DELETE, &target, Some(&request)).await?;
    let revoked = body(&api, answer)?;
    Ok(RevokedOut {
        id: revoked.share,
        revoked: revoked.revoked,
    })
}

/// Runs `flare grants`. Dormant grants, to deleted teams, are listed
/// first.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn grants(args: &GrantsArgs, env: &Snapshot) -> Result<Listing<GrantRow>, Failed> {
    let api = session(env)?;
    let id = share_id(&api, &args.id)?;
    let target = format!("/api/grants/{}", id.as_str());
    let answer: Option<ListedGrants> = api.send(Method::GET, &target, None::<&()>).await?;
    let mut items = body(&api, answer)?.items;
    items.sort_by_key(|entry| entry.state != GrantState::Dormant);
    let rows = items
        .into_iter()
        .map(|entry| GrantRow {
            grantee: entry.grantee,
            kind: match entry.kind {
                GranteeKind::Person => "person",
                GranteeKind::Team => "team",
                GranteeKind::Everyone => "everyone",
            }
            .to_owned(),
            role: match entry.role {
                GrantRole::Admin => "admin",
                GrantRole::Reader => "reader",
            }
            .to_owned(),
            state: match entry.state {
                GrantState::Active => "active",
                GrantState::Dormant => "dormant",
            }
            .to_owned(),
            granted_by: entry.granted_by,
            created: entry.created,
            audience: entry.audience.map(String::from),
        })
        .collect();
    Ok(Listing::from_all(rows, None).described("grants"))
}
