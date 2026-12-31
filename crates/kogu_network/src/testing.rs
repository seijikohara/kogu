//! Servers for the tests. All of them listen only on `127.0.0.1`.

use std::{
    io::{Read as _, Write as _},
    net::{SocketAddr, TcpListener, TcpStream},
    process::Command,
    sync::{Arc, Mutex},
    thread,
};

use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, DnType, ExtendedKeyUsagePurpose, IsCa,
    KeyPair, date_time_ymd,
};
use rustls::{
    RootCertStore, ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
    server::WebPkiClientVerifier,
    version::TLS12,
};

use crate::trust;

/// A server that sends one prepared answer per connection.
pub struct Server {
    pub address: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Starts a server. The answers go to the connections in their order. The server closes
    /// each connection after its answer.
    pub fn new(answers: Vec<Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let received = requests.clone();
        thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_request(&mut stream);
                received.lock().unwrap().push(request);
                let _ = stream.write_all(&answer);
            }
        });
        Self { address, requests }
    }

    /// Starts a server that answers with texts.
    pub fn with_texts(answers: &[&str]) -> Self {
        let answers = answers.iter().map(|answer| answer.as_bytes().to_vec());
        Self::new(answers.collect())
    }

    /// Returns the requests in their order.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// Reads one request with its body.
fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        if let Some(end) = text.find("\r\n\r\n") {
            let length = text
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .map_or(0, |length| length.parse().unwrap());
            if bytes.len() >= end + 4 + length {
                break;
            }
        }
        let length = stream.read(&mut buffer).unwrap();
        if length == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..length]);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Runs a command with the cURL of macOS, and returns the received body. The program reads
/// neither the settings of the user nor other environment variables.
pub fn run_curl(command: &str, variables: &[(&str, &str)]) -> String {
    const START: &str = "/usr/bin/curl -q --silent --show-error --noproxy '*' --max-time 10 ";
    let rest = command.strip_prefix("curl ").unwrap();
    let output = Command::new("/bin/sh")
        .args(["-c", &format!("{START}{rest}")])
        .env_clear()
        .envs(variables.iter().copied())
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{command}: {errors}");
    String::from_utf8(output.stdout).unwrap()
}

/// A certificate for a test server, and the authority that signed it.
pub struct Identity {
    pub root: CertificateDer<'static>,
    pub certificate: CertificateDer<'static>,
    key: KeyPair,
}

impl Identity {
    /// Creates an authority and a certificate. Both values end after `end`.
    pub fn new(names: &[&str], end: (i32, u8, u8)) -> Self {
        let mut authority = CertificateParams::new(Vec::new()).unwrap();
        authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        authority.not_before = date_time_ymd(2026, 1, 1);
        // The default name of `rcgen` is equal for all certificates.
        let name = "Authority for the tests";
        authority.distinguished_name.push(DnType::CommonName, name);
        let authority =
            CertifiedIssuer::self_signed(authority, KeyPair::generate().unwrap()).unwrap();
        let names: Vec<_> = names.iter().map(ToString::to_string).collect();
        let mut parameters = CertificateParams::new(names).unwrap();
        parameters.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let (year, month, day) = end;
        // macOS rejects a certificate that is valid for more than 825 days.
        parameters.not_before = date_time_ymd(year - 1, month, day);
        parameters.not_after = date_time_ymd(year, month, day);
        let key = KeyPair::generate().unwrap();
        let certificate = parameters.signed_by(&key, &authority).unwrap();
        Self {
            root: authority.der().clone(),
            certificate: certificate.der().clone(),
            key,
        }
    }

    /// Creates a certificate that signs itself.
    pub fn self_signed(name: &str, end: (i32, u8, u8)) -> Self {
        let (year, month, day) = end;
        let mut parameters = CertificateParams::new(vec![name.to_owned()]).unwrap();
        parameters.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        parameters.not_before = date_time_ymd(year - 1, month, day);
        parameters.not_after = date_time_ymd(year, month, day);
        let key = KeyPair::generate().unwrap();
        let certificate = parameters.self_signed(&key).unwrap().der().clone();
        Self {
            root: certificate.clone(),
            certificate,
            key,
        }
    }

    /// Returns the settings of a server with the certificate and its authority.
    pub fn server(&self, protocols: &[&str]) -> Arc<ServerConfig> {
        let mut chain = vec![self.certificate.clone()];
        if self.root != self.certificate {
            chain.push(self.root.clone());
        }
        self.server_with(chain, protocols)
    }

    /// Returns the settings of a server that does not send the authority.
    pub fn server_without_root(&self) -> Arc<ServerConfig> {
        self.server_with(vec![self.certificate.clone()], &[])
    }

    fn server_with(
        &self,
        chain: Vec<CertificateDer<'static>>,
        protocols: &[&str],
    ) -> Arc<ServerConfig> {
        let mut server = ServerConfig::builder_with_provider(trust::provider().clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, self.private_key())
            .unwrap();
        server.alpn_protocols = protocols
            .iter()
            .map(|protocol| protocol.as_bytes().to_vec())
            .collect();
        Arc::new(server)
    }

    /// Returns the settings of a server with TLS 1.2 that requires a certificate from the
    /// client.
    pub fn server_for_clients_with_a_certificate(&self) -> Arc<ServerConfig> {
        let mut roots = RootCertStore::empty();
        roots.add(self.root.clone()).unwrap();
        let provider = trust::provider();
        let clients =
            WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                .build()
                .unwrap();
        let server = ServerConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&TLS12])
            .unwrap()
            .with_client_cert_verifier(clients)
            .with_single_cert(vec![self.certificate.clone()], self.private_key())
            .unwrap();
        Arc::new(server)
    }

    fn private_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.serialize_der()))
    }
}
