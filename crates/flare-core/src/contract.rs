//! Contract suites that every implementation of a flare trait runs.
//!
//! Each suite is a set of public async functions. A function takes an
//! implementation and a small fixture, checks one clause of the trait's
//! contract and returns `Result<(), Violation>`. A function returns an error
//! and never panics, because this is library code (BASE-4). The calling test
//! unwraps.
//!
//! Run each function against a new store. A later crate calls every
//! function of a suite from its own tests, on its own executor.
//!
//! The functions whose names start with `concurrent` take a [`RunTogether`]
//! runner, which drives two calls so that they run at the same moment, and
//! they await the future that it returns. Pass [`Threads`] to run each call
//! on its own thread with [`block_on`]. A store whose futures need the
//! context of a runtime passes a runner of its own that awaits both calls on
//! that runtime, for example with the runtime's `join`, and runs the clause
//! on that runtime too.

use std::fmt;

pub mod access_requests;
pub mod authenticator;
pub mod comment_store;
pub mod cursor_store;
mod executor;
pub mod file_store;
pub mod grant_store;
pub mod recipient_store;
pub mod response_store;
pub mod sealing_keys;
pub mod seen_store;
pub mod session_store;
pub mod share_delete;
pub mod share_store;
pub mod team_store;
pub mod teams;
pub mod token_store;
pub mod usage_counts;

pub use executor::{RunTogether, Threads, block_on};

/// Defines [`Clause`] with one sentence per clause.
macro_rules! clauses {
    ($($variant:ident => $text:literal,)*) => {
        /// A clause of a trait's contract.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[non_exhaustive]
        pub enum Clause {
            $(#[doc = $text] $variant,)*
        }

        impl fmt::Display for Clause {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(match self { $(Self::$variant => $text,)* })
            }
        }
    };
}

clauses! {
    AcceptedCredentialGivesTheSamePrincipal => "an accepted credential gives the same principal every time",
    RejectedCredentialIsRejected => "a credential the authenticator does not accept is rejected",
    ACreatedShareReadsBack => "a created share reads back with its owner, title, kind, creation time and version 1",
    TheFirstVersionHoldsTheCreatedContent => "the first version of a created share holds the content it was created with",
    ATakenShareIdChangesNothing => "creating a share with a taken id answers id taken and leaves the first share and its content unchanged",
    ConcurrentCreatesOfOneIdGiveOneIdTaken => "two creates of one id that run together give one success and one id taken",
    PublishGivesTheNextVersion => "publishing gives the next version number and moves the share's latest to it",
    APublishLeavesOlderVersionsUnchanged => "a publish leaves every older version unchanged, with its content, publisher and time",
    EveryVersionReadsBack => "every version from 1 to the latest reads back",
    ConcurrentPublishesGetConsecutiveVersions => "two publishes that run together give two consecutive versions that each read back with their own content",
    PublishingToAnUnknownShareCreatesNothing => "publishing to an unknown share answers not found and creates nothing",
    AnUnknownShareOrVersionIsNotFound => "an unknown share, and a version above the latest, answer not found",
    TheOwnersListHoldsOnlyTheirSharesNewestFirst => "the owner's list holds exactly that owner's shares, newest first",
    AShareIsListedOnceCreated => "a share is in its owner's list as soon as it is created",
    TheShareLimitPerOwnerHolds => "a create by an owner with 500 shares answers too many shares and writes nothing, the 501st by another owner succeeds, and two creates at 499 give one success and one too many shares",
    TheVersionLimitHolds => "a publish to a share with 100 versions answers too many versions and writes nothing, and two publishes at 99 that run together give one success and one too many versions",
    AShareAlwaysHasItsFirstVersion => "a share is never written without its version 1, and a version above the latest answers not found",
    AGrantReadsBack => "a grant reads back with its role, its granter and its time",
    AGrantFromTheCurrentRoleReplacesIt => "granting again from the current role replaces the grant and leaves one entry",
    AGrantFromAStaleRoleIsChanged => "a grant from a role that is not current answers changed with the current role and writes nothing",
    ConcurrentGrantsFromNoGrantGiveOneChanged => "two grants from no grant that run together give one success and one changed",
    ARevokeIsVisibleToEveryRead => "a revoke removes the grant, and the next get, share list and person list show it gone",
    ARevokeFromAStaleRoleIsChanged => "a revoke from a role that is not current answers changed and keeps the grant",
    AGrantAndARevokeTogetherLeaveAConsistentState => "a grant and a revoke from one role that run together leave one of two consistent states",
    AGrantUnderAStaleAdminIsRefused => "a grant under an admin who no longer holds the Admin grant answers stale authority and writes nothing",
    AGrantUnderACurrentAdminIsApplied => "a grant under an admin who holds the Admin grant is applied",
    ARevokeUnderAStaleAdminIsRefused => "a revoke under an admin who no longer holds the Admin grant answers stale authority and keeps the grant",
    AnAdminsGrantNeverLandsAfterTheirRevoke => "a grant under an admin and the revoke of that admin that run together never leave a grant the admin wrote after the revoke",
    TheGrantLimitHolds => "the 257th new grantee answers too many, an existing grantee at the limit can change role, and a revoke frees a place",
    ConcurrentGrantsAtTheLimitGiveOneTooMany => "two grants at 255 grantees that run together give one success and one too many",
    AShareListHoldsOnlyItsGrants => "a share's list holds only that share's grants, and a grant on one share is not visible on another",
    APersonsListHoldsTheirGrantsNewestFirst => "a person's list holds that person's grants across shares, newest first, with the truncation flag",
    ARoleChangeKeepsTheFirstGrantTime => "a role change keeps the grant's time of first grant",
    ARevokeAndARegrantLeaveNoStaleEntry => "a revoke and a re-grant with the same role do not leave a stale list entry or a wrong-role entry",
    ALeaveAppliesUnderTheExpectedRoleAlone => "a revoke under the grantee's own authority applies under the expected role alone, including for an admin ending their own grant",
    StaleAuthorityComesBeforeChanged => "a revoke under a revoked admin answers stale authority and keeps the grant, and stale authority wins over changed",
    AListShowsItsTruncationAndOrder => "a list shows its truncation flag and its order",
    APersonsGrantsPageInOrderPastTheListingLimit => "a person's grants read in pages after a key come back once each and in order past the listing limit, a grant added during the walk repeats or skips none, and a revoked key starts at the next grant",
    EachVersionKeepsItsImageTable => "each version reads back with the image table it was written with, and a version written with none has none",
    AnHtmlShareKeepsItsFile => "a share created with an HTML file reads back as the html kind, and each version, whatever its kind, reads back with the content it was written with",
    AStoredFileReadsBack => "a stored file reads back with its media type and bytes",
    AFileIsNotFoundUnderAnotherShare => "a file stored under one share is not found under another share",
    ATakenFileIdChangesNothing => "storing to a taken id answers id taken and leaves the first file unchanged",
    ConcurrentPutsOfOneIdGiveOneIdTaken => "two puts of one id that run together give one success and one id taken",
    AnUnknownFileIsNotFound => "an unknown file answers not found",
    TheLargestFileReadsBack => "a file of the largest allowed size reads back",
    ADeletedFileIsNotFoundAndOthersStay => "a deleted file is not found, and the other files of its share still read back",
    DeletingAMissingFileSucceeds => "deleting a file that is not stored succeeds and changes nothing",
    AListNamesEachFileWithItsStoreTime => "a list names each stored file once, under its share, with the time the store stored it",
    AListPagesThroughEveryFile => "a list read in small pages names every stored file once, and a deleted file drops out",
    AListFromAShareStartsAtThatShare => "a list from the cursor at a share names every file of that share and of the shares after it, and none before",
    ACodeIsUsedOnce => "a login code gives its owner and port once, and a second use is refused",
    AnExpiredCodeIsRefused => "a code used before its expiry works, and one used at or after its expiry is refused",
    AnUnknownCodeIsRefused => "a code that was never issued is refused",
    ConcurrentUsesOfOneCodeGiveOneSuccess => "two uses of one code that run together give one success and one refusal",
    ATokenReadsBack => "a created token reads back with its owner, label, digest, creation time, a 90-day expiry and no revoked time",
    AnUnknownTokenIsNotFound => "an unknown token id answers not found",
    ARevokeKeepsItsFirstTime => "a revoke sets the revoked time, and a second revoke keeps the first time",
    ARevokeByAnotherOwnerIsNotFound => "a revoke by someone other than the owner answers not found and changes nothing, and the owner's revoke applies",
    ANewTokenWithTheSameLabelRevokesTheOld => "a new token revokes the owner's active token with the same label, and leaves other labels and other owners' tokens active",
    TheUnrevokedTokensOfAnOwnerAreNamed => "the unrevoked tokens of an owner are each token of that owner with no revoked time, one per label, expired or not, and no revoked token and no other owner's",
    TheCodesOfAnOwnerAreFoundAndRemoved => "the codes of an owner are each code of that owner, spent or not and expired or not, and a removed code is gone, refused when used, and removed again with no change",
    ATokenNeedsTheMarkOfItsCode => "a token is written only while its code holds the mark of the use that spent it, and a token of a removed code or of another use's mark is refused as code refused and writes nothing",
    AFencedCodeNeedsItsSession => "a code that names a session is issued while the session exists, and once the session is removed it is refused as session ended and writes nothing",
    ALinkReadsBackUnderItsFlare => "a link reads back under its flare with its response, version and time",
    PositionsIncreaseAndTheHeadFollows => "each new link gets a larger position, and the head is the last one given",
    ARepeatedLinkKeepsItsFirstPosition => "a repeated link of one response and flare answers the first link and adds nothing",
    ConcurrentLinksGetDistinctPositions => "two links that run together get two different positions, both at or below the head",
    AFlaresListHoldsOnlyItsLinks => "a flare's list holds only links to that flare",
    AResponsesListNamesEveryFlare => "a response's list names every flare it links to",
    TheLimitBoundsAListNewestFirst => "a flare's list holds at most the limit, newest first",
    TheNewestListHoldsLinksBelowTheBoundNewestFirst => "a flare's newest-first list holds the links below the given position, newest first, at most the limit",
    TheNewestListHoldsEveryLinkOfItsFlare => "a flare's newest-first list holds every link to that flare and only those, each at a lower position than the one before",
    ACreatedTeamReadsBack => "a created team reads back active, with its owner as its only member",
    ATeamNameInUseIsTaken => "a team name is taken while its team is active or deleting, and a refused create writes nothing",
    MemberPairsAgree => "after adds and removes, a team's member list and each person's team list agree",
    APresentMemberIsNotAddedTwice => "adding a present member answers false and writes nothing",
    AnAbsentMemberIsNotRemoved => "removing an absent member answers false and writes nothing",
    AFullTeamRefusesAMember => "a team with the member limit refuses another member and writes nothing",
    AnInactiveTeamRefusesAMember => "a deleted or missing team refuses a member and writes nothing",
    ADeletingTeamKeepsItsOwner => "a deleting team reads back deleting with its owner, and marking it again changes nothing",
    TeamsOfAndMembersAgree => "each team that a person's teams name lists the person among its members, and each member of a team names the team among their teams",
    ExistsHoldsForEveryTeamOfAPerson => "every team that the fixture puts a person in exists",
    ListGivesTheCallersTeams => "a list gives the caller's active teams in name order, each with its member count, and nothing to a person in no team",
    ShowKeepsTheVisibilityRule => "a show gives a team's members, in identifier order, to a member, and not found to anyone else and for a missing team",
    AnUnmanagedSourceChangesNothing => "a source that flare does not manage answers managed elsewhere to every change and its teams stay as they were",
    AForgottenTeamFreesItsName => "forgetting a deleting team with no members removes it and frees its name, and an active team or one with members is not forgotten",
    ATeamKeepsItsId => "a team created with an id reads it back after adds, removes, a transfer and a mark deleting, and a team created with none reads back with none",
    ATransferNeedsTheOwnerAndAMember => "a transfer makes a member the owner of an active team, and is refused from a non-owner, to a non-member or on a deleting team",
    AGroupGrantKeepsItsAudience => "a group grant reads back with the audience it was written with, in the share's list and in the group's list",
    ATeamGrantKeepsItsDirectoryId => "a team grant reads back with the directory id it was written with, in the share's list and in the team's list, and a grant to a person or to everyone has none",
    ARevokeNamingATeamIdLeavesAGrantWithAnotherId => "a revoke that names a directory id leaves a grant that records another id or none and answers changed with its role, and ends a grant that records the id it names",
    ASessionLivesTwelveHoursFromSignIn => "a session reads back as its principal until 12 hours after it was created, and is unknown from then on",
    ARequestSlidesTheExpiryAtMostEveryTenMinutes => "a request less than 10 minutes into a session's idle life leaves its expiry where it was, and a later request moves it to 12 hours from that request",
    ASessionEndsSevenDaysAfterSignIn => "a session that is used every 11 hours stops sliding at 7 days after sign-in and is unknown from then on",
    APersonHoldsEightSessions => "a person's ninth session ends the one with the earliest expiry and leaves another person's sessions",
    ASignInReplacesTheOldSession => "a sign-in that names the browser's old session ends it in the step that creates the new one",
    RemovingEndsSessions => "a removed session is unknown, removing an unknown session changes nothing, and removing one person's session leaves another person's",
    TheSessionsOfAPersonAreFound => "the sessions of a person are each session whose address or person is theirs, live or expired, under any principal id, and no other person's",
    HoldsFollowsLiveSessions => "a person holds a session while one is live and not after the last one expires or is removed",
    TheFirstCallWritesKeyOne => "the first call on an empty key store writes key 1 from its bytes and later calls answer that key",
    RotationWaitsThirtyDays => "a rotation before the newest key is 30 days old changes nothing, and one at 30 days writes the next id",
    AnOldKeyReadsForOneHourAfterRotation => "an old key reads for 1 hour after the next key was written and not after, and the newest key always reads",
    ConcurrentCallsAgreeOnOneKey => "two key calls that run together answer one key, and two rotations that run together advance the id by one",
    ACommentReadsBack => "a comment and a reply read back by id and in their flare's list with author, parent, text, time and position",
    AFlaresListHoldsOnlyItsComments => "a flare's list holds only that flare's comments and replies, oldest first",
    EveryChangeIsAnEventAtALargerPosition => "each create, edit and delete of a comment is an event at a larger position than the one before, naming the comment, its author and what happened",
    EventsAreBoundedByPositionAndLimit => "a flare's events hold those above the given position and up to the bound, at most the limit, and none of another flare",
    ARepeatedKeyAnswersTheFirstComment => "a repeat of one author's key on one flare answers the first comment and writes nothing, and another key, author or flare writes a new comment",
    ConcurrentCommentsGetDistinctPositions => "two comments that run together get two different positions, and two with one key give one created and one repeated",
    AnEditReplacesTheTextAndKeepsTheRest => "an edit replaces the text and sets the edit time and keeps the author, parent, creation time and position",
    ADeleteErasesTheTextAndKeepsTheRest => "a delete erases the text and keeps the rest, a second delete changes nothing and writes no event, and an edit of a deleted comment is refused",
    AnAnchorReadsBackAndADeleteErasesIt => "a comment's anchor reads back by id and in its flare's list with its quote, context and version, an edit keeps it, and a delete erases it with the text and keeps the replies",
    AnUnknownCommentIsNotFound => "an unknown comment is not found by a read, an edit or a delete, and nothing is written",
    ConcurrentEditAndDeleteLeaveOneConsistentState => "an edit and a delete that run together leave the comment deleted, and an edit that succeeded left its event",
    TheFlareLimitHolds => "a flare at the comment limit refuses the next comment and writes nothing, still answers a repeat with the first comment, and does not affect another flare",
    ThePersonLimitHolds => "an author at the person limit on a flare is refused the next comment and nothing is written, a repeat still answers the first comment, a deleted comment still counts, and another author, the flare's owner and another flare are not affected",
    AnAdvanceMakesTheCursor => "a cursor that was never advanced is absent, and an advance makes it and reads back",
    ACursorNeverMovesBack => "an advance to a lower position keeps the higher one and answers it",
    CursorsAreKeptApart => "cursors of two people or of two names do not meet",
    TheCursorLimitHolds => "a person at the cursor limit cannot make another cursor and can still move one, and another person is not affected",
    AnEntryReadsBackOnlyForItsReaderAndFlare => "an index entry reads back for its reader on its flare, and for no other reader or flare",
    EachEntryTakesANewPositionAndTheHeadFollows => "each new index entry takes a position above every earlier link and entry, and the head is the last one given",
    ARepeatedEntryKeepsItsFirstPosition => "a repeated index entry of one reader, response and flare keeps its first position and moves no position",
    UnindexRemovesOnlyTheReadersEntriesForTheResponse => "unindexing a reader from a response removes that reader's entries for it on every flare, and leaves other responses and other readers",
    AReadersListHoldsOnlyNewerEntriesUpToTheBound => "a reader's list on a flare holds the entries above the given position and at most the bound, oldest first, at most the limit",
    AnIndexOfManyEntriesWritesEach => "one index call of 120 entries writes each of them with its own position",
    PairsNameTheLinksFromEachResponseToTheFlare => "pairs answers the link from each named response to the flare, and nothing for a response without one",
    ConcurrentIndexesGetDistinctPositions => "two index calls that run together give their entries distinct positions, all at or below the head",
    TheLatestEntriesListHoldsAReadersEntriesNewestFirst => "a reader's newest list on a flare holds that reader's entries on that flare, newest first, at most the limit",
    TheLatestCommentsListHoldsAFlaresCommentsNewestFirst => "a flare's newest list holds its comments and replies, deleted ones included, newest first by creation, at most the limit, and none of another flare",
    AMarkReadsBack => "a flare never marked has no marker, and a mark makes the marker and reads back",
    AMarkerNeverMovesBack => "a mark at or below the marker changes nothing, and a mark that raises the position or the version keeps the larger of each",
    MarkersAreKeptApart => "markers of two readers or of two flares do not meet",
    AReadOfManyFlaresAnswersEachInOrder => "a read of more flares than one batch holds answers one marker or none for each flare, in the order asked",
    ConcurrentMarksKeepTheLargest => "two marks of one marker that run together leave the larger position and the larger version of both",
    EachUsageCountMatchesTheStores => "each usage count equals what the stores hold, with weeks from Monday 00:00 to Sunday 23:59:59 UTC and each owner counted once a week",
    EmptyStoresCountZero => "empty stores count zero everywhere and give twelve empty weeks",
    ACountPastItsBudgetFails => "a count past its deadline or its item cap fails and returns no number",
    ACountReadsEveryPage => "a count reads every share of a store larger than one page of a paginated read",
    ARecordReadsBack => "a granter with no records has an empty list, and a record reads back shared with once at its time",
    ARepeatAddsAShare => "a second record of one person adds a share and moves its last shared time to the later time, and an earlier time keeps it",
    AListIsMostRecentFirst => "a granter's list answers most recently shared first, then most shared, then by identifier",
    AFullListDropsTheLeastRecent => "a record of a new person into a full list of 200 removes the least recently shared and keeps 200, and a repeat removes no one",
    AForgetRemovesOnePerson => "a forget removes one person and answers true, a second forget answers false, and the rest of the list stays",
    RecipientListsAreKeptApart => "one granter's records never show in another granter's list",
    AnAskReadsBack => "an ask stores the request, which reads back by its flare and requester, in its flare's list and in its owner's list",
    ARepeatAskWritesNothing => "a second ask of one person on one flare while the first lives writes nothing and answers the first",
    AnExpiredRequestIsGone => "a request is gone from every read at its expiry, and an ask from then on stores a new request that each list holds once",
    RequestsAreKeptApart => "requests of two people, on two flares or of two owners do not meet, and each list holds its requests newest first",
    AListHoldsTheNewestHundred => "a list holds at most 100 requests, the newest, and says when more exist",
    ConcurrentAsksStoreOneRequest => "two asks of one person on one flare that run together store one request",
    TheDailyLimitHolds => "a person's new request past the day's limit answers limit reached and writes nothing, a repeat still answers the first request, another person can ask, the next UTC day accepts again, and two asks that run together at one below the limit store one",
    AShareCarriesNoMarkUntilADelete => "a share that no delete marked carries no mark, a mark of a missing share answers not found, and the stopped list is empty",
    AMarkedShareIsGoneFromEveryRead => "from its mark on, a share and its versions answer not found and its owner's list leaves it out, and a second mark answers the first with its owner and time",
    ADeletedShareLeavesNoItemThatNamesIt => "a finished delete leaves no share, version, grant, grantee entry, comment, event, response link, activity entry, access request, seen marker, file or mark of the share",
    ADeleteLeavesEveryOtherShareUnchanged => "a delete leaves every read of another share as it was",
    AStoppedDeleteIsFinishedByARerun => "a delete stopped after any step leaves the share unreadable and marked, and a run of every step again leaves nothing of it",
    AWriteAfterTheMarkIsRefused => "after a share's mark, a publish, a grant, a comment, a reply, an access request, a response link either way, an activity entry for a link either way and a seen mark on it are refused and write nothing, and the same writes before the mark succeed",
    AWriteAfterTheDeleteIsRefused => "after a finished delete, a publish, a grant, a comment, a reply, an access request, a response link either way, an activity entry for a link either way and a seen mark on the removed share are refused and write nothing",
    AStepNeedsTheStoredMark => "a step of a delete with a mark that the store does not hold, for a share no delete marked or with another start time, answers not found and removes nothing",
    StoppedDeletesAreFoundByAge => "the stopped list holds each mark put on before the given time, oldest first, and no younger mark",
    FixtureIsUnusable => "the fixture holds a value that its type refuses",
    TheStoreFailedUnexpectedly => "the store returned an error that no clause expects",
}

/// A clause that an implementation breaks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("contract clause broken: {clause}: {detail}")]
pub struct Violation {
    clause: Clause,
    detail: String,
}

impl Violation {
    pub(crate) fn new(clause: Clause, detail: impl fmt::Debug) -> Self {
        Self {
            clause,
            detail: format!("{detail:?}"),
        }
    }

    /// The clause that failed.
    #[must_use]
    pub fn clause(&self) -> Clause {
        self.clause
    }

    /// What the implementation did instead.
    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

/// Returns `Ok` when `condition` holds, and a [`Violation`] of `clause`
/// with `detail` when it does not.
pub(crate) fn ensure(
    condition: bool,
    clause: Clause,
    detail: impl FnOnce() -> String,
) -> Result<(), Violation> {
    if condition {
        Ok(())
    } else {
        Err(Violation::new(clause, detail()))
    }
}

/// Turns a refusal by a fixture value into a [`Violation`].
pub(crate) fn fixture<T, E: fmt::Debug>(parsed: Result<T, E>) -> Result<T, Violation> {
    parsed.map_err(|error| Violation::new(Clause::FixtureIsUnusable, error))
}

/// Which kind of people a suite's fixture names, so that each store is
/// checked with people named by address and with people named by
/// username. The team, token, session, share and grant suites take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum People {
    /// People named by address, such as `owner@example.com`.
    Emails,
    /// People named by username, such as `owner`, whose sign-in verified
    /// an address such as `owner@example.com` beside it.
    Usernames,
}

impl People {
    /// Both kinds, for a test that runs a clause once with each.
    pub const ALL: [Self; 2] = [Self::Emails, Self::Usernames];

    /// The person `stem` names: `stem@example.com` or `stem`.
    pub(crate) fn person(self, stem: &str) -> Result<crate::Person, Violation> {
        match self {
            Self::Emails => fixture(crate::Email::try_from(
                format!("{stem}@example.com").as_str(),
            ))
            .map(crate::Person::Email),
            Self::Usernames => {
                fixture(crate::Username::try_from(stem)).map(crate::Person::Username)
            }
        }
    }

    /// The id of the person `stem` names.
    pub(crate) fn id(self, stem: &str) -> Result<crate::PersonId, Violation> {
        self.person(stem).map(|person| person.principal_id())
    }

    /// A signed-in principal for the person `stem` names, with the address
    /// `stem@example.com` as its verified email.
    pub(crate) fn principal(self, stem: &str) -> Result<crate::Principal, Violation> {
        let person = self.person(stem)?;
        let email = fixture(crate::Email::try_from(
            format!("{stem}@example.com").as_str(),
        ))?;
        Ok(crate::Principal::with_person(
            person.principal_id().into_principal(),
            person,
            Some(email),
        ))
    }
}

/// Turns an error that no clause expects into a [`Violation`].
pub(crate) fn unexpected<T, E: fmt::Debug>(result: Result<T, E>) -> Result<T, Violation> {
    result.map_err(|error| Violation::new(Clause::TheStoreFailedUnexpectedly, error))
}
