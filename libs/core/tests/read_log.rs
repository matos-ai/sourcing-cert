#![allow(clippy::unwrap_used)]

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use sourcing_cert_core::{
    application::{Pass, ReadLog, ReadLogError},
    domain::{
        certificate_log::{
            Block, BlockIndex, LogUrl,
            ports::{CertificateLog, LogError},
        },
        sighting::{
            Sighting, Sightings,
            ports::{RepositoryError, SightingRepository},
        },
        watch::Watch,
    },
    infrastructure::postgres::PgSightingRepository,
};
use sqlx::PgPool;

#[derive(Clone, Default)]
struct FakeLog(Arc<Mutex<BTreeMap<BlockIndex, Option<Block>>>>);

impl FakeLog {
    fn publish(&self, index: u64, names: &[&str]) {
        let block = Block {
            hostnames: names.iter().map(|name| (*name).to_owned()).collect(),
            unreadable: 1,
        };
        self.set(index, Some(block));
    }

    fn publish_damaged(&self, index: u64) {
        self.set(index, None);
    }

    fn set(&self, index: u64, block: Option<Block>) {
        self.0.lock().unwrap().insert(BlockIndex::new(index), block);
    }
}

impl CertificateLog for FakeLog {
    async fn size(&self, _: &LogUrl) -> Result<u64, LogError> {
        let blocks = self.0.lock().unwrap();
        Ok(blocks
            .keys()
            .last()
            .map_or(0, |last| last.next().first_entry()))
    }

    async fn block(&self, _: &LogUrl, index: BlockIndex) -> Result<Block, LogError> {
        let blocks = self.0.lock().unwrap();
        blocks
            .get(&index)
            .cloned()
            .flatten()
            .ok_or_else(|| LogError::Unreadable("damaged".into()))
    }
}

fn sightings(names: &[(&str, &str)]) -> Sightings {
    names
        .iter()
        .map(|(domain, hostname)| Sighting {
            domain: (*domain).to_owned(),
            hostname: (*hostname).to_owned(),
        })
        .collect()
}

type Reader = ReadLog<FakeLog, PgSightingRepository>;

fn log() -> LogUrl {
    LogUrl::new("https://log.example/2027h1/")
}

fn reader(source: &FakeLog, pool: &PgPool) -> Reader {
    let watch = Watch::new(
        vec!["iam.*".parse().unwrap(), "auth.*".parse().unwrap()],
        vec!["fr".parse().unwrap()],
    )
    .unwrap();
    ReadLog::new(
        source.clone(),
        PgSightingRepository::new(pool.clone()),
        watch,
    )
}

async fn domains(pool: &PgPool) -> Vec<(String, Vec<String>)> {
    sqlx::query_as("SELECT domain, hostnames FROM domains ORDER BY domain")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn started(pool: &PgPool) -> (FakeLog, Reader) {
    let source = FakeLog::default();
    source.publish(0, &["iam.ancien.fr"]);
    let reader = reader(&source, pool);
    assert_eq!(reader.execute(&log()).await.unwrap(), Pass::default());
    (source, reader)
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_first_start_ignores_the_past(pool: PgPool) {
    started(&pool).await;

    assert!(domains(&pool).await.is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn spec_cert_7_a_matching_domain_is_recorded(pool: PgPool) {
    let (source, reader) = started(&pool).await;
    source.publish(1, &["iam.exemple.fr", "www.exemple.fr", "iam.exemple.com"]);

    let pass = reader.execute(&log()).await.unwrap();

    assert_eq!(
        pass,
        Pass {
            entries: 256,
            unreadable: 1,
            new_domains: sightings(&[("exemple.fr", "iam.exemple.fr")]),
            behind: 0
        }
    );
    assert_eq!(
        domains(&pool).await,
        [("exemple.fr".into(), vec!["iam.exemple.fr".into()])]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn spec_cert_3_a_renewal_is_not_a_new_domain(pool: PgPool) {
    let (source, reader) = started(&pool).await;
    source.publish(1, &["iam.exemple.fr"]);
    source.publish(2, &["iam.exemple.fr"]);
    source.publish(3, &["auth.exemple.fr"]);

    let pass = reader.execute(&log()).await.unwrap();

    assert_eq!(
        (pass.entries, pass.new_domains),
        (768, sightings(&[("exemple.fr", "iam.exemple.fr")]))
    );
    assert_eq!(
        domains(&pool).await,
        [(
            "exemple.fr".into(),
            vec!["auth.exemple.fr".into(), "iam.exemple.fr".into()]
        )]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn spec_cert_4_a_restart_resumes_where_it_stopped(pool: PgPool) {
    let (source, first) = started(&pool).await;
    source.publish(1, &["iam.un.fr"]);
    first.execute(&log()).await.unwrap();
    drop(first);
    source.publish(2, &["iam.deux.fr"]);

    let pass = reader(&source, &pool).execute(&log()).await.unwrap();

    assert_eq!(
        (pass.entries, pass.new_domains),
        (256, sightings(&[("deux.fr", "iam.deux.fr")]))
    );
    assert_eq!(domains(&pool).await.len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_damaged_block_is_not_skipped(pool: PgPool) {
    let (source, reader) = started(&pool).await;
    source.publish_damaged(1);

    assert!(matches!(
        reader.execute(&log()).await,
        Err(ReadLogError::Log(LogError::Unreadable(_)))
    ));

    source.publish(1, &["iam.exemple.fr"]);
    assert_eq!(
        reader.execute(&log()).await.unwrap().new_domains,
        sightings(&[("exemple.fr", "iam.exemple.fr")])
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_block_is_recorded_once_even_by_two_instances(pool: PgPool) {
    let repository = PgSightingRepository::new(pool.clone());
    let log = log();
    let block = BlockIndex::new(0);
    repository.start_at(&log, block).await.unwrap();
    let sightings = Watch::new(vec!["iam.*".parse().unwrap()], vec![])
        .unwrap()
        .sight(["iam.exemple.fr"]);

    let (first, second) = tokio::join!(
        repository.record(&log, block, &sightings),
        repository.record(&log, block, &sightings)
    );

    let outcomes = [first, second];
    assert_eq!(
        outcomes
            .iter()
            .filter(|one| matches!(one, Ok(new) if new == &["exemple.fr"]))
            .count(),
        1
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|one| matches!(one, Err(RepositoryError::AlreadyRead)))
            .count(),
        1
    );
}
