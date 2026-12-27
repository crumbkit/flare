//! The site's admit rule on every route of the hosted site. Each route
//! refuses a session, a login code and a token of a person whom the rule
//! does not name, and takes those of a person whom it names, on a site with
//! flare's own sign-in and on one behind a sign-in proxy.

use crate::api::{Api, CLI_PORT, STATE, cli_query, code_at, code_in, confirm, page_form};
use crate::fake_provider::{Fake, config_with, secret};
use crate::fake_proxy::{EMAIL, Sign};
use crate::faulty::{FaultyRecipients, FaultySeen, FaultyShares, FaultyTokens, Hold};
use crate::harness::{Call, Reply};
use crate::hosted::Hosted;
use crate::proxied::Proxied;
use aws_lc_rs::digest::{SHA256, digest};
use flare_auth_oidc::{
    Admit, AllowEntry, AllowList, Identity, IdentityClaim, OidcAuthenticator, TestClock,
};
use flare_core::contract::token_store::minted;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryFileStore, MemoryGrantStore, MemoryResponseStore,
    MemorySealingKeys, MemorySessionStore, MemoryTokenStore,
};
use flare_core::{
    AllAdmitted, Digest, Email, FileCursor, FileId, FilePage, FileStore, FileStoreError, Flares,
    KeyBytes, KeyId, LoginCode, NewFile, NewSession, NewToken, Person, Principal, PrincipalId,
    SealingKey, SealingKeys, SealingKeysError, SessionRule, SessionStore, SessionStoreError,
    ShareId, StoredFile, Timestamp, TokenId, TokenLabel, TokenStore as _,
};
use flare_server::{ContentHost, Limits, PublicOrigin, Sharing};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

/// Each route of the hosted site as "method pattern need", which
/// `src/routes/tests.rs` checks against the route table.
const ROUTES: &str = include_str!("../support/hosted_routes.txt");

/// What a page answers a person whom the rule does not name.
const PAGE: (u16, Option<&str>) = (403, Some("auth::not_admitted"));
/// What an API route answers them.
const API: (u16, Option<&str>) = (401, Some("flare::tokens::sign_in_needed"));

/// Each route that rightly answers 403 to a person whom the rule names, and
/// the code.
const ADMITTED_AND_FORBIDDEN: [(&str, &str, &str); 2] = [
    // A reader of a share does not see its grants.
    ("GET", "/api/grants/<name>", "flare::shares::forbidden"),
    // The site keeps no teams of its own.
    (
        "DELETE",
        "/api/teams/<name>",
        "flare::teams::managed_elsewhere",
    ),
];

/// One reply: the credential that was sent, the reply, and the status and
/// code that refuse a person the rule does not name.
type Asked = (&'static str, Reply, (u16, Option<&'static str>));

fn email(name: &str) -> Email {
    Email::try_from(format!("{name}@example.com").as_str()).unwrap()
}

/// An admit rule that lists `names` at example.com.
fn listing(names: &[&str]) -> Admit {
    let entries = names
        .iter()
        .map(|name| {
            let email = email(name);
            let id = email.principal_id();
            AllowEntry::new(email.into(), id)
        })
        .collect();
    Admit::Emails(AllowList::new(entries).unwrap())
}

fn now() -> Timestamp {
    let since = flare_core::clock::wall()
        .duration_since(UNIX_EPOCH)
        .unwrap();
    Timestamp::from_secs(since.as_secs())
}

/// The digest that a store keeps for `secret`.
fn digest_of(secret: &str) -> Digest {
    let bytes = digest(&SHA256, secret.as_bytes());
    Digest::from_bytes(bytes.as_ref().try_into().unwrap())
}

/// The credentials of one signed-in person.
pub(crate) struct Held {
    pub(crate) cookie: String,
    pub(crate) code: String,
    pub(crate) token: String,
}

/// A login code and a token of `owner` in `tokens`, beside `cookie`, their
/// live session. `mark` tells the code and the token from another person's.
async fn held(tokens: &MemoryTokenStore, owner: Email, cookie: String, mark: char) -> Held {
    let secret = mark.to_string().repeat(43);
    let code = LoginCode::new(digest_of(&secret), owner.clone().into(), CLI_PORT, now());
    tokens.issue_code(code, None).await.unwrap();
    let id = mark.to_string().repeat(32);
    let token = NewToken::new(
        TokenId::try_from(id.as_str()).unwrap(),
        digest_of(&secret),
        owner.into(),
        TokenLabel::try_from("test").unwrap(),
        now(),
    );
    minted(tokens, token).await.unwrap();
    Held {
        cookie,
        token: format!("flare_{id}_{secret}"),
        code: secret,
    }
}

/// The path of `pattern` for share `id`.
fn path_of(pattern: &str, id: &str) -> String {
    pattern
        .replace("<name>", id)
        .replace("<n>", "1")
        .replace("<file>", id)
}

/// Asks for the route `pattern` with each credential of `held` that the
/// route's `need` takes.
async fn asked(
    request: &impl Fn(&str, &str) -> Call,
    (method, pattern, need): (&str, &str, &str),
    id: &str,
    held: &Held,
) -> Vec<Asked> {
    let path = path_of(pattern, id);
    let write = |call: Call| match method {
        "GET" => call,
        _ => call.body("application/json", b"{}".to_vec()),
    };
    let cookie = write(request(method, &path).cookie(&held.cookie).same_origin());
    let bearer = write(request(method, &path).bearer(&held.token));
    match need {
        "session" => vec![("session", cookie.send().await, PAGE)],
        "session-or-json-token" => {
            let bearer = bearer.header("Accept", "application/json");
            vec![
                ("session", cookie.send().await, PAGE),
                ("token", bearer.send().await, API),
            ]
        }
        "token" => vec![("token", bearer.send().await, API)],
        "token-or-cookie" => vec![
            ("session", cookie.send().await, API),
            ("token", bearer.send().await, API),
        ],
        "open" => match (method, pattern) {
            ("GET", "/cli/login") => {
                let path = format!("{path}?{}", cli_query());
                let call = request(method, &path).cookie(&held.cookie);
                vec![("session", call.send().await, PAGE)]
            }
            // The post of the confirmation page asks the rule before it
            // reads the form, so a form with no token shows the refusal.
            ("POST", "/cli/login") => {
                let pairs = [("answer".to_owned(), "allow".to_owned())];
                let call = request(method, &path).cookie(&held.cookie).same_origin();
                vec![("session", call.form(&pairs).send().await, PAGE)]
            }
            (_, "/api/tokens/exchange") => {
                // A new token ends the owner's older one with the same label,
                // so this label differs from the held token's.
                let body = json!({"code": held.code, "label": "exchanged"}).to_string();
                let call = request(method, &path);
                let reply = call.body("application/json", body.into_bytes());
                let refused = (403, Some("flare::tokens::code_refused"));
                vec![("code", reply.send().await, refused)]
            }
            // These answer the same for every person, or sign one in.
            (
                _,
                "/up"
                | "/ready"
                | "/flare/style.css"
                | "/flare/assets/<name>"
                | "/flare/appearance"
                | "/auth/oidc/start"
                | "/auth/oidc/callback",
            ) => Vec::new(),
            _ => panic!("say here what {pattern} answers a person the rule does not name"),
        },
        _ => panic!("{pattern} has the unknown need {need}"),
    }
}

/// Asks for each route of the hosted site that `served` takes with the
/// credentials of `held`, and returns a line for each reply that does not
/// fit. A person whom the rule does not name, as `named` says, must get the
/// refusal. One whom it names must get no 401, no 403 outside
/// [`ADMITTED_AND_FORBIDDEN`] and no 5xx.
pub(crate) async fn misjudged(
    request: &impl Fn(&str, &str) -> Call,
    served: impl Fn(&str) -> bool,
    id: &str,
    (held, named): (&Held, bool),
) -> Vec<String> {
    let mut wrong = Vec::new();
    for line in ROUTES.lines() {
        let parts: Vec<&str> = line.split(' ').collect();
        let &[method, pattern, need] = parts.as_slice() else {
            panic!("{line} is not a route");
        };
        if !served(pattern) {
            continue;
        }
        let forbidden = ADMITTED_AND_FORBIDDEN
            .iter()
            .find(|(verb, path, _)| (*verb, *path) == (method, pattern))
            .map(|(_, _, code)| *code);
        for (with, reply, refused) in asked(request, (method, pattern, need), id, held).await {
            let code = reply.code();
            let got = (reply.status, code.as_deref());
            let fits = if named {
                match got.0 {
                    401 | 500.. => false,
                    403 => forbidden.is_some() && got.1 == forbidden,
                    _ => true,
                }
            } else {
                got == refused
            };
            if !fits {
                wrong.push(format!("{line}: named {named}, the {with} got {got:?}"));
            }
        }
    }
    wrong
}

#[tokio::test]
async fn every_route_refuses_a_signed_in_person_the_admit_rule_does_not_name_and_admits_one_it_does()
 {
    let api = Api::start_admitting_with_usage(listing(&["alice", "bob"])).await;
    let alice = api.token_for("alice").await;
    let with = ["bob@example.com", "rita@example.com", "everyone"];
    let id = api
        .share_markdown(&alice, "Sailings", "One sails.\n", &with)
        .await;
    let request = |method: &str, path: &str| api.hosted.request(method, path);
    let mut wrong = Vec::new();
    for (name, mark, named) in [("rita", 'a', false), ("bob", 'b', true)] {
        let cookie = api.session(name).await;
        let held = held(&api.tokens, email(name), cookie, mark).await;
        wrong.extend(misjudged(&request, |_| true, &id, (&held, named)).await);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test]
async fn every_route_behind_a_proxy_refuses_and_admits_by_the_share_apis_admit_rule() {
    let mut wrong = Vec::new();
    for (rule, named) in [(listing(&["alice"]), false), (listing(&["ada"]), true)] {
        let site = Proxied::launch(|config| config, rule).await;
        let request = |method: &str, path: &str| site.request(method, path);
        // This site has no usage page.
        let served = |pattern: &str| pattern != "/flare/usage";
        let proxys = site.fake.token(Sign::Rs256);
        let ada = Email::try_from(EMAIL).unwrap();
        let mut held = held(&site.tokens, ada, Proxied::cookie(&proxys), 'a').await;
        let id = "c".repeat(32);
        wrong.extend(misjudged(&request, served, &id, (&held, named)).await);
        // The share API takes the proxy's token as a bearer too.
        held.token = proxys;
        let bearer = |pattern: &str| served(pattern) && pattern != "/api/tokens/exchange";
        wrong.extend(misjudged(&request, bearer, &id, (&held, named)).await);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test]
async fn the_pages_of_a_person_the_admit_rule_does_not_name_show_none_of_their_shares() {
    let api = Api::start_admitting(listing(&["alice"])).await;
    let id = api.own("rita", 1).await.remove(0);
    let rita = api.session("rita").await;
    let own = api.own("alice", 1).await.remove(0);
    let alice = api.session("alice").await;
    for (cookie, shown) in [(&rita, false), (&alice, true)] {
        let id = if shown { &own } else { &id };
        for path in ["/mine".to_owned(), format!("/s/{id}")] {
            let reply = api.browser("GET", &path, cookie).send().await;
            assert_eq!(reply.status == 200, shown, "{path}: {}", reply.body);
            assert_eq!(reply.body.contains("Flare 0"), shown, "{path}");
        }
    }
}

/// Sessions that outlast the server that made them.
struct KeptSessions(Arc<MemorySessionStore>);

impl SessionStore for KeptSessions {
    async fn create(
        &self,
        session: NewSession,
        replacing: Option<Digest>,
        rule: &SessionRule,
        now: Timestamp,
    ) -> Result<Timestamp, SessionStoreError> {
        self.0.create(session, replacing, rule, now).await
    }
    async fn principal(
        &self,
        digest: &Digest,
        rule: &SessionRule,
        now: Timestamp,
    ) -> Result<Option<Principal>, SessionStoreError> {
        self.0.principal(digest, rule, now).await
    }
    async fn expiry(
        &self,
        digest: &Digest,
        now: Timestamp,
    ) -> Result<Option<Timestamp>, SessionStoreError> {
        self.0.expiry(digest, now).await
    }
    async fn holds(&self, person: &PrincipalId, now: Timestamp) -> Result<bool, SessionStoreError> {
        self.0.holds(person, now).await
    }
    async fn remove(&self, digest: &Digest) -> Result<(), SessionStoreError> {
        self.0.remove(digest).await
    }
    async fn remove_all_of(&self, person: &PrincipalId) -> Result<(), SessionStoreError> {
        self.0.remove_all_of(person).await
    }
    async fn sessions_of(&self, person: &Person) -> Result<Vec<Digest>, SessionStoreError> {
        self.0.sessions_of(person).await
    }
}

/// Files that outlast the server that stored them.
struct KeptFiles(Arc<MemoryFileStore>);

impl FileStore for KeptFiles {
    async fn put(&self, file: NewFile) -> Result<(), FileStoreError> {
        self.0.put(file).await
    }
    async fn get(&self, share: &ShareId, id: &FileId) -> Result<StoredFile, FileStoreError> {
        self.0.get(share, id).await
    }
    async fn delete(&self, share: &ShareId, id: &FileId) -> Result<(), FileStoreError> {
        self.0.delete(share, id).await
    }
    async fn list(
        &self,
        after: Option<&FileCursor>,
        limit: usize,
    ) -> Result<FilePage, FileStoreError> {
        self.0.list(after, limit).await
    }
    fn cursor_at(&self, share: &ShareId) -> Option<FileCursor> {
        self.0.cursor_at(share)
    }
}

/// Sealing keys that every server of one site reads.
struct KeptKeys(Arc<MemorySealingKeys>);

impl SealingKeys for KeptKeys {
    async fn current(
        &self,
        fresh: KeyBytes,
        now: Timestamp,
    ) -> Result<SealingKey, SealingKeysError> {
        self.0.current(fresh, now).await
    }
    async fn get(&self, id: KeyId, now: Timestamp) -> Result<Option<SealingKey>, SealingKeysError> {
        self.0.get(id, now).await
    }
    async fn rotate(
        &self,
        fresh: KeyBytes,
        now: Timestamp,
    ) -> Result<SealingKey, SealingKeysError> {
        self.0.rotate(fresh, now).await
    }
}

/// What outlasts a server: its stores, the provider and the clock.
pub(crate) struct Kept {
    pub(crate) fake: Fake,
    pub(crate) clock: TestClock,
    pub(crate) sessions: Arc<MemorySessionStore>,
    keys: Arc<MemorySealingKeys>,
    pub(crate) tokens: Arc<MemoryTokenStore>,
    files: Arc<MemoryFileStore>,
    shares: FaultyShares,
    grants: MemoryGrantStore,
    /// The hold on the share API's token creates.
    pub(crate) hold: Arc<Hold>,
    /// The hold on the share API's login code issues.
    pub(crate) issue_hold: Arc<Hold>,
}

/// How a server on [`Kept`]'s stores differs from the plain one.
#[derive(Debug, Default)]
pub(crate) struct Serving {
    /// Whether the site names people by the `preferred_username` claim.
    pub(crate) usernames: bool,
    /// The server's limits, or the defaults.
    pub(crate) limits: Option<Limits>,
}

impl Kept {
    pub(crate) async fn new() -> Self {
        let sessions = Arc::new(MemorySessionStore::new());
        Self {
            fake: Fake::start().await,
            clock: TestClock::new(),
            keys: Arc::new(MemorySealingKeys::new()),
            tokens: Arc::new(MemoryTokenStore::fenced_by(Arc::clone(&sessions))),
            sessions,
            files: Arc::new(MemoryFileStore::new()),
            shares: FaultyShares::default(),
            grants: MemoryGrantStore::new(),
            hold: Arc::default(),
            issue_hold: Arc::default(),
        }
    }

    /// A server on these stores, whose sign-in and share API both have the
    /// admit rule that lists `names`.
    async fn serve(&self, names: &[&str]) -> Hosted {
        self.serve_under(listing(names)).await
    }

    /// A server on these stores, whose sign-in and share API both have the
    /// admit rule `admit`.
    pub(crate) async fn serve_under(&self, admit: Admit) -> Hosted {
        self.serve_on(admit, false, Serving::default()).await
    }

    /// A server on these stores whose sign-in and share API both have the
    /// admit rule `admit`, served as `serving` says.
    pub(crate) async fn serve_as(&self, admit: Admit, serving: Serving) -> Hosted {
        self.serve_on(admit, false, serving).await
    }

    /// The server of [`Kept::serve_under`], which also keeps HTML shares'
    /// files on these stores and serves them on a content host named
    /// `content.localhost` on its port, under these sealing keys.
    pub(crate) async fn serve_html(&self, admit: Admit) -> Hosted {
        self.serve_on(admit, true, Serving::default()).await
    }

    async fn serve_on(&self, admit: Admit, html: bool, serving: Serving) -> Hosted {
        let mut config = config_with(&self.fake, admit.clone());
        if serving.usernames {
            let claim = IdentityClaim::try_from("preferred_username").unwrap();
            config = config.with_identity(Identity::Username(claim));
        }
        let oidc = OidcAuthenticator::connect_with_stores(
            config,
            &secret(),
            self.clock.clone(),
            KeptSessions(Arc::clone(&self.sessions)),
            MemorySealingKeys::new(),
        )
        .await
        .unwrap();
        let flares = Flares::new(
            self.shares.clone(),
            self.grants.clone(),
            MemoryResponseStore::new(),
            MemoryCommentStore::new(),
            MemoryCursorStore::new(),
            AllAdmitted,
        );
        let flares = if serving.usernames {
            flares.with_identity(flare_core::IdentityKind::Username)
        } else {
            flares
        };
        let tokens = FaultyTokens {
            inner: Arc::clone(&self.tokens),
            hold: Arc::clone(&self.hold),
            issue_hold: Arc::clone(&self.issue_hold),
            ..FaultyTokens::default()
        };
        let sharing = Sharing::new(flares, tokens, FaultyRecipients::default(), admit)
            .with_seen(FaultySeen::default());
        let (fake, clock) = (self.fake.clone(), self.clock.clone());
        let keys = KeptKeys(Arc::clone(&self.keys));
        let content = KeptKeys(Arc::clone(&self.keys));
        let files = KeptFiles(Arc::clone(&self.files));
        Hosted::serve(oidc, fake, clock, serving.limits, move |app, port| {
            if !html {
                return app.with_sharing(sharing).with_sealing_keys(keys);
            }
            let origin = format!("http://content.localhost:{port}");
            let origin = PublicOrigin::loopback_http(&origin).unwrap();
            app.with_sharing(sharing.with_files(files))
                .with_sealing_keys(keys)
                .with_content_host(ContentHost::new(origin, content))
        })
        .await
    }
}

/// The login code that Allow on the confirmation page gives the browser
/// that holds `cookie`.
pub(crate) async fn code_for(site: &Hosted, cookie: &str) -> String {
    let (_, allowed) = confirm(&|method, path| site.request(method, path), cookie, "allow").await;
    code_in(&allowed)
}

/// Sends `body` to `path` with the bearer `token`, when given, and reads the
/// 201 document.
async fn created(
    site: &Hosted,
    path: &str,
    token: Option<&str>,
    body: &Value,
) -> crate::harness::body::Json {
    let call = site.request("POST", path);
    let call = match token {
        Some(token) => call.bearer(token),
        None => call,
    };
    let call = call.body("application/json", body.to_string().into_bytes());
    let reply = call.send().await;
    assert_eq!(reply.status, 201, "{path}: {}", reply.body);
    crate::harness::body::Json::of(&reply.body)
}

#[tokio::test]
async fn a_confirmation_page_drawn_by_one_server_is_answered_by_another_that_shares_its_keys() {
    let kept = Kept::new().await;
    let drawer = kept.serve(&["alice"]).await;
    let answerer = kept.serve(&["alice"]).await;
    let cookie = drawer.sign_in_as("alice").await;
    let page = drawer
        .request("GET", &format!("/cli/login?{}", cli_query()))
        .cookie(&cookie)
        .send()
        .await;
    assert_eq!(page.status, 200, "the confirmation page's status");
    let mut pairs = page_form(&page);
    pairs.push(("answer".to_owned(), "allow".to_owned()));
    let post = |site: &Hosted| {
        site.request("POST", "/cli/login")
            .cookie(&cookie)
            .browser_post_under(page.header("referrer-policy"))
            .form(&pairs)
            .send()
    };
    let allowed = post(&answerer).await;
    let code = code_at(&allowed, CLI_PORT, STATE);
    let body = json!({"code": code, "label": "test"});
    created(&drawer, "/api/tokens/exchange", None, &body).await;
    // The server that took the page refuses it a second time.
    let again = post(&answerer).await;
    assert_eq!(again.status, 410, "a second post to the same server");
}

#[tokio::test]
async fn a_restart_with_a_list_that_leaves_a_person_out_refuses_their_session_code_and_token() {
    let kept = Kept::new().await;
    let mut before = kept.serve(&["alice", "rita"]).await;
    let mut people = Vec::new();
    for (name, named) in [("rita", false), ("alice", true)] {
        let cookie = before.sign_in_as(name).await;
        let code = code_for(&before, &cookie).await;
        let body = json!({"code": code, "label": "test"});
        let issued = created(&before, "/api/tokens/exchange", None, &body).await;
        let token = issued["token"].as_str().unwrap().to_owned();
        let body = json!({
            "title": "Sailings",
            "format": "markdown",
            "content": "One sails.\n",
            "with": [],
            "re": [],
        });
        let shared = created(&before, "/api/shares", Some(&token), &body).await;
        let id = shared["share"]["id"].as_str().unwrap().to_owned();
        let own = before.get(&format!("/s/{id}")).cookie(&cookie).send().await;
        assert_eq!(own.status, 200, "{name}: {}", own.body);
        let code = code_for(&before, &cookie).await;
        let held = Held {
            cookie,
            code,
            token,
        };
        people.push((id, held, named));
    }
    before.stop().await;

    let after = kept.serve(&["alice"]).await;
    let request = |method: &str, path: &str| after.request(method, path);
    // This site has no usage page.
    let served = |pattern: &str| pattern != "/flare/usage";
    let mut wrong = Vec::new();
    for (id, held, named) in &people {
        wrong.extend(misjudged(&request, served, id, (held, *named)).await);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test]
async fn a_cli_login_by_a_person_the_rule_does_not_name_shows_the_refusal_with_the_commands_line() {
    let api = Api::start_admitting(listing(&["alice"])).await;
    let rita = api.session("rita").await;
    let refused = api.cli_login(Some(&rita)).await;
    assert_eq!(refused.status, 403, "rita's status");
    assert_eq!(refused.code().as_deref(), Some("auth::not_admitted"));
    assert!(
        refused.header("location").is_none(),
        "rita gets no redirect"
    );
    for words in [
        "You are signed in, and this site does not admit your account.",
        "The <code>flare</code> command cannot sign in as rita@example.com because this account is not allowed on this site. Press Ctrl-C in your terminal to stop the command, then ask the people who run this site to allow your account.",
    ] {
        assert!(refused.body.contains(words), "the refusal lacks {words:?}");
    }
    // A page of the site other than the CLI login shows no such line.
    let inbox = api.hosted.get("/inbox").cookie(&rita).send().await;
    assert_eq!(inbox.status, 403, "rita's inbox");
    assert!(
        !inbox.body.contains("Ctrl-C"),
        "the inbox's refusal names the command"
    );
    // The admitted twin gets the confirmation page.
    let alice = api.session("alice").await;
    assert_eq!(
        api.cli_login(Some(&alice)).await.status,
        200,
        "alice's status"
    );
}

/// The id that the token of [`held`] with `mark` has.
fn token_id_of(mark: char) -> String {
    mark.to_string().repeat(32)
}

/// What `site` answers `method` on `path` with the bearer `token`.
async fn with_token(site: &Hosted, method: &str, path: &str, token: &str) -> (u16, Option<String>) {
    let call = site.request(method, path).bearer(token);
    let call = match method {
        "GET" | "DELETE" => call,
        _ => call.body("application/json", b"{}".to_vec()),
    };
    let reply = call.send().await;
    (reply.status, reply.code())
}

#[tokio::test]
async fn a_token_whose_owner_leaves_the_admit_rule_revokes_itself_and_stays_ended_when_the_owner_returns()
 {
    let kept = Kept::new().await;
    let held = held(&kept.tokens, email("rita"), String::new(), 'a').await;
    let own = format!("/api/tokens/{}", token_id_of('a'));
    let left = kept.serve(&["alice"]).await;
    assert_eq!(with_token(&left, "DELETE", &own, &held.token).await.0, 204);
    let back = kept.serve(&["alice", "rita"]).await;
    let refused = with_token(&back, "GET", "/api/shares?scope=mine", &held.token).await;
    assert_eq!(
        refused,
        (401, Some("flare::tokens::sign_in_needed".to_owned()))
    );
}

#[tokio::test]
async fn a_token_whose_owner_leaves_the_admit_rule_can_do_nothing_but_revoke_itself() {
    let kept = Kept::new().await;
    let held = held(&kept.tokens, email("rita"), String::new(), 'a').await;
    let other = held_second(&kept, 'b').await;
    let refused = (401, Some("flare::tokens::sign_in_needed".to_owned()));
    let left = kept.serve(&["alice"]).await;
    let others = format!("/api/tokens/{}", token_id_of('b'));
    for (method, path) in [
        ("GET", "/api/shares?scope=mine"),
        ("POST", "/api/shares"),
        ("GET", "/api/teams"),
        ("DELETE", others.as_str()),
    ] {
        let got = with_token(&left, method, path, &held.token).await;
        assert_eq!(got, refused, "{method} {path}");
    }
    let back = kept.serve(&["alice", "rita"]).await;
    assert_eq!(
        with_token(&back, "GET", "/api/shares?scope=mine", &other)
            .await
            .0,
        200
    );
    assert_eq!(
        with_token(&back, "GET", "/api/shares?scope=mine", &held.token)
            .await
            .0,
        200
    );
}

/// A second token of rita in `kept`'s token store, with `mark`. Its label
/// differs from [`held`]'s, because a new token ends the owner's older one
/// with the same label.
async fn held_second(kept: &Kept, mark: char) -> String {
    let secret = mark.to_string().repeat(43);
    let id = token_id_of(mark);
    let token = NewToken::new(
        TokenId::try_from(id.as_str()).unwrap(),
        digest_of(&secret),
        email("rita").into(),
        TokenLabel::try_from("second").unwrap(),
        now(),
    );
    minted(&*kept.tokens, token).await.unwrap();
    format!("flare_{id}_{secret}")
}

#[tokio::test]
async fn a_self_revoke_of_a_token_that_is_not_active_answers_sign_in_needed_and_ends_nothing() {
    let kept = Kept::new().await;
    let held = held(&kept.tokens, email("rita"), String::new(), 'a').await;
    let own = format!("/api/tokens/{}", token_id_of('a'));
    let refused = (401, Some("flare::tokens::sign_in_needed".to_owned()));
    let left = kept.serve(&["alice"]).await;
    let unknown = format!("flare_{}_{}", token_id_of('d'), "d".repeat(43));
    let unknown_path = format!("/api/tokens/{}", token_id_of('d'));
    assert_eq!(
        with_token(&left, "DELETE", &unknown_path, &unknown).await,
        refused
    );
    let wrong_secret = format!("flare_{}_{}", token_id_of('a'), "e".repeat(43));
    assert_eq!(
        with_token(&left, "DELETE", &own, &wrong_secret).await,
        refused
    );
    let back = kept.serve(&["alice", "rita"]).await;
    assert_eq!(
        with_token(&back, "GET", "/api/shares?scope=mine", &held.token)
            .await
            .0,
        200
    );
    let left = kept.serve(&["alice"]).await;
    assert_eq!(with_token(&left, "DELETE", &own, &held.token).await.0, 204);
    assert_eq!(
        with_token(&left, "DELETE", &own, &held.token).await,
        refused
    );
}

#[tokio::test]
async fn a_self_revoke_of_an_expired_token_answers_sign_in_needed() {
    let kept = Kept::new().await;
    let secret = "f".repeat(43);
    let id = token_id_of('f');
    let long_ago = Timestamp::from_secs(now().as_secs() - 91 * 24 * 60 * 60);
    let token = NewToken::new(
        TokenId::try_from(id.as_str()).unwrap(),
        digest_of(&secret),
        email("rita").into(),
        TokenLabel::try_from("old").unwrap(),
        long_ago,
    );
    minted(&*kept.tokens, token).await.unwrap();
    let bearer = format!("flare_{id}_{secret}");
    let left = kept.serve(&["alice"]).await;
    let got = with_token(&left, "DELETE", &format!("/api/tokens/{id}"), &bearer).await;
    assert_eq!(got, (401, Some("flare::tokens::sign_in_needed".to_owned())));
}
