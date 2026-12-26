use thiserror::Error;

use super::{Block, BlockIndex, KnownLog, LogUrl};

#[derive(Debug, Error)]
pub enum LogError {
    #[error("the log cannot be reached: {0}")]
    Unreachable(String),
    #[error("the log answered something unreadable: {0}")]
    Unreadable(String),
}

pub trait CertificateLog: Send + Sync {
    fn size(&self, log: &LogUrl) -> impl Future<Output = Result<u64, LogError>> + Send;

    fn block(
        &self,
        log: &LogUrl,
        block: BlockIndex,
    ) -> impl Future<Output = Result<Block, LogError>> + Send;
}

pub trait LogDirectory: Send + Sync {
    fn known_logs(&self) -> impl Future<Output = Result<Vec<KnownLog>, LogError>> + Send;
}
