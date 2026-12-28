//! A hosted test server with the share API on memory stores: the fake
//! provider admits every account of `example.com`, and the creators are
//! alice, bob and carol. Each person gets a CLI token the way `flare login`
//! does: a browser session, `/cli/login`, then the code exchange.

use crate::faulty::{
    Faults, FaultyAccess, FaultyCreators, FaultyPastRecipients, FaultyRecipients, FaultyResponses,
    FaultySeen, FaultyShares, FaultyTokens, PausedDeletes, SharedFiles,
};
use crate::harness::body::Json;
pub use crate::harness::{CLI_CODE, cli_query_for, code_at, confirm_at, page_form};
use crate::harness::{Call, Reply, cookie_pair};
use crate::hosted::{Admits, Front, Hosted, HostedApp, SESSION};
use flare_auth_oidc::{Admit, DomainRule, WorkspaceDomain};
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore,
    MemorySealingKeys, MemorySequence, MemoryShareDeletes, MemoryTeamStore, MemoryTokenStore,
    MemoryUsage,
};
use flare_core::{
    CreatorList, DocumentText, Email, FlareTeams, Flares, Principal, ShareContent, ShareId,
    ShareTitle, Shares, Teams, Timestamp,
};
use flare_server::{ContentHost, GetFlare, Limits, PublicOrigin, Sharing, UsagePage, UsageReaders};
use serde_json::{Value, json};
use std::sync::Arc;

/// The loopback port the tests name as the CLI's.
pub const CLI_PORT: u16 = 47_123;

/// The state the tests name as the CLI's.
pub const STATE: &str = "teststate0123456789abcdef";

/// The query of the `/cli/login` link that `flare login` opens.
pub fn cli_query() -> String {
    cli_query_for(CLI_PORT, STATE)
}

/// Draws the confirmation page with `cookie` through `request`, then posts
/// its form with `answer` (`allow` or `cancel`) from the same page, as a
/// browser does. Returns the page's reply and the post's reply.
pub async fn confirm(
    request: &impl Fn(&str, &str) -> Call,
    cookie: &str,
    answer: &str,
) -> (Reply, Reply) {
    confirm_at(request, &cli_query(), cookie, answer).await
}

/// The login code in a redirect to the CLI's listener, which must be on
/// [`CLI_PORT`] and carry [`STATE`]. A failure names the part that is
/// wrong and never prints the code.
pub fn code_in(reply: &Reply) -> String {
    code_at(reply, CLI_PORT, STATE)
}

/// A hosted server with the share API.
#[derive(Debug)]
pub struct Api {
    /// The hosted server.
    pub hosted: Hosted,
    /// The stores' fault switches.
    pub faults: Faults,
    /// The share store the API keeps its shares in.
    pub shares: FaultyShares,
    /// The store the API keeps its login codes and tokens in.
    pub tokens: Arc<MemoryTokenStore>,
    /// The usage counts over the API's share, grant, comment and response
    /// stores, and a team store of its own.
    pub usage: MemoryUsage,
    /// The deletes over the API's stores, whose steps the `deletes` switch
    /// of [`Faults`] holds.
    pub deletes: PausedDeletes,
    /// The store the API keeps the files of shares in.
    pub files: SharedFiles,
}

impl Api {
    /// A server whose creators are alice, bob and carol at example.com,
    /// under an admit rule that admits anyone.
    pub async fn start() -> Self {
        Self::start_full(Admit::Anyone, |app| app).await
    }

    /// As [`Api::start`], with the share API's admit rule `admit`.
    pub async fn start_admitting(admit: Admit) -> Self {
        Self::start_full(admit, |app| app).await
    }

    /// The server of [`Api::start`], whose app `extra` finishes after the
    /// share API is added, such as by turning metrics on.
    pub async fn start_with(extra: impl FnOnce(HostedApp) -> HostedApp) -> Self {
        Self::launch(Admit::Anyone, None, (false, false), |app, _| extra(app)).await
    }

    /// The server of [`Api::start`] keeping to `limits`.
    pub async fn start_with_limits(limits: Limits) -> Self {
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        let admit = Admit::Anyone;
        let (front, switches) = (Front::Plain, (false, false));
        Self::launch_behind(
            front,
            Some(limits),
            admit,
            None,
            switches,
            teams,
            None,
            |app, _| app,
        )
        .await
    }

    /// The server of [`Api::start`], which a browser reaches through a TLS
    /// front, as [`Api::start_behind_tls_with`] says.
    pub async fn start_behind_tls() -> Self {
        Self::start_behind_tls_with(|app| app).await
    }

    /// The server of [`Api::start_with`], which a browser reaches through
    /// a TLS front at `https://localhost:<front port>`, so it keeps the
    /// `Secure` cookies the server sets.
    pub async fn start_behind_tls_with(extra: impl FnOnce(HostedApp) -> HostedApp) -> Self {
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        Self::launch_behind(
            Front::Tls,
            None,
            Admit::Anyone,
            None,
            (false, false),
            teams,
            None,
            |app, _| extra(app),
        )
        .await
    }

    /// As [`Api::start_admitting`], with the usage page open to everyone
    /// signed in.
    pub async fn start_admitting_with_usage(admit: Admit) -> Self {
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        let readers = Some(UsageReaders::SignedIn);
        Self::launch_with(admit, None, (false, false), teams, readers, |app, _| app).await
    }

    /// The server of [`Api::start`] with a content host named
    /// `content.localhost` on its port, and an HTML-capable share API.
    pub async fn start_with_content_host() -> Self {
        Self::launch(Admit::Anyone, None, (false, false), |app, port| {
            let origin =
                PublicOrigin::loopback_http(&format!("http://content.localhost:{port}")).unwrap();
            app.with_content_host(ContentHost::new(origin, MemorySealingKeys::new()))
        })
        .await
    }

    /// The server of [`Api::start_with_domain`], whose teams come from
    /// `teams` in place of flare's own store.
    pub async fn start_with_teams(teams: impl Teams + 'static) -> Self {
        let domain = WorkspaceDomain::try_from("example.com").unwrap();
        let admit = Admit::Domain(DomainRule::new(domain));
        Self::launch_with(admit, None, (false, false), teams, None, |app, _| app).await
    }

    /// The server of [`Api::start_with_domain`] with the usage page on,
    /// open to `readers`.
    pub async fn start_with_usage(readers: UsageReaders) -> Self {
        Self::start_with_usage_and(readers, |app| app).await
    }

    /// The server of [`Api::start_with_usage`], whose app `extra` finishes
    /// after the share API is added, such as by turning metrics on.
    pub async fn start_with_usage_and(
        readers: UsageReaders,
        extra: impl FnOnce(HostedApp) -> HostedApp,
    ) -> Self {
        Self::usage_behind(Front::Plain, readers, extra).await
    }

    /// The server of [`Api::start_with_usage`], which a browser reaches
    /// through a TLS front at `https://localhost:<front port>`, so it keeps
    /// the `Secure` cookies the server sets.
    pub async fn start_with_usage_behind_tls(readers: UsageReaders) -> Self {
        Self::usage_behind(Front::Tls, readers, |app| app).await
    }

    async fn usage_behind(
        front: Front,
        readers: UsageReaders,
        extra: impl FnOnce(HostedApp) -> HostedApp,
    ) -> Self {
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        let domain = WorkspaceDomain::try_from("example.com").unwrap();
        let admit = Admit::Domain(DomainRule::new(domain));
        let switches = (false, false);
        Self::launch_behind(
            front,
            None,
            admit,
            None,
            switches,
            teams,
            Some(readers),
            |app, _| extra(app),
        )
        .await
    }

    /// The server of [`Api::start`] with `hosted.everyone_signed_in` on, so
    /// an everyone grant opens to every signed-in person.
    pub async fn start_everyone_signed_in() -> Self {
        Self::launch(Admit::Anyone, None, (true, false), |app, _| app).await
    }

    /// The same server under an admit rule of the domain example.com.
    pub async fn start_with_domain() -> Self {
        let domain = WorkspaceDomain::try_from("example.com").unwrap();
        Self::start_admitting(Admit::Domain(DomainRule::new(domain))).await
    }

    /// The server of [`Api::start_with_domain`], which a browser reaches
    /// through a TLS front at `https://localhost:<front port>`, so it keeps
    /// the `Secure` cookies the server sets.
    pub async fn start_with_domain_behind_tls() -> Self {
        let domain = WorkspaceDomain::try_from("example.com").unwrap();
        let admit = Admit::Domain(DomainRule::new(domain));
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        let switches = (false, false);
        Self::launch_behind(
            Front::Tls,
            None,
            admit,
            None,
            switches,
            teams,
            None,
            |app, _| app,
        )
        .await
    }

    /// The server of [`Api::start`] with the share API's admit rule `admit`,
    /// whose app `extra` finishes after the share API is added.
    pub async fn start_full(admit: Admit, extra: impl FnOnce(HostedApp) -> HostedApp) -> Self {
        Self::launch(admit, None, (false, false), |app, _| extra(app)).await
    }

    /// The server of [`Api::start`], whose reading pages link readers who
    /// have never shared to `get_flare`.
    pub async fn with_get_flare(get_flare: &str) -> Self {
        let address = GetFlare::try_from(get_flare).unwrap();
        Self::launch(Admit::Anyone, Some(address), (false, false), |app, _| app).await
    }

    /// A server on a deployment that turns access requests on, keeping
    /// them in a memory store that fails while `faults.access` is on.
    pub async fn start_asking_owner() -> Self {
        Self::start_asking_owner_with(|app| app).await
    }

    /// The server of [`Api::start_asking_owner`], whose app `extra`
    /// finishes after the share API is added, such as by turning metrics
    /// on.
    pub async fn start_asking_owner_with(extra: impl FnOnce(HostedApp) -> HostedApp) -> Self {
        Self::launch(Admit::Anyone, None, (false, true), |app, _| extra(app)).await
    }

    /// The server of [`Api::start_asking_owner`], which a browser reaches
    /// through a TLS front at `https://localhost:<front port>`, so it keeps
    /// the `Secure` cookies the server sets.
    pub async fn start_asking_owner_behind_tls() -> Self {
        Self::start_asking_owner_behind_tls_with(|app| app).await
    }

    /// The server of [`Api::start_asking_owner_behind_tls`], whose app
    /// `extra` finishes after the share API is added, such as by giving
    /// it a brand.
    pub async fn start_asking_owner_behind_tls_with(
        extra: impl FnOnce(HostedApp) -> HostedApp,
    ) -> Self {
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        Self::launch_behind(
            Front::Tls,
            None,
            Admit::Anyone,
            None,
            (false, true),
            teams,
            None,
            |app, _| extra(app),
        )
        .await
    }

    /// `switches` is whether everyone grants open to everyone signed in,
    /// and whether access requests are on.
    async fn launch(
        admit: Admit,
        get_flare: Option<GetFlare>,
        switches: (bool, bool),
        extra: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        let teams = FlareTeams::new(
            MemoryTeamStore::new(),
            flare_core::memory::sequential_team_bits,
        );
        Self::launch_with(admit, get_flare, switches, teams, None, extra).await
    }

    async fn launch_with(
        admit: Admit,
        get_flare: Option<GetFlare>,
        switches: (bool, bool),
        teams: impl Teams + 'static,
        readers: Option<UsageReaders>,
        extra: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        let front = Front::Plain;
        Self::launch_behind(
            front, None, admit, get_flare, switches, teams, readers, extra,
        )
        .await
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "each caller names the one or two of the server's settings it changes"
    )]
    async fn launch_behind(
        front: Front,
        limits: Option<Limits>,
        admit: Admit,
        get_flare: Option<GetFlare>,
        (everyone_signed_in, ask_owner): (bool, bool),
        teams: impl Teams + 'static,
        readers: Option<UsageReaders>,
        extra: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        let faults = Faults::default();
        let switches = faults.clone();
        let shares = FaultyShares {
            fail: faults.shares.clone(),
            calls: faults.calls.clone(),
            ..FaultyShares::default()
        };
        let store = shares.clone();
        let tokens = Arc::new(MemoryTokenStore::default());
        let kept = Arc::clone(&tokens);
        let sequence = MemorySequence::new();
        let grants = MemoryGrantStore::new();
        let responses = MemoryResponseStore::with_sequence(sequence.clone());
        let comments = MemoryCommentStore::with_sequence(sequence);
        let usage = MemoryUsage::new(
            &shares.inner,
            &grants,
            &comments,
            &responses,
            &MemoryTeamStore::new(),
        );
        let counter = usage.clone();
        let seen = FaultySeen {
            fail: faults.seen.clone(),
            ..FaultySeen::default()
        };
        let access = FaultyAccess {
            fail: faults.access.clone(),
            ..FaultyAccess::default()
        };
        let deletes = PausedDeletes {
            inner: MemoryShareDeletes::new(
                &shares.inner,
                &grants,
                &comments,
                &access.inner,
                &responses,
                &seen.inner,
            ),
            paused: faults.deletes.clone(),
            failing: Arc::default(),
            begun: Arc::default(),
        };
        let files = SharedFiles::default();
        let (kept_deletes, kept_files) = (deletes.clone(), files.clone());
        let hosted = Hosted::start_behind(front, Admits::Domain, limits, move |app, port| {
            let admit = admit.clone();
            let creators = FaultyCreators {
                fail: switches.creators.clone(),
                inner: CreatorList::only(
                    ["alice", "bob", "carol"]
                        .iter()
                        .map(|name| {
                            Email::try_from(format!("{name}@example.com").as_str())
                                .unwrap()
                                .into()
                        })
                        .collect(),
                ),
            };
            let flares = Flares::new(
                store,
                grants,
                FaultyResponses {
                    fail: switches.responses.clone(),
                    inner: responses,
                    fail_index: switches.index.clone(),
                    calls: switches.calls.clone(),
                },
                comments,
                MemoryCursorStore::new(),
                creators,
            )
            .with_teams(teams)
            .with_recipients(FaultyPastRecipients {
                fail: switches.past_recipients.clone(),
                ..FaultyPastRecipients::default()
            });
            let mut tokens = FaultyTokens {
                fail: switches.tokens.clone(),
                ..FaultyTokens::default()
            };
            tokens.inner = kept;
            let recipients = FaultyRecipients {
                fail: switches.recipients.clone(),
            };
            let sharing = Sharing::new(flares, tokens, recipients, admit)
                .with_everyone_signed_in(everyone_signed_in)
                .with_files(files)
                .with_seen(seen)
                .with_deletes(deletes);
            let sharing = match get_flare {
                Some(address) => sharing.with_get_flare(address),
                None => sharing,
            };
            let app = if ask_owner {
                app.with_sharing(sharing.with_access_requests(access))
            } else {
                app.with_sharing(sharing)
            };
            let app = app.with_sealing_keys(MemorySealingKeys::new());
            let app = match readers {
                Some(readers) => app.with_usage(UsagePage::new(counter, readers)),
                None => app,
            };
            extra(app, port)
        })
        .await;
        Self {
            hosted,
            faults,
            shares,
            tokens,
            usage,
            deletes: kept_deletes,
            files: kept_files,
        }
    }

    /// Publishes `markdown` as the next version of share `id`, as its owner
    /// `<owner>@example.com`.
    pub async fn publish(&self, owner: &str, id: &str, markdown: &str) {
        let email = Email::try_from(format!("{owner}@example.com").as_str()).unwrap();
        let who = Principal::with_email(email.principal_id(), email);
        Shares::new(self.shares.clone(), MemoryGrantStore::new())
            .publish(
                &who,
                &ShareId::try_from(id).unwrap(),
                ShareContent::Document(DocumentText::try_from(markdown).unwrap()),
                Timestamp::from_secs(1_795_219_200),
            )
            .await
            .unwrap();
    }

    /// Creates `count` Markdown shares owned by `<owner>@example.com`,
    /// titled "Flare 0" upward, each one second newer than the one before,
    /// and returns their ids in that order. They are written to the share
    /// store directly, so no grant or response is made.
    pub async fn own(&self, owner: &str, count: u32) -> Vec<String> {
        let email = Email::try_from(format!("{owner}@example.com").as_str()).unwrap();
        let who = Principal::with_email(email.principal_id(), email);
        let shares = Shares::new(self.shares.clone(), MemoryGrantStore::new());
        let mut ids = Vec::new();
        for number in 0..count {
            let mut bytes = [0x5a; 16];
            bytes[0] = owner.as_bytes().first().copied().unwrap_or(0);
            for (slot, byte) in bytes.iter_mut().skip(12).zip(number.to_be_bytes()) {
                *slot = byte;
            }
            let id = ShareId::from_random(bytes);
            shares
                .create(
                    &who,
                    id.clone(),
                    ShareTitle::try_from(format!("Flare {number}").as_str()).unwrap(),
                    ShareContent::Document(DocumentText::try_from("# Flare\n").unwrap()),
                    Timestamp::from_secs(1_795_000_000 + u64::from(number)),
                )
                .await
                .unwrap();
            ids.push(id.as_str().to_owned());
        }
        ids
    }

    /// Shares `markdown` titled `title` with `with`, which must succeed, and
    /// returns its id.
    pub async fn share_markdown(
        &self,
        token: &str,
        title: &str,
        markdown: &str,
        with: &[&str],
    ) -> String {
        let body = json!({
            "title": title,
            "format": "markdown",
            "content": markdown,
            "with": with,
            "re": [],
        });
        let (status, shared) = self.json("POST", "/api/shares", Some(token), body).await;
        assert_eq!(status, 201, "{shared}");
        shared["share"]["id"].as_str().unwrap().to_owned()
    }

    /// The origin, as `flare login` names it.
    pub fn origin(&self) -> &str {
        &self.hosted.origin
    }

    /// A browser session of `<name>@example.com`.
    pub async fn session(&self, name: &str) -> String {
        let cookie = self.hosted.sign_in_as(name).await;
        assert!(cookie.starts_with(SESSION));
        cookie
    }

    /// The reply to `/cli/login` with `cookie`, as the browser that `flare
    /// login` opened would get it.
    pub async fn cli_login(&self, cookie: Option<&str>) -> Reply {
        let call = self.hosted.get(&format!("/cli/login?{}", cli_query()));
        match cookie {
            Some(cookie) => call.cookie(cookie).send().await,
            None => call.send().await,
        }
    }

    /// The confirmation page with `cookie` and the answer to posting it
    /// with `answer`.
    pub async fn confirm(&self, cookie: &str, answer: &str) -> (Reply, Reply) {
        confirm(
            &|method, path| self.hosted.request(method, path),
            cookie,
            answer,
        )
        .await
    }

    /// A login code for `<name>@example.com`, from the redirect to the CLI
    /// that Allow on the confirmation page answers.
    pub async fn code_for(&self, name: &str) -> String {
        let cookie = self.session(name).await;
        let (_, allowed) = self.confirm(&cookie, "allow").await;
        code_in(&allowed)
    }

    /// Exchanges `code` for a token with `label`.
    pub async fn exchange(&self, code: &str, label: &str) -> (u16, Json) {
        self.json(
            "POST",
            "/api/tokens/exchange",
            None,
            json!({"code": code, "label": label}),
        )
        .await
    }

    /// The issued-token document for `<name>@example.com` with `label`.
    pub async fn issued(&self, name: &str, label: &str) -> Json {
        let code = self.code_for(name).await;
        let (status, issued) = self.exchange(&code, label).await;
        assert_eq!(status, 201, "the exchange answered {issued}");
        issued
    }

    /// A CLI token for `<name>@example.com`.
    pub async fn token_for(&self, name: &str) -> String {
        self.issued(name, "test").await["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// A request, with the bearer `token` when given.
    pub fn call(&self, method: &str, path: &str, token: Option<&str>) -> Call {
        let call = self.hosted.request(method, path);
        match token {
            Some(token) => call.bearer(token),
            None => call,
        }
    }

    /// A request as a signed-in browser's script sends it: the session
    /// `cookie`, the same-origin headers and, for a body, JSON.
    pub fn browser(&self, method: &str, path: &str, cookie: &str) -> Call {
        self.hosted
            .request(method, path)
            .cookie(cookie)
            .same_origin()
    }

    /// Sends a request with a JSON body and reads the JSON reply.
    pub async fn json(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
    ) -> (u16, Json) {
        let reply = self
            .call(method, path, token)
            .body("application/json", body.to_string().into_bytes())
            .send()
            .await;
        (reply.status, parse(&reply))
    }

    /// Sends a request with no body and reads the JSON reply.
    pub async fn read(&self, method: &str, path: &str, token: Option<&str>) -> (u16, Json) {
        let reply = self.call(method, path, token).send().await;
        (reply.status, parse(&reply))
    }

    /// Shares a Markdown flare titled `title`, which must succeed, and
    /// returns its id.
    pub async fn share(&self, token: &str, title: &str, with: &[&str], re: &[&str]) -> String {
        let (status, shared) = self
            .json(
                "POST",
                "/api/shares",
                Some(token),
                share_body(title, with, re),
            )
            .await;
        assert_eq!(status, 201, "{shared}");
        shared["share"]["id"].as_str().unwrap().to_owned()
    }
}

/// The body of a Markdown share.
pub fn share_body(title: &str, with: &[&str], re: &[&str]) -> Value {
    json!({
        "title": title,
        "format": "markdown",
        "content": format!("# {title}\n"),
        "with": with,
        "re": re,
    })
}

/// The reply's body as JSON, or `null`, which a failure message prints
/// without its values.
pub fn parse(reply: &Reply) -> Json {
    Json::parse(&reply.body)
}

/// The session cookie the reply sets.
pub fn session_of(reply: &Reply) -> Option<String> {
    cookie_pair(reply, SESSION)
}
