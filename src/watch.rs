use std::{collections::BTreeSet, str::FromStr};

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WatchError {
    #[error("the pattern {0:?} is not a host name with optional `*`")]
    Pattern(String),
    #[error("the extension {0:?} is not a domain suffix such as `fr`")]
    Tld(String),
    #[error("at least one pattern is required")]
    NoPattern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(String);

impl FromStr for Pattern {
    type Err = WatchError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let pattern = raw.trim().to_ascii_lowercase();
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.*".contains(&byte);
        let has_text = pattern.bytes().any(|byte| byte.is_ascii_alphanumeric());
        if !has_text || !pattern.bytes().all(allowed) {
            return Err(WatchError::Pattern(raw.to_owned()));
        }
        Ok(Self(pattern))
    }
}

impl Pattern {
    fn matches(&self, hostname: &str) -> bool {
        let mut parts = self.0.split('*');
        let first = parts.next().unwrap_or_default();
        let Some(mut rest) = hostname.strip_prefix(first) else {
            return false;
        };
        let Some(last) = parts.next_back() else {
            return rest.is_empty();
        };
        for part in parts {
            let Some(at) = rest.find(part) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
        rest.ends_with(last)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tld(String);

impl FromStr for Tld {
    type Err = WatchError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let tld = raw.trim().trim_start_matches('.').to_ascii_lowercase();
        let is_label = |label: &str| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        };
        if !tld.split('.').all(is_label) {
            return Err(WatchError::Tld(raw.to_owned()));
        }
        Ok(Self(tld))
    }
}

impl Tld {
    fn covers(&self, hostname: &str) -> bool {
        hostname
            .strip_suffix(self.0.as_str())
            .is_some_and(|rest| rest.ends_with('.'))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Match {
    pub domain: String,
    pub hostname: String,
}

#[derive(Debug, Clone)]
pub struct Watch {
    patterns: Vec<Pattern>,
    tlds: Vec<Tld>,
}

impl Watch {
    pub fn new(patterns: Vec<Pattern>, tlds: Vec<Tld>) -> Result<Self, WatchError> {
        if patterns.is_empty() {
            return Err(WatchError::NoPattern);
        }
        Ok(Self { patterns, tlds })
    }

    pub fn matches<'a>(&self, hostnames: impl IntoIterator<Item = &'a str>) -> BTreeSet<Match> {
        hostnames
            .into_iter()
            .filter_map(|hostname| self.keep(hostname))
            .collect()
    }

    fn keep(&self, hostname: &str) -> Option<Match> {
        let hostname = hostname.trim_end_matches('.').to_ascii_lowercase();
        let wanted = !hostname.starts_with("*.")
            && self
                .patterns
                .iter()
                .any(|pattern| pattern.matches(&hostname))
            && (self.tlds.is_empty() || self.tlds.iter().any(|tld| tld.covers(&hostname)));
        if !wanted {
            return None;
        }
        let domain = psl::domain_str(&hostname).filter(|domain| *domain != hostname)?;
        Some(Match {
            domain: domain.to_owned(),
            hostname,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(patterns: &[&str], tlds: &[&str]) -> Watch {
        Watch::new(
            patterns.iter().map(|raw| raw.parse().unwrap()).collect(),
            tlds.iter().map(|raw| raw.parse().unwrap()).collect(),
        )
        .unwrap()
    }

    fn domains(watch: &Watch, hostnames: &[&str]) -> Vec<String> {
        watch
            .matches(hostnames.iter().copied())
            .into_iter()
            .map(|found| found.domain)
            .collect()
    }

    #[test]
    fn spec_cert_1_a_matching_name_gives_its_domain() {
        let found = watch(&["iam.*"], &["fr"]).matches(["IAM.Exemple.fr"]);

        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            [Match {
                domain: "exemple.fr".into(),
                hostname: "iam.exemple.fr".into()
            }]
        );
    }

    #[test]
    fn spec_cert_2_other_names_are_dropped() {
        let watch = watch(&["iam.*"], &["fr"]);

        assert!(
            domains(
                &watch,
                &[
                    "www.exemple.fr",
                    "iam.exemple.com",
                    "miam.exemple.fr",
                    "www.iam.exemple.fr",
                    "*.iam.exemple.fr",
                    "iam.fr",
                    "iam.exemplefr",
                ]
            )
            .is_empty()
        );
    }

    #[test]
    fn spec_cert_8_a_compound_suffix_is_kept_in_the_domain() {
        assert_eq!(
            domains(&watch(&["auth.*"], &["fr"]), &["auth.exemple.asso.fr"]),
            ["exemple.asso.fr"]
        );
    }

    #[test]
    fn no_extension_means_every_extension() {
        assert_eq!(
            domains(
                &watch(&["iam.*"], &[]),
                &["iam.exemple.com", "iam.corp.exemple.io"]
            ),
            ["exemple.com", "exemple.io"]
        );
    }

    #[test]
    fn a_star_matches_anywhere_in_a_pattern() {
        let anywhere = watch(&["*keycloak*"], &[]);
        let exact = watch(&["iam.exemple.fr"], &[]);

        assert_eq!(
            domains(&anywhere, &["my-keycloak-prod.exemple.fr"]),
            ["exemple.fr"]
        );
        assert_eq!(domains(&exact, &["iam.exemple.fr"]), ["exemple.fr"]);
        assert!(domains(&exact, &["iam.exemple.fr.exemple.com"]).is_empty());
        assert!(!"a*a".parse::<Pattern>().unwrap().matches("a"));
    }

    #[test]
    fn invalid_settings_are_refused() {
        for raw in ["", " ", "*", "*.*", "iam .fr", "https://iam"] {
            assert_eq!(raw.parse::<Pattern>(), Err(WatchError::Pattern(raw.into())));
        }
        for raw in ["", "fr,com", "a..b", "*.fr"] {
            assert_eq!(raw.parse::<Tld>(), Err(WatchError::Tld(raw.into())));
        }
        assert_eq!(
            Watch::new(vec![], vec![]).unwrap_err(),
            WatchError::NoPattern
        );
    }
}
