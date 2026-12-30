//! A [`Database`] over a deadpool-postgres pool: queries share its
//! connections, and pool failures come back as [`Error::Pool`].

#![expect(clippy::expect_used, reason = "test setup fails the test loudly")]

mod common;

use std::time::Duration;

use common::{pool_builder, test_config};
use mizzle::prelude::*;
use mizzle_postgres::deadpool_postgres::{PoolError, Runtime, TimeoutType};
use mizzle_postgres::{Database, Error};

/// The Postgres process behind a connection, which identifies the connection.
#[derive(Debug, Table)]
#[table(name = "backends")]
struct Backend {
    pid: i32,
}

/// Slow enough that two of them overlap when they are awaited together.
const SLOW_BACKEND_PID: &str = "select pg_backend_pid() from pg_sleep(0.2)";

async fn slow_backend_pid(db: Database) -> i32 {
    let rows: Vec<Backend> = db
        .query_raw(SLOW_BACKEND_PID, &[])
        .await
        .expect("the pool gives a connection");
    rows[0].pid
}

#[tokio::test]
async fn clones_run_queries_at_the_same_time_on_two_connections() {
    let pool = pool_builder(test_config()).max_size(2).build().unwrap();
    let db = Database::new(pool);

    let (first, second) = tokio::join!(slow_backend_pid(db.clone()), slow_backend_pid(db));

    assert_ne!(first, second);
}

#[tokio::test]
async fn queries_wait_for_the_only_connection_and_reuse_it() {
    let pool = pool_builder(test_config()).max_size(1).build().unwrap();
    let db = Database::new(pool);

    let (first, second) = tokio::join!(slow_backend_pid(db.clone()), slow_backend_pid(db));

    assert_eq!(first, second);
}

#[tokio::test]
async fn a_failed_query_gives_its_connection_back() {
    let pool = pool_builder(test_config()).max_size(1).build().unwrap();
    let db = Database::new(pool.clone());

    // The table does not exist.
    let error = db.select(()).from(backends).all().await.unwrap_err();

    assert!(matches!(error, Error::Postgres(_)), "{error:?}");
    assert_eq!(pool.status().available, 1);
    slow_backend_pid(db).await;
}

#[tokio::test]
async fn a_database_that_cannot_be_reached_is_a_pool_error() {
    // Nothing listens on port 1.
    let config = "postgres://drizzle@127.0.0.1:1/drizzle".parse().unwrap();
    let pool = pool_builder(config).build().unwrap();
    let db = Database::new(pool);

    let error = db.select(()).from(backends).all().await.unwrap_err();

    assert!(
        matches!(error, Error::Pool(PoolError::Backend(_))),
        "{error:?}"
    );
}

#[tokio::test]
async fn waiting_too_long_for_a_connection_is_a_pool_error() {
    let pool = pool_builder(test_config())
        .max_size(1)
        .wait_timeout(Some(Duration::from_millis(50)))
        .runtime(Runtime::Tokio1)
        .build()
        .unwrap();
    let db = Database::new(pool.clone());
    let _only_connection = pool.get().await.unwrap();

    let error = db.select(()).from(backends).all().await.unwrap_err();

    assert!(
        matches!(error, Error::Pool(PoolError::Timeout(TimeoutType::Wait))),
        "{error:?}"
    );
}

/// Drops `work` after 100 ms, as an HTTP timeout does.
async fn drop_after_100_ms(work: impl Future) {
    let result = tokio::time::timeout(Duration::from_millis(100), work).await;
    assert!(result.is_err(), "the work is still running");
}

/// A pool of one connection, which is open already: connecting can take longer
/// than the 100 ms of [`drop_after_100_ms`].
async fn connected_pool_of_one() -> Database {
    let pool = pool_builder(test_config())
        .max_size(1)
        .build()
        .expect("the pool settings are valid");
    let _connection = pool.get().await.expect("Postgres is running");
    Database::new(pool.clone())
}

/// Fails when the query has to wait for `pg_sleep(30)` on its connection.
async fn assert_next_query_does_not_wait(db: Database) {
    let next_query = tokio::time::timeout(Duration::from_secs(5), slow_backend_pid(db)).await;
    assert!(next_query.is_ok(), "the next query waits for the old one");
}

/// How many connections named `application_name` are inside `pg_sleep`.
async fn sleeping_connections(observer: &Database, application_name: &str) -> i64 {
    let count = sql!(
        "select count(*) from pg_stat_activity where application_name = {} and wait_event = 'PgSleep'",
        application_name
    );
    let (sleeping,): (i64,) = observer
        .execute(count)
        .rows()
        .one()
        .await
        .expect("the count is one row");
    sleeping
}

#[tokio::test]
async fn the_next_query_does_not_wait_for_a_dropped_one() {
    let db = connected_pool_of_one().await;

    drop_after_100_ms(db.execute_raw("select pg_sleep(30)", &[])).await;
    assert_next_query_does_not_wait(db.clone()).await;

    drop_after_100_ms(db.query_raw::<Backend>("select 1 from pg_sleep(30)", &[])).await;
    assert_next_query_does_not_wait(db).await;
}

#[tokio::test]
async fn the_next_query_does_not_wait_for_a_transaction_dropped_during_a_query() {
    let db = connected_pool_of_one().await;

    drop_after_100_ms(db.transaction(async |tx| tx.execute_raw("select pg_sleep(30)", &[]).await))
        .await;

    assert_next_query_does_not_wait(db).await;
}

/// The docs of `Transaction` say so.
#[tokio::test]
async fn a_transaction_goes_on_after_a_dropped_query() {
    let db = connected_pool_of_one().await;

    let tx = db.begin().await.unwrap();
    drop_after_100_ms(tx.execute_raw("select pg_sleep(0.3)", &[])).await;
    let one: (i32,) = tx.execute(sql!("select 1")).rows().one().await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(one, (1,));
}

/// The docs of `Database::new` recommend the setting.
#[tokio::test]
async fn postgres_stops_a_dropped_query_when_it_checks_the_connection() {
    let name = "mizzle_dropped_query";
    let mut config = test_config();
    config.application_name(name);
    config.options("-c client_connection_check_interval=100ms");
    let pool = pool_builder(config).build().unwrap();
    let db = Database::new(pool);
    let observer = Database::new(pool_builder(test_config()).build().unwrap());

    let mut query = Box::pin(db.execute_raw("select pg_sleep(30)", &[]));
    while sleeping_connections(&observer, name).await == 0 {
        drop_after_100_ms(query.as_mut()).await;
    }
    drop(query);

    let stopped = tokio::time::timeout(Duration::from_secs(5), async {
        while sleeping_connections(&observer, name).await > 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(stopped.is_ok(), "the statement still runs in Postgres");
}

/// Postgres still sends the rows after the one that does not decode.
#[tokio::test]
async fn the_next_query_does_not_wait_for_rows_after_a_decode_error() {
    let db = connected_pool_of_one().await;
    let connection = slow_backend_pid(db.clone()).await;

    // The long texts make Postgres send the first rows before it sleeps.
    let rows = sql!(
        "select null::integer as pid, \
         repeat('x', 9000) || pg_sleep(case when n = 4 then 2 else 0 end)::text \
         from generate_series(1, 4) as n"
    );
    let error = db.execute(rows).rows::<Backend>().await.unwrap_err();
    assert!(matches!(error, Error::Decode(_)), "{error:?}");

    let next_query = tokio::time::timeout(Duration::from_secs(1), slow_backend_pid(db)).await;
    assert_eq!(next_query, Ok(connection));
}

#[tokio::test]
async fn debug_does_not_show_the_settings_of_the_pool() {
    let db = Database::new(pool_builder(test_config()).build().unwrap());
    assert_eq!(format!("{db:?}"), "Database { .. }");
}

#[tokio::test]
async fn an_error_after_a_decode_error_does_not_hide_it() {
    let db = connected_pool_of_one().await;
    // The long texts make Postgres send the first rows before the division fails.
    let rows = sql!(
        "select null::integer as pid, repeat('x', 9000) || 1 / (4 - n) \
         from generate_series(1, 4) as n"
    );
    let error = db.execute(rows).rows::<Backend>().await.unwrap_err();
    assert!(matches!(error, Error::Decode(_)), "{error:?}");
}
