use std::{collections::HashMap, time::Duration};

use sourcing_cert_core::{
    application::ReadLog,
    domain::{
        certificate_log::{LogUrl, ports::CertificateLog},
        sighting::ports::SightingRepository,
    },
};
use tokio::{
    task::{AbortHandle, JoinSet},
    time::sleep,
};
use tracing::{debug, info, warn};

const POLL_INTERVAL: Duration = Duration::from_secs(30);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(300);

pub struct Follower<L, R> {
    read_log: ReadLog<L, R>,
    tasks: JoinSet<()>,
    followed: HashMap<LogUrl, AbortHandle>,
}

impl<L, R> Follower<L, R>
where
    L: CertificateLog + Clone + 'static,
    R: SightingRepository + Clone + 'static,
{
    pub fn new(read_log: ReadLog<L, R>) -> Self {
        Self {
            read_log,
            tasks: JoinSet::new(),
            followed: HashMap::new(),
        }
    }

    pub fn follow_only(&mut self, open: &[LogUrl]) {
        self.followed.retain(|log, task| {
            let is_open = open.contains(log);
            if !is_open {
                info!(log = log.as_str(), "log left");
                task.abort();
            }
            is_open
        });
        for log in open {
            if self.followed.contains_key(log) {
                continue;
            }
            info!(log = log.as_str(), "log followed");
            let task = self.tasks.spawn(follow(self.read_log.clone(), log.clone()));
            self.followed.insert(log.clone(), task);
        }
    }

    pub async fn failed(&mut self) {
        while let Some(ended) = self.tasks.join_next().await {
            if ended.is_err_and(|error| error.is_panic()) {
                return;
            }
        }
    }
}

async fn follow<L: CertificateLog, R: SightingRepository>(read_log: ReadLog<L, R>, log: LogUrl) {
    let mut retry = FIRST_RETRY;
    loop {
        match read_log.execute(&log).await {
            Ok(pass) => {
                retry = FIRST_RETRY;
                for (domain, hostnames) in pass.new_domains.by_domain() {
                    info!(domain, ?hostnames, "domain found");
                }
                if pass.entries > 0 {
                    debug!(
                        log = log.as_str(),
                        entries = pass.entries,
                        unreadable = pass.unreadable,
                        behind = pass.behind,
                        "log read"
                    );
                }
                if pass.is_up_to_date() {
                    sleep(POLL_INTERVAL).await;
                }
            }
            Err(error) => {
                warn!(log = log.as_str(), %error, retry_in = ?retry, "log not read");
                sleep(retry).await;
                retry = (retry * 2).min(LAST_RETRY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sourcing_cert_core::domain::{
        certificate_log::{Block, BlockIndex, ports::LogError},
        sighting::{Sightings, ports::RepositoryError},
        watch::Watch,
    };

    use super::*;

    #[derive(Clone)]
    struct Silent;

    impl CertificateLog for Silent {
        async fn size(&self, _: &LogUrl) -> Result<u64, LogError> {
            Ok(0)
        }

        async fn block(&self, _: &LogUrl, _: BlockIndex) -> Result<Block, LogError> {
            Ok(Block::default())
        }
    }

    impl SightingRepository for Silent {
        async fn next_block(&self, _: &LogUrl) -> Result<Option<BlockIndex>, RepositoryError> {
            Ok(None)
        }

        async fn start_at(&self, _: &LogUrl, _: BlockIndex) -> Result<(), RepositoryError> {
            Ok(())
        }

        async fn record(
            &self,
            _: &LogUrl,
            _: BlockIndex,
            _: &Sightings,
        ) -> Result<Vec<String>, RepositoryError> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn spec_cert_9_the_followed_logs_change_without_a_restart() {
        let watch = Watch::new(vec!["iam.*".parse().unwrap()], vec![]).unwrap();
        let mut follower = Follower::new(ReadLog::new(Silent, Silent, watch));
        let old = LogUrl::new("https://log.example/2026h2");
        let new = LogUrl::new("https://log.example/2027h1");

        follower.follow_only(std::slice::from_ref(&old));
        assert_eq!(follower.followed.keys().collect::<Vec<_>>(), [&old]);
        follower.follow_only(std::slice::from_ref(&new));
        assert_eq!(follower.followed.keys().collect::<Vec<_>>(), [&new]);
    }
}
