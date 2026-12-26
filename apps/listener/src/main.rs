mod follower;
mod settings;

use std::{
    io::{self, IsTerminal},
    time::Duration,
};

use anyhow::{Context, bail};
use chrono::Utc;
use clap::Parser;
use sourcing_cert_core::{
    application::{OpenLogs, ReadLog},
    domain::watch::Watch,
    infrastructure::{
        certificate_log::StaticCtClient,
        postgres::{PgSightingRepository, migrate},
    },
};
use sqlx::postgres::PgPoolOptions;
use tokio::{
    select,
    signal::{
        ctrl_c,
        unix::{SignalKind, signal},
    },
    time::sleep,
};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::{follower::Follower, settings::Settings};

const LOG_LIST_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const LOG_FILTER: &str = "info,sqlx=warn";
const MAX_CONNECTIONS: u32 = 5;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let settings = Settings::parse();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(LOG_FILTER));
    let logs = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false);
    if io::stdout().is_terminal() {
        logs.init();
    } else {
        logs.json().init();
    }

    select! {
        result = run(settings) => result,
        result = stop_requested() => {
            info!("stopping");
            result.context("cannot listen for the stop signal")
        }
    }
}

async fn run(settings: Settings) -> anyhow::Result<()> {
    let watch = Watch::new(settings.patterns.0, settings.tlds.0)?;
    if settings.logs.0.is_empty() {
        bail!("LOGS names no certificate log");
    }
    let client = StaticCtClient::new()?;
    let open_logs = OpenLogs::new(client.clone(), settings.logs.0);
    let logs = open_logs.execute(Utc::now()).await?;

    let pool = PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect(&settings.database_url)
        .await
        .context("cannot connect to the database")?;
    migrate(&pool)
        .await
        .context("cannot migrate the database")?;

    let read_log = ReadLog::new(client, PgSightingRepository::new(pool), watch);
    let mut follower = Follower::new(read_log);
    follower.follow_only(&logs);
    loop {
        select! {
            () = sleep(LOG_LIST_INTERVAL) => {}
            () = follower.failed() => bail!("a log reader crashed"),
        }
        match open_logs.execute(Utc::now()).await {
            Ok(logs) => follower.follow_only(&logs),
            Err(error) => warn!(%error, "log list not refreshed"),
        }
    }
}

async fn stop_requested() -> io::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    select! {
        result = ctrl_c() => result,
        _ = terminate.recv() => Ok(()),
    }
}
