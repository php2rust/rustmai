//! `Domain/Certificate.php`: asks a server for its certificate.

use std::io;
use std::net::{TcpStream, ToSocketAddrs as _};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{self, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme};
use x509_parser::parse_x509_certificate;

const TIMEOUT: Duration = Duration::from_secs(8);
const PORT: u16 = 443;

/// Keeps the certificate of the server and accepts each one: the date of an
/// expired or wrong certificate is exactly what is wanted. The plugin sends
/// nothing over the connection.
#[derive(Debug)]
struct Keeper {
    provider: Arc<CryptoProvider>,
    certificate: Mutex<Option<Vec<u8>>>,
}

impl ServerCertVerifier for Keeper {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let mut kept = self
            .certificate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *kept = Some(end_entity.to_vec());
        Ok(ServerCertVerified::assertion())
    }

    // `rustls` refuses the signature of an old certificate (X.509 version 1), and
    // its date is wanted too. Each certificate is accepted, so the signature
    // protects nothing here.
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// `read($address)`: when it expires, or nothing when no certificate could be
/// read.
pub(crate) fn read(address: &str) -> Option<i64> {
    let certificate = fetch(address)
        .inspect_err(|error| tracing::debug!("no certificate of {address}: {error}"))
        .ok()??;
    let (_, certificate) = parse_x509_certificate(&certificate).ok()?;
    Some(certificate.validity().not_after.timestamp())
}

/// The algorithms of the other clients of the program.
#[expect(
    deprecated,
    reason = "the other provider has C code, and this connection sends nothing secret"
)]
fn algorithms() -> CryptoProvider {
    crypto::ring::default_provider()
}

fn fetch(address: &str) -> io::Result<Option<Vec<u8>>> {
    let provider = Arc::new(algorithms());
    let keeper = Arc::new(Keeper {
        provider: Arc::clone(&provider),
        certificate: Mutex::new(None),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::clone(&keeper) as Arc<dyn ServerCertVerifier>)
        .with_no_client_auth();
    let name = ServerName::try_from(address.to_owned()).map_err(io::Error::other)?;
    let mut connection = ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
    let mut stream = connect(address)?;
    while connection.is_handshaking() {
        connection.complete_io(&mut stream)?;
    }
    let mut kept = keeper
        .certificate
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Ok(kept.take())
}

fn connect(address: &str) -> io::Result<TcpStream> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for target in (address, PORT).to_socket_addrs()? {
        match TcpStream::connect_timeout(&target, TIMEOUT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                return Ok(stream);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}
