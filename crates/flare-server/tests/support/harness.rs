//! What every test server shares: a clock that tests move forward, the
//! limits, and a raw HTTP/1.1 client that sends exactly the headers a test
//! names.

use flare_server::{Clock, Limits};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

/// A clock that tests move forward.
#[derive(Debug, Clone, Default)]
pub struct TestTime(Arc<Mutex<Duration>>);

impl TestTime {
    /// Moves the clock forward by `by`.
    pub fn advance(&self, by: Duration) {
        *flare_core::lock::recovered(&self.0) += by;
    }

    fn offset(&self) -> Duration {
        *flare_core::lock::recovered(&self.0)
    }
}

impl Clock for TestTime {
    fn now(&self) -> Instant {
        flare_core::clock::instant() + self.offset()
    }

    fn wall(&self) -> SystemTime {
        flare_core::clock::wall() + self.offset()
    }
}

/// The default limits with `edit` applied.
pub fn limits(edit: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::default();
    edit(&mut limits);
    limits
}

/// One request, built header by header.
#[derive(Debug, Clone)]
pub struct Call {
    port: u16,
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    origin: String,
}

impl Call {
    /// A request to `port` with exactly the headers `Host: <host>` and
    /// `Connection: close`, whose same-origin helpers send `origin`.
    pub fn new(port: u16, method: &str, path: &str, host: &str, origin: &str) -> Self {
        Self {
            port,
            method: method.to_owned(),
            path: path.to_owned(),
            headers: vec![
                ("Host".to_owned(), host.to_owned()),
                ("Connection".to_owned(), "close".to_owned()),
            ],
            body: Vec::new(),
            origin: origin.to_owned(),
        }
    }

    /// Adds a header.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Removes every header named `name`.
    pub fn without(mut self, name: &str) -> Self {
        self.headers
            .retain(|(key, _)| !key.eq_ignore_ascii_case(name));
        self
    }

    /// Replaces the Host header.
    pub fn host(self, host: &str) -> Self {
        self.without("Host").header("Host", host)
    }

    /// Sends the session cookie pair `cookie`.
    pub fn cookie(self, cookie: &str) -> Self {
        self.header("Cookie", cookie)
    }

    /// Sends `token` as a bearer token.
    pub fn bearer(self, token: &str) -> Self {
        self.header("Authorization", &format!("Bearer {token}"))
    }

    /// Sets `Origin` to the launch origin and `Sec-Fetch-Site: same-origin` by
    /// hand, for tests that are not about browser fidelity.
    pub fn same_origin(self) -> Self {
        let origin = self.origin.clone();
        self.header("Origin", &origin)
            .header("Sec-Fetch-Site", "same-origin")
    }

    /// Adds `Origin` and `Sec-Fetch-Site: same-origin` as a browser sends them
    /// for a form post from a page served with `policy` as its Referrer-Policy.
    /// Under `no-referrer` the browser sends `Origin: null`; under any other
    /// policy it sends the page's own origin.
    pub fn browser_post_under(self, policy: Option<&str>) -> Self {
        let origin = match policy {
            Some("no-referrer") => "null".to_owned(),
            _ => self.origin.clone(),
        };
        self.header("Origin", &origin)
            .header("Sec-Fetch-Site", "same-origin")
    }

    /// Sends `pairs` as a form post body.
    pub fn form(mut self, pairs: &[(String, String)]) -> Self {
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        self.body = body.into_bytes();
        self.header("Content-Type", "application/x-www-form-urlencoded")
    }

    /// Sends `body` with `content_type`.
    pub fn body(mut self, content_type: &str, body: Vec<u8>) -> Self {
        self.body = body;
        self.header("Content-Type", content_type)
    }

    /// The method and the path, for a failure message. The headers, the
    /// query and the fragment are left out, because they can hold a session
    /// cookie, a token or a code.
    pub fn told(&self) -> String {
        let path = self.path.split(['?', '#']).next().unwrap_or_default();
        format!("{} {path}", self.method)
    }

    /// The request's bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = format!("{} {} HTTP/1.1\r\n", self.method, self.path);
        for (name, value) in &self.headers {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
        if !self.body.is_empty() || self.method == "POST" {
            out.push_str(&format!("Content-Length: {}\r\n", self.body.len()));
        }
        out.push_str("\r\n");
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }

    /// Sends the request and reads the whole reply.
    pub async fn send(self) -> Reply {
        exchange(self.port, &self.bytes()).await
    }
}

/// A reply as the client read it.
#[derive(Debug, Clone)]
pub struct Reply {
    /// The status code.
    pub status: u16,
    /// The headers, names in lower case, in order.
    pub headers: Vec<(String, String)>,
    /// The body as text.
    pub body: String,
}

impl Reply {
    /// The value of the one header `name`.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Every value of the header `name`.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
            .collect()
    }

    /// The problem code in the body, from JSON or from the HTML document's
    /// `data-code` attribute.
    pub fn code(&self) -> Option<String> {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&self.body) {
            return value["code"].as_str().map(str::to_owned);
        }
        let start = self.body.find("data-code=\"")? + "data-code=\"".len();
        let rest = &self.body[start..];
        Some(rest[..rest.find('"')?].to_owned())
    }
}

/// `cookies`, as `Set-Cookie` values, with each value left out, for a
/// failure message: the name and the attributes of each. CI's logs are
/// public, and a value can be a session or a sign-in state.
///
/// A cookie without `=` before its first `;` prints as a cookie without a
/// name, because the whole text could be a value. Each attribute prints by
/// its name. Path, Domain and Expires can hold any text that the server
/// under test writes there, so they print without their value. `SameSite`
/// prints its value only when it is `Strict`, `Lax` or `None`, and `Max-Age`
/// only when it is a whole number. `Secure`, `HttpOnly` and `Partitioned`
/// hold no value. Any other attribute, such as the rest of a quoted value
/// that holds a `;`, prints as an unknown attribute.
pub fn cookies_told(cookies: &[&str]) -> String {
    cookies
        .iter()
        .map(|cookie| {
            let mut parts = cookie.split(';');
            let pair = parts.next().unwrap_or_default();
            let name = pair
                .split_once('=')
                .map_or("a cookie without a name", |(name, _)| name.trim());
            let mut told = vec![name.to_owned()];
            told.extend(parts.map(attribute_told));
            told.join("; ")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// One attribute of a `Set-Cookie` value, for [`cookies_told`].
fn attribute_told(attribute: &str) -> String {
    let (name, value) = attribute
        .split_once('=')
        .map_or((attribute.trim(), None), |(name, value)| {
            (name.trim(), Some(value.trim()))
        });
    let fixed = ["Path", "Domain", "Expires", "SameSite", "Max-Age"]
        .into_iter()
        .chain(["Secure", "HttpOnly", "Partitioned"])
        .find(|known| known.eq_ignore_ascii_case(name));
    match (fixed, value) {
        (Some("SameSite"), Some(value))
            if ["Strict", "Lax", "None"]
                .iter()
                .any(|kept| kept.eq_ignore_ascii_case(value)) =>
        {
            format!("SameSite={value}")
        }
        (Some("Max-Age"), Some(value))
            if !value.is_empty()
                && value
                    .strip_prefix('-')
                    .unwrap_or(value)
                    .bytes()
                    .all(|byte| byte.is_ascii_digit()) =>
        {
            format!("Max-Age={value}")
        }
        (Some("Secure" | "HttpOnly" | "Partitioned"), Some(_)) | (None, _) => {
            "an unknown attribute".to_owned()
        }
        (Some(known), _) => known.to_owned(),
    }
}

/// The kinds of the `secrets` that `text` holds, joined with commas for a
/// failure message, or an empty text when it holds none. Each secret is a
/// `(kind, value)` pair, and only its kind is printed: CI's logs are
/// public, so a failure message never prints the value or the whole text.
pub fn kinds_held(text: &str, secrets: &[(&str, &str)]) -> String {
    secrets
        .iter()
        .filter(|(_, value)| text.contains(value))
        .map(|(kind, _)| *kind)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `name=value` pair of the cookie `name` that the reply sets.
pub fn cookie_pair(reply: &Reply, name: &str) -> Option<String> {
    reply
        .all("set-cookie")
        .into_iter()
        .find(|cookie| cookie.starts_with(&format!("{name}=")))
        .and_then(|cookie| cookie.split(';').next())
        .map(str::to_owned)
}

/// Sends `call()` every 20 ms until its reply passes `wanted`, for at most
/// `limit`, and returns the last reply.
pub async fn first_reply<F: std::future::Future<Output = Reply>>(
    limit: Duration,
    wanted: impl Fn(&Reply) -> bool,
    call: impl Fn() -> F,
) -> Reply {
    let started = flare_core::clock::instant();
    loop {
        let reply = call().await;
        if wanted(&reply) || flare_core::clock::elapsed(started) >= limit {
            return reply;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "the test asks the server again until its answer changes, which it shows no other sign of"
        )]
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Writes `bytes` to a new connection to `port` and reads the reply until
/// the server closes it.
pub async fn exchange(port: u16, bytes: &[u8]) -> Reply {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream.write_all(bytes).await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut raw))
        .await
        .expect("the server answers within 20 seconds")
        .unwrap();
    parse(&raw)
}

/// Parses one HTTP/1.1 reply.
pub fn parse(raw: &[u8]) -> Reply {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| {
            // The raw reply can hold a Set-Cookie value, so only its length
            // is printed.
            panic!("the reply of {} bytes has no end of its headers", raw.len())
        });
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let rest = &raw[split + 4..];
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap();
    let status = status_line.split(' ').nth(1).unwrap().parse().unwrap();
    let headers: Vec<(String, String)> = lines
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            (name.trim().to_ascii_lowercase(), value.trim().to_owned())
        })
        .collect();
    let chunked = headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.contains("chunked"));
    let body = if chunked {
        unchunk(rest)
    } else {
        rest.to_vec()
    };
    Reply {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn unchunk(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(end) = rest.windows(2).position(|window| window == b"\r\n") else {
            return out;
        };
        let size =
            usize::from_str_radix(std::str::from_utf8(&rest[..end]).unwrap().trim(), 16).unwrap();
        if size == 0 {
            return out;
        }
        out.extend_from_slice(&rest[end + 2..end + 2 + size]);
        rest = &rest[end + 4 + size..];
    }
}

/// The hidden inputs and field values of the first form in `html`, as a
/// browser would post them, HTML entities decoded.
pub fn form_pairs(html: &str) -> Vec<(String, String)> {
    let start = html.find("<form").expect("a form");
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |end| start + end);
    let form = &html[start..end];
    let mut pairs = Vec::new();
    let mut rest = form;
    while let Some(at) = rest.find("<input") {
        let tag_end = rest[at..].find('>').unwrap() + at;
        let tag = &rest[at..tag_end];
        if let (Some(name), Some(value)) = (attribute(tag, "name"), attribute(tag, "value")) {
            pairs.push((name, value));
        }
        rest = &rest[tag_end..];
    }
    pairs
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(unescape(&tag[start..end]))
}

/// Decodes the five entities flare-render writes.
pub fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Sets the value of `name` in `pairs`.
pub fn set(pairs: &mut [(String, String)], name: &str, value: &str) {
    let pair = pairs
        .iter_mut()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("no {name} in the form"));
    pair.1 = value.to_owned();
}

/// The value of `name` in `pairs`.
pub fn value<'a>(pairs: &'a [(String, String)], name: &str) -> &'a str {
    &pairs
        .iter()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("no {name} in the form"))
        .1
}

/// The code the tests name as the one `flare login` prints and the
/// confirmation page shows.
pub const CLI_CODE: &str = "KPWD-7RQM";

/// The query of the `/cli/login` link with `port` and `state`.
pub fn cli_query_for(port: u16, state: &str) -> String {
    format!("port={port}&state={state}&code={CLI_CODE}")
}

/// Draws the confirmation page of the `/cli/login` link with `query` with
/// `cookie` through `request`, then posts its form with `answer` (`allow`
/// or `cancel`) from the same page, as a browser does. Returns the page's
/// reply and the post's reply.
pub async fn confirm_at(
    request: &impl Fn(&str, &str) -> Call,
    query: &str,
    cookie: &str,
    answer: &str,
) -> (Reply, Reply) {
    let page = request("GET", &format!("/cli/login?{query}"))
        .cookie(cookie)
        .send()
        .await;
    assert_eq!(page.status, 200, "the confirmation page's status");
    let mut pairs = page_form(&page);
    pairs.push(("answer".to_owned(), answer.to_owned()));
    let post = request("POST", "/cli/login")
        .cookie(cookie)
        .browser_post_under(page.header("referrer-policy"))
        .form(&pairs)
        .send()
        .await;
    (page, post)
}

/// The hidden inputs of the confirmation page's form, which follows the
/// header's appearance form.
pub fn page_form(page: &Reply) -> Vec<(String, String)> {
    let main = page.body.find("<main").expect("a main element");
    form_pairs(&page.body[main..])
}

/// The login code in a redirect to the CLI's listener on `port` with
/// `state`. A failure names the part that is wrong and never prints the
/// code.
pub fn code_at(reply: &Reply, port: u16, state: &str) -> String {
    assert_eq!(reply.status, 303, "the answer to Allow");
    let location = url::Url::parse(reply.header("location").expect("a Location")).unwrap();
    assert_eq!(
        location.host_str(),
        Some("127.0.0.1"),
        "the listener's host"
    );
    assert_eq!(location.port(), Some(port), "the listener's port");
    assert_eq!(location.path(), "/callback", "the listener's path");
    let pairs: Vec<(String, String)> = location.query_pairs().into_owned().collect();
    assert!(
        pairs.contains(&("state".to_owned(), state.to_owned())),
        "the redirect carries the CLI's state"
    );
    pairs
        .into_iter()
        .find(|(key, _)| key == "code")
        .map(|(_, value)| value)
        .expect("the redirect carries a login code")
}
