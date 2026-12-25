//! What a group grant records, which its grant item and its listing entry
//! both hold: the audience of an everyone grant, and the directory id of a
//! grant to a directory team.

use super::{Item, ItemKind, Malformed, attr, text};
use aws_sdk_dynamodb::types::AttributeValue;
use flare_core::{Audience, DirectoryTeamId, Grant, Grantee, PrincipalId, Role};

/// Adds a group grant's audience and directory id to its item or its
/// entry.
pub(super) fn with_recorded(mut item: Item, grant: &Grant) -> Item {
    if let Some(audience) = grant.audience() {
        item.insert(attr::AUDIENCE.to_owned(), text(audience.as_str()));
    }
    if let Some(team_id) = grant.team_id() {
        item.insert(attr::TEAM_ID.to_owned(), text(team_id.as_str()));
    }
    item
}

/// The grantee that `item` holds for the grantee id `id` with `role`,
/// with the audience and the directory id the item records. A shape flare
/// never writes is malformed.
pub(super) fn read_grantee(
    id: &PrincipalId,
    role: Role,
    item: &Item,
    kind: ItemKind,
) -> Result<Grantee, Malformed> {
    let audience = match item.get(attr::AUDIENCE) {
        None => None,
        Some(AttributeValue::S(audience)) => {
            Some(Audience::try_from(audience.as_str()).map_err(|_| Malformed(kind))?)
        }
        Some(_) => return Err(Malformed(kind)),
    };
    let team_id = match item.get(attr::TEAM_ID) {
        None => None,
        Some(AttributeValue::S(id)) => {
            Some(DirectoryTeamId::try_from(id.as_str()).map_err(|_| Malformed(kind))?)
        }
        Some(_) => return Err(Malformed(kind)),
    };
    Grantee::from_stored(id, role, audience, team_id).ok_or(Malformed(kind))
}
