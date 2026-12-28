//! `DELETE /api/shares/{id}`: only the owner deletes a share, and every
//! read of it then answers not found. The owner reads a share whose delete
//! stopped as being deleted and finishes it with the same request. A
//! delete that outlasts its request goes on in the server, and one that
//! the server's stop cuts off leaves the share unreadable until the sweep
//! finishes it. Each refusal test also shows the admitted case.

use crate::api::Api;
use crate::harness::limits;
use flare_core::{
    FileBytes, FileId, FileStore, MediaType, NewFile, SWEEP_AGE, ShareDeletes, ShareId, ShareStore,
    ShareStoreError, Timestamp, finish_stopped,
};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::time::Duration;

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or_default()
}

/// A set time to mark a share at, so the tests read no clock.
const MARKED_AT: Timestamp = Timestamp::from_secs(1_800_000_000);

fn id_of(text: &str) -> ShareId {
    ShareId::try_from(text).unwrap()
}

/// Stores one file under `share`, as an image of its version would be.
async fn put_file(api: &Api, share: &str) {
    let file = NewFile::new(
        id_of(share),
        FileId::from_random([7; 16]),
        MediaType::try_from("image/png").unwrap(),
        FileBytes::try_from(vec![1; 4]).unwrap(),
    );
    api.files.put(file).await.unwrap();
}

async fn delete(api: &Api, token: &str, share: &str) -> (u16, Value) {
    let (status, body) = api
        .read("DELETE", &format!("/api/shares/{share}"), Some(token))
        .await;
    (status, body.into_value())
}

async fn open(api: &Api, token: &str, share: &str) -> (u16, Value) {
    let (status, body) = api
        .read("GET", &format!("/api/shares/{share}"), Some(token))
        .await;
    (status, body.into_value())
}

fn listed(list: &Value) -> Vec<String> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_owner_deletes_a_share_and_every_read_of_it_answers_not_found() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let kept = api.share(&alice, "Kept", &["bob@example.com"], &[]).await;
    let id = api
        .share(&alice, "Budget review", &["bob@example.com"], &[])
        .await;
    put_file(&api, &id).await;
    let body = json!({"flare": id, "body": "a comment", "key": "one"});
    let (status, _) = api.json("POST", "/api/comments", Some(&bob), body).await;
    assert_eq!(status, 201);

    let (status, deleted) = delete(&api, &alice, &id).await;
    assert_eq!(status, 200, "{deleted}");
    assert_eq!(deleted["id"], id.as_str());
    assert_eq!(deleted["finished"], true);
    assert_eq!(deleted["files_deleted"], 1);
    assert!(deleted["items_deleted"].as_u64().unwrap() >= 4, "{deleted}");

    for token in [&alice, &bob] {
        let (status, body) = open(&api, token, &id).await;
        assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
    }
    let cookie = api.session("bob").await;
    let page = api
        .hosted
        .get(&format!("/s/{id}"))
        .cookie(&cookie)
        .send()
        .await;
    assert_eq!(page.status, 404);
    let (_, mine) = api
        .read("GET", "/api/shares?scope=mine", Some(&alice))
        .await;
    assert_eq!(listed(&mine), vec![kept.clone()]);
    let (_, with_me) = api
        .read("GET", "/api/shares?scope=with-me", Some(&bob))
        .await;
    assert_eq!(listed(&with_me), vec![kept.clone()]);
    let image = format!(
        "/api/shares/{id}/versions/1/files/{}",
        FileId::from_random([7; 16]).as_str()
    );
    let (status, _) = api.read("GET", &image, Some(&alice)).await;
    assert_eq!(status, 404);
    let comment = json!({"flare": id, "body": "late", "key": "two"});
    let (status, _) = api.json("POST", "/api/comments", Some(&bob), comment).await;
    assert_eq!(status, 404);
    let (status, _) = open(&api, &alice, &kept).await;
    assert_eq!(status, 200);
    let (status, again) = delete(&api, &alice, &id).await;
    assert_eq!((status, code(&again)), (404, "flare::shares::not_found"));
}

#[tokio::test]
async fn a_reader_and_a_stranger_get_not_found_and_the_share_stays() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let carol = api.token_for("carol").await;
    let id = api.share(&alice, "Plan", &["bob@example.com"], &[]).await;
    for token in [&bob, &carol] {
        let (status, body) = delete(&api, token, &id).await;
        assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
    }
    assert_eq!(api.deletes.marked(&id_of(&id)).await, Ok(None));
    let (status, _) = open(&api, &bob, &id).await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn the_owner_of_a_share_whose_delete_stopped_reads_it_as_being_deleted_and_finishes_it() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let id = api.share(&alice, "Plan", &["bob@example.com"], &[]).await;
    api.deletes.mark(&id_of(&id), MARKED_AT).await.unwrap();

    let (status, body) = open(&api, &alice, &id).await;
    assert_eq!((status, code(&body)), (410, "flare::shares::deleting"));
    assert_eq!(body["flare"], id.as_str());
    let (status, body) = open(&api, &bob, &id).await;
    assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
    let (status, body) = delete(&api, &bob, &id).await;
    assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));

    let (status, deleted) = delete(&api, &alice, &id).await;
    assert_eq!(status, 200, "{deleted}");
    assert_eq!(deleted["finished"], true);
    let (status, body) = open(&api, &alice, &id).await;
    assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
}

/// A server whose requests end after 3 seconds.
async fn short_requests() -> Api {
    Api::start_with_limits(limits(|limits| {
        limits.request_time = Duration::from_secs(3);
    }))
    .await
}

/// Waits up to 10 seconds for the delete of `share` to end.
async fn ended(api: &Api, share: &str) -> bool {
    for _ in 0..1_000 {
        if api.deletes.marked(&id_of(share)).await == Ok(None) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test]
async fn a_delete_that_outlasts_its_request_answers_unfinished_and_ends_in_the_server() {
    let api = short_requests().await;
    let alice = api.token_for("alice").await;
    let id = api.share(&alice, "Plan", &[], &[]).await;
    api.faults.deletes.store(true, Ordering::SeqCst);
    let (status, deleted) = delete(&api, &alice, &id).await;
    assert_eq!(status, 202, "{deleted}");
    assert_eq!(deleted["finished"], false);
    assert_eq!(deleted["items_deleted"], 0);
    let (status, body) = open(&api, &alice, &id).await;
    assert_eq!((status, code(&body)), (410, "flare::shares::deleting"));
    api.faults.deletes.store(false, Ordering::SeqCst);
    assert!(ended(&api, &id).await);
    let (status, body) = open(&api, &alice, &id).await;
    assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
}

#[tokio::test]
async fn a_server_that_stops_during_a_delete_leaves_the_share_unreadable_until_the_sweep_finishes_it()
 {
    let mut api = short_requests().await;
    let alice = api.token_for("alice").await;
    let id = api.share(&alice, "Plan", &[], &[]).await;
    put_file(&api, &id).await;
    api.faults.deletes.store(true, Ordering::SeqCst);
    let (status, _) = delete(&api, &alice, &id).await;
    assert_eq!(status, 202);
    api.hosted.stop().await;
    api.faults.deletes.store(false, Ordering::SeqCst);
    let mark = api.deletes.marked(&id_of(&id)).await.unwrap().unwrap();
    let read = api.shares.inner.get(&id_of(&id)).await;
    assert_eq!(read.unwrap_err(), ShareStoreError::NotFound);
    let later = Timestamp::from_secs(mark.started().as_secs() + SWEEP_AGE + 1);
    let swept = finish_stopped(&api.deletes, &api.files, later)
        .await
        .unwrap();
    assert_eq!((swept.finished, swept.failed), (1, 0));
    assert_eq!(api.deletes.marked(&id_of(&id)).await, Ok(None));
    let page = api.files.list(None, 10).await.unwrap();
    assert!(page.files.is_empty());
}

#[tokio::test]
async fn a_second_delete_while_the_first_runs_starts_no_other_delete() {
    let api = short_requests().await;
    let alice = api.token_for("alice").await;
    let id = api.share(&alice, "Plan", &[], &[]).await;
    api.faults.deletes.store(true, Ordering::SeqCst);
    let (status, first) = delete(&api, &alice, &id).await;
    assert_eq!(status, 202, "{first}");
    let (status, second) = delete(&api, &alice, &id).await;
    assert_eq!(status, 202, "{second}");
    assert_eq!(second["finished"], false);
    api.faults.deletes.store(false, Ordering::SeqCst);
    assert!(ended(&api, &id).await);
    assert_eq!(api.deletes.begun.load(Ordering::SeqCst), 1);
    let (status, body) = delete(&api, &alice, &id).await;
    assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
}

#[tokio::test]
async fn a_delete_whose_step_fails_answers_that_it_has_not_finished_and_a_rerun_finishes_it() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let id = api.share(&alice, "Plan", &["bob@example.com"], &[]).await;
    api.deletes.failing.store(true, Ordering::SeqCst);
    let (status, body) = delete(&api, &alice, &id).await;
    assert_eq!((status, code(&body)), (410, "flare::shares::deleting"));
    assert_eq!(body["flare"], id.as_str());
    let (status, body) = open(&api, &bob, &id).await;
    assert_eq!((status, code(&body)), (404, "flare::shares::not_found"));
    api.deletes.failing.store(false, Ordering::SeqCst);
    let (status, deleted) = delete(&api, &alice, &id).await;
    assert_eq!(status, 200, "{deleted}");
    assert_eq!(deleted["finished"], true);
}
