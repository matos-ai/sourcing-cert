pub mod ports;

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sighting {
    pub domain: String,
    pub hostname: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sightings(BTreeMap<String, BTreeSet<String>>);

impl FromIterator<Sighting> for Sightings {
    fn from_iter<I: IntoIterator<Item = Sighting>>(sightings: I) -> Self {
        let mut domains: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for Sighting { domain, hostname } in sightings {
            domains.entry(domain).or_default().insert(hostname);
        }
        Self(domains)
    }
}

impl Sightings {
    pub fn restricted_to(mut self, domains: &[String]) -> Self {
        self.0.retain(|domain, _| domains.contains(domain));
        self
    }

    pub fn append(&mut self, mut other: Self) {
        self.0.append(&mut other.0);
    }

    pub fn by_domain(&self) -> impl Iterator<Item = (&str, &BTreeSet<String>)> {
        self.0
            .iter()
            .map(|(domain, hostnames)| (domain.as_str(), hostnames))
    }
}
