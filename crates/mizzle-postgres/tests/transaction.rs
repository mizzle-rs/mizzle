//! Transactions on Postgres: the closure form, the value from `begin()`, and
//! savepoints. Setup and isolation are described in `common/mod.rs`: the pool
//! has one connection, so a transaction left open would show up in the next
//! query.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use std::cell::Cell;
use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use common::connect;
use futures_util::FutureExt;
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error, Transaction};

#[derive(Debug, PartialEq, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    balance: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "products")]
struct Product {
    #[column(primary_key)]
    id: i32,
    price: i32,
    stock: i32,
}

const CREATE_USERS: &str = "create temporary table users (
    id serial not null primary key, balance integer not null)";

const CREATE_USERS_AND_PRODUCTS: &str = "
    create temporary table users (
        id serial not null primary key, balance integer not null);
    create temporary table products (
        id serial not null primary key, price integer not null, stock integer not null);
    insert into users (balance) values (100);
    insert into products (price, stock) values (10, 10);";

/// Why a use case failed: its own reason, or the database's.
#[derive(Debug)]
enum UseCaseError {
    Refused,
    Database(Error),
}

impl From<Error> for UseCaseError {
    fn from(error: Error) -> Self {
        Self::Database(error)
    }
}

/// A repository method that runs on a pool and in a transaction (#34).
async fn add_user<D: Session>(db: &D, id: i32, balance: i32) -> Result<u64, D::Error> {
    db.insert(users).values(&User { id, balance }).await
}

async fn balances(db: &Database) -> Vec<(i32, i32)> {
    let rows = db
        .select(())
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    rows.iter().map(|user| (user.id, user.balance)).collect()
}

fn sql_state(error: &Error) -> Option<&SqlState> {
    match error {
        Error::Postgres(error) => error.code(),
        _ => None,
    }
}

/// Postgres accepts `savepoint` only inside a transaction.
async fn assert_no_open_transaction(db: &Database) {
    let error = db.execute_raw("savepoint probe", &[]).await.unwrap_err();
    assert_eq!(
        sql_state(&error),
        Some(&SqlState::NO_ACTIVE_SQL_TRANSACTION),
        "{error:?}"
    );
}

// awsdatapi.test.ts:1024
#[tokio::test]
async fn transaction() {
    let db = connect(CREATE_USERS_AND_PRODUCTS).await;

    db.transaction(async |tx| {
        tx.update(users)
            .set(users.balance, 90)
            .where_(eq(users.id, 1))
            .await?;
        tx.update(products)
            .set(products.stock, 9)
            .where_(eq(products.id, 1))
            .await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();

    assert_no_open_transaction(&db).await;
    assert_eq!(balances(&db).await, [(1, 90)]);
    let stock = db.select(()).from(products).all().await.unwrap();
    assert_eq!(
        stock,
        [Product {
            id: 1,
            price: 10,
            stock: 9
        }]
    );
}

// awsdatapi.test.ts:1075
#[tokio::test]
async fn transaction_rollback() {
    let db = connect(CREATE_USERS).await;

    let result: Result<(), UseCaseError> = db
        .transaction(async |tx| {
            add_user(tx, 1, 100).await?;
            Err(UseCaseError::Refused)
        })
        .await;

    assert!(matches!(result, Err(UseCaseError::Refused)), "{result:?}");
    assert_no_open_transaction(&db).await;
    assert_eq!(balances(&db).await, []);
}

#[tokio::test]
async fn a_failed_query_reaches_the_caller_in_its_own_error_type() {
    let db = connect(CREATE_USERS).await;

    let result: Result<u64, UseCaseError> = db
        .transaction(async |tx| {
            add_user(tx, 1, 100).await?;
            Ok(add_user(tx, 1, 200).await?)
        })
        .await;

    let Err(UseCaseError::Database(error)) = result else {
        panic!("{result:?}");
    };
    assert_eq!(sql_state(&error), Some(&SqlState::UNIQUE_VIOLATION));
    assert_eq!(balances(&db).await, []);
}

// awsdatapi.test.ts:1101
#[tokio::test]
async fn nested_transaction() {
    let db = connect(CREATE_USERS).await;

    db.transaction(async |tx| {
        add_user(tx, 1, 100).await?;
        tx.transaction(async |nested| nested.update(users).set(users.balance, 200).await)
            .await
    })
    .await
    .unwrap();

    assert_eq!(balances(&db).await, [(1, 200)]);
}

// drizzle-orm/type-tests/pg/result-parity.ts:384
#[tokio::test]
async fn a_nested_transaction_returns_what_its_body_returns() {
    let db = connect(CREATE_USERS).await;
    add_user(&db, 1, 100).await.unwrap();

    let ids: Result<Vec<(i32,)>, Error> = db
        .transaction(async |tx| {
            tx.transaction(async |nested| nested.select((users.id,)).from(users).all().await)
                .await
        })
        .await;

    assert_eq!(ids.unwrap(), [(1,)]);
}

// awsdatapi.test.ts:1128
#[tokio::test]
async fn nested_transaction_rollback() {
    let db = connect(CREATE_USERS).await;

    db.transaction(async |tx| {
        add_user(tx, 1, 100).await?;
        let nested: Result<(), UseCaseError> = tx
            .transaction(async |nested| {
                nested.update(users).set(users.balance, 200).await?;
                Err(UseCaseError::Refused)
            })
            .await;
        assert!(matches!(nested, Err(UseCaseError::Refused)), "{nested:?}");
        Ok::<_, Error>(())
    })
    .await
    .unwrap();

    assert_eq!(balances(&db).await, [(1, 100)]);
}

// node-postgres.test.ts:670
#[tokio::test]
async fn transaction_rejects_when_pooled_connection_is_dropped() {
    let db = connect("").await;

    let result = db
        .transaction(async |tx| {
            // Fails, because Postgres closes the connection that runs it.
            let _ = tx
                .execute_raw("select pg_terminate_backend(pg_backend_pid())", &[])
                .await;
            Ok::<_, Error>(())
        })
        .await;

    assert!(matches!(result, Err(Error::Postgres(_))), "{result:?}");
    // The pool replaces the broken connection.
    db.execute_raw("select 1", &[]).await.unwrap();
}

#[tokio::test]
async fn a_failed_statement_in_a_nested_transaction_leaves_the_outer_one_usable() {
    let db = connect(CREATE_USERS).await;

    let mut tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    let duplicate = tx
        .transaction(async |nested| add_user(nested, 1, 200).await)
        .await
        .unwrap_err();
    add_user(&tx, 2, 300).await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(sql_state(&duplicate), Some(&SqlState::UNIQUE_VIOLATION));
    assert_eq!(balances(&db).await, [(1, 100), (2, 300)]);
}

#[tokio::test]
async fn a_nested_rollback_undoes_only_the_innermost_transaction() {
    let db = connect(CREATE_USERS).await;

    db.transaction(async |tx| {
        tx.transaction(async |middle| {
            add_user(middle, 1, 100).await?;
            let inner: Result<(), UseCaseError> = middle
                .transaction(async |inner| {
                    add_user(inner, 2, 200).await?;
                    Err(UseCaseError::Refused)
                })
                .await;
            assert!(inner.is_err());
            add_user(middle, 3, 300).await
        })
        .await
    })
    .await
    .unwrap();

    assert_eq!(balances(&db).await, [(1, 100), (3, 300)]);
}

/// A nested transaction that cannot start must not roll back to the savepoint
/// of an earlier one: that would revive the failed transaction without the
/// writes made in between.
#[tokio::test]
async fn a_nested_transaction_does_not_revive_a_failed_outer_one() {
    let db = connect(CREATE_USERS).await;

    let mut tx = db.begin().await.unwrap();
    let refused: Result<(), UseCaseError> =
        tx.transaction(async |_| Err(UseCaseError::Refused)).await;
    add_user(&tx, 1, 100).await.unwrap();
    let _ignored = add_user(&tx, 1, 200).await;
    let not_started = tx
        .transaction(async |nested| add_user(nested, 2, 300).await)
        .await;
    let committed = tx.commit().await;

    assert!(refused.is_err());
    assert!(not_started.is_err());
    assert!(committed.is_err());
    assert_eq!(balances(&db).await, []);
}

#[tokio::test]
async fn a_nested_transaction_cancelled_halfway_is_rolled_back() {
    let db = connect(CREATE_USERS).await;

    let mut tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    let cancelled = tokio::time::timeout(
        Duration::from_millis(200),
        tx.transaction(async |nested| {
            add_user(nested, 2, 200).await?;
            std::future::pending::<Result<(), Error>>().await
        }),
    )
    .await;
    tx.commit().await.unwrap();

    assert!(cancelled.is_err());
    assert_eq!(balances(&db).await, [(1, 100)]);
}

/// Postgres may have ended the nested transaction already, so its writes can no
/// longer be undone alone. The outer transaction must then not save them.
#[tokio::test]
async fn a_nested_transaction_cancelled_while_it_ends_fails_the_outer_one() {
    let db = connect(CREATE_USERS).await;

    let mut tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    let work_is_done = Cell::new(false);
    let mut nested = Box::pin(tx.transaction(async |nested| {
        add_user(nested, 2, 200).await?;
        work_is_done.set(true);
        Ok::<_, Error>(())
    }));
    // The poll that finishes the work also sends `release savepoint`.
    poll_fn(|context| {
        assert!(nested.as_mut().poll(context).is_pending());
        if work_is_done.get() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    drop(nested);
    let error = tx.commit().await.unwrap_err();

    assert_eq!(
        sql_state(&error),
        Some(&SqlState::IN_FAILED_SQL_TRANSACTION)
    );
    assert_eq!(balances(&db).await, []);
}

#[tokio::test]
async fn a_begun_transaction_saves_its_writes_on_commit() {
    let db = connect(CREATE_USERS).await;

    let tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    tx.commit().await.unwrap();

    assert_no_open_transaction(&db).await;
    assert_eq!(balances(&db).await, [(1, 100)]);
}

#[tokio::test]
async fn an_explicit_rollback_undoes_the_writes() {
    let db = connect(CREATE_USERS).await;

    let tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    tx.rollback().await.unwrap();

    assert_no_open_transaction(&db).await;
    assert_eq!(balances(&db).await, []);
}

#[tokio::test]
async fn dropping_a_transaction_rolls_it_back_before_the_next_query() {
    let db = connect(CREATE_USERS).await;

    let tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    drop(tx);

    // The temporary table is still there, so this is the same connection.
    assert_no_open_transaction(&db).await;
    assert_eq!(balances(&db).await, []);
}

#[tokio::test]
async fn a_begin_cancelled_before_postgres_answers_leaves_no_open_transaction() {
    let db = connect("").await;

    // One poll sends `begin`, and the future is dropped before the answer.
    let unfinished = db.begin().now_or_never();

    assert!(unfinished.is_none());
    assert_no_open_transaction(&db).await;
}

/// The docs of `commit` warn about this.
#[tokio::test]
async fn a_commit_cancelled_before_postgres_answers_can_still_save() {
    let db = connect(CREATE_USERS).await;

    let tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    // One poll sends `commit`, and the future is dropped before the answer.
    let unfinished = tx.commit().now_or_never();

    assert!(unfinished.is_none());
    assert_eq!(balances(&db).await, [(1, 100)]);
}

/// Postgres answers `commit` in a failed transaction with a rollback and no
/// error. The caller must not take that for success.
#[tokio::test]
async fn committing_after_an_ignored_error_is_an_error() {
    let db = connect(CREATE_USERS).await;

    let tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    let _ignored = add_user(&tx, 1, 200).await;
    let error = tx.commit().await.unwrap_err();

    assert_eq!(
        sql_state(&error),
        Some(&SqlState::IN_FAILED_SQL_TRANSACTION)
    );
    assert_no_open_transaction(&db).await;
    assert_eq!(balances(&db).await, []);
}

type CommitFuture = Pin<Box<dyn Future<Output = Result<(), Error>> + Send>>;

/// The transaction port of rct, which its use cases hold as a trait object.
trait UnitOfWork: Send {
    fn commit(self: Box<Self>) -> CommitFuture;
}

impl UnitOfWork for Transaction {
    fn commit(self: Box<Self>) -> CommitFuture {
        Box::pin(Transaction::commit(*self))
    }
}

#[tokio::test]
async fn a_boxed_transaction_moves_into_a_spawned_task() {
    let db = connect(CREATE_USERS).await;

    let tx = db.begin().await.unwrap();
    add_user(&tx, 1, 100).await.unwrap();
    let boxed: Box<dyn UnitOfWork + Send> = Box::new(tx);
    tokio::spawn(async move { boxed.commit().await })
        .await
        .unwrap()
        .unwrap();

    assert_eq!(balances(&db).await, [(1, 100)]);
}

#[tokio::test]
async fn the_closure_form_runs_inside_tokio_spawn() {
    let db = connect(CREATE_USERS).await;

    let task_db = db.clone();
    let balance = 100;
    tokio::spawn(async move {
        task_db
            .transaction(async |tx| {
                add_user(tx, 1, balance).await?;
                tx.transaction(async |nested| add_user(nested, 2, balance).await)
                    .await
            })
            .await
    })
    .await
    .unwrap()
    .unwrap();

    assert_eq!(balances(&db).await, [(1, 100), (2, 100)]);
}
