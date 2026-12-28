//! The reply of an answer or a refusal of the share API.

use crate::problem::document_reply;
use crate::reply::Reply;
use crate::sharing::{Answer, Refusal};
use flare_contract::ProblemDocument;
use http::StatusCode;

/// The problem document of `refusal` as a reply.
pub(super) fn refused(refusal: Refusal, origin: &str) -> Reply {
    let mut document = ProblemDocument::new(refusal.code, origin);
    if let Some(detail) = refusal.detail {
        document = document.with_detail(detail);
    }
    if let Some(share) = refusal.share {
        document = document.with_flare(share);
    }
    if let Some(recipient) = refusal.recipient {
        document = document.with_recipient(recipient);
    }
    let document = document
        .with_errors(refusal.errors)
        .with_changed(refusal.changed);
    document_reply(&document)
}

/// The reply that carries `answer`.
pub(super) fn reply_of(answer: Answer, origin: &str) -> Reply {
    match answer {
        Ok((status, body)) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
            match body {
                Some(body) => Reply::with_body(status, "application/json", body),
                None => Reply::empty(status),
            }
        }
        Err(refusal) => refused(refusal, origin),
    }
}
