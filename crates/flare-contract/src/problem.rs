//! [`ProblemDocument`]: every refusal of the JSON API, as an RFC 9457
//! problem document with a `flare::<area>::<kind>` code and the recovery
//! that the `flare` command prints, in crumbkit's JSON shape.

use crate::search::SearchError;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Defines [`ApiCode`] with its spelling, status, title and recovery.
macro_rules! codes {
    ($($variant:ident => ($text:literal, $status:literal, $title:literal, $recovery:expr),)*) => {
        /// The codes of the JSON API's refusals.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum ApiCode {
            $(#[doc = $title] $variant,)*
        }

        impl ApiCode {
            /// Every code.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The code's spelling, such as `flare::shares::not_found`.
            #[must_use]
            pub const fn text(self) -> &'static str {
                match self { $(Self::$variant => $text,)* }
            }

            /// The HTTP status.
            #[must_use]
            pub const fn status(self) -> u16 {
                match self { $(Self::$variant => $status,)* }
            }

            /// The one-line title.
            #[must_use]
            pub const fn title(self) -> &'static str {
                match self { $(Self::$variant => $title,)* }
            }

            /// What the caller does next. `server` is the deployment's
            /// origin, which `flare login` names.
            ///
            /// The text is for a caller of the API. The `flare` command
            /// knows which command it ran, so for some codes it prints a
            /// typed call or a repair of its own in place of this text.
            #[must_use]
            pub fn recovery(self, server: &str) -> Recovery {
                let make: fn(&str) -> Recovery = match self { $(Self::$variant => $recovery,)* };
                make(server)
            }

            /// The code that `text` spells, if any.
            #[must_use]
            pub fn from_text(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|code| code.text() == text)
            }
        }
    };
}

fn hint(text: &str) -> Recovery {
    Recovery::Hint {
        text: text.to_owned(),
    }
}

codes! {
    ShareNotFound => ("flare::shares::not_found", 404, "No flare with this id is shared with you.",
        |_| hint("check the flare id, or ask its owner to share it with you")),
    NotACreator => ("flare::shares::not_a_creator", 403, "Only the deployment's creators may share.",
        |_| hint("ask the operator of this flare deployment to add your address to its creators list")),
    ShareInvalid => ("flare::shares::invalid", 400, "The share's title or content is not valid.",
        |_| hint("fix the title or the file as the detail says")),
    ShareTooLarge => ("flare::shares::too_large", 413, "A Markdown share holds at most 256 KiB.",
        |_| hint("split the file into shares of at most 256 KiB")),
    ShareForbidden => ("flare::shares::forbidden", 403, "Your role on this flare does not let you make this change.",
        |_| hint("ask the flare's owner to make the change")),
    TooManyShares => ("flare::shares::too_many", 409, "You own as many shares as one person may.",
        |_| hint("ask the operator to raise the limit")),
    TooManyVersions => ("flare::versions::too_many", 409, "A share holds at most 100 versions.",
        |_| hint("share the file again as a new share")),
    VersionKindChanged => ("flare::versions::kind_changed", 422, "A new version holds the kind of file that its share holds: Markdown or HTML.",
        |_| hint("share the file as a new share instead")),
    TooManyFlares => ("flare::shares::too_many_flares", 400, "A request names at most 16 flares.",
        |_| hint("name at most 16 flares with --re or in one activity call")),
    PartlyShared => ("flare::shares::partly_shared", 409, "The share was created, and some of its grants or responses were not written.",
        |_| hint("run flare grant with the share id, --with and --re to finish")),
    NoVerifiedEmail => ("flare::shares::no_email", 403, "Your sign-in has no verified email address.",
        |server| Recovery::Run { call: format!("flare login {server}") }),
    NoUsername => ("flare::shares::no_username", 403, "Your sign-in has no username, and this deployment names people by username.",
        |server| Recovery::Run { call: format!("flare login {server}") }),
    SharesBadCursor => ("flare::shares::bad_cursor", 400, "The cursor is not one this flare wrote for this list of shares.",
        |_| hint("pass the cursor that the last flare shares printed, or none to start over")),
    SharesUnavailable => ("flare::shares::unavailable", 503, "The share stores did not answer.",
        |_| Recovery::Retry),
    EveryoneUnbounded => ("flare::grants::everyone_unbounded", 409, "This deployment admits anyone to sign in, so a flare cannot be opened to everyone.",
        |_| hint("name people or a team with --with, or ask the operator to turn on hosted.everyone_signed_in")),
    TeamNotFound => ("flare::teams::not_found", 404, "No team with this name has you as a member.",
        |_| hint("ask the team's owner to add you")),
    TeamNameInvalid => ("flare::teams::invalid_name", 400, "A team's name is 1 to 40 lowercase letters, digits and dashes.",
        |_| hint("name the team with lowercase letters, digits and dashes, such as design-review")),
    TeamNameTaken => ("flare::teams::name_taken", 409, "A team with this name exists, or is being deleted.",
        |_| hint("pick another name")),
    TeamNotAMember => ("flare::teams::not_a_member", 409, "A team passes only to one of its members.",
        |_| hint("add the person to the team with flare teams add, then transfer it")),
    TeamNotACreator => ("flare::teams::not_a_creator", 403, "Only the deployment's creators may create a team.",
        |_| hint("ask the operator of this flare deployment to add your address to its creators list")),
    TeamForbidden => ("flare::teams::forbidden", 403, "Only the team's owner may make this change.",
        |_| hint("ask the team's owner to make the change")),
    TeamOwnerCannotLeave => ("flare::teams::owner_cannot_leave", 409, "The team's owner cannot leave the team.",
        |_| hint("delete the team instead")),
    TooManyMembers => ("flare::teams::too_many_members", 409, "A team has at most 256 members.",
        |_| hint("remove a member you no longer need")),
    TooManyTeamsOwned => ("flare::teams::too_many_owned", 409, "One person owns at most 20 teams.",
        |_| hint("delete a team you no longer need")),
    TooManyTeamsJoined => ("flare::teams::too_many_joined", 409, "One person belongs to at most 32 teams.",
        |_| hint("the person leaves a team, or its owner removes them")),
    TeamsManagedElsewhere => ("flare::teams::managed_elsewhere", 403, "This deployment manages its teams in its own directory, so flare cannot change them.",
        |_| hint("change the team in the deployment's directory")),
    TeamsUnavailable => ("flare::teams::unavailable", 503, "The team store did not answer.",
        |_| Recovery::Retry),
    TooManyGrants => ("flare::grants::too_many", 409, "A flare is shared with at most 256 people.",
        |_| hint("revoke a grant you no longer need")),
    GrantChanged => ("flare::grants::changed", 409, "A grant changed while yours was written.",
        |_| Recovery::Retry),
    GrantThroughTeam => ("flare::grants::through_team", 409, "This flare reaches you through a team or an everyone grant, so you hold no grant of your own to leave.",
        |_| hint("leaving a team also ends your access to everything else shared with that team; if a team gives you the flare and you still want to leave the team, run flare teams remove <team> --with <your address>; if an everyone grant does, ask the flare's owner to revoke it")),
    NotAnAddress => ("flare::recipients::not_an_address", 400, "Each --with names an email address on this deployment.",
        |_| hint("name each recipient by address, such as --with ana@example.org")),
    NotAUsername => ("flare::recipients::not_a_username", 400, "Each --with names a username on this deployment.",
        |_| hint("name each recipient by username, such as --with ana")),
    RecipientsUnavailable => ("flare::recipients::unavailable", 503, "The recipients directory did not answer.",
        |_| Recovery::Retry),
    CreatorsUnavailable => ("flare::creators::unavailable", 503, "The directory that says who may share did not answer.",
        |_| Recovery::Retry),
    SignInNeeded => ("flare::tokens::sign_in_needed", 401, "Your token is missing, unknown, expired or revoked, or this server no longer admits its owner.",
        |server| Recovery::Run { call: format!("flare login {server}") }),
    CodeRefused => ("flare::tokens::code_refused", 403, "This server refused the login code. It may be unknown, already used or expired, or its owner may no longer be admitted.",
        |server| Recovery::Run { call: format!("flare login {server}") }),
    TokenNotFound => ("flare::tokens::not_found", 404, "You hold no token with this id.",
        |_| hint("name one of your own tokens")),
    TokensUnavailable => ("flare::tokens::unavailable", 503, "The token store did not answer.",
        |_| Recovery::Retry),
    BadCursor => ("flare::activity::bad_cursor", 400, "The cursor is not one this flare wrote.",
        |_| hint("pass the cursor that the last flare activity printed, or none to start over")),
    ResponsesBadCursor => ("flare::responses::bad_cursor", 400, "The cursor is not one this flare wrote for this flare's responses.",
        |_| hint("reload the page, or pass the before cursor of the last page of this flare's responses")),
    ActivityUnavailable => ("flare::activity::unavailable", 503, "The activity store did not answer.",
        |_| Recovery::Retry),
    InboxUnavailable => ("flare::inbox::unavailable", 503, "A store did not answer, so the Inbox could not say what is new.",
        |_| Recovery::Retry),
    SeenUnavailable => ("flare::markers::unavailable", 503, "The seen store did not answer, so the flare may still show as new.",
        |_| Recovery::Retry),
    PastRecipientsUnavailable => ("flare::suggestions::unavailable", 503, "Your list of past recipients did not answer.",
        |_| Recovery::Retry),
    CommentNotFound => ("flare::comments::not_found", 404, "No comment with this id is visible to you.",
        |_| hint("check the comment id; a comment on a flare you cannot open is not visible")),
    NotCommentAuthor => ("flare::comments::not_author", 403, "Only a comment's author edits or deletes it.",
        |_| hint("write a reply of your own instead")),
    ReplyDepth => ("flare::comments::reply_depth", 400, "A reply has no replies.",
        |_| hint("reply to the comment that the reply answers")),
    CommentInvalid => ("flare::comments::invalid", 400, "A comment is 1 to 8,000 characters of plain text.",
        |_| hint("shorten the text, or remove control characters, as the detail says")),
    AnchorOnReply => ("flare::comments::anchor_on_reply", 400, "A reply quotes no text of the page; only a comment does.",
        |_| hint("send the reply without an anchor, or quote the text in a new comment")),
    AnchorKind => ("flare::comments::anchor_kind", 400, "Only a Markdown flare's text can be quoted.",
        |_| hint("send the comment without an anchor, as a comment on the whole flare")),
    AnchorInvalid => ("flare::comments::anchor_invalid", 400, "A quote is 3 to 500 characters with at most 64 characters of page text on each side, from a version of the flare.",
        |_| hint("select between 3 and 500 characters on a version the flare has, as the detail says")),
    TooManyComments => ("flare::comments::too_many", 409, "A flare holds at most 2,000 comments and replies.",
        |_| hint("share the file again as a new flare to continue the discussion")),
    TooManyYourComments => ("flare::comments::too_many_yours", 409, "One person writes at most 200 comments and replies on a flare; its owner has no such limit.",
        |_| hint("edit one of your comments, or ask the flare's owner to share the file again as a new flare")),
    CommentsUnavailable => ("flare::comments::unavailable", 503, "The comment store did not answer.",
        |_| Recovery::Retry),
    CursorNotFound => ("flare::cursors::not_found", 404, "You have saved no cursor with this name.",
        |_| hint("start from the beginning; GET /api/activity with since_last saves the cursor")),
    TooManyCursors => ("flare::cursors::too_many", 409, "A person keeps at most 32 named cursors.",
        |_| hint("reuse one of your cursor names")),
    ImageTooLarge => ("flare::images::too_large", 413, "An image holds at most 5 MiB.",
        |_| hint("make the image smaller, such as by saving a screenshot as JPEG, and share again")),
    TooManyImages => ("flare::images::too_many", 422, "A document carries at most 10 images.",
        |_| hint("show at most 10 images in one document, or split it into several shares")),
    ImageBadPath => ("flare::images::bad_path", 422, "An image's name is a relative path inside the document's folder.",
        |_| hint("name the image with a relative path such as img/chart.png, with no .. or leading /")),
    ImageDuplicate => ("flare::images::duplicate", 422, "Two images in one request have the same path.",
        |_| hint("send each image once")),
    ImageUnused => ("flare::images::unused", 422, "The request carries an image that the document does not show.",
        |_| hint("send only the images that the Markdown names")),
    ImageFormatRefused => ("flare::images::format_refused", 422, "flare accepts PNG, JPEG, GIF and WebP images.",
        |_| hint("convert the image to PNG; SVG and other formats are refused")),
    ImageUnreadable => ("flare::images::unreadable", 422, "An image's file is damaged or cut short.",
        |_| hint("save the image again from the program that made it")),
    NotAnImage => ("flare::images::not_an_image", 422, "An image's file does not decode as the format it starts as.",
        |_| hint("save the image again from the program that made it")),
    TooManyPixels => ("flare::images::too_many_pixels", 422, "An image is at most 16,384 pixels on a side and 40 million pixels in all, and decodes in at most 256 MiB.",
        |_| hint("scale the image down and share again")),
    HtmlNoContentHost => ("flare::html::no_content_host", 422, "This deployment has no content host, so it cannot serve uploaded HTML.",
        |_| hint("ask the operator to set hosted.content_origin, or share a .md file")),
    HtmlTooLarge => ("flare::html::too_large", 413, "An uploaded HTML file holds at most 4 MiB.",
        |_| hint("make the file smaller, such as by inlining fewer or smaller assets, and share again")),
    HtmlNotUtf8 => ("flare::html::not_utf8", 422, "An uploaded HTML file must be valid UTF-8.",
        |_| hint("save the file as UTF-8 and share again")),
    HtmlNeedsForm => ("flare::html::needs_form", 415, "An HTML share is uploaded as a multipart form with an html part.",
        |_| hint("send the HTML file as a multipart form with an html part")),
    BadBody => ("flare::requests::bad_body", 400, "The request's body is not the JSON this route takes.",
        |_| hint("send the body that schema/flare-api.schema.json describes")),
    BadQuery => ("flare::requests::bad_query", 400, "The request's query is missing a value or holds a malformed one.",
        |_| hint("send the query that docs/hosting.md describes")),
    NotFound => ("flare::requests::not_found", 404, "This server has no API at this path.",
        |_| hint("check the server's address and the path; a server that runs an older flare lacks newer paths, and a server without the share API has none")),
    MethodNotAllowed => ("flare::requests::method_not_allowed", 405, "This API path does not take that method.",
        |_| hint("check the method; a server that runs an older flare lacks newer methods")),
    WrongHost => ("flare::requests::wrong_host", 403, "The request's Host header is not this server's address.",
        |_| hint("send the request to the address that the operator of this server gives; a proxy in front of the server passes the Host header unchanged")),
    NotThisMachine => ("flare::requests::not_this_machine", 403, "The request did not come from this machine.",
        |_| hint("send the request from the machine that runs the server")),
    WrongOrigin => ("flare::requests::wrong_origin", 403, "The request's Origin, Sec-Fetch or Content-Type headers do not show that a page of this site sent it.",
        |_| hint("send a bearer token from a program; a page of the site sends its session cookie with Sec-Fetch-Site: same-origin, and with a write also its own Origin and Content-Type: application/json")),
    HeadersTooLarge => ("flare::requests::headers_too_large", 431, "The request's headers are larger than 32 KiB.",
        |_| hint("send fewer or shorter headers, such as a shorter token or fewer cookies")),
    BodyTooLarge => ("flare::requests::body_too_large", 413, "The request's body is larger than 1 MiB.",
        |_| hint("send a smaller body; a Markdown share holds at most 256 KiB")),
    UploadTooLarge => ("flare::requests::upload_too_large", 413, "The request's body, a document with its images or an HTML file, is larger than 4 MiB.",
        |_| hint("make the images or the HTML file smaller, such as by saving screenshots as JPEG")),
    SlowBody => ("flare::requests::slow_body", 408, "The request's body took longer than 10 seconds to arrive.",
        |_| hint("send the request over a faster connection, or send a smaller body")),
    UnreadableBody => ("flare::requests::unreadable_body", 400, "The request's body could not be read to its end.",
        |_| Recovery::Retry),
    BadCredential => ("flare::tokens::bad_credential", 401, "The request's credential is malformed or repeated.",
        |_| hint("send the credential once, as one Authorization: Bearer <token> header or one session cookie")),
    ServerBusy => ("flare::server::busy", 503, "The server is busy, so it did not start the request.",
        |_| Recovery::Retry),
    ServerDeadline => ("flare::server::deadline", 503, "The request took longer than 30 seconds, and the server stopped it.",
        |_| hint("send a read again; before you send a write again, check whether the first one was made")),
    ServerFault => ("flare::server::fault", 500, "The server failed while answering. The failure is in its log.",
        |_| hint("send a read again; before you send a write again, check whether the first one was made")),
    SearchInvalid => ("flare::search::invalid", 422, "The search has an error, so it did not run.",
        |_| hint("fix each part that an error names, as its message says; docs/search.md shows the syntax")),
    UnknownPerson => ("flare::search::unknown_person", 422, "The search names a person this server does not know.",
        |_| hint("name the person with from:me, an email address or a name this server knows")),
}

/// The schema lists every code's spelling with its title, so a caller reads
/// from the published schema which codes a refusal may hold.
impl JsonSchema for ApiCode {
    fn schema_name() -> Cow<'static, str> {
        "ApiCode".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let codes: Vec<Schema> = Self::ALL
            .iter()
            .map(|code| {
                json_schema!({
                    "type": "string",
                    "const": code.text(),
                    "description": code.title(),
                })
            })
            .collect();
        json_schema!({
            "description": "The codes of the JSON API's refusals.",
            "oneOf": codes,
        })
    }
}

/// The schema of a field that holds an [`ApiCode`]: each known code, or any
/// other text, so a later release can add a code and its answers still match
/// this release's schema.
pub(crate) enum SentCode {}

impl JsonSchema for SentCode {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SentCode".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "anyOf": [
                generator.subschema_for::<ApiCode>(),
                {"type": "string", "description": "A code that a newer server added."},
            ],
        })
    }
}

/// What the caller does next, in the shape of crumbkit's JSON failure
/// document: an object tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Recovery {
    /// Run this command line.
    Run {
        /// The command line, such as `flare login https://flare.example.org`.
        call: String,
    },
    /// Run the same command again later.
    Retry,
    /// Follow this advice.
    Hint {
        /// The advice.
        text: String,
    },
}

/// An RFC 9457 problem document with flare's code and recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct ProblemDocument {
    /// Always `about:blank`: the code names the problem.
    #[serde(rename = "type")]
    pub kind: String,
    /// The one-line title.
    pub title: String,
    /// The HTTP status.
    pub status: u16,
    /// The stable code, `flare::<area>::<kind>`. A newer server may send a
    /// code that this list does not hold.
    #[schemars(with = "SentCode")]
    pub code: String,
    /// What the caller does next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<Recovery>,
    /// What exactly is wrong, when the title does not say. It never holds
    /// an address or a secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The id of the flare that a partly finished share created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flare: Option<String>,
    /// Each error of a search that did not run, in the order of its text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<SearchError>,
    /// The members that a team change added or removed before a store
    /// refusal stopped it, as the success answer's `changed` names them.
    /// A repeat of the same change is safe: it changes only the others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
}

impl ProblemDocument {
    /// The document for `code` on the deployment at `server`.
    #[must_use]
    pub fn new(code: ApiCode, server: &str) -> Self {
        Self {
            kind: "about:blank".to_owned(),
            title: code.title().to_owned(),
            status: code.status(),
            code: code.text().to_owned(),
            recovery: Some(code.recovery(server)),
            detail: None,
            flare: None,
            errors: Vec::new(),
            changed: Vec::new(),
        }
    }

    /// The same document with `detail`.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The same document listing the errors of a search.
    #[must_use]
    pub fn with_errors(mut self, errors: Vec<SearchError>) -> Self {
        self.errors = errors;
        self
    }

    /// The same document naming the members a team change wrote before it
    /// stopped.
    #[must_use]
    pub fn with_changed(mut self, changed: Vec<String>) -> Self {
        self.changed = changed;
        self
    }

    /// The same document naming the flare `flare`.
    #[must_use]
    pub fn with_flare(mut self, flare: impl Into<String>) -> Self {
        self.flare = Some(flare.into());
        self
    }
}

#[cfg(test)]
mod tests;
