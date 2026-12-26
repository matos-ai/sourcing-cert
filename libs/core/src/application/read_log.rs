use thiserror::Error;

use crate::domain::{
    certificate_log::{
        BLOCK_ENTRIES, BlockIndex, LogUrl,
        ports::{CertificateLog, LogError},
    },
    sighting::{
        Sightings,
        ports::{RepositoryError, SightingRepository},
    },
    watch::Watch,
};

const BLOCKS_PER_PASS: usize = 100;

#[derive(Debug, Error)]
pub enum ReadLogError {
    #[error(transparent)]
    Log(#[from] LogError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub entries: u64,
    pub unreadable: u64,
    pub new_domains: Sightings,
    pub behind: u64,
}

impl Pass {
    pub const fn is_up_to_date(&self) -> bool {
        self.behind < BLOCK_ENTRIES
    }
}

#[derive(Debug, Clone)]
pub struct ReadLog<L, R> {
    certificate_log: L,
    repository: R,
    watch: Watch,
}

impl<L: CertificateLog, R: SightingRepository> ReadLog<L, R> {
    pub fn new(certificate_log: L, repository: R, watch: Watch) -> Self {
        Self {
            certificate_log,
            repository,
            watch,
        }
    }

    pub async fn execute(&self, log: &LogUrl) -> Result<Pass, ReadLogError> {
        let size = self.certificate_log.size(log).await?;
        let mut index = match self.repository.next_block(log).await? {
            Some(next) => next,
            None => {
                let end = BlockIndex::containing(size);
                self.repository.start_at(log, end).await?;
                end
            }
        };
        let mut pass = Pass::default();
        for _ in 0..BLOCKS_PER_PASS {
            if !index.is_complete(size) {
                break;
            }
            let block = self.certificate_log.block(log, index).await?;
            let sightings = self.watch.sight(block.hostnames.iter().map(String::as_str));
            let new_domains = self.repository.record(log, index, &sightings).await?;
            pass.new_domains
                .append(sightings.restricted_to(&new_domains));
            pass.unreadable += block.unreadable;
            pass.entries += BLOCK_ENTRIES;
            index = index.next();
        }
        pass.behind = size.saturating_sub(index.first_entry());
        Ok(pass)
    }
}
