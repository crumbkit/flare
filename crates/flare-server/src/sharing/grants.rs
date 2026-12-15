//! The share API's grant calls: resolving `--with` identifiers into people
//! and groups, granting, listing and revoking.

use super::convert::{flare_error, grant_entry, recipient_error, share_error};
use super::run::{json, share_id, shared};
use super::{Answer, Refusal, Sharing, admission};
use flare_contract::{
    ApiCode, EveryoneChoice, GrantList, GrantRequest, RevokeRequest, Revoked, Role as WireRole,
};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Group, Person, Principal, RecipientStore,
    Recipients, ResponseStore, ShareStore, Standing, Teams, Timestamp, TokenStore,
};

/// The refusal of a request that names nobody to revoke.
fn nobody() -> Refusal {
    Refusal {
        code: ApiCode::BadBody,
        detail: Some("name a person or a team in with, or set everyone".to_owned()),
        share: None,
        errors: Vec::new(),
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A> {
    /// The share API of `self`, where an everyone grant under an `anyone`
    /// admit rule opens the share to every signed-in person while `on` is
    /// true. While it is false such a grant is refused, and a stored one
    /// opens the share to no one.
    #[must_use]
    pub fn with_everyone_signed_in(mut self, on: bool) -> Self {
        self.flares = self.flares.admitting(admission(&self.admit), on);
        self
    }

    /// The caller's person of the deployment's identifier kind: a
    /// verified email under the email kind, a username under the username
    /// kind.
    pub(super) fn caller<'a>(&self, who: &'a Principal) -> Result<&'a Person, ApiCode> {
        self.flares.shares().person(who).map_err(share_error)
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    T: TokenStore,
    X: Recipients,
    M: Teams,
    K: Creators,
    P: RecipientStore,
{
    /// The people and the groups that the identifiers name, with
    /// everyone added when `everyone` is set. `team:<name>` names a team
    /// and `everyone` names everyone; the directory resolves every other
    /// identifier to a person. A malformed team name answers the same
    /// refusal as a team the caller is not in.
    pub(super) async fn named(
        &self,
        with: &[String],
        everyone: bool,
    ) -> Result<(Vec<Person>, Vec<Group>), Refusal> {
        let mut people = Vec::new();
        let mut groups = Vec::new();
        for identifier in with {
            match Group::parse(identifier) {
                Some(Ok(group)) => groups.push(group),
                Some(Err(_)) => return Err(ApiCode::TeamNotFound.into()),
                None => people.push(
                    self.recipients
                        .resolve(identifier)
                        .await
                        .map_err(|error| recipient_error(error, identifier))?,
                ),
            }
        }
        if everyone {
            groups.push(Group::Everyone);
        }
        Ok((people, groups))
    }

    pub(super) async fn grant(
        &self,
        who: &Principal,
        id: &str,
        request: GrantRequest,
        now: Timestamp,
    ) -> Answer {
        let id = share_id(id)?;
        let (with, groups) = self.named(&request.with, request.everyone).await?;
        let re = request
            .re
            .iter()
            .map(|text| share_id(text))
            .collect::<Result<Vec<_>, _>>()?;
        let flared = self
            .flares
            .grant_all(who, &id, &with, &groups, &re, now)
            .await
            .map_err(flare_error)?;
        super::recipients::log_unrecorded(&flared);
        let owner = who.person().map(Person::principal_id);
        let role = if owner.as_ref() == Some(flared.share.owner()) {
            WireRole::Owner
        } else {
            WireRole::Admin
        };
        json(200, &shared(&flared, role))
    }

    /// The share's grants, and, for its owner alone, whether everyone
    /// signed in can be chosen and the audience it would record.
    pub(super) async fn list_grants(&self, who: &Principal, id: &str) -> Answer {
        let id = share_id(id)?;
        let shares = self.flares.shares();
        let (listed, standing) = shares
            .grants_and_standing(who, &id)
            .await
            .map_err(share_error)?;
        let everyone = (standing == Standing::Owner).then(|| {
            let audience = shares.everyone_audience();
            EveryoneChoice {
                available: audience.is_some(),
                refusal: audience
                    .is_none()
                    .then(|| ApiCode::EveryoneUnbounded.text().to_owned()),
                audience: audience.map(|audience| audience.as_str().to_owned()),
            }
        });
        json(
            200,
            &GrantList {
                share: id.as_str().to_owned(),
                items: listed.iter().map(grant_entry).collect(),
                everyone,
            },
        )
    }

    pub(super) async fn revoke_grants(
        &self,
        who: &Principal,
        id: &str,
        request: RevokeRequest,
    ) -> Answer {
        if request.with.is_empty() && !request.everyone {
            return Err(nobody());
        }
        let id = share_id(id)?;
        let (with, groups) = self.named(&request.with, request.everyone).await?;
        let revoked = self
            .flares
            .revoke(who, &id, &with, &groups)
            .await
            .map_err(flare_error)?;
        json(
            200,
            &Revoked {
                share: id.as_str().to_owned(),
                revoked: revoked
                    .people
                    .iter()
                    .map(|person| person.as_str().to_owned())
                    .chain(revoked.groups.iter().map(ToString::to_string))
                    .collect(),
            },
        )
    }
}
