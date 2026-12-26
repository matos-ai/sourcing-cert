use std::time::Duration;

use reqwest::{Client, StatusCode, Url, header::RETRY_AFTER, redirect::Policy};
use serde::Serialize;
use thiserror::Error;

use crate::domain::signal::{
    Signal,
    ports::{PublishError, SignalPublisher},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_WAIT: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(3600);
const EVIDENCE_URL: &str = "https://crt.sh/?q=";

#[derive(Debug, Error)]
pub enum InvalidSource {
    #[error("the address of the Matos source is not an http or https URL")]
    Address,
    #[error("the HTTP client cannot start: {0}")]
    Client(#[from] reqwest::Error),
}

#[derive(Clone)]
pub struct MatosSource {
    client: Client,
    hook: Url,
}

#[derive(Serialize)]
struct Payload<'a> {
    title: &'a str,
    domain: &'a str,
    hostnames: &'a [String],
    signal: &'static str,
    observed_at: String,
    evidence_url: String,
}

impl<'a> From<&'a Signal> for Payload<'a> {
    fn from(signal: &'a Signal) -> Self {
        Self {
            title: &signal.domain,
            domain: &signal.domain,
            hostnames: &signal.hostnames,
            signal: "certificate",
            observed_at: signal
                .first_seen_at
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            evidence_url: format!("{EVIDENCE_URL}{}", signal.domain),
        }
    }
}

impl MatosSource {
    pub fn new(hook: &str) -> Result<Self, InvalidSource> {
        let hook = Url::parse(hook).map_err(|_| InvalidSource::Address)?;
        if !matches!(hook.scheme(), "http" | "https") {
            return Err(InvalidSource::Address);
        }
        let client = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(Policy::none())
            .build()?;
        Ok(Self { client, hook })
    }
}

impl SignalPublisher for MatosSource {
    async fn publish(&self, signal: &Signal) -> Result<(), PublishError> {
        let response = self
            .client
            .post(self.hook.clone())
            .json(&Payload::from(signal))
            .send()
            .await
            .map_err(|error| PublishError::Unavailable(error.without_url().to_string()))?;
        let status = response.status();
        match status {
            _ if status.is_success() => Ok(()),
            StatusCode::TOO_MANY_REQUESTS => {
                let wait = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|seconds| seconds.parse().ok())
                    .map_or(DEFAULT_WAIT, Duration::from_secs);
                Err(PublishError::RateLimited(wait.min(LONGEST_WAIT)))
            }
            StatusCode::BAD_REQUEST
            | StatusCode::PAYLOAD_TOO_LARGE
            | StatusCode::UNPROCESSABLE_ENTITY => Err(PublishError::Refused(status.to_string())),
            StatusCode::NOT_FOUND => Err(PublishError::Unavailable(
                "no enabled source has this address, check MATOS_URL".into(),
            )),
            _ => Err(PublishError::Unavailable(status.to_string())),
        }
    }
}
