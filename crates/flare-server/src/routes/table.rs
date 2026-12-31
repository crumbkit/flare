//! The route table itself, which `routes.rs` describes.

use super::{Handler, Need, Route, route};
use crate::handlers::ApiRoute;
use http::Method;

const OPEN: Need = Need::Nothing;
const READ: Need = Need::Credential;
const TOKEN: Need = Need::Token;
const BROWSER: Need = Need::TokenOrCookie;

/// The table.
pub(crate) static ROUTES: [Route; 50] = [
    route(Method::GET, "/up", OPEN, Handler::Up),
    route(Method::GET, "/ready", OPEN, Handler::Ready),
    route(Method::GET, "/auth/oidc/start", OPEN, Handler::OidcStart),
    route(
        Method::GET,
        "/auth/oidc/callback",
        OPEN,
        Handler::OidcCallback,
    ),
    route(Method::GET, "/flare/style.css", OPEN, Handler::Style),
    route(Method::GET, "/flare/assets/<name>", OPEN, Handler::Asset),
    // The reader's appearance writes only a cookie in their browser.
    route(Method::POST, "/flare/appearance", OPEN, Handler::Appearance),
    route(Method::GET, "/", READ, Handler::Root),
    // The ask route comes before the reading page's, whose pattern ends in
    // <name>. It is the hosted site's one form post outside /api/, which
    // hosted::check admits only with the site's Origin and
    // Sec-Fetch-Site: same-origin. It writes an access request and never
    // a board record.
    route(Method::POST, "/s/<name>/access", READ, Handler::Ask),
    // The compare page precedes the reading page, whose pattern takes the
    // rest of the path after `/s/`.
    route(Method::GET, "/s/<name>/compare", READ, Handler::Compare),
    route(Method::GET, "/s/<name>", READ, Handler::Read),
    route(Method::GET, "/inbox", READ, Handler::Inbox),
    route(Method::GET, "/mine", READ, Handler::Mine),
    route(
        Method::GET,
        "/flare/usage",
        Need::CookieOrJsonToken,
        Handler::Usage,
    ),
    route(
        Method::GET,
        "/cli/login",
        OPEN,
        Handler::Api(ApiRoute::CliLogin),
    ),
    // The confirmation page's form, which `hosted::check` admits only from
    // the site's own origin. Its handler checks the session itself.
    route(
        Method::POST,
        "/cli/login",
        OPEN,
        Handler::Api(ApiRoute::CliAnswer),
    ),
    route(
        Method::POST,
        "/api/tokens/exchange",
        OPEN,
        Handler::Api(ApiRoute::Exchange),
    ),
    route(
        Method::DELETE,
        "/api/tokens/<name>",
        TOKEN,
        Handler::Api(ApiRoute::RevokeToken),
    ),
    route(
        Method::POST,
        "/api/shares",
        TOKEN,
        Handler::Api(ApiRoute::CreateShare),
    ),
    route(
        Method::GET,
        "/api/shares",
        TOKEN,
        Handler::Api(ApiRoute::ListShares),
    ),
    route(
        Method::GET,
        "/api/shares/<name>/versions/<n>/files/<file>",
        BROWSER,
        Handler::Api(ApiRoute::ShareFile),
    ),
    // The responses and document routes come before the share's own, whose
    // pattern ends in <name> and would otherwise take `abc/responses` or
    // `abc/document` as the name.
    route(
        Method::GET,
        "/api/shares/<name>/responses",
        BROWSER,
        Handler::Api(ApiRoute::Responses),
    ),
    route(
        Method::GET,
        "/api/shares/<name>/document",
        BROWSER,
        Handler::Api(ApiRoute::Document),
    ),
    route(
        Method::GET,
        "/api/shares/<name>",
        TOKEN,
        Handler::Api(ApiRoute::OpenShare),
    ),
    route(
        Method::DELETE,
        "/api/shares/<name>",
        TOKEN,
        Handler::Api(ApiRoute::DeleteShare),
    ),
    route(
        Method::POST,
        "/api/shares/<name>/versions",
        TOKEN,
        Handler::Api(ApiRoute::PublishVersion),
    ),
    route(
        Method::POST,
        "/api/grants/<name>",
        BROWSER,
        Handler::Api(ApiRoute::Grant),
    ),
    route(
        Method::GET,
        "/api/grants/<name>",
        BROWSER,
        Handler::Api(ApiRoute::ListGrants),
    ),
    route(
        Method::DELETE,
        "/api/grants/<name>",
        BROWSER,
        Handler::Api(ApiRoute::RevokeGrants),
    ),
    route(
        Method::GET,
        "/api/recipients",
        BROWSER,
        Handler::Api(ApiRoute::Recipients),
    ),
    route(
        Method::DELETE,
        "/api/recipients/<name>",
        BROWSER,
        Handler::Api(ApiRoute::ForgetRecipient),
    ),
    route(
        Method::POST,
        "/api/teams",
        TOKEN,
        Handler::Api(ApiRoute::CreateTeam),
    ),
    route(
        Method::GET,
        "/api/teams",
        BROWSER,
        Handler::Api(ApiRoute::ListTeams),
    ),
    // The members and owner routes come before the team's own, whose
    // pattern ends in <name> and would otherwise take `design/members` as
    // the name.
    route(
        Method::POST,
        "/api/teams/<name>/members",
        TOKEN,
        Handler::Api(ApiRoute::AddMembers),
    ),
    route(
        Method::DELETE,
        "/api/teams/<name>/members",
        TOKEN,
        Handler::Api(ApiRoute::RemoveMembers),
    ),
    route(
        Method::PUT,
        "/api/teams/<name>/owner",
        TOKEN,
        Handler::Api(ApiRoute::TransferTeam),
    ),
    route(
        Method::GET,
        "/api/teams/<name>",
        TOKEN,
        Handler::Api(ApiRoute::ShowTeam),
    ),
    route(
        Method::DELETE,
        "/api/teams/<name>",
        TOKEN,
        Handler::Api(ApiRoute::DeleteTeam),
    ),
    route(
        Method::GET,
        "/api/activity",
        BROWSER,
        Handler::Api(ApiRoute::Activity),
    ),
    route(
        Method::GET,
        "/api/comments",
        BROWSER,
        Handler::Api(ApiRoute::Comments),
    ),
    route(
        Method::POST,
        "/api/comments",
        BROWSER,
        Handler::Api(ApiRoute::PostComment),
    ),
    route(
        Method::PATCH,
        "/api/comments/<name>",
        BROWSER,
        Handler::Api(ApiRoute::EditComment),
    ),
    route(
        Method::DELETE,
        "/api/comments/<name>",
        BROWSER,
        Handler::Api(ApiRoute::DeleteComment),
    ),
    route(
        Method::GET,
        "/api/cursors/<name>",
        TOKEN,
        Handler::Api(ApiRoute::Cursor),
    ),
    route(
        Method::PUT,
        "/api/cursors/<name>",
        TOKEN,
        Handler::Api(ApiRoute::SaveCursor),
    ),
    route(
        Method::GET,
        "/api/search",
        TOKEN,
        Handler::Api(ApiRoute::Search),
    ),
    route(
        Method::GET,
        "/api/inbox",
        BROWSER,
        Handler::Api(ApiRoute::Inbox),
    ),
    route(
        Method::GET,
        "/api/access-requests",
        TOKEN,
        Handler::Api(ApiRoute::AccessRequests),
    ),
    route(
        Method::PUT,
        "/api/seen/<name>",
        BROWSER,
        Handler::Api(ApiRoute::Seen),
    ),
    route(
        Method::GET,
        "/api/search/fields",
        TOKEN,
        Handler::Api(ApiRoute::SearchFields),
    ),
];
