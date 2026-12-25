//! The client of a flare server's share API. It is one of the modules that
//! read the token (BASE-24), to put it in the bearer header.
//!
//! The client follows no redirect, so the token never goes to another
//! origin. A refusal's problem document becomes [`Refused`] with the
//! server's [`ApiCode`]; any other answer that is not the expected JSON is
//! [`SharingFailed::BadAnswer`]. The client reads at most 80 MiB of an
//! answer and refuses a longer one as a bad answer. A share sent with its
//! images goes as a `multipart/form-data` body that [`form`] writes.

use crate::codes::{Failed, NextRun, Refused, SharingFailed};
use crate::origin::ServerOrigin;
use crate::sharing::LocalPart;
use flare_contract::{ApiCode, ProblemDocument};
use reqwest::{Client, Method, StatusCode};
use secrecy::{ExposeSecret as _, SecretString};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::time::Duration;

/// How long one request may take.
const DEADLINE: Duration = Duration::from_secs(30);

/// The most bytes of one answer that the client reads: 80 MiB. The largest
/// answer of the share API is a flare's whole comment thread, which
/// `GET /api/comments` sends in one answer: up to
/// [`flare_core::MAX_COMMENTS_PER_FLARE`] comments and replies, each of up
/// to [`flare_core::MAX_COMMENT_CHARS`] characters that UTF-8 may spell in
/// four bytes, about 71 MB with their ids, authors and quoted text. The
/// limit is above it. What the limit misses: it caps only the bytes of the
/// body, so a server may still hold the connection open until the
/// 30-second deadline.
const MAX_ANSWER: usize = 80 * MIB;

/// One mebibyte, in bytes.
const MIB: usize = 1024 * 1024;

/// The words that refuse an answer longer than `most` bytes, such as
/// `the answer is longer than 80 MiB`.
fn longer_than(most: usize) -> String {
    if most.is_multiple_of(MIB) {
        format!("the answer is longer than {} MiB", most / MIB)
    } else {
        format!("the answer is longer than {most} bytes")
    }
}

/// A client of one server's share API.
pub(crate) struct Api {
    client: Client,
    origin: ServerOrigin,
    token: Option<SecretString>,
    /// The token command that gave `token`, when the config names one.
    helper: Option<String>,
}

impl Api {
    /// A client of `origin` that sends `token` as its bearer, when given.
    ///
    /// # Errors
    ///
    /// Returns [`Failed::System`] when the HTTP client cannot be built.
    pub(crate) fn new(origin: &ServerOrigin, token: Option<SecretString>) -> Result<Self, Failed> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(DEADLINE)
            .build()
            .map_err(|error| Failed::System {
                problem: format!("the HTTP client could not be built: {error}"),
            })?;
        Ok(Self {
            client,
            origin: origin.clone(),
            token,
            helper: None,
        })
    }

    /// The same client, whose token came from the token command `helper`.
    pub(crate) fn with_helper(mut self, helper: &str) -> Self {
        self.helper = Some(helper.to_owned());
        self
    }

    /// The server's origin.
    pub(crate) fn origin(&self) -> &ServerOrigin {
        &self.origin
    }

    /// A bad answer with `status`, which flare could not read as the share
    /// API's answer. After a success status, or any 5xx that the server or a
    /// proxy in front of it may send after the server did the work, the
    /// server may have done what the request asked, which the command that
    /// sent it weighs with [`Failed::after_a_write`]. Any other status says
    /// the request did not succeed.
    fn bad(&self, status: StatusCode, problem: impl Into<String>) -> Failed {
        let maybe_done = status.is_success() || status.is_server_error();
        SharingFailed::BadAnswer {
            server: self.origin.to_string(),
            problem: problem.into(),
            next: if maybe_done {
                NextRun::MaybeDone
            } else {
                NextRun::Clean
            },
        }
        .into()
    }

    /// Sends `method` to `target`, a path with its query, with `body` as
    /// JSON, and reads the JSON answer. An answer with no body is `None`.
    ///
    /// # Errors
    ///
    /// Returns [`Refused`] for a problem document of the share API,
    /// [`SharingFailed::Unreachable`] when the server does not answer, and
    /// [`SharingFailed::BadAnswer`] for any other answer.
    pub(crate) async fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        target: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Option<T>, Failed> {
        let mut request = self.request(method, target);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(json(body)?);
        }
        self.answer(request).await
    }

    /// Sends `method` to `target` as a `multipart/form-data` body with one
    /// `share` part that holds `share` as JSON and one `image` part per
    /// image, named by its path, and reads the JSON answer.
    ///
    /// # Errors
    ///
    /// Returns the failures of [`Api::send`].
    pub(crate) async fn send_form<T: DeserializeOwned>(
        &self,
        method: Method,
        target: &str,
        share: &impl Serialize,
        images: &[LocalPart],
    ) -> Result<Option<T>, Failed> {
        let share = json(share)?;
        let boundary = boundary(&share, images);
        let body = form(&boundary, &share, images);
        let request = self
            .request(method, target)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);
        self.answer(request).await
    }

    /// A request of `method` to `target` with the bearer token.
    fn request(&self, method: Method, target: &str) -> reqwest::RequestBuilder {
        let request = self
            .client
            .request(method, format!("{}{target}", self.origin))
            .header("accept", "application/json");
        match &self.token {
            Some(token) => request.bearer_auth(token.expose_secret()),
            None => request,
        }
    }

    /// The body of `reply`, read chunk by chunk, at most `most` bytes.
    async fn body(
        &self,
        status: StatusCode,
        mut reply: reqwest::Response,
        most: usize,
    ) -> Result<Vec<u8>, Failed> {
        let longer = || self.bad(status, longer_than(most));
        let declared = reply.content_length().unwrap_or(0);
        if usize::try_from(declared).map_or(true, |declared| declared > most) {
            return Err(longer());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = reply
            .chunk()
            .await
            .map_err(|_| self.bad(status, "the answer was cut short"))?
        {
            if bytes.len().saturating_add(chunk.len()) > most {
                return Err(longer());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    /// Sends `request` and reads its JSON answer.
    async fn answer<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<Option<T>, Failed> {
        let reply = request.send().await.map_err(|error| {
            Failed::from(SharingFailed::Unreachable {
                server: self.origin.to_string(),
                problem: without_url(&error),
                // A refused connection sent nothing; any other failure may
                // follow a request the server received.
                next: if error.is_connect() {
                    NextRun::Clean
                } else {
                    NextRun::MaybeDone
                },
            })
        })?;
        let status = reply.status();
        let bytes = self.body(status, reply, MAX_ANSWER).await?;
        if status.is_success() {
            if bytes.is_empty() || status == StatusCode::NO_CONTENT {
                return Ok(None);
            }
            return serde_json::from_slice(&bytes).map(Some).map_err(|error| {
                self.bad(
                    status,
                    format!("the answer is not the expected JSON: {error}"),
                )
            });
        }
        let problem: ProblemDocument = serde_json::from_slice(&bytes).map_err(|_| {
            self.bad(
                status,
                format!("it answered {status} with no problem document"),
            )
        })?;
        match ApiCode::from_text(&problem.code) {
            Some(code) => Err(Refused::new(code, problem.detail, self.origin.as_str())
                .naming(problem.flare.as_deref())
                .with_errors(problem.errors)
                .with_helper(self.helper.as_deref())
                .into()),
            None => Err(self.bad(status, format!(
                "it answered {status} with the code {}, which this flare does not know; a newer flare may",
                problem.code
            ))),
        }
    }
}

/// `body` as JSON bytes.
fn json(body: &impl Serialize) -> Result<Vec<u8>, Failed> {
    serde_json::to_vec(body).map_err(|error| Failed::System {
        problem: format!("the request could not be written: {error}"),
    })
}

/// A form boundary that appears in no part: `flare-form-` and the first
/// number that gives one.
pub(crate) fn boundary(share: &[u8], images: &[LocalPart]) -> String {
    let appears = |boundary: &str| {
        let needle = boundary.as_bytes();
        std::iter::once(share)
            .chain(images.iter().map(|image| image.bytes.as_slice()))
            .any(|part| part.windows(needle.len()).any(|window| window == needle))
    };
    (0_u64..)
        .map(|number| format!("flare-form-{number:016x}"))
        .find(|boundary| !appears(boundary))
        .unwrap_or_default()
}

/// The form body of `share` and `images`, each as the part its kind names, with `boundary`. A filename
/// escapes a quote and a backslash with a backslash.
pub(crate) fn form(boundary: &str, share: &[u8], images: &[LocalPart]) -> Vec<u8> {
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(share);
    for image in images {
        let name = image.path.replace('\\', "\\\\").replace('"', "\\\"");
        body.extend_from_slice(
            format!(
                "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{name}\"\r\nContent-Type: {}\r\n\r\n",
                image.part.name(),
                image.part.content_type(),
            )
            .as_bytes(),
        );
        body.extend_from_slice(&image.bytes);
    }
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// What went wrong with a request, without its URL, whose query can hold a
/// cursor or a flare's id.
fn without_url(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        format!("no answer within {} seconds", DEADLINE.as_secs())
    } else if error.is_connect() {
        "the connection was refused or could not be made".to_owned()
    } else {
        "the request failed".to_owned()
    }
}

#[cfg(test)]
mod tests;
