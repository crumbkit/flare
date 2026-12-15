//! The app's housekeeping: the state directory and server file of the
//! local site, written when the server starts and removed when it stops,
//! and the sweep that drops expired launch codes, form tokens and
//! hand-over codes.

use super::App;
use crate::schemas::Schemas;
use crate::sign_in::HostedSignIn;
use crate::site::Site;
use crate::tasks;
use flare_auth_loopback::StateError;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use std::time::Duration;

impl<P, R, S, K, H> App<P, R, S, K, H>
where
    P: PageStore + 'static,
    R: RecordStore + 'static,
    S: Schemas + 'static,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    /// Prepares the state directory and writes the server file, on the
    /// local site. The hosted site writes no file.
    pub(crate) fn open_files(&self) -> Result<(), StateError> {
        let shared = &self.shared;
        let Site::Local { gate, state } = &shared.site else {
            return Ok(());
        };
        state.prepare(shared.clock.wall())?;
        state.write_server(&gate.loopback().server_record())
    }

    /// Removes the server file, when it is still this server's, and every
    /// opener this server wrote, on the local site.
    pub(crate) fn close_files(&self) {
        let shared = &self.shared;
        let Site::Local { gate, state } = &shared.site else {
            return;
        };
        if let Err(error) = state.remove_server(&gate.loopback().server_record()) {
            tracing::warn!(error = %error, "the server file could not be removed");
        }
        let far = shared.clock.now() + Duration::from_secs(365 * 24 * 60 * 60);
        for opener in gate.loopback().expire(far) {
            let _ = state.remove_opener(&opener);
        }
    }

    /// Drops expired launch codes, form tokens and hand-over codes every
    /// [`Limits::sweep_every`](crate::limits::Limits::sweep_every), removing their openers and signing out the
    /// sessions of hand-over codes that were never redeemed.
    pub(crate) async fn sweep_forever(self) {
        loop {
            tasks::tick(self.shared.limits.sweep_every).await;
            self.sweep().await;
        }
    }

    pub(crate) async fn sweep(&self) {
        let shared = &self.shared;
        let now = shared.clock.now();
        if let Site::Local { gate, state } = &shared.site {
            for opener in gate.loopback().expire(now) {
                let _ = state.remove_opener(&opener);
            }
        }
        shared.forms.expire(now);
        for session in shared.handover.expire(now) {
            if let Some(oidc) = shared.site.oidc() {
                let _ = oidc.sign_out(&session).await;
            }
        }
    }
}
