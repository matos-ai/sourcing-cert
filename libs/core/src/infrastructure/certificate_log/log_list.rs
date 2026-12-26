use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::domain::certificate_log::{KnownLog, LogUrl};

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

impl From<LogList> for Vec<KnownLog> {
    fn from(list: LogList) -> Self {
        list.operators
            .into_iter()
            .flat_map(|operator| operator.tiled_logs)
            .map(KnownLog::from)
            .collect()
    }
}

impl From<TiledLog> for KnownLog {
    fn from(log: TiledLog) -> Self {
        Self {
            name: log.description,
            url: LogUrl::new(&log.monitoring_url),
            accepts_entries: log.state.usable.is_some() || log.state.qualified.is_some(),
            closes_at: log.temporal_interval.map(|interval| interval.end_exclusive),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"version": "105.1", "operators": [
        {"name": "Old", "logs": [{"url": "https://old.example/"}]},
        {"name": "Let's Encrypt", "logs": [], "tiled_logs": [
            {"description": "Let's Encrypt Willow2027h1",
             "monitoring_url": "https://mon.willow.example/2027h1/",
             "state": {"usable": {"timestamp": "2025-01-01T00:00:00Z"}},
             "temporal_interval": {"start_inclusive": "2026-12-16T00:00:00Z", "end_exclusive": "2027-06-17T00:00:00Z"}},
            {"description": "Let's Encrypt Willow2024h1",
             "monitoring_url": "https://mon.willow.example/2024h1/",
             "state": {"retired": {"timestamp": "2025-01-01T00:00:00Z"}}}
        ]}]}"#;

    #[test]
    fn only_tiled_logs_are_known() {
        let logs = Vec::<KnownLog>::from(serde_json::from_str::<LogList>(LIST).unwrap());

        assert_eq!(
            logs,
            [
                KnownLog {
                    name: "Let's Encrypt Willow2027h1".into(),
                    url: LogUrl::new("https://mon.willow.example/2027h1"),
                    accepts_entries: true,
                    closes_at: Some("2027-06-17T00:00:00Z".parse().unwrap()),
                },
                KnownLog {
                    name: "Let's Encrypt Willow2024h1".into(),
                    url: LogUrl::new("https://mon.willow.example/2024h1"),
                    accepts_entries: false,
                    closes_at: None,
                },
            ]
        );
    }
}
