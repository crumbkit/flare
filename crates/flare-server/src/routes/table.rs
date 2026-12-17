//! The route table itself, which `routes.rs` describes.

use super::{Handler, Need, Route, Sites, route};
use crate::handlers::ApiRoute;
use flare_core::Access;
use http::Method;

const OPEN: (Need, Option<Access>) = (Need::Nothing, None);
const READ: (Need, Option<Access>) = (Need::Credential, Some(Access::Read));
const TOKEN: (Need, Option<Access>) = (Need::Token, None);
const BROWSER: (Need, Option<Access>) = (Need::TokenOrCookie, None);

/// The table.
pub(crate) static ROUTES: [Route; 56] = [
    route(Method::GET, "/up", OPEN, Handler::Up, Sites::Both),
    route(Method::GET, "/ready", OPEN, Handler::Ready, Sites::Local),
    route(Method::GET, "/launch", OPEN, Handler::Launch, Sites::Local),
    route(
        Method::GET,
        "/auth/oidc/finish",
        OPEN,
        Handler::Finish,
        Sites::Local,
    ),
    route(
        Method::GET,
        "/auth/oidc/start",
        OPEN,
        Handler::OidcStart,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/auth/oidc/callback",
        OPEN,
        Handler::OidcCallback,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/flare/style.css",
        OPEN,
        Handler::Style,
        Sites::Both,
    ),
    route(
        Method::GET,
        "/flare/assets/<name>",
        OPEN,
        Handler::Asset,
        Sites::Both,
    ),
    // The reader's appearance writes only a cookie in their browser.
    route(
        Method::POST,
        "/flare/appearance",
        OPEN,
        Handler::Appearance,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/",
        (Need::Credential, None),
        Handler::Root,
        Sites::Both,
    ),
    // The ask route comes before the reading page's, whose pattern ends in
    // <name>. It is the hosted site's one form post outside /api/, which
    // hosted::check admits only with the site's Origin and
    // Sec-Fetch-Site: same-origin. It writes an access request and never
    // a board record.
    route(
        Method::POST,
        "/s/<name>/access",
        (Need::Credential, None),
        Handler::Ask,
        Sites::Hosted,
    ),
    // The compare page precedes the reading page, whose pattern takes the
    // rest of the path after `/s/`.
    route(
        Method::GET,
        "/s/<name>/compare",
        (Need::Credential, None),
        Handler::Compare,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/s/<name>",
        (Need::Credential, None),
        Handler::Read,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/inbox",
        (Need::Credential, None),
        Handler::Inbox,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/mine",
        (Need::Credential, None),
        Handler::Mine,
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/flare/usage",
        (Need::CookieOrJsonToken, None),
        Handler::Usage,
        Sites::Hosted,
    ),
    route(Method::GET, "/flare/", READ, Handler::Index, Sites::Both),
    route(
        Method::GET,
        "/pages/<name>",
        READ,
        Handler::Page,
        Sites::Both,
    ),
    route(
        Method::GET,
        "/b/<name>",
        READ,
        Handler::Binding,
        Sites::Local,
    ),
    route(
        Method::POST,
        "/b/<name>",
        (Need::Session, Some(Access::Write)),
        Handler::Edit,
        Sites::Local,
    ),
    route(
        Method::POST,
        "/launch/codes",
        (Need::Bearer, None),
        Handler::Codes,
        Sites::Local,
    ),
    route(
        Method::GET,
        "/launch/probe",
        OPEN,
        Handler::Probe,
        Sites::Local,
    ),
    route(
        Method::GET,
        "/cli/login",
        OPEN,
        Handler::Api(ApiRoute::CliLogin),
        Sites::Hosted,
    ),
    // The confirmation page's form, which `hosted::check` admits only from
    // the site's own origin. Its handler checks the session itself.
    route(
        Method::POST,
        "/cli/login",
        OPEN,
        Handler::Api(ApiRoute::CliAnswer),
        Sites::Hosted,
    ),
    route(
        Method::POST,
        "/api/tokens/exchange",
        OPEN,
        Handler::Api(ApiRoute::Exchange),
        Sites::Hosted,
    ),
    route(
        Method::DELETE,
        "/api/tokens/<name>",
        TOKEN,
        Handler::Api(ApiRoute::RevokeToken),
        Sites::Hosted,
    ),
    route(
        Method::POST,
        "/api/shares",
        TOKEN,
        Handler::Api(ApiRoute::CreateShare),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/shares",
        TOKEN,
        Handler::Api(ApiRoute::ListShares),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/shares/<name>/versions/<n>/files/<file>",
        BROWSER,
        Handler::Api(ApiRoute::ShareFile),
        Sites::Hosted,
    ),
    // The responses route comes before the share's own, whose pattern
    // ends in <name> and would otherwise take `abc/responses` as the name.
    route(
        Method::GET,
        "/api/shares/<name>/responses",
        BROWSER,
        Handler::Api(ApiRoute::Responses),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/shares/<name>",
        TOKEN,
        Handler::Api(ApiRoute::OpenShare),
        Sites::Hosted,
    ),
    route(
        Method::POST,
        "/api/shares/<name>/versions",
        TOKEN,
        Handler::Api(ApiRoute::PublishVersion),
        Sites::Hosted,
    ),
    route(
        Method::POST,
        "/api/grants/<name>",
        BROWSER,
        Handler::Api(ApiRoute::Grant),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/grants/<name>",
        BROWSER,
        Handler::Api(ApiRoute::ListGrants),
        Sites::Hosted,
    ),
    route(
        Method::DELETE,
        "/api/grants/<name>",
        BROWSER,
        Handler::Api(ApiRoute::RevokeGrants),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/recipients",
        BROWSER,
        Handler::Api(ApiRoute::Recipients),
        Sites::Hosted,
    ),
    route(
        Method::DELETE,
        "/api/recipients/<name>",
        BROWSER,
        Handler::Api(ApiRoute::ForgetRecipient),
        Sites::Hosted,
    ),
    route(
        Method::POST,
        "/api/teams",
        TOKEN,
        Handler::Api(ApiRoute::CreateTeam),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/teams",
        BROWSER,
        Handler::Api(ApiRoute::ListTeams),
        Sites::Hosted,
    ),
    // The members and owner routes come before the team's own, whose
    // pattern ends in <name> and would otherwise take `design/members` as
    // the name.
    route(
        Method::POST,
        "/api/teams/<name>/members",
        TOKEN,
        Handler::Api(ApiRoute::AddMembers),
        Sites::Hosted,
    ),
    route(
        Method::DELETE,
        "/api/teams/<name>/members",
        TOKEN,
        Handler::Api(ApiRoute::RemoveMembers),
        Sites::Hosted,
    ),
    route(
        Method::PUT,
        "/api/teams/<name>/owner",
        TOKEN,
        Handler::Api(ApiRoute::TransferTeam),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/teams/<name>",
        TOKEN,
        Handler::Api(ApiRoute::ShowTeam),
        Sites::Hosted,
    ),
    route(
        Method::DELETE,
        "/api/teams/<name>",
        TOKEN,
        Handler::Api(ApiRoute::DeleteTeam),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/activity",
        BROWSER,
        Handler::Api(ApiRoute::Activity),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/comments",
        BROWSER,
        Handler::Api(ApiRoute::Comments),
        Sites::Hosted,
    ),
    route(
        Method::POST,
        "/api/comments",
        BROWSER,
        Handler::Api(ApiRoute::PostComment),
        Sites::Hosted,
    ),
    route(
        Method::PATCH,
        "/api/comments/<name>",
        BROWSER,
        Handler::Api(ApiRoute::EditComment),
        Sites::Hosted,
    ),
    route(
        Method::DELETE,
        "/api/comments/<name>",
        BROWSER,
        Handler::Api(ApiRoute::DeleteComment),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/cursors/<name>",
        TOKEN,
        Handler::Api(ApiRoute::Cursor),
        Sites::Hosted,
    ),
    route(
        Method::PUT,
        "/api/cursors/<name>",
        TOKEN,
        Handler::Api(ApiRoute::SaveCursor),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/search",
        TOKEN,
        Handler::Api(ApiRoute::Search),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/inbox",
        BROWSER,
        Handler::Api(ApiRoute::Inbox),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/access-requests",
        TOKEN,
        Handler::Api(ApiRoute::AccessRequests),
        Sites::Hosted,
    ),
    route(
        Method::PUT,
        "/api/seen/<name>",
        BROWSER,
        Handler::Api(ApiRoute::Seen),
        Sites::Hosted,
    ),
    route(
        Method::GET,
        "/api/search/fields",
        TOKEN,
        Handler::Api(ApiRoute::SearchFields),
        Sites::Hosted,
    ),
];
