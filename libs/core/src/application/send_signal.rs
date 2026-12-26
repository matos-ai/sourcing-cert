use std::num::NonZeroU32;

use thiserror::Error;

use crate::domain::{
    sighting::ports::RepositoryError,
    signal::ports::{PublishError, SignalPublisher, SignalRepository},
};

#[derive(Debug, Error)]
pub enum SendSignalError {
    #[error(transparent)]
    Publish(PublishError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    Sent { domain: String },
    Refused { domain: String, reason: String },
    NothingToSend,
    DailyLimitReached,
}

#[derive(Debug, Clone)]
pub struct SendSignal<P, R> {
    publisher: P,
    repository: R,
    max_per_day: NonZeroU32,
}

impl<P: SignalPublisher, R: SignalRepository> SendSignal<P, R> {
    pub fn new(publisher: P, repository: R, max_per_day: NonZeroU32) -> Self {
        Self {
            publisher,
            repository,
            max_per_day,
        }
    }

    pub async fn execute(&self) -> Result<Delivery, SendSignalError> {
        if self.repository.sent_today().await? >= u64::from(self.max_per_day.get()) {
            return Ok(Delivery::DailyLimitReached);
        }
        let Some(signal) = self.repository.latest_pending().await? else {
            return Ok(Delivery::NothingToSend);
        };
        let domain = signal.domain.clone();
        match self.publisher.publish(&signal).await {
            Ok(()) => {
                self.repository.mark_sent(&domain).await?;
                Ok(Delivery::Sent { domain })
            }
            Err(PublishError::Refused(reason)) => {
                self.repository.mark_refused(&domain, &reason).await?;
                Ok(Delivery::Refused { domain, reason })
            }
            Err(error) => Err(SendSignalError::Publish(error)),
        }
    }
}
