//! The checks of the certificates of servers.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use kogu_tool::Problem;
use rustls::{
    ClientConfig, DigitallySignedStruct, Error, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{CryptoProvider, ring, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime},
};

/// Decides whether Kogu accepts the certificates of a server.
pub type Verifier = Arc<dyn ServerCertVerifier>;

/// Returns the cryptography of all connections.
#[expect(
    deprecated,
    reason = "the replacement needs a C compiler, and TLS stays secure without the new key exchange"
)]
pub fn provider() -> &'static Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    PROVIDER.get_or_init(|| Arc::new(ring::default_provider()))
}

/// Returns the check of macOS, with the certificates that the user or a company added.
///
/// # Errors
///
/// Returns a problem if the check is not available.
pub fn system() -> Result<Verifier, Problem> {
    match rustls_platform_verifier::Verifier::new(provider().clone()) {
        Ok(verifier) => Ok(Arc::new(verifier)),
        Err(error) => Err(unavailable(&error)),
    }
}

/// Returns a check that also accepts one more root certificate.
#[cfg(test)]
pub fn with_root(root: CertificateDer<'static>) -> Verifier {
    let verifier =
        rustls_platform_verifier::Verifier::new_with_extra_roots([root], provider().clone());
    Arc::new(verifier.unwrap())
}

/// Returns the settings for a connection. The server selects one of the protocols, such
/// as `h2`.
///
/// # Errors
///
/// Returns a problem if the versions of TLS are not available.
pub fn settings(verifier: Verifier, protocols: &[&str]) -> Result<Arc<ClientConfig>, Problem> {
    let builder = ClientConfig::builder_with_provider(provider().clone())
        .with_safe_default_protocol_versions()
        .map_err(|error| unavailable(&error))?;
    let mut settings = builder
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    settings.alpn_protocols = protocols
        .iter()
        .map(|protocol| protocol.as_bytes().to_vec())
        .collect();
    Ok(Arc::new(settings))
}

fn unavailable(error: &Error) -> Problem {
    Problem::new(format!("Kogu could not prepare TLS. {error}."))
}

/// Accepts all certificates, and records the OCSP response of the server.
///
/// The server still proves that it has the private key of its certificate.
#[derive(Debug)]
pub struct AcceptAll {
    ocsp_response: Mutex<Vec<u8>>,
}

impl AcceptAll {
    /// Creates a check without a recorded response.
    pub fn new() -> Self {
        Self {
            ocsp_response: Mutex::new(Vec::new()),
        }
    }

    /// Returns the OCSP response of the last connection. The value is empty if the server
    /// sent none.
    pub fn ocsp_response(&self) -> Vec<u8> {
        let response = self.ocsp_response.lock();
        response.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl ServerCertVerifier for AcceptAll {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        ocsp_response: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let mut response = self
            .ocsp_response
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *response = ocsp_response.to_vec();
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let algorithms = &provider().signature_verification_algorithms;
        verify_tls12_signature(message, certificate, signature, algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let algorithms = &provider().signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signature, algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
