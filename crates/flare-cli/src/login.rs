//! `flare login` and `flare logout`.
//!
//! `flare login <server>` checks that the Keychain program runs, listens on
//! a loopback port, picks a code such as `KPWD-7RQM` and prints it with two
//! more lines on standard error, and opens the browser at the server's
//! `/cli/login` with the code. The server's confirmation page shows the
//! code, and its Allow brings the browser back with a login code. The
//! command exchanges that for a token, saves the token in the Keychain and
//! saves the login. Cancel on the page brings the browser back with a
//! cancel mark, and the command stops at once. The label is `--label`, else the label of
//! the last login to that server, else a new `flare-cli-<8 hex>`, and it is
//! recorded before the exchange, so a second login on this computer makes
//! the server revoke the first login's token, even one the first login
//! never received. A login that replaces a saved login to another server
//! then revokes that server's token and deletes it from the Keychain. A
//! build with a default server signs in to that server when the command
//! names none (built_in.rs). `flare logout` revokes the token on the server
//! and forgets it here.

mod callback;
pub(crate) mod saved;
#[cfg(test)]
mod tests;

use crate::built_in::{BUILT_IN, login_server};
use crate::cli::LoginArgs;
use crate::client::Api;
use crate::codes::{Failed, NextRun, SharingFailed};
use crate::documents::{LoggedIn, LoggedOut};
use crate::env::Snapshot;
use crate::nonce::Nonce;
use crate::origin::{ServerOrigin, redacted};
use crate::{keychain, opener};
use callback::Callback;
use flare_contract::{ApiCode, ExchangeRequest, TokenIssued};
use flare_core::{TokenId, TokenLabel};
use reqwest::Method;
use saved::Saved;
use secrecy::{ExposeSecret as _, SecretString};
use std::io::Write as _;
use std::time::Duration;

/// How long `flare login` waits for the browser to come back. The server's
/// confirmation page works for the same 5 minutes.
const LOGIN_WAIT: Duration = Duration::from_secs(300);

/// The characters of the code that `flare login` prints, which the site
/// checks too.
const CODE_ALPHABET: &[u8] = flare_contract::LOGIN_CODE_ALPHABET;

/// The characters of a code, in two groups of half as many.
const CODE_CHARS: usize = 8;

/// The largest multiple of the alphabet's length below 256. A random byte
/// below it picks each character of the alphabet equally often.
const CODE_BYTES_BELOW: u8 = 248;

/// How long a login waits for the server of the login it replaces to revoke
/// that login's token. The new login is already saved, so a server that
/// does not answer delays its end by no more than this.
const REPLACED_WAIT: Duration = Duration::from_secs(5);

/// The origin of `server`: an `https` URL, or an `http` URL on a loopback
/// host, with no path, query or user.
///
/// # Errors
///
/// Returns [`SharingFailed::InvalidServer`], which names `server` only by
/// its scheme and host.
pub(crate) fn origin(server: &str) -> Result<ServerOrigin, Failed> {
    ServerOrigin::parse(server).map_err(|problem| {
        SharingFailed::InvalidServer {
            server: redacted(server),
            problem: problem.to_owned(),
        }
        .into()
    })
}

fn random_hex(env_problem: &str) -> Result<String, Failed> {
    Nonce::new()
        .map(|nonce| nonce.as_str().to_owned())
        .map_err(|_| Failed::System {
            problem: format!("the operating system gave no random bytes for {env_problem}"),
        })
}

/// `label` as a token's label.
///
/// # Errors
///
/// Returns [`SharingFailed::InvalidLabel`].
fn checked_label(label: &str) -> Result<TokenLabel, Failed> {
    TokenLabel::try_from(label).map_err(|error| {
        SharingFailed::InvalidLabel {
            label: format!("\"{}\"", label.escape_debug()),
            problem: error.to_string(),
        }
        .into()
    })
}

/// A new code of [`CODE_CHARS`] characters of [`CODE_ALPHABET`] in two
/// groups of 4, such as `KPWD-7RQM`. The command prints it and the
/// confirmation page shows it, so the person can see that the page belongs
/// to this command.
pub(crate) fn new_code() -> Result<String, Failed> {
    let mut picked = String::with_capacity(CODE_CHARS + 1);
    let mut count = 0;
    while count < CODE_CHARS {
        let hex = random_hex("the confirmation code")?;
        let bytes = hex
            .as_bytes()
            .chunks(2)
            .filter_map(|pair| std::str::from_utf8(pair).ok())
            .filter_map(|pair| u8::from_str_radix(pair, 16).ok())
            .filter(|byte| *byte < CODE_BYTES_BELOW);
        for byte in bytes {
            let Some(&character) = CODE_ALPHABET.get(usize::from(byte) % CODE_ALPHABET.len())
            else {
                continue;
            };
            if count == CODE_CHARS {
                break;
            }
            if count == CODE_CHARS / 2 {
                picked.push('-');
            }
            picked.push(char::from(character));
            count += 1;
        }
    }
    Ok(picked)
}

/// The three lines that `flare login` prints on standard error before it
/// opens the browser at `origin`'s confirmation page, which shows `code`.
pub(crate) fn waiting_lines(origin: &ServerOrigin, code: &str) -> [String; 3] {
    [
        format!("Opening your browser to sign in to {origin}."),
        format!(
            "Sign in in the browser if asked. On the confirmation page, press Allow only if its code matches {code}."
        ),
        format!(
            "Waiting up to {}. Press Ctrl-C to stop.",
            callback::waited(LOGIN_WAIT)
        ),
    ]
}

/// A new label, `flare-cli-<8 hex>`.
fn new_label() -> Result<TokenLabel, Failed> {
    let label = format!(
        "flare-cli-{}",
        random_hex("the label")?.get(..8).unwrap_or("0")
    );
    checked_label(&label)
}

/// A finished login, and the server of the login it replaced when that
/// server's token could not be revoked.
pub(crate) struct SignedIn {
    /// What `flare login` reports.
    pub(crate) document: LoggedIn,
    /// The server whose token stays active because it could not be revoked.
    pub(crate) unrevoked: Option<ServerOrigin>,
}

/// The line on standard error that tells the person the token of the login
/// to `server` that this login replaced could not be revoked. It names the
/// server by its scheme, host and port, and holds no token, code or path.
pub(crate) fn unrevoked_line(server: &ServerOrigin) -> String {
    format!(
        "flare could not revoke the token of the earlier login to {}, so that token stays active there until it expires or the next flare login to that server revokes it",
        redacted(server.as_str())
    )
}

/// Writes [`unrevoked_line`] to standard error when the login left a token
/// active, and returns what `flare login` reports.
pub(crate) fn reported(signed: SignedIn) -> LoggedIn {
    if let Some(server) = &signed.unrevoked {
        #[expect(
            clippy::disallowed_methods,
            reason = "crumbkit's output has no note for a command that succeeds, and this line must reach the person whatever format the document takes (CLI-1)"
        )]
        let mut stderr = std::io::stderr();
        // A closed standard error loses the line and leaves the login done.
        let _ = writeln!(stderr, "{}", unrevoked_line(server));
    }
    signed.document
}

/// Runs `flare login`.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn login(args: &LoginArgs, env: &Snapshot) -> Result<SignedIn, Failed> {
    let origin = login_server(args.server.as_deref(), BUILT_IN)?;
    // Running `flare login` again starts a new browser sign-in, so every
    // failure from here on hands its retry to a person.
    signing_in(args, env, &origin)
        .await
        .map_err(|failed| failed.in_a_sign_in(origin.as_str()))
}

/// [`login`] once its server is known.
async fn signing_in(
    args: &LoginArgs,
    env: &Snapshot,
    origin: &ServerOrigin,
) -> Result<SignedIn, Failed> {
    // Checked before anything is saved or the browser opens, so a label
    // that the server would refuse costs no sign-in and is not kept.
    let named = args.label.as_deref().map(checked_label).transpose()?;
    // Checked first, so a computer with no Keychain program, such as one
    // that runs Linux, opens no browser and gets no token it cannot keep.
    keychain::check(env, origin)?;
    saved::refuse_newer(env)?;
    let label = match (named, saved::label(env, origin)?) {
        (Some(label), _) | (None, Some(label)) => label,
        (None, None) => new_label()?,
    };
    // Recorded before the exchange, so a token whose answer is lost or that
    // the Keychain refuses is revoked by the next login with this label.
    saved::remember_label(env, origin, &label)?;
    let state = random_hex("the login state")?;
    let code = new_code()?;
    let callback = Callback::bind().await?;
    let url = format!(
        "{origin}/cli/login?port={}&state={state}&code={code}",
        callback.port()
    );
    {
        #[expect(
            clippy::disallowed_methods,
            reason = "the person must read these lines before the browser opens, whatever format the result takes, and standard output carries only the result (CLI-1)"
        )]
        let mut stderr = std::io::stderr();
        for line in waiting_lines(origin, &code) {
            // A closed standard error loses the lines and leaves the login
            // running.
            let _ = writeln!(stderr, "{line}");
        }
    }
    let mut opening = {
        let env = env.clone();
        #[expect(
            clippy::disallowed_methods,
            reason = "login joins the opener's thread on every path before it returns, and the opener's own deadline bounds it (SVC-1)"
        )]
        tokio::task::spawn_blocking(move || opener::open(&url, &env))
    };
    // An opener that fails ends the login at once; one that succeeds
    // leaves the wait for the browser running.
    let waiting = callback.code(origin.as_str(), &state, LOGIN_WAIT);
    tokio::pin!(waiting);
    let (code, opened) = tokio::select! {
        code = &mut waiting => (code, None),
        opened = &mut opening => {
            joined(opened)?;
            (waiting.await, Some(()))
        }
    };
    if opened.is_none() {
        // The opener has a deadline of its own, so this join ends.
        let opened = opening.await;
        let code = code?;
        joined(opened)?;
        return finish(env, origin, &code, &label).await;
    }
    finish(env, origin, &code?, &label).await
}

/// The opener's result from its thread.
fn joined(opened: Result<Result<(), Failed>, tokio::task::JoinError>) -> Result<(), Failed> {
    opened.map_err(|error| Failed::System {
        problem: format!("the browser opener's thread failed: {error}"),
    })?
}

/// Exchanges the code, saves the token and the login, and reports it.
async fn finish(
    env: &Snapshot,
    origin: &ServerOrigin,
    code: &SecretString,
    label: &TokenLabel,
) -> Result<SignedIn, Failed> {
    let issued = exchange(origin, code, label).await?;
    let token_id = TokenId::try_from(issued.id.as_str()).map_err(|error| {
        Failed::from(SharingFailed::BadAnswer {
            server: origin.to_string(),
            problem: format!("the exchange answered with a token id that is not one: {error}"),
            next: NextRun::MaybeDone,
        })
    })?;
    let token = SecretString::from(issued.token);
    keychain::save(env, origin, &token)?;
    // This login replaces a saved login to another server, whose token no
    // flare command reads once login.json names this server.
    let replaced = saved::load(env)
        .ok()
        .flatten()
        .filter(|earlier| earlier.server != *origin);
    saved::store(
        env,
        &Saved {
            server: origin.clone(),
            token_id,
            label: label.as_str().to_owned(),
            owner: issued.owner.clone(),
        },
    )?;
    // The new login is saved whatever happens here. A token that cannot be
    // revoked within its time stays in the Keychain and active on its server
    // until it expires or the next login there revokes it by its label.
    let unrevoked = match replaced {
        Some(replaced) => {
            match tokio::time::timeout(REPLACED_WAIT, revoke_on_server(env, &replaced)).await {
                Ok(Ok(true)) => {
                    // The server has revoked the token, so a Keychain item
                    // that cannot be deleted holds a dead token, and the
                    // stderr line, which says the token stays active, would
                    // be false.
                    let _ = keychain::delete(env, &replaced.server);
                    None
                }
                Ok(Ok(false)) => None,
                Ok(Err(_)) | Err(_) => Some(replaced.server),
            }
        }
        None => None,
    };
    Ok(SignedIn {
        document: LoggedIn {
            server: origin.to_string(),
            owner: issued.owner,
            label: label.as_str().to_owned(),
            expires: issued.expires,
        },
        unrevoked,
    })
}

/// Trades the login code for a token.
async fn exchange(
    origin: &ServerOrigin,
    code: &SecretString,
    label: &TokenLabel,
) -> Result<TokenIssued, Failed> {
    let api = Api::new(origin, None)?;
    let request = ExchangeRequest {
        code: code.expose_secret().to_owned(),
        label: label.as_str().to_owned(),
    };
    api.send(Method::POST, "/api/tokens/exchange", Some(&request))
        .await
        .and_then(|answer| {
            answer.ok_or_else(|| {
                SharingFailed::BadAnswer {
                    server: origin.to_string(),
                    problem: "the exchange answered with no token".to_owned(),
                    next: NextRun::MaybeDone,
                }
                .into()
            })
        })
}

/// Revokes the token of the login `saved` on its server and deletes it
/// from the Keychain, and answers whether the Keychain held one. It
/// revokes the id that the Keychain's token holds, and `saved`'s id only
/// when the token holds none. A token that the server no longer knows
/// counts as revoked. A failure keeps the Keychain item.
///
/// # Errors
///
/// Returns the failure of the Keychain or of the request.
async fn revoke(env: &Snapshot, saved: &Saved) -> Result<bool, Failed> {
    let revoked = revoke_on_server(env, saved).await?;
    if revoked {
        keychain::delete(env, &saved.server)?;
    }
    Ok(revoked)
}

/// Revokes on its server the Keychain's token for `saved`, and leaves the
/// Keychain as it is. Answers false when the Keychain holds none, and true
/// when the server revoked it or answered `sign_in_needed`, which a token's
/// revoke of itself gets only when it is unknown, expired or revoked.
///
/// # Errors
///
/// Returns the failure of the Keychain read or of the request.
async fn revoke_on_server(env: &Snapshot, saved: &Saved) -> Result<bool, Failed> {
    let Some(token) = keychain::read(env, &saved.server)? else {
        return Ok(false);
    };
    // The token's own id, because a login that stopped after the Keychain
    // save left login.json with the id of the token before it.
    let id = keychain::token_id(&token).unwrap_or_else(|| saved.token_id.clone());
    let api = Api::new(&saved.server, Some(token))?;
    let target = format!("/api/tokens/{}", id.as_str());
    match api
        .send::<serde_json::Value>(Method::DELETE, &target, None::<&()>)
        .await
    {
        Ok(_) => {}
        Err(Failed::Refused(refused))
            if matches!(
                refused.api_code(),
                ApiCode::SignInNeeded | ApiCode::TokenNotFound
            ) => {}
        Err(other) => return Err(other),
    }
    Ok(true)
}

/// Runs `flare logout`: revokes the saved login's token on the server,
/// then deletes it from the Keychain and forgets the login. It revokes the
/// id that the Keychain's token holds, and login.json's id only when the
/// token holds none. A token that
/// the server no longer knows counts as revoked. A config whose `client`
/// section names a token command saves no token, so with no saved login
/// it revokes nothing and sends no request; a login saved before is still
/// revoked. `revoked` says whether a token was revoked.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn logout(env: &Snapshot) -> Result<LoggedOut, Failed> {
    let Some(saved) = saved::load(env)? else {
        if let Some(client) = crate::config::load(None, env)?.client {
            return Ok(LoggedOut {
                server: client.server.into(),
                label: None,
                revoked: false,
            });
        }
        return Err(SharingFailed::LoginNeeded { server: None }.into());
    };
    let revoked = revoke(env, &saved).await?;
    saved::forget(env)?;
    Ok(LoggedOut {
        server: saved.server.into(),
        label: Some(saved.label),
        revoked,
    })
}
