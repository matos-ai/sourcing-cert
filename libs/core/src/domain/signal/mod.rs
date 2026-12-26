pub mod ports;

use chrono::{DateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signal {
    pub domain: String,
    pub hostnames: Vec<String>,
    pub first_seen_at: DateTime<Utc>,
}
