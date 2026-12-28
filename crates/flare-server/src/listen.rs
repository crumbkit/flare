//! [`Listeners`]: the hosted site's socket, the accept loop and graceful
//! shutdown.

use crate::app::App;
use crate::sign_in::HostedSignIn;
use crate::tasks::{self, Tasks};
use flare_auth_oidc::Clock as OidcClock;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::net::{SocketAddr, TcpListener as StdListener};
use std::pin::pin;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use write_deadline::WriteDeadline;

mod write_deadline;

/// Why the listeners could not be bound.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BindError {
    /// Another program holds the port.
    #[error("port {port} is in use")]
    PortInUse {
        /// The port.
        port: u16,
    },
    /// The operating system refused the socket for another reason.
    #[error("the socket could not be bound")]
    Io(#[source] io::Error),
}

/// Why serving stopped with an error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ServeError {
    /// The listener could not be handed to the runtime.
    #[error("a listener failed")]
    Listener(#[source] io::Error),
}

/// Why serving stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stopped {
    /// The shutdown future resolved.
    Shutdown,
}

/// The hosted site's one plain-HTTP socket on the configured address,
/// behind a TLS proxy.
#[derive(Debug)]
pub struct Listeners {
    primary: StdListener,
}

impl Listeners {
    /// Binds the hosted site's one listener on `address`, where port 0
    /// picks a free port. flare never terminates TLS: the proxy in front
    /// does, and only the proxy should reach this address.
    ///
    /// # Errors
    ///
    /// Returns [`BindError::PortInUse`] when the port is held and
    /// [`BindError::Io`] for any other refusal.
    pub fn bind_hosted(address: SocketAddr) -> Result<Self, BindError> {
        Ok(Self {
            primary: listen(address)?,
        })
    }

    /// The listener's port.
    ///
    /// # Panics
    ///
    /// Never: a bound socket always has an address.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.primary
            .local_addr()
            .map_or(0, |address| address.port())
    }

    /// Serves until `shutdown` resolves. Then it stops accepting, lets
    /// requests in work finish for at most
    /// [`Limits::drain`](crate::Limits::drain), aborts a running usage count,
    /// waits for it to end, and returns.
    ///
    /// # Errors
    ///
    /// Returns [`ServeError::Listener`] when the socket cannot join the
    /// runtime.
    pub async fn serve<K, H>(
        self,
        app: App<K, H>,
        shutdown: impl Future<Output = ()>,
    ) -> Result<Stopped, ServeError>
    where
        K: OidcClock + 'static,
        H: HostedSignIn<K>,
    {
        let listener = runtime_listener(self.primary)?;
        let limits = app.limits().clone();
        let connections = Arc::new(Semaphore::new(limits.connections));
        let graceful = GracefulShutdown::new();
        let mut owned = Tasks::default();
        let mut shutdown = pin!(shutdown);
        let reason = loop {
            let accepted = async {
                let permit = Arc::clone(&connections).acquire_owned().await;
                let accepted = listener.accept().await;
                (permit, accepted)
            };
            tokio::select! {
                () = &mut shutdown => break Stopped::Shutdown,
                () = owned.reap() => {}
                (permit, accepted) = accepted => {
                    let (Ok(permit), Ok((stream, _peer))) = (permit, accepted) else {
                        continue;
                    };
                    let app = app.clone();
                    let io = TokioIo::new(WriteDeadline::new(stream, limits.write_time));
                    let service = service_fn(move |request| {
                        let app = app.clone();
                        async move { Ok::<_, Infallible>(app.respond(request).await) }
                    });
                    let mut builder = http1::Builder::new();
                    builder
                        .timer(TokioTimer::new())
                        .header_read_timeout(limits.read_time)
                        .max_buf_size(limits.header_bytes.saturating_mul(2).max(8192));
                    let connection = graceful.watch(builder.serve_connection(io, service));
                    owned.spawn(async move {
                        let _ = connection.await;
                        drop(permit);
                    });
                }
            }
        };
        drop(listener);
        let drained = async {
            graceful.shutdown().await;
        };
        let _ = tasks::within(limits.drain, drained).await;
        owned.finish(std::time::Duration::ZERO).await;
        app.stop_usage().await;
        app.stop_deletes().await;
        Ok(reason)
    }
}

fn listen(address: SocketAddr) -> Result<StdListener, BindError> {
    let socket = StdListener::bind(address).map_err(|error| {
        if error.kind() == io::ErrorKind::AddrInUse {
            BindError::PortInUse {
                port: address.port(),
            }
        } else {
            BindError::Io(error)
        }
    })?;
    socket.set_nonblocking(true).map_err(BindError::Io)?;
    Ok(socket)
}

fn runtime_listener(socket: StdListener) -> Result<TcpListener, ServeError> {
    TcpListener::from_std(socket).map_err(ServeError::Listener)
}
