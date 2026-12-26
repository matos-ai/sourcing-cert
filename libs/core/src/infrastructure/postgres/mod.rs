mod sighting;
mod signal;

use sqlx::{PgPool, migrate::MigrateError};

use crate::domain::sighting::ports::RepositoryError;

pub use sighting::PgSightingRepository;
pub use signal::PgSignalRepository;

pub async fn migrate(pool: &PgPool) -> Result<(), MigrateError> {
    sqlx::migrate!("../../migrations").run(pool).await
}

fn unavailable(error: sqlx::Error) -> RepositoryError {
    RepositoryError::Unavailable(error.to_string())
}
