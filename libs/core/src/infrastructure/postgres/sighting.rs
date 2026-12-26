use sqlx::PgPool;

use crate::domain::{
    certificate_log::{BlockIndex, LogUrl},
    sighting::{
        Sightings,
        ports::{RepositoryError, SightingRepository},
    },
};

#[derive(Debug, Clone)]
pub struct PgSightingRepository(PgPool);

impl PgSightingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self(pool)
    }
}

impl SightingRepository for PgSightingRepository {
    async fn next_block(&self, log: &LogUrl) -> Result<Option<BlockIndex>, RepositoryError> {
        let next: Option<i64> =
            sqlx::query_scalar("SELECT next_entry FROM positions WHERE log_url = $1")
                .bind(log.as_str())
                .fetch_optional(&self.0)
                .await
                .map_err(unavailable)?;
        next.map(|entry| {
            u64::try_from(entry)
                .map(BlockIndex::containing)
                .map_err(|_| RepositoryError::Position)
        })
        .transpose()
    }

    async fn start_at(&self, log: &LogUrl, block: BlockIndex) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO positions (log_url, next_entry) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(log.as_str())
        .bind(first_entry(block)?)
        .execute(&self.0)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn record(
        &self,
        log: &LogUrl,
        block: BlockIndex,
        sightings: &Sightings,
    ) -> Result<Vec<String>, RepositoryError> {
        let mut transaction = self.0.begin().await.map_err(unavailable)?;
        let moved = sqlx::query(
            "UPDATE positions SET next_entry = $3, updated_at = now()
             WHERE log_url = $1 AND next_entry = $2",
        )
        .bind(log.as_str())
        .bind(first_entry(block)?)
        .bind(first_entry(block.next())?)
        .execute(&mut *transaction)
        .await
        .map_err(unavailable)?;
        if moved.rows_affected() == 0 {
            return Err(RepositoryError::AlreadyRead);
        }
        let mut new_domains = Vec::new();
        for (domain, hostnames) in sightings.by_domain() {
            let hostnames: Vec<&str> = hostnames.iter().map(String::as_str).collect();
            let is_new: Option<bool> = sqlx::query_scalar(
                "INSERT INTO domains (domain, hostnames) VALUES ($1, $2)
                 ON CONFLICT (domain) DO UPDATE SET hostnames = ARRAY(
                     SELECT DISTINCT name
                     FROM unnest(domains.hostnames || excluded.hostnames) AS name
                     ORDER BY name
                 )
                 WHERE NOT domains.hostnames @> excluded.hostnames
                 RETURNING xmax = 0",
            )
            .bind(domain)
            .bind(hostnames)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(unavailable)?;
            if is_new == Some(true) {
                new_domains.push(domain.to_owned());
            }
        }
        transaction.commit().await.map_err(unavailable)?;
        Ok(new_domains)
    }
}

fn first_entry(block: BlockIndex) -> Result<i64, RepositoryError> {
    i64::try_from(block.first_entry()).map_err(|_| RepositoryError::Position)
}

fn unavailable(error: sqlx::Error) -> RepositoryError {
    RepositoryError::Unavailable(error.to_string())
}
