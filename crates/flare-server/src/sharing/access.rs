//! Access requests on a deployment that turns them on with
//! [`Sharing::with_access_requests`]: the no-access page's read, the ask
//! behind its button, the "Asked for access" line of the owner's reading
//! page and `GET /api/access-requests`. [`NoAccessRequests`] is the store
//! of a share API that has not turned them on, under which a person without
//! access gets the not-found page and nothing is ever written.

use super::read::ReadRefusal;
use super::run::json;
use super::{Answer, Sharing};
use flare_contract::{AccessRequestList, AccessRequestRow, ApiCode, utc};
use flare_core::{
    AccessRequest, AccessRequests, AccessRequestsError, Asked, CommentStore, Creators, CursorStore,
    GrantStore, Principal, PrincipalId, Reach, RequestList, ResponseStore, ShareError, ShareId,
    ShareStore, Teams, Timestamp,
};
use std::collections::HashMap;

/// The access request store of a share API with none: every call answers
/// `Unavailable`. The share API never calls it, because it shows the
/// no-access page only once a store is given.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct NoAccessRequests;

impl AccessRequests for NoAccessRequests {
    async fn ask(&self, _request: AccessRequest) -> Result<Asked, AccessRequestsError> {
        Err(AccessRequestsError::Unavailable)
    }

    async fn get(
        &self,
        _flare: &ShareId,
        _requester: &PrincipalId,
        _now: Timestamp,
    ) -> Result<Option<AccessRequest>, AccessRequestsError> {
        Err(AccessRequestsError::Unavailable)
    }

    async fn on_flare(
        &self,
        _flare: &ShareId,
        _owner: &PrincipalId,
        _now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        Err(AccessRequestsError::Unavailable)
    }

    async fn of_owner(
        &self,
        _owner: &PrincipalId,
        _now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        Err(AccessRequestsError::Unavailable)
    }
}

/// What the ask behind the no-access page's button did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asking {
    /// A new request was stored.
    Sent,
    /// A live request was held, so nothing was written.
    AlreadySent,
}

/// Why the ask behind the no-access page's button wrote nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskRefusal {
    /// The deployment shows no no-access page, the flare is missing, or the
    /// caller already has standing in it.
    NotFound,
    /// A store did not answer, so the request may not have been stored.
    Unavailable,
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A> {
    /// The same share API keeping access requests in `access`. A signed-in
    /// person who opens a flare that exists and has no standing in it then
    /// sees the no-access page and can ask its owner for access, in place
    /// of the not-found page.
    #[must_use]
    #[expect(
        clippy::type_complexity,
        reason = "Sharing takes one type parameter for each store it holds, thirteen in all"
    )]
    pub fn with_access_requests<B: AccessRequests>(
        self,
        access: B,
    ) -> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, B> {
        Sharing {
            flares: self.flares,
            files: self.files,
            seen: self.seen,
            tokens: self.tokens,
            recipients: self.recipients,
            admit: self.admit,
            get_flare: self.get_flare,
            access,
            ask_owner: true,
        }
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    M: Teams,
    K: Creators,
    A: AccessRequests,
{
    /// The share `id` when the caller has no standing in it, with the
    /// caller's own live request on it, if any.
    async fn stranger(
        &self,
        who: &Principal,
        id: &ShareId,
    ) -> Result<flare_core::Share, AskRefusal> {
        match self.flares.shares().reach(who, id).await {
            Ok(Reach::Stranger(share)) => Ok(share),
            Ok(_) | Err(ShareError::NotFound | ShareError::NoPerson(_)) => {
                Err(AskRefusal::NotFound)
            }
            Err(_) => Err(AskRefusal::Unavailable),
        }
    }

    /// The caller's id, as their request names them.
    fn requester(&self, who: &Principal) -> Result<PrincipalId, AskRefusal> {
        self.flares
            .shares()
            .person(who)
            .map(flare_core::Person::principal_id)
            .map_err(|_| AskRefusal::NotFound)
    }

    /// The refusal the reading page gives a caller whom `Shares::open`
    /// refused as not found: the no-access page, with the time of the
    /// caller's live request, when the deployment shows it and the share
    /// exists with the caller as a stranger, and not found otherwise.
    pub(super) async fn no_access(
        &self,
        who: &Principal,
        id: &ShareId,
        now: Timestamp,
    ) -> ReadRefusal {
        if !self.ask_owner {
            return ReadRefusal::NotFound;
        }
        let found = async {
            self.stranger(who, id).await?;
            let requester = self.requester(who)?;
            let held = self
                .access
                .get(id, &requester, now)
                .await
                .map_err(|_| AskRefusal::Unavailable)?;
            Ok::<_, AskRefusal>(held.map(|request| request.asked.as_secs()))
        };
        match found.await {
            Ok(asked) => ReadRefusal::NoAccess(asked),
            Err(AskRefusal::NotFound) => ReadRefusal::NotFound,
            Err(AskRefusal::Unavailable) => ReadRefusal::Unavailable,
        }
    }

    /// Stores the caller's request for access to share `id` at `now`. The
    /// caller's standing is read before the write, so a caller who gained
    /// access meanwhile writes nothing.
    pub(super) async fn ask_owner(
        &self,
        who: &Principal,
        id: &str,
        now: Timestamp,
    ) -> Result<Asking, AskRefusal> {
        if !self.ask_owner {
            return Err(AskRefusal::NotFound);
        }
        let id = ShareId::try_from(id).map_err(|_| AskRefusal::NotFound)?;
        let share = self.stranger(who, &id).await?;
        let requester = self.requester(who)?;
        let request = AccessRequest::new(id, share.owner().clone(), requester, now);
        match self.access.ask(request).await {
            Ok(Asked::Sent(_)) => Ok(Asking::Sent),
            Ok(_) => Ok(Asking::AlreadySent),
            Err(_) => Err(AskRefusal::Unavailable),
        }
    }

    /// Who asked `owner` for access to share `id`, newest first, for the
    /// owner's reading page; empty when the deployment shows no no-access
    /// page or the store did not answer.
    pub(super) async fn asked_for(
        &self,
        id: &ShareId,
        owner: &PrincipalId,
        now: Timestamp,
    ) -> Vec<String> {
        if !self.ask_owner {
            return Vec::new();
        }
        match self.access.on_flare(id, owner, now).await {
            Ok(list) => list
                .items
                .iter()
                .map(|request| request.requester.as_str().to_owned())
                .collect(),
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "the access requests could not be read, so the owner's reading page shows no Asked for access line"
                );
                Vec::new()
            }
        }
    }

    /// `GET /api/access-requests`: the live requests on the caller's
    /// flares, each with its flare's title and the command that answers
    /// it. A deployment that shows no no-access page holds none.
    pub(super) async fn access_requests(&self, who: &Principal, now: Timestamp) -> Answer {
        let mut answer = AccessRequestList {
            items: Vec::new(),
            more: false,
        };
        if !self.ask_owner {
            return json(200, &answer);
        }
        let owner = self
            .flares
            .shares()
            .person(who)
            .map_err(|_| ApiCode::ShareNotFound)?
            .principal_id();
        let list = self
            .access
            .of_owner(&owner, now)
            .await
            .map_err(|_| ApiCode::SharesUnavailable)?;
        let mut titles: HashMap<ShareId, String> = HashMap::new();
        for request in list.items {
            let title = match titles.get(&request.flare) {
                Some(title) => title.clone(),
                None => match self.flares.shares().readable(who, &request.flare).await {
                    Ok((share, _)) => {
                        let title = share.title().as_str().to_owned();
                        titles.insert(request.flare.clone(), title.clone());
                        title
                    }
                    // A request names its flare's owner, so a flare the
                    // owner cannot read is gone; its request is left out.
                    Err(ShareError::NotFound) => continue,
                    Err(_) => return Err(ApiCode::SharesUnavailable.into()),
                },
            };
            answer.items.push(AccessRequestRow {
                grant: grant_line(&request.flare, &request.requester),
                requester: request.requester.as_str().to_owned(),
                share: request.flare.as_str().to_owned(),
                title,
                asked: utc(request.asked.as_secs()),
            });
        }
        answer.more = list.more;
        json(200, &answer)
    }
}

/// The `flare grant` command that gives `requester` access to `flare`,
/// with each value quoted so that a POSIX shell reads it as one word, or
/// the empty string for a requester whose identifier holds a comma. The
/// requester chose their own address, which may hold any visible ASCII
/// character, and the owner is asked to paste this line into a shell.
fn grant_line(flare: &ShareId, requester: &PrincipalId) -> String {
    // `--with` splits its value on commas, so no line grants a requester
    // whose identifier holds one; sign-in refuses such an address, so only
    // a request stored before that holds one.
    if requester.as_str().contains(',') {
        return String::new();
    }
    format!(
        "flare grant {} --with {}",
        shell_word(flare.as_str()),
        shell_word(requester.as_str())
    )
}

/// Returns `word` as a POSIX shell reads it back as one argument: as it is
/// when it holds only ASCII letters, digits and `-_./:,=+@%`, and otherwise
/// between single quotes, with each `'` in it written as `'\''`. This is
/// the rule of crumbkit's `help::quote`, which the `flare` command prints
/// its own command lines with; the server does not depend on crumbkit.
//
// RUST-10: the quoting suits POSIX shells. It misses PowerShell and
// cmd.exe, which read single quotes and backslashes differently; a line
// for each shell replaces it if flare supports Windows owners.
fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:,=+@%".contains(c));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests;
