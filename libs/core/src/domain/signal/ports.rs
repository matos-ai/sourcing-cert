use std::time::Duration;

use thiserror::Error;

use super::Signal;
use crate::domain::sighting::ports::RepositoryError;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PublishError {
    #[error("the signal is refused: {0}")]
    Refused(String),
    #[error("the destination asks to wait {} s", .0.as_secs())]
    RateLimited(Duration),
    #[error("the destination does not accept signals: {0}")]
    Unavailable(String),
}

pub trait SignalPublisher: Send + Sync {
    fn publish(&self, signal: &Signal) -> impl Future<Output = Result<(), PublishError>> + Send;
}

pub trait SignalRepository: Send + Sync {
    fn sent_today(&self) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    fn latest_pending(
        &self,
    ) -> impl Future<Output = Result<Option<Signal>, RepositoryError>> + Send;

    fn mark_sent(&self, domain: &str) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    fn mark_refused(
        &self,
        domain: &str,
        reason: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}
