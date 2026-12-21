//! The share API's team calls: create, list, show, transfer and delete a
//! team, and add or remove its members.

use super::convert::{recipient_error, team_summary, teams_error};
use super::run::json;
use super::{Answer, Refusal, Sharing};
use flare_contract::{
    ApiCode, MembersChanged, MembersRequest, TeamDeleted, TeamList, TeamRequest, TeamShown,
    TransferRequest,
};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Principal, RecipientStore, Recipients,
    ResponseStore, ShareStore, TeamName, TeamView, Teams, TeamsError, Timestamp, TokenStore,
};

/// The team that `text` names; a malformed name is a missing team.
fn team_name(text: &str) -> Result<TeamName, Refusal> {
    TeamName::try_from(text).map_err(|_| ApiCode::TeamNotFound.into())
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
    pub(super) async fn create_team(
        &self,
        who: &Principal,
        request: &TeamRequest,
        now: Timestamp,
    ) -> Answer {
        let owner = self.caller(who)?;
        let name = TeamName::try_from(request.name.as_str()).map_err(|error| Refusal {
            code: ApiCode::TeamNameInvalid,
            detail: Some(error.to_string()),
            share: None,
            errors: Vec::new(),
            changed: Vec::new(),
        })?;
        let team = self
            .flares
            .create_team(who, name, now)
            .await
            .map_err(teams_error)?;
        json(201, &team_summary(&TeamView::from(team), owner))
    }

    pub(super) async fn list_teams(&self, who: &Principal) -> Answer {
        let person = self.caller(who)?;
        let teams = self
            .flares
            .shares()
            .teams()
            .list(person)
            .await
            .map_err(teams_error)?;
        let items = teams
            .iter()
            .map(|team| team_summary(team, person))
            .collect();
        json(200, &TeamList { items })
    }

    pub(super) async fn show_team(&self, who: &Principal, name: &str) -> Answer {
        let person = self.caller(who)?;
        let name = team_name(name)?;
        let (team, members) = self
            .flares
            .shares()
            .teams()
            .show(person, &name)
            .await
            .map_err(teams_error)?;
        json(
            200,
            &TeamShown {
                team: team_summary(&team, person),
                members: members.iter().map(|m| m.as_str().to_owned()).collect(),
            },
        )
    }

    /// Deletes the team for its owner: removes its grant from every share,
    /// at most 200 a call, then its members, and frees the name.
    pub(super) async fn delete_team(&self, who: &Principal, name: &str) -> Answer {
        self.caller(who)?;
        let name = team_name(name)?;
        let deletion = self
            .flares
            .delete_team(who, &name)
            .await
            .map_err(teams_error)?;
        json(
            200,
            &TeamDeleted {
                team: name.as_str().to_owned(),
                finished: deletion.finished,
                grants_removed: u32::try_from(deletion.removed).unwrap_or(u32::MAX),
            },
        )
    }

    /// Hands the team to the member the request names, for its owner.
    pub(super) async fn transfer_team(
        &self,
        who: &Principal,
        name: &str,
        request: &TransferRequest,
    ) -> Answer {
        let person = self.caller(who)?;
        let name = team_name(name)?;
        let teams = self.flares.shares().teams();
        if !teams.manages() {
            return Err(teams_error(TeamsError::ManagedElsewhere).into());
        }
        // The team is read first, so a caller who cannot see it learns
        // nothing about the person named.
        teams.show(person, &name).await.map_err(teams_error)?;
        let to = self
            .recipients
            .resolve(&request.to)
            .await
            .map_err(|error| recipient_error(error, &request.to))?;
        let team = teams
            .transfer(person, &name, &to)
            .await
            .map_err(teams_error)?;
        json(200, &team_summary(&TeamView::from(team), person))
    }

    /// Adds the people the request names, when `add`, or removes them.
    /// Every identifier is resolved before the first write. A store
    /// refusal part way answers the members already changed in the
    /// problem's `changed` member.
    pub(super) async fn change_members(
        &self,
        who: &Principal,
        name: &str,
        request: &MembersRequest,
        add: bool,
    ) -> Answer {
        let person = self.caller(who)?;
        let name = team_name(name)?;
        let teams = self.flares.shares().teams();
        if !teams.manages() {
            return Err(teams_error(TeamsError::ManagedElsewhere).into());
        }
        // The team is read first, so a caller who cannot see it learns
        // nothing about the people named, and a member who leaves still
        // gets the team's summary.
        let (before, _) = teams.show(person, &name).await.map_err(teams_error)?;
        // Every identifier resolves before the first write, so a change
        // that names one unknown person writes nothing.
        let mut members = Vec::with_capacity(request.with.len());
        for identifier in &request.with {
            let member = self
                .recipients
                .resolve(identifier)
                .await
                .map_err(|error| recipient_error(error, identifier))?;
            members.push(member);
        }
        let mut changed = Vec::new();
        for member in &members {
            let done = if add {
                teams.add(person, &name, member).await
            } else {
                teams.remove(person, &name, member).await
            };
            match done {
                Ok(true) => changed.push(member.as_str().to_owned()),
                Ok(false) => {}
                Err(error) => {
                    // A refusal part way names what was written, as the
                    // answer would, so the caller knows what a repeat does.
                    let mut refusal = Refusal::from(teams_error(error));
                    refusal.changed = changed;
                    return Err(refusal);
                }
            }
        }
        let count = teams.members(&name).await.map_err(teams_error)?.len();
        let team = before.with_members(count);
        json(
            200,
            &MembersChanged {
                team: team_summary(&team, person),
                changed,
            },
        )
    }
}
