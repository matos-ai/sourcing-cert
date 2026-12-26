use chrono::{DateTime, Utc};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct LogList {
    operators: Vec<Operator>,
}

#[derive(Debug, Deserialize)]
struct Operator {
    #[serde(default)]
    tiled_logs: Vec<TiledLog>,
}

#[derive(Debug, Deserialize)]
struct TiledLog {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    monitoring_url: String,
    #[serde(default)]
    state: State,
    temporal_interval: Option<TemporalInterval>,
}

#[derive(Debug, Default, Deserialize)]
struct State {
    qualified: Option<serde::de::IgnoredAny>,
    usable: Option<serde::de::IgnoredAny>,
}

#[derive(Debug, Deserialize)]
struct TemporalInterval {
    end_exclusive: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogUrl(String);

impl LogUrl {
    pub fn new(url: &str) -> Self {
        Self(url.trim_end_matches('/').to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn join(&self, path: &str) -> String {
        format!("{}/{path}", self.0)
    }
}

impl LogList {
    pub fn open_logs(&self, names: &[String], now: DateTime<Utc>) -> Vec<LogUrl> {
        self.operators
            .iter()
            .flat_map(|operator| &operator.tiled_logs)
            .filter(|log| log.is_open(now) && names.iter().any(|name| log.is_named(name)))
            .map(|log| LogUrl::new(&log.monitoring_url))
            .collect()
    }
}

impl TiledLog {
    fn is_open(&self, now: DateTime<Utc>) -> bool {
        let accepts_entries = self.state.usable.is_some() || self.state.qualified.is_some();
        let expired = self
            .temporal_interval
            .as_ref()
            .is_some_and(|interval| interval.end_exclusive <= now);
        accepts_entries && !expired
    }

    fn is_named(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        self.name.to_ascii_lowercase().contains(&name)
            || self.description.to_ascii_lowercase().contains(&name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"version": "105.1", "operators": [
        {"name": "Old", "logs": [{"url": "https://old.example/"}]},
        {"name": "Let's Encrypt", "logs": [], "tiled_logs": [
            {"name": "letsencrypt_willow2026h2", "description": "Let's Encrypt Willow2026h2",
             "monitoring_url": "https://mon.willow.example/2026h2/",
             "state": {"usable": {"timestamp": "2025-01-01T00:00:00Z"}},
             "temporal_interval": {"start_inclusive": "2026-06-18T00:00:00Z", "end_exclusive": "2026-12-16T00:00:00Z"}},
            {"description": "Let's Encrypt Willow2027h1",
             "monitoring_url": "https://mon.willow.example/2027h1/",
             "state": {"usable": {"timestamp": "2025-01-01T00:00:00Z"}},
             "temporal_interval": {"start_inclusive": "2026-12-16T00:00:00Z", "end_exclusive": "2027-06-17T00:00:00Z"}},
            {"name": "letsencrypt_willow2027h2", "description": "",
             "monitoring_url": "https://mon.willow.example/2027h2/",
             "state": {"qualified": {"timestamp": "2025-01-01T00:00:00Z"}},
             "temporal_interval": {"start_inclusive": "2027-06-17T00:00:00Z", "end_exclusive": "2027-12-15T00:00:00Z"}},
            {"name": "letsencrypt_willow2028h1", "description": "",
             "monitoring_url": "https://mon.willow.example/2028h1/",
             "state": {"retired": {"timestamp": "2025-01-01T00:00:00Z"}}},
            {"name": "letsencrypt_sycamore2027h1", "description": "",
             "monitoring_url": "https://mon.sycamore.example/2027h1/",
             "state": {"usable": {"timestamp": "2025-01-01T00:00:00Z"}}}
        ]}]}"#;

    fn open(names: &[&str], now: &str) -> Vec<String> {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        serde_json::from_str::<LogList>(LIST)
            .unwrap()
            .open_logs(&names, now.parse().unwrap())
            .iter()
            .map(|log| log.as_str().to_owned())
            .collect()
    }

    #[test]
    fn only_open_logs_with_a_wanted_name_are_followed() {
        assert_eq!(
            open(&["Willow"], "2026-12-26T00:00:00Z"),
            [
                "https://mon.willow.example/2027h1",
                "https://mon.willow.example/2027h2"
            ]
        );
        assert!(open(&["unknown"], "2026-12-26T00:00:00Z").is_empty());
    }

    #[test]
    fn spec_cert_9_a_log_is_left_once_its_interval_ends() {
        assert_eq!(
            open(&["willow"], "2027-07-01T00:00:00Z"),
            ["https://mon.willow.example/2027h2"]
        );
    }
}
