//! A TLS front for a hosted test server, as the TLS proxy of a real
//! deployment is: it accepts HTTPS on a new port of 127.0.0.1 with a
//! certificate for `localhost` that each run generates, and copies the
//! bytes of each connection to the server's plain-HTTP listener.
//!
//! A browser keeps a `Secure` cookie only from an https origin, and WebKit
//! does not treat `http://localhost` as one, so a browser journey that
//! checks the cookies the server sets reaches the server through this
//! front. The certificate is self-signed, so the browser must be told to
//! accept it. The front reads nothing of the requests it passes on.

use rcgen::{CertificateParams, KeyPair};
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::aws_lc_rs::default_provider;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

/// A bound front that has not started passing connections on.
#[derive(Debug)]
pub struct TlsFront {
    listener: std::net::TcpListener,
    /// The port the front listens on, on 127.0.0.1.
    pub port: u16,
    /// The front's certificate as PEM, for a client that checks it.
    pub certificate_pem: String,
    config: Arc<ServerConfig>,
}

/// A TLS configuration with a self-signed certificate for `localhost`, and
/// the certificate as PEM.
fn config() -> (ServerConfig, String) {
    let key = KeyPair::generate().expect("a key");
    let certificate = CertificateParams::new(vec!["localhost".to_owned()])
        .expect("certificate parameters")
        .self_signed(&key)
        .expect("a certificate");
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate.der().clone()], key)
        .expect("a certificate chain");
    (config, certificate.pem())
}

impl TlsFront {
    /// Binds a new port of 127.0.0.1, so the server's public origin can
    /// name it before the server starts.
    pub fn bind() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        listener
            .set_nonblocking(true)
            .expect("a non-blocking listener");
        let port = listener.local_addr().expect("an address").port();
        let (config, certificate_pem) = config();
        Self {
            listener,
            port,
            certificate_pem,
            config: Arc::new(config),
        }
    }

    /// Passes each connection on to `backend`, a port of 127.0.0.1, on the
    /// current Tokio runtime, until the runtime ends.
    pub fn forward_to(self, backend: u16) {
        let listener = TcpListener::from_std(self.listener).expect("a Tokio listener");
        let acceptor = TlsAcceptor::from(self.config);
        #[expect(
            clippy::disallowed_methods,
            reason = "the front's tasks end with the test's runtime"
        )]
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                #[expect(
                    clippy::disallowed_methods,
                    reason = "each connection's task ends with the connection or the test's runtime"
                )]
                tokio::spawn(async move {
                    let Ok(mut outside) = acceptor.accept(stream).await else {
                        return;
                    };
                    let Ok(mut inside) = TcpStream::connect(("127.0.0.1", backend)).await else {
                        return;
                    };
                    let _ = tokio::io::copy_bidirectional(&mut outside, &mut inside).await;
                });
            }
        });
    }
}
