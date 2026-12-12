//! A throwaway PKI for the TLS tests: one CA, one provider certificate and one requestor
//! certificate, all generated in memory with `rcgen`.

#![allow(dead_code)]

use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose,
};

pub struct Pki {
    /// The CA certificate, PEM, used as the only trust anchor.
    pub ca_pem: String,
    /// The provider certificate chain, end entity first, PEM.
    pub server_cert_pem: String,
    pub server_key_pem: String,
    /// The requestor certificate chain, end entity first, PEM.
    pub client_cert_pem: String,
    pub client_key_pem: String,
}

impl Pki {
    pub fn new() -> Self {
        let ca_key = KeyPair::generate().expect("CA key");
        let mut ca_params = CertificateParams::new(Vec::<String>::new()).expect("CA parameters");
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.key_usages.push(KeyUsagePurpose::KeyCertSign);
        ca_params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "dcm4rs test CA");
        let ca_cert = ca_params.self_signed(&ca_key).expect("CA certificate");

        let server_key = KeyPair::generate().expect("provider key");
        // rcgen turns a string that parses as an address into an IP subject alternative name,
        // which is what the client checks against the peer's socket address.
        let mut server_params =
            CertificateParams::new(vec!["127.0.0.1".to_owned()]).expect("provider parameters");
        server_params
            .extended_key_usages
            .push(ExtendedKeyUsagePurpose::ServerAuth);
        let server_cert = server_params
            .signed_by(&server_key, &ca_cert, &ca_key)
            .expect("provider certificate");

        let client_key = KeyPair::generate().expect("requestor key");
        let mut client_params =
            CertificateParams::new(Vec::<String>::new()).expect("requestor parameters");
        client_params
            .extended_key_usages
            .push(ExtendedKeyUsagePurpose::ClientAuth);
        let client_cert = client_params
            .signed_by(&client_key, &ca_cert, &ca_key)
            .expect("requestor certificate");

        Self {
            ca_pem: ca_cert.pem(),
            server_cert_pem: format!("{}{}", server_cert.pem(), ca_cert.pem()),
            server_key_pem: server_key.serialize_pem(),
            client_cert_pem: format!("{}{}", client_cert.pem(), ca_cert.pem()),
            client_key_pem: client_key.serialize_pem(),
        }
    }
}
