//! The server that a build of flare signs in to when none is named, for a
//! team that publishes its own flare command (docs/custom-cli.md).
//!
//! The compiler reads `FLARE_BUILD_DEFAULT_SERVER` once. The functions take
//! the value as a parameter, so the unit tests cover a stock build and a
//! custom build in one binary.
//!
//! A value that does not start with `https://` or `http://`, or that holds
//! a user name, password, path, query, fragment or backslash, fails the
//! build. An origin holds none of them, and a secret in any of them would be
//! built into the binary, and a user name or password would also show in
//! `flare --version` and `flare login --help`. The compiler's message names
//! the variable and not its value.

#[cfg(test)]
mod tests;

use crate::codes::{Failed, SharingFailed};
use crate::login::origin;
use crate::origin::{ServerOrigin, redacted};
use clap::Arg;
use std::sync::LazyLock;

/// The default server of this build, as `FLARE_BUILD_DEFAULT_SERVER` gave
/// it to the compiler, or `None` in a stock build. [`server`] checks it.
/// The compiler evaluates [`checked`] here, so a value that holds more than
/// an origin fails the build.
pub(crate) const BUILT_IN: Option<&str> = checked(given(option_env!("FLARE_BUILD_DEFAULT_SERVER")));

/// What `flare --version` prints after the command's name.
pub(crate) static VERSION: LazyLock<String> = LazyLock::new(|| version_line(BUILT_IN));

/// The variable's value, where an empty value counts as unset, as flare
/// reads its other variables.
const fn given(value: Option<&'static str>) -> Option<&'static str> {
    match value {
        Some(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

/// `value`, which must hold no more than an origin. The compiler evaluates
/// it for [`BUILT_IN`], so its panic fails the build with a message that
/// names the variable and not the value, which may hold a secret.
///
/// # Panics
///
/// Panics when `value` holds more than an origin, as
/// [`holds_more_than_an_origin`] says.
const fn checked(value: Option<&'static str>) -> Option<&'static str> {
    assert!(
        !holds_more_than_an_origin(value),
        "FLARE_BUILD_DEFAULT_SERVER does not start with https:// or http://, or holds a user name, password, path, query or fragment, which would be built into flare; set it to the server's origin alone, such as https://flare.example.org"
    );
    value
}

/// Whether `value` is anything but `https://` or `http://` followed by a
/// host that holds none of `@`, which starts a user name or password, `?`,
/// `#`, `\` and `/`, except one `/` at the end. The URL parser reads
/// spellings such as `https:host/key` as `https://host/key`, so a value
/// that does not start with `https://` or `http://` is refused too. Such a
/// value can only be a mistake, and a key or password in it would be built
/// into the binary even where flare never prints it.
const fn holds_more_than_an_origin(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let mut rest = match value.as_bytes() {
        [b'h', b't', b't', b'p', b's', b':', b'/', b'/', host @ ..]
        | [b'h', b't', b't', b'p', b':', b'/', b'/', host @ ..] => host,
        _ => return true,
    };
    while let [first, others @ ..] = rest {
        match *first {
            b'@' | b'?' | b'#' | b'\\' => return true,
            b'/' if !others.is_empty() => return true,
            _ => {}
        }
        rest = others;
    }
    false
}

/// The origin of the server in `built_in`, when there is one and it passes
/// the check that a server a person names passes.
pub(crate) fn server(built_in: Option<&str>) -> Option<ServerOrigin> {
    built_in.and_then(|value| ServerOrigin::parse(value).ok())
}

/// `value` as flare prints it: the origin that a login contacts, or, for a
/// value that is no origin, only its scheme and host, as [`redacted`] gives
/// them, so neither a secret in the value nor a control character reaches
/// help, the version or a refusal.
fn shown(value: &str) -> String {
    server(Some(value)).map_or_else(|| redacted(value), String::from)
}

/// The crate's version, and the default server of a custom build.
fn version_line(built_in: Option<&str>) -> String {
    let version = env!("CARGO_PKG_VERSION");
    built_in.map_or_else(
        || version.to_owned(),
        |value| format!("{version}, built with default server {}", shown(value)),
    )
}

/// An argument of `flare login` as a build with `built_in` has it: a custom
/// build makes SERVER optional, and its help names the server that a login
/// without one uses.
pub(crate) fn login_arg(arg: Arg, built_in: Option<&str>) -> Arg {
    match built_in {
        Some(value) if arg.get_id() == "server" => arg.required(false).help(format!(
            "The flare server, such as https://flare.example.org. Without one, flare uses {}, the server this flare was built with.",
            shown(value)
        )),
        _ => arg,
    }
}

/// The origin that `flare login` signs in to: the `named` server, else the
/// built-in one.
///
/// # Errors
///
/// Returns [`SharingFailed::InvalidServer`] for a server that is not an
/// origin, and [`SharingFailed::LoginNeeded`] with neither server, which
/// the parser refuses first in a stock build.
pub(crate) fn login_server(
    named: Option<&str>,
    built_in: Option<&str>,
) -> Result<ServerOrigin, Failed> {
    if let Some(named) = named {
        return origin(named);
    }
    let Some(value) = built_in else {
        return Err(SharingFailed::LoginNeeded { server: None }.into());
    };
    ServerOrigin::parse(value).map_err(|reason| {
        SharingFailed::InvalidServer {
            server: shown(value),
            problem: format!(
                "{reason}; this address was built into flare with FLARE_BUILD_DEFAULT_SERVER, so name a server yourself: flare login <SERVER>"
            ),
        }
        .into()
    })
}
