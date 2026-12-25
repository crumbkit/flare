//! The pieces of the `hosted_stores` test: the built `flare serve` on a
//! hosted config, the person's browser, and the commands that need the
//! stand-ins and the generated CA in their environment.
//!
//! Only the fake provider speaks TLS. `flare serve` listens on plain HTTP
//! at 127.0.0.1 and its config names an `https://localhost:<port>` origin,
//! so the browser here sends `Host: localhost:<port>`, which is all the
//! server's Host check compares, and replays the `__Host-` cookies by hand
//! because the server sets them `Secure`. A real browser needs an https
//! origin, so [`Rig::behind_tls`] puts a TLS front before the server and
//! names the front's port in the origin.
//!
//! CI's logs are public, so a failure here never prints a login code, a
//! sign-in state, a cookie, a token, a page or a table item. [`told`]
//! describes a reply by its status and path, [`kinds`] describes table items
//! by their count and kinds, and a failed request is reported without its
//! URL. Every hosted test prints through these two, and the test
//! `hosted_stores::printed` fails on the spellings that print a whole value.

use crate::api::Fakes as _;
use crate::run::{Home, Ran, write};
use crate::stand_in::{
    ACCESS_KEY_ID, SECRET_ACCESS_KEY, create_bucket, create_table, random_name, stand_in_url,
};
use crate::tls_front::TlsFront;
use crate::tls_provider::{CLIENT_ID, CLIENT_SECRET, Provider};
use aws_sdk_dynamodb::types::AttributeValue;
use reqwest::header::{COOKIE, HOST, LOCATION, SET_COOKIE};
use reqwest::{Client, Response, Url, redirect};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::runtime::Runtime;

/// The address of the person who asks for access in [`Rig::asking_owner`].
pub const ASKER: &str = "bea@example.com";

/// The `oidc.admit` of every rig but [`Rig::admitting_anyone`]: ada as
/// `ada` and [`ASKER`] as `bea`.
pub const ALLOW_LIST: &str = r#"{"emails":[{"email":"ada@example.com","principal":"ada"},{"email":"bea@example.com","principal":"bea"}]}"#;

/// How long a step waits for the server or for the CLI.
const WAIT: Duration = Duration::from_secs(60);

/// A port that was free a moment ago.
pub fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A child process that is killed when it drops.
#[derive(Debug)]
pub struct Guard(Option<Child>);

impl Guard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn child(&mut self) -> &mut Child {
        self.0
            .as_mut()
            .expect("a child that was not yet waited for")
    }

    /// Waits for the child to end and returns what it printed.
    fn finish(mut self) -> std::process::Output {
        self.0
            .take()
            .expect("a child that was not yet waited for")
            .wait_with_output()
            .unwrap()
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A running `flare serve`, which is killed when it drops. When the test is
/// failing, the drop prints the server's log, which holds the reason of a
/// refused sign-in or a failed store call. The log names routes, statuses,
/// refusals and error codes, and never a code, a cookie, a token or a key.
#[derive(Debug)]
pub struct Server {
    guard: Guard,
    log: PathBuf,
    out: PathBuf,
}

/// What a `flare serve` that a signal stopped left: its exit code, the
/// document it printed and its log.
#[derive(Debug)]
pub struct Stopped {
    /// The exit code, or `None` when a signal ended it.
    pub code: Option<i32>,
    /// The document on standard output.
    pub document: String,
    /// The log on standard error.
    pub log: String,
}

impl Server {
    /// Stops the server with SIGTERM and waits for it to end.
    pub fn stop(self) -> Stopped {
        self.stop_with("TERM")
    }

    /// Stops the server with the signal `signal`, such as `INT` for
    /// Ctrl-C, and waits for it to end.
    pub fn stop_with(mut self, signal: &str) -> Stopped {
        let id = self.guard.child().id().to_string();
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stops the built binary with a signal"
        )]
        let status = Command::new("kill")
            .args([&format!("-{signal}"), &id])
            .status()
            .unwrap();
        assert!(status.success(), "kill -{signal} failed");
        let code = self.guard.child().wait().unwrap().code();
        let read = |path: &PathBuf| std::fs::read_to_string(path).unwrap_or_default();
        Stopped {
            code,
            document: read(&self.out),
            log: read(&self.log),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let log = std::fs::read_to_string(&self.log);
            eprintln!(
                "the log of flare serve:\n{}",
                log.unwrap_or_else(|error| format!("it could not be read: {error}"))
            );
        }
    }
}

/// Waits until `ready` holds, panicking with `what` after [`WAIT`].
pub fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let start = flare_core::clock::instant();
    while !ready() {
        assert!(
            flare_core::clock::elapsed(start) < WAIT,
            "timed out waiting for {what}"
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "the test polls a child process and a file it cannot wait on"
        )]
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Which of the config's table and bucket exist on the stand-ins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// Both.
    Both,
    /// The table only.
    TableOnly,
    /// Neither.
    Neither,
}

/// Everything one run needs: the provider, the CA file, a secret file and
/// a config that names a table and a bucket. No board is made: a hosted
/// site reads none.
#[derive(Debug)]
pub struct Rig {
    /// The runtime that runs the provider and the browser's requests.
    pub runtime: Runtime,
    /// The scratch home of the commands.
    pub home: Home,
    /// The fake provider.
    pub provider: Provider,
    /// The port that `flare serve` listens on.
    pub port: u16,
    /// The port of the public origin: the TLS front's, or [`Rig::port`]
    /// without one.
    public: u16,
    /// The table the config names.
    pub table: String,
    /// The bucket the config names.
    pub bucket: String,
    ca: PathBuf,
    secret: PathBuf,
    admit: &'static str,
}

impl Rig {
    /// Starts the provider and writes the CA, the secret file and the
    /// config. The table and bucket are created as `made`
    /// says.
    pub fn new(made: Made) -> Self {
        Self::configured(made, "", ALLOW_LIST, None)
    }

    /// The rig of [`Rig::new`] with both stores, whose public origin is a
    /// TLS front that a real browser and the commands can reach.
    pub fn behind_tls() -> Self {
        Self::configured(Made::Both, "", ALLOW_LIST, Some(TlsFront::bind()))
    }

    /// The rig of [`Rig::new`] with both stores, whose config admits every
    /// address the provider verifies and lets each of them share.
    pub fn admitting_anyone() -> Self {
        Self::configured(
            Made::Both,
            r#","creators":"anyone admitted""#,
            r#"{"anyone":true}"#,
            None,
        )
    }

    /// The rig of [`Rig::new`] with both stores, whose config sets
    /// `hosted.no_access` to `"ask_owner"` and also admits
    /// [`ASKER`], who signs in with the provider's `login_hint`.
    pub fn asking_owner() -> Self {
        Self::configured(Made::Both, r#","no_access":"ask_owner""#, ALLOW_LIST, None)
    }

    /// The rig of [`Rig::new`], whose `hosted` object ends with `extra` and
    /// whose `oidc.admit` is `admit`. Its public origin is `front`, when
    /// there is one.
    fn configured(made: Made, extra: &str, admit: &'static str, front: Option<TlsFront>) -> Self {
        let runtime = Runtime::new().unwrap();
        let provider = runtime.block_on(Provider::start());
        let home = Home::new();
        let ca = home.path().join("ca.pem");
        let front_pem = front.as_ref().map_or("", |front| &front.certificate_pem);
        write(&ca, &format!("{}{front_pem}", provider.ca_pem));
        let secret = home.path().join("client_secret");
        write(&secret, CLIENT_SECRET);
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
        let port = free_port();
        let public = front.map_or(port, |front| {
            let public = front.port;
            runtime.block_on(async { front.forward_to(port) });
            public
        });
        let table = random_name("flare-e2e");
        let bucket = random_name("flare-e2e");
        runtime.block_on(async {
            if made != Made::Neither {
                create_table(&table, None).await;
            }
            if made == Made::Both {
                create_bucket(&bucket).await;
            }
        });
        let rig = Self {
            runtime,
            home,
            provider,
            port,
            public,
            table,
            bucket,
            ca,
            secret,
            admit,
        };
        rig.configure(extra);
        rig
    }

    /// Makes `admit` the config's `oidc.admit` and writes the config with
    /// a `hosted` object that ends with `extra`.
    pub fn admit(&mut self, admit: &'static str, extra: &str) {
        self.admit = admit;
        self.configure(extra);
    }

    /// Writes the config, whose `hosted` object ends with `extra`.
    pub fn configure(&self, extra: &str) {
        self.configure_with(extra, "");
    }

    /// Writes the config, whose `hosted` object ends with `extra` and whose
    /// other sections start with `sections`, such as `"log":{...},`.
    pub fn configure_with(&self, extra: &str, sections: &str) {
        self.home.write_config(&format!(
            r#"{{{sections}"hosted":{{"origin":"https://localhost:{public}","listen":"127.0.0.1:{port}","stores":{{"region":"us-east-1","table":"{table}","bucket":"{bucket}"}}{extra}}},"oidc":{{"issuer":"{issuer}","client_id":"{CLIENT_ID}","client_secret_file":"{secret}","admit":{admit}}}}}"#,
            public = self.public,
            port = self.port,
            table = self.table,
            bucket = self.bucket,
            issuer = self.provider.issuer,
            secret = self.secret.display(),
            admit = self.admit,
        ));
    }

    /// The origin that `flare login` and the commands use.
    pub fn origin(&self) -> String {
        if self.public == self.port {
            format!("http://localhost:{}", self.port)
        } else {
            self.public_origin()
        }
    }

    /// The origin that the config names and a browser uses.
    pub fn public_origin(&self) -> String {
        format!("https://localhost:{}", self.public)
    }

    /// `args` with the generated CA as the only roots the process trusts
    /// and the stand-ins as the AWS endpoints, with made-up keys. The
    /// shipped `Stores::connect` reads these variables from the process
    /// environment, so no config key and no feature names an endpoint.
    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.home.command(args);
        command
            .env("SSL_CERT_FILE", &self.ca)
            .env(
                "AWS_ENDPOINT_URL_DYNAMODB",
                stand_in_url("FLARE_TEST_DYNAMODB"),
            )
            .env("AWS_ENDPOINT_URL_S3", stand_in_url("FLARE_TEST_S3"))
            .env("AWS_ACCESS_KEY_ID", ACCESS_KEY_ID)
            .env("AWS_SECRET_ACCESS_KEY", SECRET_ACCESS_KEY);
        command
    }

    /// `flare serve` with `args` after `serve`, run in the home, which
    /// holds no board, with a `PATH` of one empty directory, so no board
    /// program can be found.
    fn serve_command(&self, args: &[&str]) -> Command {
        let empty = self.home.path().join("empty-bin");
        std::fs::create_dir_all(&empty).unwrap();
        let mut all = vec!["serve"];
        all.extend(args);
        let mut command = self.command(&all);
        command.current_dir(self.home.path()).env("PATH", &empty);
        command
    }

    /// Runs `flare serve` to its end, which it reaches only when it
    /// refuses to start.
    pub fn serve_to_end(&self) -> Ran {
        self.serve_to_end_with(&[])
    }

    /// Runs `flare serve` with `args` after `serve` to its end.
    pub fn serve_to_end_with(&self, args: &[&str]) -> Ran {
        #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
        let output = self.serve_command(args).output().unwrap();
        Ran::from(output)
    }

    /// Starts `flare serve` and waits until it answers `/up`.
    pub fn serve(&self) -> Server {
        self.serve_with(&[])
    }

    /// Starts `flare serve` with `args` after `serve` and waits until it
    /// answers `/up`.
    pub fn serve_with(&self, args: &[&str]) -> Server {
        self.serve_where(args, &[])
    }

    /// Starts `flare serve` with `args` after `serve` and the variables
    /// `vars` in its environment, and waits until it answers `/up`.
    pub fn serve_where(&self, args: &[&str], vars: &[(&str, &str)]) -> Server {
        let log = self.home.path().join("serve.log");
        let out = self.home.path().join("serve.out");
        #[expect(
            clippy::disallowed_methods,
            reason = "the test writes the server's log and document to scratch files"
        )]
        let (file, printed) = (
            std::fs::File::create(&log).unwrap(),
            std::fs::File::create(&out).unwrap(),
        );
        let mut command = self.serve_command(args);
        command.envs(vars.iter().copied());
        command
            .stdout(Stdio::from(printed))
            .stderr(Stdio::from(file));
        #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
        let guard = Guard::new(command.spawn().unwrap());
        let mut server = Server { guard, log, out };
        let client = Client::new();
        wait_for("flare serve to answer /up", || {
            if let Some(status) = server.guard.child().try_wait().unwrap() {
                panic!("flare serve ended with {status}");
            }
            self.runtime
                .block_on(self.get(&client, "/up", None))
                .is_ok_and(|response| response.status().is_success())
        });
        server
    }

    /// A GET to the server as the proxy would send it: to 127.0.0.1 with
    /// the public origin's Host.
    ///
    /// # Errors
    ///
    /// Returns the error of the request.
    pub async fn get(
        &self,
        client: &Client,
        target: &str,
        extra: Option<(&str, &str)>,
    ) -> Result<Response, reqwest::Error> {
        let mut request = client
            .get(format!("http://127.0.0.1:{}{target}", self.port))
            .header(HOST, format!("localhost:{}", self.public));
        if let Some((name, value)) = extra {
            request = request.header(name, value);
        }
        request.send().await.map_err(reqwest::Error::without_url)
    }

    /// A POST of a same-origin form with no fields, as the person's browser
    /// sends it with the session cookie `session`.
    ///
    /// # Errors
    ///
    /// Returns the error of the request.
    pub async fn post_form(
        &self,
        client: &Client,
        target: &str,
        session: &str,
    ) -> Result<Response, reqwest::Error> {
        self.post_fields(client, target, session, &[]).await
    }

    /// A POST of a same-origin form with `fields`, as the person's browser
    /// sends it with the session cookie `session`: to 127.0.0.1 with the
    /// public origin's Host, its exact Origin and `Sec-Fetch-Site:
    /// same-origin`.
    ///
    /// # Errors
    ///
    /// Returns the error of the request.
    pub async fn post_fields(
        &self,
        client: &Client,
        target: &str,
        session: &str,
        fields: &[(&str, &str)],
    ) -> Result<Response, reqwest::Error> {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        client
            .post(format!("http://127.0.0.1:{}{target}", self.port))
            .header(HOST, format!("localhost:{}", self.public))
            .header("origin", self.public_origin())
            .header("sec-fetch-site", "same-origin")
            .header(COOKIE, session)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(reqwest::Error::without_url)
    }

    /// Signs `email` in through the provider in a browser that does not
    /// follow redirects, coming back to `back`, and returns the session
    /// cookie's `name=value` pair.
    pub async fn sign_in(&self, email: &str, back: &str) -> String {
        let signed = self.sign_in_reply(email, back).await;
        assert_eq!(signed.status(), 303, "callback: {}", told(&signed));
        cookies(&signed, "__Host-flare_session")
    }

    /// Signs `email` in as [`Rig::sign_in`] does, and returns the reply of
    /// the provider's callback.
    pub async fn sign_in_reply(&self, email: &str, back: &str) -> Response {
        let plain = Client::builder()
            .redirect(redirect::Policy::none())
            .build()
            .unwrap();
        let start = format!(
            "/auth/oidc/start?{}",
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair("return_to", back)
                .finish()
        );
        let started = self.get(&plain, &start, None).await.unwrap();
        assert_eq!(started.status(), 303, "start: {}", told(&started));
        let kept = cookies(&started, "__Host-flare_oidc_state");
        let mut authorize = Url::parse(&location(&started)).unwrap();
        authorize.query_pairs_mut().append_pair("login_hint", email);
        let approved = sent(self.provider_client().get(authorize)).await;
        assert_eq!(approved.status(), 302, "authorize: {}", told(&approved));
        let callback = Url::parse(&location(&approved)).unwrap();
        let target = format!("{}?{}", callback.path(), callback.query().unwrap());
        self.get(&plain, &target, Some((COOKIE.as_str(), &kept)))
            .await
            .unwrap()
    }

    /// A client that trusts the provider's CA and reaches it at localhost.
    fn provider_client(&self) -> Client {
        Client::builder()
            .redirect(redirect::Policy::none())
            .add_root_certificate(
                reqwest::Certificate::from_pem(self.provider.ca_pem.as_bytes()).unwrap(),
            )
            .resolve(
                "localhost",
                SocketAddr::from((Ipv4Addr::LOCALHOST, self.provider.port)),
            )
            .build()
            .unwrap()
    }

    /// Plays the person's browser through the sign-in that the URL `login`
    /// opened asks for, then reads the confirmation page, checks that it
    /// shows the code that `flare login` put in the URL and printed, and
    /// presses Allow, which delivers the login code to the CLI.
    pub async fn browser(&self, login: &str) {
        let plain = Client::builder()
            .redirect(redirect::Policy::none())
            .build()
            .unwrap();
        let tls = self.provider_client();
        let wanted = Url::parse(login).unwrap();
        let back = format!("{}?{}", wanted.path(), wanted.query().unwrap_or_default());
        let start = format!(
            "/auth/oidc/start?{}",
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair("return_to", &back)
                .finish()
        );
        let started = self.get(&plain, &start, None).await.unwrap();
        assert_eq!(started.status(), 303, "start: {}", told(&started));
        let kept = cookies(&started, "__Host-flare_oidc_state");
        let authorize = location(&started);
        let approved = sent(tls.get(authorize)).await;
        assert_eq!(approved.status(), 302, "authorize: {}", told(&approved));
        let callback = Url::parse(&location(&approved)).unwrap();
        let target = format!("{}?{}", callback.path(), callback.query().unwrap());
        let signed = self
            .get(&plain, &target, Some((COOKIE.as_str(), &kept)))
            .await
            .unwrap();
        assert_eq!(signed.status(), 303, "callback: {}", told(&signed));
        let session = cookies(&signed, "__Host-flare_session");
        let page = self
            .get(&plain, &back, Some((COOKIE.as_str(), &session)))
            .await
            .unwrap();
        assert_eq!(page.status(), 200, "cli login: {}", told(&page));
        let code = wanted
            .query_pairs()
            .find(|(key, _)| key == "code")
            .map(|(_, value)| value.into_owned())
            .expect("the login URL carries the code that flare login printed");
        let page = page.text().await.unwrap();
        assert!(
            page.contains(&format!("<code class=\"match\">{code}</code>")),
            "the confirmation page shows the code that flare login printed"
        );
        let token = confirmation_token(&page);
        let fields = [("token", token.as_str()), ("answer", "allow")];
        let allowed = self
            .post_fields(&plain, "/cli/login", &session, &fields)
            .await
            .unwrap();
        assert_eq!(allowed.status(), 303, "allow: {}", told(&allowed));
        let delivered = sent(plain.get(location(&allowed))).await;
        assert!(
            delivered.status().is_success(),
            "the CLI's listener: {}",
            told(&delivered)
        );
    }

    /// Runs a sharing command, such as `share`, to its end with the fake
    /// Keychain. It trusts the TLS front, as [`Rig::login`] does.
    pub fn sharing(&self, args: &[&str]) -> Ran {
        let mut command = self.command(args);
        command.env("FLARE_KEYCHAIN", self.home.keychain());
        #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
        let output = command.output().unwrap();
        Ran::from(output)
    }

    /// Runs `flare login` against the server, plays the browser when the
    /// opener records the URL, and returns what the command printed.
    pub fn login(&self) -> Ran {
        let origin = self.origin();
        let mut command = self.command(&["login", &origin, "--json"]);
        command
            .env("FLARE_KEYCHAIN", self.home.keychain())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
        let child = Guard::new(command.spawn().unwrap());
        wait_for("flare login to open the browser", || {
            !self.home.opened().is_empty()
        });
        let url = self.home.opened().remove(0);
        self.runtime
            .block_on(self.browser(&url.display().to_string()));
        Ran::from(child.finish())
    }
}

/// The status and path of `response`, for a failure message. The query,
/// the headers, the body and a view token in the path are left out.
pub fn told(response: &Response) -> String {
    let path = crate::view_token::hidden(response.url().path()).into_owned();
    format!("{} from {path}", response.status())
}

/// How many `items` there are and the kind of each, the word before the
/// first `#` of its `pk`, for a failure message. The rest of an item is left
/// out, because the table keeps session digests and the sealing key.
pub fn kinds(items: &[HashMap<String, AttributeValue>]) -> String {
    let mut kinds: Vec<&str> = items
        .iter()
        .map(|item| {
            item.get("pk")
                .and_then(|pk| pk.as_s().ok())
                .and_then(|pk| pk.split_once('#'))
                .map_or("an item without a kind", |(kind, _)| kind)
        })
        .collect();
    kinds.sort_unstable();
    format!("{} items: {}", items.len(), kinds.join(", "))
}

/// The reply to `request`. A failure leaves out the URL, whose query can
/// hold a login code or a sign-in state.
async fn sent(request: reqwest::RequestBuilder) -> Response {
    request
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .unwrap()
}

/// The token of the confirmation page's form, whose action is
/// `/cli/login`. A failure says which part is missing and prints no page.
fn confirmation_token(page: &str) -> String {
    let (_, form) = page
        .split_once("action=\"/cli/login\">")
        .expect("the confirmation page has its form");
    let (_, rest) = form
        .split_once("name=\"token\" value=\"")
        .expect("the confirmation page's form carries a token");
    rest.split_once('"')
        .expect("the token's value ends")
        .0
        .to_owned()
}

/// The `Location` header.
fn location(response: &Response) -> String {
    response
        .headers()
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
        .unwrap_or_default()
}

/// The `name=value` pair of the cookie `name` that `response` sets.
fn cookies(response: &Response, name: &str) -> String {
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with(&format!("{name}=")) && !value.contains("Max-Age=0"))
        .and_then(|value| value.split(';').next())
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("the response sets no {name} cookie: {}", told(response)))
}
