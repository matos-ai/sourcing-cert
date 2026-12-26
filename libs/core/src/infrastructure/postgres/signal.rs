use chrono::{DateTime, Utc};
use sqlx::PgPool;

use super::unavailable;
use crate::domain::{
    sighting::ports::RepositoryError,
    signal::{Signal, ports::SignalRepository},
};

#[derive(Debug, Clone)]
pub struct PgSignalRepository(PgPool);

impl PgSignalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self(pool)
    }
}

impl SignalRepository for PgSignalRepository {
    async fn sent_today(&self) -> Result<u64, RepositoryError> {
        let sent: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM domains WHERE sent_at >= date_trunc('day', now(), 'UTC')",
        )
        .fetch_one(&self.0)
        .await
        .map_err(unavailable)?;
        Ok(sent.unsigned_abs())
    }

    async fn latest_pending(&self) -> Result<Option<Signal>, RepositoryError> {
        let row: Option<(String, Vec<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT domain, hostnames, first_seen_at FROM domains
             WHERE sent_at IS NULL AND refused_reason IS NULL
             ORDER BY first_seen_at DESC
             LIMIT 1",
        )
        .fetch_optional(&self.0)
        .await
        .map_err(unavailable)?;
        Ok(row.map(|(domain, hostnames, first_seen_at)| Signal {
            domain,
            hostnames,
            first_seen_at,
        }))
    }

    async fn mark_sent(&self, domain: &str) -> Result<(), RepositoryError> {
        sqlx::query("UPDATE domains SET sent_at = now() WHERE domain = $1")
            .bind(domain)
            .execute(&self.0)
            .await
            .map_err(unavailable)?;
        Ok(())
    }

    async fn mark_refused(&self, domain: &str, reason: &str) -> Result<(), RepositoryError> {
        sqlx::query("UPDATE domains SET refused_reason = $2 WHERE domain = $1")
            .bind(domain)
            .bind(reason)
            .execute(&self.0)
            .await
            .map_err(unavailable)?;
        Ok(())
    }
}
