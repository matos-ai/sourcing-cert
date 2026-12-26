use chrono::{DateTime, Utc};
use thiserror::Error;

use crate::domain::certificate_log::{
    LogUrl,
    ports::{LogDirectory, LogError},
};

#[derive(Debug, Error)]
pub enum OpenLogsError {
    #[error(transparent)]
    Directory(#[from] LogError),
    #[error("no open certificate log is named {0:?}")]
    Unknown(String),
}

#[derive(Debug, Clone)]
pub struct OpenLogs<D> {
    directory: D,
    names: Vec<String>,
}

impl<D: LogDirectory> OpenLogs<D> {
    pub fn new(directory: D, names: Vec<String>) -> Self {
        Self { directory, names }
    }

    pub async fn execute(&self, now: DateTime<Utc>) -> Result<Vec<LogUrl>, OpenLogsError> {
        let mut known = self.directory.known_logs().await?;
        known.retain(|log| log.is_open(now));
        if let Some(name) = self
            .names
            .iter()
            .find(|name| !known.iter().any(|log| log.is_named(name)))
        {
            return Err(OpenLogsError::Unknown(name.clone()));
        }
        Ok(known
            .into_iter()
            .filter(|log| self.names.iter().any(|name| log.is_named(name)))
            .map(|log| log.url)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::certificate_log::KnownLog;

    struct FixedDirectory;

    impl LogDirectory for FixedDirectory {
        async fn known_logs(&self) -> Result<Vec<KnownLog>, LogError> {
            Ok([
                ("Willow2026h2", "2026-12-16T00:00:00Z"),
                ("Willow2027h1", "2027-06-17T00:00:00Z"),
                ("Willow2027h2", "2027-12-15T00:00:00Z"),
                ("Sycamore2027h1", "2027-06-18T00:00:00Z"),
            ]
            .map(|(name, closes_at)| KnownLog {
                name: name.into(),
                url: LogUrl::new(&format!("https://log.example/{name}")),
                accepts_entries: true,
                closes_at: Some(closes_at.parse().unwrap()),
            })
            .into())
        }
    }

    async fn open(names: &[&str], now: &str) -> Result<Vec<String>, OpenLogsError> {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        let logs = OpenLogs::new(FixedDirectory, names)
            .execute(now.parse().unwrap())
            .await?;
        Ok(logs.iter().map(|log| log.as_str().to_owned()).collect())
    }

    #[tokio::test]
    async fn spec_cert_9_the_open_logs_change_with_time() {
        assert_eq!(
            open(&["willow"], "2026-12-26T00:00:00Z").await.unwrap(),
            [
                "https://log.example/Willow2027h1",
                "https://log.example/Willow2027h2"
            ]
        );
        assert_eq!(
            open(&["willow"], "2027-07-01T00:00:00Z").await.unwrap(),
            ["https://log.example/Willow2027h2"]
        );
    }

    #[tokio::test]
    async fn a_name_without_an_open_log_is_an_error() {
        let error = open(&["willow", "wilow"], "2026-12-26T00:00:00Z")
            .await
            .unwrap_err();

        assert!(matches!(error, OpenLogsError::Unknown(name) if name == "wilow"));
    }
}
