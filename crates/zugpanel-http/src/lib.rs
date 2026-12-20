//! What the sources that talk http share: trusting a private certificate authority

use std::fs;

use ureq::tls::{PemItem, RootCerts, TlsConfig, parse_pem};

/// The TLS settings for a server whose certificate was signed by the authority in this file
///
/// The file is in pem format and may hold more than one certificate
/// Only the authorities in the file are trusted, the public ones are not, so the file is what
/// decides which servers the panel talks to. The name of the server is still checked.
pub fn tls_trusting(path: &str) -> Result<TlsConfig, String> {
    let pem = fs::read(path).map_err(|error| format!("could not read ca_cert {path}: {error}"))?;

    let mut certificates = Vec::new();
    for item in parse_pem(&pem) {
        let item = item.map_err(|error| {
            format!("ca_cert {path} is not a certificate file in pem format: {error}")
        })?;
        if let PemItem::Certificate(certificate) = item {
            certificates.push(certificate);
        }
    }

    if certificates.is_empty() {
        return Err(format!("ca_cert {path} has no certificate in it"));
    }

    Ok(TlsConfig::builder()
        .root_certs(RootCerts::new_with_certs(&certificates))
        .build())
}
