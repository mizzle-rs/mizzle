//! Row locks on Postgres: what `for_` does to a second transaction.
//!
//! Two transactions need two connections, which cannot share a temporary
//! table. So each test has a schema of its own, which the next run replaces.

#![expect(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers fail the test loudly"
)]

mod common;

use common::{pool_builder, test_config};
use mizzle::prelude::*;
use mizzle_postgres::Database;

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    city_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "cities")]
struct City {
    #[column(primary_key)]
    id: i32,
}

/// Connects to the new schema `schema`, which holds users 1 and 2 in city 1.
async fn connect(schema: &str) -> Database {
    let mut config = test_config();
    // The timeout fails a test that would wait for a lock forever.
    config.options(format!("-c search_path={schema} -c lock_timeout=5s"));
    let pool = pool_builder(config)
        .max_size(2)
        .build()
        .expect("the pool settings are valid");
    let client = pool
        .get()
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    client
        .batch_execute(&format!(
            "drop schema if exists {schema} cascade;
            create schema {schema};
            create table cities (id integer primary key);
            create table users (id integer primary key, city_id integer);
            insert into cities values (1);
            insert into users values (1, 1), (2, 1);"
        ))
        .await
        .expect("setup SQL runs");
    Database::new(pool)
}

/// The first user that no other transaction has locked.
async fn claim_user<D: Session>(tx: &D) -> Option<i32> {
    let user = tx
        .select(())
        .from(users)
        .order_by(users.id)
        .limit(1)
        .for_(RowLock::update().skip_locked())
        .optional()
        .await
        .unwrap();
    user.map(|user| user.id)
}

/// How rct's outbox relays share the work: each claims rows no other holds.
#[tokio::test]
async fn skip_locked_leaves_out_rows_that_another_transaction_holds() {
    let db = connect("row_lock_skip_locked").await;
    let (first, second) = (db.begin().await.unwrap(), db.begin().await.unwrap());

    let claimed_first = claim_user(&first).await;
    let claimed_second = claim_user(&second).await;
    first.commit().await.unwrap();
    let after_commit = claim_user(&second).await;

    assert_eq!(claimed_first, Some(1));
    assert_eq!(claimed_second, Some(2));
    assert_eq!(after_commit, Some(1));
}

#[tokio::test]
async fn no_wait_fails_on_a_locked_row_and_of_locks_only_its_table() {
    let db = connect("row_lock_no_wait").await;
    let (first, second) = (db.begin().await.unwrap(), db.begin().await.unwrap());

    // Without `of`, Postgres refuses to lock the outer-joined table.
    let locked: Vec<(User, Option<City>)> = first
        .select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .for_(RowLock::update().of(users))
        .all()
        .await
        .unwrap();
    let free_cities = second
        .select(())
        .from(cities)
        .for_(RowLock::update().no_wait())
        .all()
        .await
        .unwrap();
    let error = second
        .select(())
        .from(users)
        .for_(RowLock::share().no_wait())
        .all()
        .await
        .unwrap_err();

    assert_eq!(locked.len(), 2);
    assert_eq!(free_cities, [City { id: 1 }]);
    // Not the message of `lock_timeout`, which has the same error code.
    assert!(
        error
            .to_string()
            .contains(r#"could not obtain lock on row in relation "users""#),
        "{error}"
    );
}
