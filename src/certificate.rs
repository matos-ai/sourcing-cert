use thiserror::Error;
use x509_parser::{extensions::GeneralName, parse_x509_certificate};

#[derive(Debug, Error)]
#[error("the certificate cannot be read")]
pub struct UnreadableCertificate;

pub fn hostnames(der: &[u8]) -> Result<Vec<String>, UnreadableCertificate> {
    let (_, certificate) = parse_x509_certificate(der).map_err(|_| UnreadableCertificate)?;
    let names = certificate
        .subject_alternative_name()
        .map_err(|_| UnreadableCertificate)?;
    Ok(names
        .into_iter()
        .flat_map(|extension| &extension.value.general_names)
        .filter_map(|name| match name {
            GeneralName::DNSName(name) => Some((*name).to_owned()),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dns_name_is_read() {
        let signed = rcgen::generate_simple_self_signed(vec![
            "iam.exemple.fr".to_owned(),
            "www.exemple.fr".to_owned(),
        ])
        .unwrap();

        assert_eq!(
            hostnames(signed.cert.der()).unwrap(),
            ["iam.exemple.fr", "www.exemple.fr"]
        );
    }

    #[test]
    fn a_certificate_without_names_gives_none() {
        let signed = rcgen::generate_simple_self_signed(Vec::<String>::new()).unwrap();

        assert!(hostnames(signed.cert.der()).unwrap().is_empty());
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(hostnames(b"not a certificate").is_err());
    }
}
