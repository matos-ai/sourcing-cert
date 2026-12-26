mod sighting;

use sqlx::{PgPool, migrate::MigrateError};

pub use sighting::PgSightingRepository;

pub async fn migrate(pool: &PgPool) -> Result<(), MigrateError> {
    sqlx::migrate!("../../migrations").run(pool).await
}
