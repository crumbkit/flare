//! `flare delete`: the owner deletes a share and everything stored under
//! it through the server, or the site's operator deletes any owner's share
//! on the stores that `--config` names.
//!
//! The command reads the share first, so the question names its title and
//! version count, and with `--config` its owner. A share whose earlier
//! delete stopped part way gets the shorter question that finishes it.
//! With `--no-input` and no `--yes` it refuses before it reads or sends
//! anything. The server finishes a delete that outlasts the request, and
//! its answer then says `finished: false`; the command says so on standard
//! error.

use crate::cli::DeleteArgs;
use crate::client::Api;
use crate::codes::{Failed, Refused};
use crate::config::{self, Hosted};
use crate::env::Snapshot;
use crate::sharing::{body, session, share_id};
use crumbkit::{Document, Row};
use flare_aws::Stores;
use flare_contract::{ApiCode, OpenedShare, Role, ShareDeleted};
use flare_core::{
    ShareDeletes as _, ShareDeletesError, ShareError, ShareId, ShareStore as _, ShareStoreError,
    Timestamp, finish_delete,
};
use reqwest::Method;
use schemars::JsonSchema;
use serde::Serialize;
use std::io::Write as _;
use std::process::ExitCode;
use std::time::UNIX_EPOCH;

/// What `flare delete` removed. It holds no title or address.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct Deleted {
    /// The share's id.
    #[row(column)]
    pub(crate) id: String,
    /// The stored items that the delete removed, the share's own item
    /// included.
    #[row(column)]
    pub(crate) items_deleted: u64,
    /// The share's files that the delete removed.
    #[row(column)]
    pub(crate) files_deleted: u64,
    /// Whether the delete ended before the command did. A server that
    /// answered first goes on deleting, and the counts are then 0.
    #[row(column)]
    pub(crate) finished: bool,
}

/// The document of `flare delete`.
pub(crate) const SHARE_DELETE: Document<Deleted> = Document::new(
    "flare",
    "share-delete",
    1,
    "How many stored items and files a delete of one share removed, and whether it finished.",
);

/// What the command found before it asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// A share, with its title, its version count and, for the operator,
    /// its owner.
    Share {
        title: String,
        versions: u32,
        owner: Option<String>,
    },
    /// A share whose earlier delete stopped part way.
    Stopped,
}

/// The question that `flare delete` asks about share `id`.
pub(crate) fn question(id: &ShareId, found: &Found) -> String {
    let short = short(id);
    match found {
        Found::Share {
            title,
            versions,
            owner,
        } => {
            let owned = owner
                .as_ref()
                .map_or_else(String::new, |owner| format!(", owned by {owner}"));
            let versions = match versions {
                1 => "its 1 version".to_owned(),
                count => format!("all {count} versions"),
            };
            format!(
                "Delete the share {short}, \"{title}\"{owned}? Its text, {versions}, its images and comments, and every grant are erased for everyone. This cannot be undone. Backups of this site may keep the text for a time."
            )
        }
        Found::Stopped => {
            format!("Finish deleting the share {short}? An earlier delete of it stopped part way.")
        }
    }
}

/// The id's first and last 4 characters, as `7f3c…e1a9`.
fn short(id: &ShareId) -> String {
    let text = id.as_str();
    let start = text.get(..4).unwrap_or(text);
    let end = text.get(text.len().saturating_sub(4)..).unwrap_or(text);
    format!("{start}…{end}")
}

/// What the delete acts on: the server, or the operator's stores.
enum Target {
    Server(Api),
    Stores(Box<Stores>, String),
}

/// Runs `flare delete` and returns the process's exit code.
pub(crate) fn run(mut run: crumbkit::Run, args: &DeleteArgs, env: &Snapshot) -> ExitCode {
    // With --no-input nobody can answer, so it refuses before it reads
    // the share.
    if run.no_input()
        && let Err(refused) = run.confirm(args.yes, "Delete the share?")
    {
        return crumbkit::finish(run, SHARE_DELETE, Err(refused));
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let failed = Failed::System {
                problem: format!("the async runtime could not start: {error}"),
            };
            return crumbkit::finish(run, SHARE_DELETE, Err::<Deleted, _>(failed));
        }
    };
    let found = runtime.block_on(async {
        match &args.config {
            Some(_) => operator_target(args, env).await,
            None => owner_target(args, env).await,
        }
    });
    let (target, id, found) = match found {
        Ok(found) => found,
        Err(failed) => return crumbkit::finish(run, SHARE_DELETE, Err(failed)),
    };
    if let Err(refused) = run.confirm(args.yes, &question(&id, &found)) {
        return crumbkit::finish(run, SHARE_DELETE, Err(refused));
    }
    let result = runtime.block_on(delete(target, &id));
    if let Ok(deleted) = &result
        && !deleted.finished
    {
        tell(&format!(
            "The server goes on deleting the share {id}. flare show {id} answers flare::shares::not_found once the delete has finished."
        ));
    }
    crumbkit::finish(run, SHARE_DELETE, result)
}

/// The owner's share `args.id` on the server: its title and version
/// count, or a delete of it that stopped.
async fn owner_target(
    args: &DeleteArgs,
    env: &Snapshot,
) -> Result<(Target, ShareId, Found), Failed> {
    let api = session(env)?;
    let id = share_id(&api, &args.id)?;
    let target = format!("/api/shares/{}", id.as_str());
    let found = match api
        .send::<OpenedShare>(Method::GET, &target, None::<&()>)
        .await
    {
        Ok(answer) => {
            let opened = body(&api, answer)?;
            // The server refuses everyone but the owner as for a missing
            // share, so the command does too, before it asks.
            if opened.share.role != Role::Owner {
                return Err(
                    Refused::new(ApiCode::ShareNotFound, None, api.origin().as_str()).into(),
                );
            }
            Found::Share {
                title: opened.share.title,
                versions: opened.share.version,
                owner: None,
            }
        }
        Err(Failed::Refused(refused)) if refused.api_code() == ApiCode::ShareDeleting => {
            Found::Stopped
        }
        Err(failed) => return Err(failed),
    };
    Ok((Target::Server(api), id, found))
}

/// Share `args.id` on the stores that `args.config` names: its title,
/// version count and owner, or a delete of it that stopped.
async fn operator_target(
    args: &DeleteArgs,
    env: &Snapshot,
) -> Result<(Target, ShareId, Found), Failed> {
    let loaded = config::load(args.config.as_deref(), env)?;
    let Some(hosted) = loaded.site else {
        return Err(Failed::ConfigInvalid {
            path: config::path(args.config.as_deref(), env).map_or_else(
                || "the config".to_owned(),
                |path| path.display().to_string(),
            ),
            problem:
                "it names no hosted.stores, so flare delete --config has no table to delete from"
                    .to_owned(),
        });
    };
    let missing = |hosted: &Hosted| -> Failed {
        Refused::new(ApiCode::ShareNotFound, None, hosted.origin.as_str()).into()
    };
    let id = ShareId::try_from(args.id.as_str()).map_err(|_| missing(&hosted))?;
    let stores = Stores::connect(&hosted.sharing.stores).await;
    stores
        .check()
        .await
        .map_err(|error| Failed::StoresUnavailable {
            problem: error.to_string(),
        })?;
    let stopped = |problem: &str| Failed::StoresStopped {
        problem: problem.to_owned(),
    };
    let found = match stores.shares.get(&id).await {
        Ok(share) => Found::Share {
            title: share.title().as_str().to_owned(),
            versions: share.latest().get(),
            owner: Some(share.owner().to_string()),
        },
        Err(ShareStoreError::NotFound) => match stores.deletes.marked(&id).await {
            Ok(Some(_)) => Found::Stopped,
            Ok(None) => return Err(missing(&hosted)),
            Err(_) => return Err(stopped("the table did not answer; nothing was deleted")),
        },
        Err(_) => return Err(stopped("the table did not answer; nothing was deleted")),
    };
    let origin = hosted.origin.as_str().to_owned();
    Ok((Target::Stores(Box::new(stores), origin), id, found))
}

/// Deletes share `id` on `target`.
async fn delete(target: Target, id: &ShareId) -> Result<Deleted, Failed> {
    match target {
        Target::Server(api) => {
            let path = format!("/api/shares/{}", id.as_str());
            let answer = api
                .send::<ShareDeleted>(Method::DELETE, &path, None::<&()>)
                .await?;
            let deleted = body(&api, answer)?;
            Ok(Deleted {
                id: deleted.id,
                items_deleted: deleted.items_deleted,
                files_deleted: deleted.files_deleted,
                finished: deleted.finished,
            })
        }
        Target::Stores(stores, origin) => {
            let now = crumbkit_clock::wall()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let stopped = || {
                Failed::StoresStopped {
                problem: "the table or the bucket stopped answering during the delete; nobody can read the share, and running the same command again finishes the delete".to_owned(),
            }
            };
            let mark = match stores.deletes.mark(id, Timestamp::from_secs(now)).await {
                Ok(mark) => mark,
                Err(ShareDeletesError::NotFound) => {
                    return Err(Refused::new(ApiCode::ShareNotFound, None, &origin).into());
                }
                Err(_) => return Err(mark_failed()),
            };
            let deleted = match finish_delete(&stores.deletes, &stores.files, &mark).await {
                Ok(deleted) => deleted,
                // Another delete of the share finished it first.
                Err(ShareError::NotFound) => flare_core::Deleted::default(),
                Err(_) => return Err(stopped()),
            };
            Ok(Deleted {
                id: id.as_str().to_owned(),
                items_deleted: deleted.items,
                files_deleted: deleted.files,
                finished: true,
            })
        }
    }
}

/// The failure of a mark that the table did not answer. The mark may not
/// have been written, so the share may still be readable.
pub(crate) fn mark_failed() -> Failed {
    Failed::StoresStopped {
        problem: "the table did not answer while the share was marked for deletion; the share may still be readable, and running the same command again starts or finishes the delete".to_owned(),
    }
}

/// Writes `line` to standard error. A closed standard error loses the line
/// and the command goes on.
fn tell(line: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "the person must read that the server goes on deleting, whatever format the result takes, and standard output carries only the result (CLI-1)"
    )]
    let mut stderr = std::io::stderr();
    let _ = writeln!(stderr, "{line}");
}

#[cfg(test)]
mod tests;
