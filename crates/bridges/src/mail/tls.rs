//! Encryption for mail connections.

use std::io::ErrorKind;
use std::sync::Arc;

use huangnotes_remote::{RemoteError, Result};
use rustls_platform_verifier::Verifier;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::crypto::{
    WebPkiSupportedAlgorithms, aws_lc_rs, verify_tls12_signature, verify_tls13_signature,
};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{ClientConfig, DigitallySignedStruct, Error, SignatureScheme};

use crate::net::{allowance, is_loopback, is_untrusted};

/// Encrypts a connection and returns the fingerprint to remember, if any.
///
/// A server on this computer may show a certificate it made itself, as Proton
/// Mail Bridge does. The first one is taken on trust, and after that no other.
/// Everywhere else the certificate has to be valid for the name.
pub async fn encrypt<S>(stream: S, host: &str, known: Option<&str>) -> Result<(TlsStream<S>, Option<String>)>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let near = is_loopback(host);
    let name = ServerName::try_from(host.to_owned())
        .map_err(|_| RemoteError::Other(format!("{host} is not a valid server name.")))?;
    let config = config(near)
        .map_err(|error| RemoteError::Other(format!("Encrypted connections don't work on this computer: {error}.")))?;
    let handshake = TlsConnector::from(Arc::new(config)).connect(name, stream);
    let stream = match timeout(allowance(0), handshake).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) if is_untrusted(&error) => {
            return Err(RemoteError::Other(format!(
                "This computer doesn't trust the certificate of {host}, so HuangNotes didn't sign in."
            )));
        }
        Ok(Err(error)) if error.kind() == ErrorKind::InvalidData => return Err(mismatch(host)),
        _ => return Err(RemoteError::Offline(host.to_owned())),
    };
    if !near {
        return Ok((stream, None));
    }
    // Nothing has been sent over the connection yet, the password least of all.
    let seen = fingerprint(&stream);
    match known {
        Some(known) if !known.eq_ignore_ascii_case(&seen) => Err(RemoteError::SignedOut(format!(
            "The mail server on {host} shows a different certificate than before. That is normal \
             after Proton Mail Bridge was reinstalled. Otherwise another program may be posing as \
             it. If you trust it, set up the mail connection again."
        ))),
        _ => Ok((stream, Some(seen))),
    }
}

/// The usual reason for an answer that makes no sense.
pub fn mismatch(host: &str) -> RemoteError {
    RemoteError::Other(format!(
        "{host} doesn't answer like a mail server. Check the port, and whether it uses TLS or \
         STARTTLS."
    ))
}

fn config(near: bool) -> Result<ClientConfig, Error> {
    // Named instead of looked up, because rustls panics if a program links two
    // providers and chose neither.
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier: Arc<dyn ServerCertVerifier> = if near {
        Arc::new(AnyCertificate(provider.signature_verification_algorithms))
    } else {
        Arc::new(Verifier::new(provider.clone())?)
    };
    Ok(ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth())
}

fn fingerprint<S>(stream: &TlsStream<S>) -> String {
    let certificate = stream.get_ref().1.peer_certificates().and_then(|chain| chain.first());
    let digest = Sha256::digest(certificate.map_or(&[][..], |certificate| certificate));
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Leaves the decision to `encrypt`, but still checks that the server owns the
/// certificate it shows.
#[derive(Debug)]
struct AnyCertificate(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, certificate, signature, &self.0)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, certificate, signature, &self.0)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;
    use tokio_rustls::TlsAcceptor;
    use tokio_rustls::rustls::ServerConfig;
    use tokio_rustls::rustls::pki_types::PrivateKeyDer;

    use super::*;

    /// Connects to a server that made its own certificate, valid for `host`.
    /// Returns the outcome and what the server could read.
    async fn visit(host: &str, known: Option<&str>) -> (Result<Option<String>>, Vec<u8>) {
        let made = rcgen::generate_simple_self_signed(vec![host.to_owned()]).unwrap();
        let key = PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![made.cert.der().clone()], key)
            .unwrap();
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            if let Ok(mut stream) = TlsAcceptor::from(Arc::new(config)).accept(theirs).await {
                let _ = stream.read_to_end(&mut seen).await;
            }
            seen
        });
        let outcome = encrypt(ours, host, known).await.map(|(_, seen)| seen);
        (outcome, server.await.unwrap())
    }

    #[tokio::test]
    async fn trusts_a_homemade_certificate_on_this_computer_only() {
        for host in ["127.0.0.1", "localhost", "::1"] {
            assert_eq!(visit(host, None).await.0.unwrap().map(|print| print.len()), Some(64));
        }
        for host in ["mail.example.org", "192.168.1.5"] {
            let (outcome, read) = visit(host, None).await;
            let error = outcome.unwrap_err().to_string();
            assert!(error.contains("doesn't trust the certificate"), "{error}");
            assert!(read.is_empty());
        }
    }

    #[tokio::test]
    async fn says_nothing_to_a_server_with_another_certificate() {
        let (outcome, read) = visit("127.0.0.1", Some(&"0".repeat(64))).await;
        assert!(matches!(outcome, Err(RemoteError::SignedOut(_))));
        assert!(read.is_empty());
    }
}
