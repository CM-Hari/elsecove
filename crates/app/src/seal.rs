//! Encryption for the https requests that you write yourself. macOS checks the certificate, as it does for pages.
use base::machine::{Fault, Kind, Wire};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{CryptoProvider, ring, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use rustls_platform_verifier::BuilderVerifierExt;
use std::sync::Arc;
use tokio_rustls::TlsConnector;

/// For apps in development, whose certificates nobody signed. Only for localhost: on the way to a server's it is inside ssh.
#[derive(Debug)]
struct Anyone(Arc<CryptoProvider>);

impl ServerCertVerifier for Anyone {
    fn verify_server_cert(&self, _: &CertificateDer, _: &[CertificateDer], _: &ServerName, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer, by: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, by, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer, by: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, by, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

// It is called outdated because it cannot agree on keys that a quantum computer could not break. What can do that needs a large C library to be built.
#[expect(deprecated, reason = "the other choice brings a C library and more licences, which is still to be decided")]
fn config(anyone: bool) -> Result<ClientConfig, Error> {
    let crypto = Arc::new(ring::default_provider());
    let start = ClientConfig::builder_with_provider(crypto.clone()).with_safe_default_protocol_versions()?;
    let mut config = if anyone {
        start.dangerous().with_custom_certificate_verifier(Arc::new(Anyone(crypto))).with_no_client_auth()
    } else {
        start.with_platform_verifier()?.with_no_client_auth()
    };
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

/// The words of a failure are ready to be shown.
pub fn seal(anyone: bool) -> gate::Seal {
    Box::new(move |wire, host| {
        Box::pin(async move {
            let no = |words: &str| Fault::new(Kind::Other, words);
            const ODD: &str = "The request failed (ERR_SSL_PROTOCOL_ERROR).";
            let name = ServerName::try_from(host.trim_matches(['[', ']']).to_string()).map_err(|_| no(ODD))?;
            let config = config(anyone).map_err(|_| no(ODD))?;
            match TlsConnector::from(Arc::new(config)).connect(name, wire).await {
                Ok(sealed) => Ok(Box::new(sealed) as Box<dyn Wire>),
                Err(e) => {
                    let why = e.get_ref().and_then(|e| e.downcast_ref::<Error>());
                    let cert = matches!(why, Some(Error::InvalidCertificate(_)));
                    Err(no(if cert { "The site’s security certificate is not valid, so nothing was sent." } else { ODD }))
                }
            }
        })
    })
}
