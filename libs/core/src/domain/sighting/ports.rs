use thiserror::Error;

use super::Sightings;
use crate::domain::certificate_log::{BlockIndex, LogUrl};

#[derive(Debug, Error)]
pub enum RepositoryError {
    #[error("the database is unavailable: {0}")]
    Unavailable(String),
    #[error("the position in the log is out of range")]
    Position,
    #[error("another instance already read this part of the log")]
    AlreadyRead,
}

pub trait SightingRepository: Send + Sync {
    fn next_block(
        &self,
        log: &LogUrl,
    ) -> impl Future<Output = Result<Option<BlockIndex>, RepositoryError>> + Send;

    fn start_at(
        &self,
        log: &LogUrl,
        block: BlockIndex,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    fn record(
        &self,
        log: &LogUrl,
        block: BlockIndex,
        sightings: &Sightings,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;
}
