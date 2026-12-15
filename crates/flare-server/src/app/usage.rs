//! [`App::with_usage`], which turns the usage page on.

use super::App;
use crate::schemas::Schemas;
use crate::sign_in::HostedSignIn;
use crate::usage::UsagePage;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use std::sync::Arc;

impl<P, R, S, K, H> App<P, R, S, K, H>
where
    P: PageStore + 'static,
    R: RecordStore + 'static,
    S: Schemas + 'static,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    /// The same app serving the usage page at `/flare/usage` on the hosted
    /// site, from `usage`. Call it before cloning the app; on a cloned app
    /// it changes nothing.
    #[must_use]
    pub fn with_usage(mut self, usage: UsagePage) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.usage = Some(Arc::new(usage));
        }
        self
    }

    /// Aborts the usage page's running count, when the page is on, and
    /// waits for it to end. `serve` calls it before it returns.
    pub(crate) async fn stop_usage(&self) {
        if let Some(usage) = &self.shared.usage {
            usage.stop().await;
        }
    }
}
