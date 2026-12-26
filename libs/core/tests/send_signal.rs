#![allow(clippy::unwrap_used)]

use std::{
    num::NonZeroU32,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use serde_json::{Value, json};
use sourcing_cert_core::{
    application::{Delivery, SendSignal, SendSignalError},
    domain::signal::ports::PublishError,
    infrastructure::{matos::MatosSource, postgres::PgSignalRepository},
};
use sqlx::PgPool;
use tokio::net::TcpListener;

#[derive(Clone, Default)]
struct FakeMatos(Arc<Mutex<Inbox>>);

#[derive(Default)]
struct Inbox {
    received: Vec<Value>,
    answer: Option<(u16, Option<&'static str>)>,
}

impl FakeMatos {
    async fn start(&self) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new()
            .route("/hooks/sources/secret-token", post(receive))
            .with_state(self.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        format!("http://{address}/hooks/sources/secret-token")
    }

    fn answer(&self, status: u16, retry_after: Option<&'static str>) {
        self.0.lock().unwrap().answer = Some((status, retry_after));
    }

    fn accept(&self) {
        self.0.lock().unwrap().answer = None;
    }

    fn received(&self) -> Vec<String> {
        let inbox = self.0.lock().unwrap();
        inbox
            .received
            .iter()
            .map(|payload| payload["domain"].as_str().unwrap().to_owned())
            .collect()
    }
}

async fn receive(
    State(matos): State<FakeMatos>,
    Json(payload): Json<Value>,
) -> (StatusCode, HeaderMap) {
    let mut inbox = matos.0.lock().unwrap();
    let mut headers = HeaderMap::new();
    let Some((status, retry_after)) = inbox.answer else {
        inbox.received.push(payload);
        return (StatusCode::ACCEPTED, headers);
    };
    if let Some(seconds) = retry_after {
        headers.insert("retry-after", seconds.parse().unwrap());
    }
    (StatusCode::from_u16(status).unwrap(), headers)
}

fn sender(hook: &str, pool: &PgPool, max: u32) -> SendSignal<MatosSource, PgSignalRepository> {
    SendSignal::new(
        MatosSource::new(hook).unwrap(),
        PgSignalRepository::new(pool.clone()),
        NonZeroU32::new(max).unwrap(),
    )
}

async fn found(pool: &PgPool, domain: &str, seen_at: &str) {
    sqlx::query(
        "INSERT INTO domains (domain, hostnames, first_seen_at)
         VALUES ($1, ARRAY['iam.' || $1], $2::timestamptz)",
    )
    .bind(domain)
    .bind(seen_at)
    .execute(pool)
    .await
    .unwrap();
}

fn sent(domain: &str) -> Delivery {
    Delivery::Sent {
        domain: domain.into(),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn spec_cert_1_a_domain_is_sent_once(pool: PgPool) {
    let matos = FakeMatos::default();
    let sender = sender(&matos.start().await, &pool, 50);
    found(&pool, "exemple.fr", "2026-12-26T09:12:00Z").await;

    assert_eq!(sender.execute().await.unwrap(), sent("exemple.fr"));
    assert_eq!(sender.execute().await.unwrap(), Delivery::NothingToSend);

    assert_eq!(
        matos.0.lock().unwrap().received,
        [json!({
            "title": "exemple.fr",
            "domain": "exemple.fr",
            "hostnames": ["iam.exemple.fr"],
            "signal": "certificate",
            "observed_at": "2026-12-26T09:12:00Z",
            "evidence_url": "https://crt.sh/?q=exemple.fr",
        })]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn spec_cert_5_a_domain_waits_while_matos_is_down(pool: PgPool) {
    let matos = FakeMatos::default();
    let sender = sender(&matos.start().await, &pool, 50);
    found(&pool, "exemple.fr", "2026-12-26T09:12:00Z").await;

    for status in [500, 404, 301] {
        matos.answer(status, None);
        assert!(matches!(
            sender.execute().await,
            Err(SendSignalError::Publish(PublishError::Unavailable(_)))
        ));
    }
    matos.accept();

    assert_eq!(sender.execute().await.unwrap(), sent("exemple.fr"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn spec_cert_6_matos_can_ask_to_wait(pool: PgPool) {
    let matos = FakeMatos::default();
    let sender = sender(&matos.start().await, &pool, 50);
    found(&pool, "exemple.fr", "2026-12-26T09:12:00Z").await;

    for (header, seconds) in [(Some("7"), 7), (None, 60), (Some("999999"), 3600)] {
        matos.answer(429, header);
        assert!(matches!(
            sender.execute().await,
            Err(SendSignalError::Publish(PublishError::RateLimited(wait)))
                if wait == Duration::from_secs(seconds)
        ));
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_refused_domain_does_not_block_the_next_one(pool: PgPool) {
    let matos = FakeMatos::default();
    let sender = sender(&matos.start().await, &pool, 50);
    found(&pool, "ancien.fr", "2026-12-25T09:00:00Z").await;
    found(&pool, "recent.fr", "2026-12-26T09:00:00Z").await;

    matos.answer(422, None);
    assert!(matches!(
        sender.execute().await.unwrap(),
        Delivery::Refused { domain, .. } if domain == "recent.fr"
    ));
    matos.accept();

    assert_eq!(sender.execute().await.unwrap(), sent("ancien.fr"));
    assert_eq!(sender.execute().await.unwrap(), Delivery::NothingToSend);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_daily_limit_keeps_the_latest_domains(pool: PgPool) {
    let matos = FakeMatos::default();
    let sender = sender(&matos.start().await, &pool, 2);
    for (domain, seen_at) in [
        ("un.fr", "2026-12-24T09:00:00Z"),
        ("deux.fr", "2026-12-25T09:00:00Z"),
        ("trois.fr", "2026-12-26T09:00:00Z"),
    ] {
        found(&pool, domain, seen_at).await;
    }

    sender.execute().await.unwrap();
    sender.execute().await.unwrap();
    assert_eq!(sender.execute().await.unwrap(), Delivery::DailyLimitReached);
    assert_eq!(matos.received(), ["trois.fr", "deux.fr"]);

    sqlx::query("UPDATE domains SET sent_at = sent_at - interval '1 day'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(sender.execute().await.unwrap(), sent("un.fr"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_error_never_shows_the_token(pool: PgPool) {
    found(&pool, "exemple.fr", "2026-12-26T09:12:00Z").await;
    let sender = sender("http://127.0.0.1:1/hooks/sources/secret-token", &pool, 50);

    let error = sender.execute().await.unwrap_err();

    assert!(!format!("{error} {error:?}").contains("secret-token"));
    for address in ["secret-token", "ftp://matos/secret-token"] {
        let error = MatosSource::new(address).err().unwrap();
        assert!(!format!("{error} {error:?}").contains("secret-token"));
    }
}
