//! `.stream()`: rows that are read one by one, and what a stream does to its
//! connection while it is open and when it is dropped half-read.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use std::time::Duration;

use common::{
    assert_postgres_error, connect, decode_error, pool_builder, postgres_error, test_config,
};
use futures_util::{FutureExt, TryStreamExt, stream};
use mizzle::prelude::*;
use mizzle::type_rules::SqlQuery;
use mizzle::{QueryError, RowStream};
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error, Transaction};

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    user_id: i32,
    title: String,
}

const THREE_USERS: &str = "
    create temporary table users (id integer primary key, name text not null);
    insert into users values (1, 'John'), (2, 'Jane'), (3, 'Joe');
";

/// 4 MB, which tokio-postgres gets in many network reads.
const MANY_USERS: &str = "
    create temporary table users (id integer primary key, name text not null);
    insert into users select id, repeat('x', 200) from generate_series(1, 20000) as id;
";

/// 50 MB in 5000 rows, more than the sockets hold, so Postgres waits for the reader.
fn large_result() -> Expr<(), SqlQuery> {
    sql!("select repeat('x', 10000) from generate_series(1, 5000)")
}

async fn read_all<R>(mut rows: RowStream<'_, R, Error>) -> Result<Vec<R>, Error> {
    let mut all = Vec::new();
    while let Some(row) = rows.try_next().await? {
        all.push(row);
    }
    Ok(all)
}

/// The Postgres process behind the only connection of the pool.
async fn backend_pid<D: Session>(db: &D) -> Result<i32, D::Error> {
    let query = sql!("select pg_backend_pid()");
    let (pid,) = db.execute(query).rows().one().await?;
    Ok(pid)
}

/// Fails when the query has to wait for the rows of a dropped stream.
async fn backend_pid_soon(db: &Database) -> i32 {
    let pid = tokio::time::timeout(Duration::from_secs(5), backend_pid(db)).await;
    pid.unwrap().unwrap()
}

#[track_caller]
fn assert_refused_by_open_stream<T>(result: Result<T, Error>) {
    let error = result.err().unwrap();
    assert!(
        matches!(error, Error::Query(QueryError::OpenStream)),
        "{error:?}"
    );
}

// Drizzle has `.iterator()` only for other databases:
// integration-tests/tests/mysql/mysql-common-3.ts:372
#[tokio::test]
async fn select_iterator() {
    let db = connect(MANY_USERS).await;

    let task_db = db.clone();
    let task = tokio::spawn(async move {
        let query = task_db.select(()).from(users).order_by(users.id);
        read_all(query.stream().await?).await
    });
    let streamed = task.await.unwrap().unwrap();

    let query = db.select(()).from(users).order_by(users.id);
    assert_eq!(streamed.len(), 20_000);
    assert!(streamed == query.all().await.unwrap());
}

// integration-tests/tests/mysql/mysql-common-3.ts:392
#[tokio::test]
async fn select_iterator_with_prepared_statement() {
    #[derive(Placeholders)]
    struct After {
        id: i32,
    }

    let db = connect(THREE_USERS).await;
    let after = select((users.name,))
        .from(users)
        .where_(gt(users.id, After::placeholders().id))
        .order_by(users.id)
        .prepare();
    let by_hand = db
        .execute(sql!("select name, id from {} where id = 1", users))
        .rows::<User>()
        .prepare();

    let names = read_all(after.stream(&db, After { id: 1 }).await.unwrap()).await;
    let john = read_all(by_hand.stream(&db, ()).await.unwrap()).await;

    assert_eq!(names.unwrap(), [("Jane".to_owned(),), ("Joe".to_owned(),)]);
    assert_eq!(john.unwrap()[0].name, "John");
}

#[tokio::test]
async fn a_stream_reads_joined_rows_as_a_query_does() {
    let db = connect(THREE_USERS).await;
    db.execute(sql!(
        "create temporary table posts as select 1 as user_id, 'Hello' as title"
    ))
    .await
    .unwrap();

    let query = db
        .select(())
        .from(users)
        .left_join(posts, eq(posts.user_id, users.id))
        .order_by(users.id)
        .limit(2);
    let rows = read_all(query.clone().stream().await.unwrap()).await;

    let rows = rows.unwrap();
    assert_eq!(rows[0].1.as_ref().unwrap().title, "Hello");
    assert_eq!(rows[1].1, None);
    assert_eq!(rows, query.all().await.unwrap());
}

/// The columns stand in another order than the fields.
#[tokio::test]
async fn a_stream_of_sql_reads_a_struct_by_name() {
    let db = connect(THREE_USERS).await;

    let query = sql!("select name, id from {} order by id", users);
    let rows = db.execute(query).rows::<User>().stream().await.unwrap();

    assert_eq!(read_all(rows).await.unwrap()[2].name, "Joe");
}

/// The docs of `RowStream` show it.
#[tokio::test]
async fn a_stream_becomes_a_stream_of_the_futures_crates() {
    let db = connect(THREE_USERS).await;

    let query = db.select((users.id,)).from(users).order_by(users.id);
    let mut rows = query.stream().await.unwrap();
    let rows = stream::poll_fn(move |cx| rows.poll_next(cx));

    let ids: Vec<i32> = rows.map_ok(|(id,)| id).try_collect().await.unwrap();
    assert_eq!(ids, [1, 2, 3]);
}

#[tokio::test]
async fn a_stream_without_rows_ends_at_once() {
    let db = connect(THREE_USERS).await;

    let query = db.select(()).from(users).where_(gt(users.id, 3));
    let mut rows = query.stream().await.unwrap();

    assert_eq!(rows.try_next().await.unwrap(), None);
    assert_eq!(rows.try_next().await.unwrap(), None);
}

#[tokio::test]
async fn a_stream_that_lacks_a_column_does_not_run() {
    let db = connect(THREE_USERS).await;

    let delete = sql!("delete from {} returning id", users);
    let result = db.execute(delete).rows::<(i32, String)>().stream().await;

    let error = result.err().unwrap();
    assert!(
        matches!(error, Error::Query(QueryError::TooFewColumns { .. })),
        "{error:?}"
    );
    assert_eq!(db.count(users).await.unwrap(), 3);
}

/// `all` would give only the error.
#[tokio::test]
async fn rows_arrive_before_a_later_row_fails() {
    let db = connect("").await;
    let pid = backend_pid(&db).await.unwrap();

    let query = sql!("select 100 / (3 - i) from generate_series(1, 5) as i");
    let mut rows = db.execute(query).rows::<(i32,)>().stream().await.unwrap();

    assert_eq!(rows.try_next().await.unwrap(), Some((50,)));
    assert_eq!(rows.try_next().await.unwrap(), Some((100,)));
    assert_postgres_error(rows.try_next().await.unwrap_err(), "division by zero");
    assert_eq!(rows.try_next().await.unwrap(), None);
    // The query is over, so its connection is free and still open.
    assert_eq!(backend_pid_soon(&db).await, pid);
}

#[tokio::test]
async fn a_stream_goes_on_after_a_row_that_does_not_decode() {
    let db = connect("").await;

    let query = sql!("select nullif(i, 2) from generate_series(1, 3) as i");
    let mut rows = db.execute(query).rows::<(i32,)>().stream().await.unwrap();

    assert_eq!(rows.try_next().await.unwrap(), Some((1,)));
    decode_error(rows.try_next().await.unwrap_err());
    assert_eq!(rows.try_next().await.unwrap(), Some((3,)));
    assert_eq!(rows.try_next().await.unwrap(), None);
}

#[tokio::test]
async fn the_end_of_a_stream_gives_the_connection_back() {
    let db = connect(THREE_USERS).await;
    let pid = backend_pid(&db).await.unwrap();

    let mut rows = db.select(()).from(users).stream().await.unwrap();
    while rows.try_next().await.unwrap().is_some() {}

    // `rows` still exists, and the pool has one connection.
    assert_eq!(backend_pid_soon(&db).await, pid);
    drop(rows);
}

/// The last row does not say that it is the last one.
#[tokio::test]
async fn a_stream_that_did_not_return_none_closes_its_connection() {
    let db = connect(THREE_USERS).await;
    let pid = backend_pid(&db).await.unwrap();

    let mut rows = db.select(()).from(users).limit(1).stream().await.unwrap();
    rows.try_next().await.unwrap().unwrap();
    drop(rows);

    assert_ne!(backend_pid_soon(&db).await, pid);
}

#[tokio::test]
async fn a_half_read_stream_closes_its_connection() {
    let db = connect("").await;
    let pid = backend_pid(&db).await.unwrap();

    let query = db.execute(large_result()).rows::<(String,)>();
    let mut rows = query.stream().await.unwrap();
    rows.try_next().await.unwrap().unwrap();
    drop(rows);

    assert_ne!(backend_pid_soon(&db).await, pid);
}

/// Postgres can be slow to prepare a query, for example behind a lock.
#[tokio::test]
async fn a_stream_that_was_dropped_while_postgres_prepares_it_closes_its_connection() {
    let db = connect("").await;
    let pid = backend_pid(&db).await.unwrap();

    // One poll sends the query, and the answer is not there yet.
    let started = db.execute(large_result()).rows::<(String,)>().stream();
    assert!(started.now_or_never().is_none());

    assert_ne!(backend_pid_soon(&db).await, pid);
}

/// Without the check they would wait forever: their answers come after the rows
/// of the stream, and nobody reads those.
#[tokio::test]
async fn a_transaction_refuses_a_query_beside_an_open_stream() {
    let db = connect(MANY_USERS).await;
    let tx = db.begin().await.unwrap();

    let mut rows = tx.select(()).from(users).stream().await.unwrap();
    rows.try_next().await.unwrap();

    assert_refused_by_open_stream(tx.count(users).await);
    assert_refused_by_open_stream(tx.delete(users).await);
    assert_refused_by_open_stream(tx.select(()).from(users).stream().await);

    while rows.try_next().await.unwrap().is_some() {}
    // `rows` still exists.
    assert_eq!(tx.count(users).await.unwrap(), 20_000);
    drop(rows);
    tx.commit().await.unwrap();
}

/// The count is prepared while the stream starts.
#[tokio::test]
async fn a_transaction_refuses_a_query_that_a_stream_overtakes() {
    let db = connect(MANY_USERS).await;
    let tx = db.begin().await.unwrap();
    let query = tx.select(()).from(users);
    drop(query.clone().stream().await.unwrap());

    let both = async { tokio::join!(tx.count(users).into_future(), query.stream()) };
    let (count, rows) = tokio::time::timeout(Duration::from_secs(5), both)
        .await
        .unwrap();

    assert_refused_by_open_stream(count);
    assert_eq!(read_all(rows.unwrap()).await.unwrap().len(), 20_000);
}

/// To prepare a query with a type that is new to the connection, tokio-postgres
/// sends more queries, and their answers would come after the rows of the stream.
#[tokio::test]
async fn a_transaction_refuses_a_query_with_a_new_type_that_a_stream_overtakes() {
    let db = connect("create type pg_temp.mood as enum ('happy')").await;
    let tx = db.begin().await.unwrap();
    let large = tx.execute(large_result()).rows::<(String,)>();
    drop(large.clone().stream().await.unwrap());

    let mood = tx.execute(sql!("select null::pg_temp.mood"));
    let mood = mood.rows::<(Option<String>,)>();
    let both = async { tokio::join!(mood.clone().into_future(), large.stream()) };
    let (refused, rows) = tokio::time::timeout(Duration::from_secs(5), both)
        .await
        .unwrap();

    assert_refused_by_open_stream(refused);
    assert_eq!(read_all(rows.unwrap()).await.unwrap().len(), 5000);
    // The refused query left nothing behind that breaks its next run.
    assert_eq!(mood.await.unwrap(), [(None,)]);
}

#[tokio::test]
async fn a_transaction_goes_on_after_a_half_read_stream() {
    let db = connect(MANY_USERS).await;

    let tx = db.begin().await.unwrap();
    let mut rows = tx.select(()).from(users).stream().await.unwrap();
    rows.try_next().await.unwrap();
    drop(rows);
    let deleted = tx.delete(users).where_(eq(users.id, 1)).await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(deleted, 1);
}

#[tokio::test]
async fn a_transaction_goes_on_after_a_stream_that_was_dropped_before_its_first_row() {
    let db = connect("").await;

    let tx = db.begin().await.unwrap();
    let slow = tx.execute(sql!("select 1 from pg_sleep(0.3)"));
    let started = slow.rows::<(i32,)>().stream();
    let started = tokio::time::timeout(Duration::from_millis(100), started).await;
    assert!(started.is_err(), "the query is still running");

    backend_pid(&tx).await.unwrap();
}

/// The docs of `Database::new` recommend the setting.
#[tokio::test]
async fn a_slow_reader_reaches_the_statement_timeout() {
    let mut config = test_config();
    config.options("-c statement_timeout=300ms");
    let db = Database::new(pool_builder(config).build().unwrap());

    let read_slowly = async |tx: &mut Transaction| {
        let query = tx.execute(large_result()).rows::<(String,)>();
        let mut rows = query.stream().await?;
        rows.try_next().await?;
        tokio::time::sleep(Duration::from_millis(600)).await;
        while rows.try_next().await?.is_some() {}
        Ok::<_, Error>(())
    };
    let stopped = db.transaction(read_slowly).await;
    let without_limit = db
        .transaction(async |tx| {
            tx.execute(sql!("set local statement_timeout = 0")).await?;
            read_slowly(tx).await
        })
        .await;

    let error = postgres_error(stopped.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::QUERY_CANCELED));
    without_limit.unwrap();
}
