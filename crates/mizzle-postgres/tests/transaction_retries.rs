//! `transaction_with_retries` on Postgres: which failures run the transaction
//! again, and which do not. The first tests raise the error of a conflict
//! themselves, as Drizzle's do. The others make two transactions conflict.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use std::cell::{Cell, RefCell};
use std::time::Duration;

use common::{connect, pool_builder, postgres_error, test_config};
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error, Transaction, TransactionOptions};

#[derive(Debug, PartialEq, Table)]
#[table(name = "accounts")]
struct Account {
    #[column(primary_key)]
    id: i32,
    balance: i32,
}

const CREATE_ACCOUNTS: &str = "create temporary table accounts (
    id integer primary key, balance integer not null)";

/// Counts the runs. `work` can only change something outside through a cell.
#[derive(Default)]
struct Runs(Cell<u32>);

impl Runs {
    /// Begins a run, and returns its number, from 1.
    fn begin(&self) -> u32 {
        self.0.set(self.0.get() + 1);
        self.0.get()
    }

    fn count(&self) -> u32 {
        self.0.get()
    }
}

/// Fails as a query does when Postgres finds a conflict with another transaction.
async fn raise(tx: &Transaction, code: &SqlState) -> Result<(), Error> {
    let code = code.code();
    let sql = format!("do $$ begin raise exception 'conflict' using errcode = '{code}'; end $$");
    tx.execute_raw(&sql, &[]).await?;
    Ok(())
}

async fn add_to_balance<D: Session>(db: &D, id: i32, amount: i32) -> Result<u64, D::Error> {
    db.update(accounts)
        .set(accounts.balance, sql!("{} + {}", accounts.balance, amount))
        .where_(eq(accounts.id, id))
        .await
}

async fn balances(db: &Database) -> Vec<(i32, i32)> {
    let query = db.select((accounts.id, accounts.balance)).from(accounts);
    query.order_by(accounts.id).all().await.unwrap()
}

// integration-tests/tests/dsql/common-pt2.ts:6394
#[tokio::test]
async fn transaction_with_occ_retries_conflict_resolved() {
    let db = connect(CREATE_ACCOUNTS).await;

    let runs = Runs::default();
    let result: Result<&str, Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            let run = runs.begin();
            // The same key in each attempt: a failed one must be rolled back.
            let account = Account {
                id: 1,
                balance: 100,
            };
            tx.insert(accounts).values(&account).await?;
            match run {
                1 => raise(tx, &SqlState::T_R_SERIALIZATION_FAILURE).await?,
                2 => raise(tx, &SqlState::T_R_DEADLOCK_DETECTED).await?,
                _ => {}
            }
            Ok("done")
        })
        .await;

    assert_eq!(result.unwrap(), "done");
    assert_eq!(runs.count(), 3);
    assert_eq!(balances(&db).await, [(1, 100)]);
}

// integration-tests/tests/dsql/common-pt2.ts:6417
#[tokio::test]
async fn transaction_with_occ_retries_retries_exhausted() {
    let db = connect("").await;

    let runs = Runs::default();
    let result: Result<(), Error> = db
        .transaction_with_retries(TransactionOptions::new(), 2, async |tx| {
            runs.begin();
            raise(tx, &SqlState::T_R_SERIALIZATION_FAILURE).await
        })
        .await;

    let error = postgres_error(result.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::T_R_SERIALIZATION_FAILURE));
    assert_eq!(runs.count(), 3);
    // The last attempt left no failed transaction on the only connection.
    db.execute(sql!("select 1")).await.unwrap();
}

// integration-tests/tests/dsql/common-pt2.ts:6427
#[tokio::test]
async fn transaction_with_occ_retries_disabled() {
    let db = connect("").await;
    let options = TransactionOptions::new;

    let runs = Runs::default();
    let work = async |tx: &mut Transaction| {
        runs.begin();
        raise(tx, &SqlState::T_R_SERIALIZATION_FAILURE).await
    };
    db.transaction_with_retries(options(), 0, work)
        .await
        .unwrap_err();
    db.transaction_with(options(), work).await.unwrap_err();
    db.transaction(work).await.unwrap_err();

    assert_eq!(runs.count(), 3, "one run for each call");
}

// integration-tests/tests/dsql/common-pt2.ts:6454
#[tokio::test]
async fn transaction_with_occ_retries_non_conflict_error() {
    let db = connect("").await;

    let runs = Runs::default();
    let result: Result<(), Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            runs.begin();
            raise(tx, &SqlState::UNIQUE_VIOLATION).await
        })
        .await;

    let error = postgres_error(result.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::UNIQUE_VIOLATION));
    assert_eq!(runs.count(), 1);
}

/// For a transaction from `begin`, which the caller runs again.
#[tokio::test]
async fn an_error_says_whether_it_is_a_conflict() {
    let db = connect("").await;

    for (code, is_conflict) in [
        (&SqlState::T_R_SERIALIZATION_FAILURE, true),
        (&SqlState::T_R_DEADLOCK_DETECTED, true),
        (&SqlState::UNIQUE_VIOLATION, false),
    ] {
        let tx = db.begin().await.unwrap();
        let error = raise(&tx, code).await.unwrap_err();
        assert_eq!(error.is_conflict(), is_conflict, "{error}");
    }
}

/// An error type that does not keep the cause, as a use case may have.
#[derive(Debug)]
struct StorageFailed;

impl From<Error> for StorageFailed {
    fn from(_: Error) -> Self {
        Self
    }
}

#[tokio::test]
async fn a_conflict_is_found_when_the_error_of_the_caller_hides_it() {
    let db = connect("").await;

    let runs = Runs::default();
    let result: Result<(), StorageFailed> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            let run = runs.begin();
            if run == 1 {
                raise(tx, &SqlState::T_R_SERIALIZATION_FAILURE).await?;
            }
            Ok(())
        })
        .await;

    result.unwrap();
    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn a_conflict_in_a_nested_transaction_runs_the_whole_transaction_again() {
    let db = connect("").await;

    let runs = Runs::default();
    let result: Result<(), Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            let run = runs.begin();
            if run == 1 {
                tx.transaction(async |nested| {
                    raise(nested, &SqlState::T_R_DEADLOCK_DETECTED).await
                })
                .await?;
            }
            Ok(())
        })
        .await;

    result.unwrap();
    assert_eq!(runs.count(), 2);
}

#[tokio::test]
async fn a_conflict_that_the_closure_ignores_is_not_run_again() {
    let db = connect("").await;

    let runs = Runs::default();
    let result: Result<(), Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            runs.begin();
            let _ = raise(tx, &SqlState::T_R_SERIALIZATION_FAILURE).await;
            Ok(())
        })
        .await;

    let error = postgres_error(result.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::IN_FAILED_SQL_TRANSACTION));
    assert_eq!(runs.count(), 1);
}

#[tokio::test]
async fn a_conflict_while_a_stream_is_read_runs_the_transaction_again() {
    let db = connect(
        "create function pg_temp.conflict_at_3(number integer) returns integer
        language plpgsql as $$ begin
            if number = 3 then
                raise exception 'conflict' using errcode = 'serialization_failure';
            end if;
            return number;
        end $$",
    )
    .await;

    let runs = Runs::default();
    let result: Result<i32, Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            let run = runs.begin();
            // The first attempt reads up to the conflict, the second one stops before it.
            let last = if run == 1 { 3 } else { 2 };
            let numbers = sql!(
                "select pg_temp.conflict_at_3(n) from generate_series(1, {}) n",
                last
            );
            let mut rows = tx.execute(numbers).rows::<(i32,)>().stream().await?;
            let mut sum = 0;
            while let Some((number,)) = rows.try_next().await? {
                sum += number;
            }
            Ok(sum)
        })
        .await;

    assert_eq!(result.unwrap(), 3);
    assert_eq!(runs.count(), 2);
}

/// When the connection breaks during the commit, the writes may be saved. A
/// second run could then save them twice, also after an earlier conflict that
/// the caller handled.
#[tokio::test]
async fn a_commit_without_an_answer_is_not_run_again() {
    let db = connect("").await;

    let runs = Runs::default();
    let result: Result<(), Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            runs.begin();
            let handled = tx
                .transaction(async |nested| raise(nested, &SqlState::T_R_DEADLOCK_DETECTED).await)
                .await;
            assert!(handled.is_err());
            let _ = tx
                .execute_raw("select pg_terminate_backend(pg_backend_pid())", &[])
                .await;
            Ok(())
        })
        .await;

    assert!(matches!(result, Err(Error::Postgres(_))), "{result:?}");
    assert_eq!(runs.count(), 1);
}

#[tokio::test]
async fn it_runs_inside_tokio_spawn() {
    let db = connect(CREATE_ACCOUNTS).await;

    let task_db = db.clone();
    let account = Account {
        id: 1,
        balance: 100,
    };
    tokio::spawn(async move {
        task_db
            .transaction_with_retries(TransactionOptions::serializable(), 3, async |tx| {
                tx.insert(accounts).values(&account).await
            })
            .await
    })
    .await
    .unwrap()
    .unwrap();

    assert_eq!(balances(&db).await, [(1, 100)]);
}

/// Two databases with one connection each, for transactions that conflict. They
/// share the accounts 1 and 2 in `schema`, because no other connection sees a
/// temporary table. The test ends with [`drop_schema`].
async fn connect_two(schema: &str) -> (Database, Database) {
    connect(&format!(
        "drop schema if exists {schema} cascade;
        create schema {schema};
        create table {schema}.accounts (id integer primary key, balance integer not null);
        insert into {schema}.accounts values (1, 100), (2, 100);"
    ))
    .await;
    let connect_to_schema = || {
        let mut config = test_config();
        config.options(format!("-c search_path={schema}"));
        Database::new(pool_builder(config).max_size(1).build().unwrap())
    };
    (connect_to_schema(), connect_to_schema())
}

async fn drop_schema(schema: &str) {
    connect(&format!("drop schema {schema} cascade")).await;
}

#[tokio::test]
async fn an_update_that_conflicts_sees_the_new_data_in_its_second_run() {
    let schema = "retries_after_an_update";
    let (db, other) = connect_two(schema).await;

    let seen = RefCell::new(Vec::new());
    let options = TransactionOptions::repeatable_read();
    let result: Result<(), Error> = db
        .transaction_with_retries(options, 3, async |tx| {
            let account = tx.select(()).from(accounts).where_(eq(accounts.id, 1));
            let balance = account.one().await?.balance;
            seen.borrow_mut().push(balance);
            if balance == 100 {
                add_to_balance(&other, 1, 50).await?;
            }
            let update = tx.update(accounts).set(accounts.balance, balance + 1);
            update.where_(eq(accounts.id, 1)).await?;
            Ok(())
        })
        .await;

    let saved = balances(&db).await;
    drop_schema(schema).await;
    result.unwrap();
    assert_eq!(seen.into_inner(), [100, 150]);
    assert_eq!(saved, [(1, 151), (2, 100)]);
}

/// Each transaction reads both accounts and writes one of them. Postgres finds
/// this conflict when the second one commits.
#[tokio::test]
async fn a_conflict_found_by_the_commit_runs_the_transaction_again() {
    let schema = "retries_after_a_commit";
    let (db, other) = connect_two(schema).await;
    let total = async |tx: &mut Transaction| -> Result<i32, Error> {
        let rows = tx.select(()).from(accounts).all().await?;
        Ok(rows.iter().map(|account| account.balance).sum())
    };

    let finished_runs = RefCell::new(Vec::new());
    let serializable = TransactionOptions::serializable;
    let result: Result<(), Error> = db
        .transaction_with_retries(serializable(), 3, async |tx| {
            let seen = total(tx).await?;
            add_to_balance(tx, 1, -10).await?;
            if seen == 200 {
                other
                    .transaction_with(serializable(), async |other_tx| {
                        total(other_tx).await?;
                        add_to_balance(other_tx, 2, -20).await
                    })
                    .await?;
            }
            finished_runs.borrow_mut().push(seen);
            Ok(())
        })
        .await;

    let saved = balances(&db).await;
    drop_schema(schema).await;
    result.unwrap();
    assert_eq!(finished_runs.into_inner(), [200, 180]);
    assert_eq!(saved, [(1, 90), (2, 80)]);
}

#[tokio::test]
async fn a_deadlock_runs_the_transaction_again() {
    let schema = "retries_after_a_deadlock";
    let (db, other) = connect_two(schema).await;

    let other_tx = other.begin().await.unwrap();
    // Only the first transaction looks for a deadlock, so it is the one that fails.
    let wait_long = sql!("set local deadlock_timeout = '1min'");
    other_tx.execute(wait_long).await.unwrap();
    let backend = other_tx.execute(sql!("select pg_backend_pid()"));
    let (other_backend,): (i32,) = backend.rows().one().await.unwrap();
    add_to_balance(&other_tx, 2, 5).await.unwrap();

    let runs = Runs::default();
    let other_tx = Cell::new(Some(other_tx));
    let other_task = Cell::new(None);
    let result: Result<u64, Error> = db
        .transaction_with_retries(TransactionOptions::new(), 3, async |tx| {
            runs.begin();
            tx.execute(sql!("set local deadlock_timeout = '10ms'"))
                .await?;
            add_to_balance(tx, 1, 1).await?;
            if let Some(other_tx) = other_tx.take() {
                other_task.set(Some(tokio::spawn(async move {
                    add_to_balance(&other_tx, 1, 5).await?;
                    other_tx.commit().await
                })));
                wait_until_blocked(tx, other_backend).await?;
            }
            add_to_balance(tx, 2, 1).await
        })
        .await;
    let other_result = other_task.into_inner().unwrap().await.unwrap();

    let saved = balances(&db).await;
    drop_schema(schema).await;
    result.unwrap();
    other_result.unwrap();
    assert_eq!(runs.count(), 2);
    assert_eq!(saved, [(1, 106), (2, 106)]);
}

/// Waits until the connection `backend` waits for a lock.
async fn wait_until_blocked(tx: &Transaction, backend: i32) -> Result<(), Error> {
    loop {
        let blocked = sql!("select cardinality(pg_blocking_pids({})) > 0", backend);
        let (blocked,): (bool,) = tx.execute(blocked).rows().one().await?;
        if blocked {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}
