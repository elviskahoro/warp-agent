//! End-to-end: dbos-rust migrations + launch on embedded tursopg.

use dbos::sysdb::migrations::{quote_identifier, SHARED_MIGRATIONS};
use dbos::sysdb::postgres::{Config as SysdbConfig, PostgresSystemDatabase};
use dbos::sysdb::DEFAULT_SCHEMA;
use dbos::{Config, DBOS, Error, StartOptions};
use dbos_tursopg_integration::EmbeddedTursopg;
use sqlx::{AssertSqlSafe, Row};

const APP_VERSION: &str = "1.0.0";

#[tokio::test]
async fn dbos_sysdb_migrates_on_embedded_tursopg() {
    let pg = EmbeddedTursopg::start();
    let url = pg.database_url();
    let sysdb = SysdbConfig {
        max_connections: 4,
        ..SysdbConfig::new(&url)
    };
    PostgresSystemDatabase::connect(&sysdb)
        .await
        .expect("connect+migrate");

    let pool = sqlx::PgPool::connect(&url).await.expect("pool");
    let version: i64 = sqlx::query(AssertSqlSafe(format!(
        "SELECT version FROM {}.dbos_migrations",
        quote_identifier(DEFAULT_SCHEMA)
    )))
    .fetch_one(&pool)
    .await
    .expect("version row")
    .get(0);
    assert_eq!(version, i64::from(SHARED_MIGRATIONS));
    pool.close().await;
}

#[tokio::test]
async fn dbos_launch_runs_workflow_on_embedded_tursopg() {
    let pg = EmbeddedTursopg::start();
    let url = pg.database_url();
    let config = Config {
        app_version: Some(APP_VERSION.to_owned()),
        ..Config::new("dbos-tursopg-it", url)
    };
    let dbos = DBOS::new(config);
    let greet = dbos
        .register_workflow("greet", |_| async {
            Ok::<String, Error>("ok-on-tursopg".to_owned())
        })
        .expect("register");
    dbos.launch().await.expect("launch");

    let out = greet
        .start_with((), StartOptions::default())
        .await
        .expect("start")
        .result()
        .await
        .expect("workflow result");
    assert_eq!(out, "ok-on-tursopg");
}