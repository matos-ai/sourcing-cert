pub mod ports;

use chrono::{DateTime, Utc};

pub const BLOCK_ENTRIES: u64 = 256;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogUrl(String);

impl LogUrl {
    pub fn new(url: &str) -> Self {
        Self(url.trim_end_matches('/').to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownLog {
    pub name: String,
    pub url: LogUrl,
    pub accepts_entries: bool,
    pub closes_at: Option<DateTime<Utc>>,
}

impl KnownLog {
    pub fn is_open(&self, now: DateTime<Utc>) -> bool {
        self.accepts_entries && self.closes_at.is_none_or(|closes_at| now < closes_at)
    }

    pub fn is_named(&self, name: &str) -> bool {
        self.name
            .to_ascii_lowercase()
            .contains(&name.to_ascii_lowercase())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockIndex(u64);

impl BlockIndex {
    pub const fn new(index: u64) -> Self {
        Self(index)
    }

    pub const fn containing(entry: u64) -> Self {
        Self(entry / BLOCK_ENTRIES)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    pub const fn first_entry(self) -> u64 {
        self.0 * BLOCK_ENTRIES
    }

    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }

    pub const fn is_complete(self, log_size: u64) -> bool {
        self.next().first_entry() <= log_size
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block {
    pub hostnames: Vec<String>,
    pub unreadable: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_complete_once_the_log_covers_it() {
        let block = BlockIndex::containing(300);

        assert_eq!(block.first_entry(), 256);
        assert!(!block.is_complete(511));
        assert!(block.is_complete(512));
    }

    #[test]
    fn a_log_is_open_until_it_closes() {
        let closes_at: DateTime<Utc> = "2027-06-17T00:00:00Z".parse().unwrap();
        let log = KnownLog {
            name: "Let's Encrypt Willow2027h1".into(),
            url: LogUrl::new("https://log.example/2027h1/"),
            accepts_entries: true,
            closes_at: Some(closes_at),
        };
        let retired = KnownLog {
            accepts_entries: false,
            ..log.clone()
        };

        assert!(log.is_open("2027-06-16T23:59:59Z".parse().unwrap()));
        assert!(!log.is_open(closes_at));
        assert!(!retired.is_open("2027-01-01T00:00:00Z".parse().unwrap()));
        assert!(log.is_named("WILLOW") && !log.is_named("sycamore"));
        assert_eq!(log.url.as_str(), "https://log.example/2027h1");
    }
}
