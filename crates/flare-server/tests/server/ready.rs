//! `GET /ready`: 200 while the stores answer and 503 while one does not,
//! with no sign-in, beside `GET /up`, which answers 200 either way
//! (SVC-6).

use crate::api::Api;
use flare_core::Readiness;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A readiness check that answers its switch.
#[derive(Debug, Clone, Default)]
struct Switched(Arc<AtomicBool>);

impl Readiness for Switched {
    async fn ready(&self) -> bool {
        !self.0.load(Ordering::SeqCst)
    }
}

#[tokio::test]
async fn ready_answers_503_while_a_store_is_unavailable_and_200_while_every_store_answers() {
    let down = Switched::default();
    down.0.store(true, Ordering::SeqCst);
    let api = Api::start_with(|app| app.with_readiness(down.clone())).await;
    let refused = api.hosted.get("/ready").send().await;
    assert_eq!(refused.status, 503, "{}", refused.body);
    assert_eq!(refused.code().as_deref(), Some("server::not_ready"));
    let up = api.hosted.get("/up").send().await;
    assert_eq!(up.status, 200);
    // The twin: a site whose stores answer is ready.
    let answering = Api::start_with(|app| app.with_readiness(Switched::default())).await;
    assert_eq!(answering.hosted.get("/ready").send().await.status, 200);
}

#[tokio::test]
async fn a_site_with_no_readiness_check_answers_ready() {
    let api = Api::start_with(|app| app).await;
    assert_eq!(api.hosted.get("/ready").send().await.status, 200);
}
