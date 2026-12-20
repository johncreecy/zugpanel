use std::fs;
use std::sync::OnceLock;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};

use zugpanel_http::tls_trusting;

// A throwaway certificate authority, made when the tests run, so there is a file to read
// It signs nothing and its key is dropped as soon as it is made
fn test_ca_path() -> String {
    static PATH: OnceLock<String> = OnceLock::new();

    PATH.get_or_init(|| {
        let mut parameters = match CertificateParams::new(Vec::<String>::new()) {
            Ok(parameters) => parameters,
            Err(error) => panic!("could not set up a certificate: {error}"),
        };
        parameters.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        parameters
            .distinguished_name
            .push(DnType::CommonName, "zugpanel test only");

        let key = match KeyPair::generate() {
            Ok(key) => key,
            Err(error) => panic!("could not make a key: {error}"),
        };
        let certificate = match parameters.self_signed(&key) {
            Ok(certificate) => certificate,
            Err(error) => panic!("could not make a certificate: {error}"),
        };

        // cargo gives the tests a folder of their own inside target
        let path = format!("{}/test-ca.pem", env!("CARGO_TARGET_TMPDIR"));
        if let Err(error) = fs::write(&path, certificate.pem()) {
            panic!("could not write {path}: {error}");
        }

        path
    })
    .clone()
}

fn error_of(path: &str) -> String {
    match tls_trusting(path) {
        Ok(_) => panic!("expected an error"),
        Err(message) => message,
    }
}

fn temporary_file(name: &str, text: &str) -> String {
    let path = std::env::temp_dir().join(format!("zugpanel-http-{}-{name}", std::process::id()));
    if let Err(error) = fs::write(&path, text) {
        panic!("could not write the test file: {error}");
    }

    path.to_string_lossy().into_owned()
}

#[test]
fn a_file_with_a_certificate_is_accepted() {
    assert!(tls_trusting(&test_ca_path()).is_ok());
}

#[test]
fn a_file_with_two_certificates_is_accepted() {
    let one = match fs::read_to_string(test_ca_path()) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let path = temporary_file("two.pem", &format!("{one}\n{one}"));

    let result = tls_trusting(&path);
    let _ = fs::remove_file(&path);

    assert!(result.is_ok());
}

#[test]
fn a_file_that_is_missing_names_its_path() {
    let message = error_of("/no/such/folder/ca.pem");

    assert!(message.contains("could not read ca_cert"), "got: {message}");
    assert!(message.contains("/no/such/folder/ca.pem"), "got: {message}");
}

#[test]
fn a_file_with_no_certificate_in_it_is_rejected() {
    let path = temporary_file("empty.pem", "this is not a certificate\n");

    let message = error_of(&path);
    let _ = fs::remove_file(&path);

    assert!(
        message.contains("has no certificate in it"),
        "got: {message}"
    );
}

#[test]
fn a_file_with_a_broken_certificate_is_rejected() {
    let path = temporary_file(
        "broken.pem",
        "-----BEGIN CERTIFICATE-----\n!!!!\n-----END CERTIFICATE-----\n",
    );

    let message = error_of(&path);
    let _ = fs::remove_file(&path);

    assert!(message.contains("pem"), "got: {message}");
}
