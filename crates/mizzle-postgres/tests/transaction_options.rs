//! `TransactionOptions` on Postgres, beyond Drizzle's shared cases in
//! `common_pt2.rs`: every option reaches Postgres, and snapshots.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod common;

use common::{assert_postgres_error, connect};
use mizzle::prelude::*;
use mizzle_postgres::{Database, Error, TransactionOptions};

/// The isolation level, access mode and deferrable mode of a transaction that
/// begins with `options`.
async fn modes(db: &Database, options: TransactionOptions) -> (String, String, String) {
    let tx = db.begin_with(options).await.unwrap();
    let modes = sql!(
        "select current_setting('transaction_isolation'),
            current_setting('transaction_read_only'),
            current_setting('transaction_deferrable')"
    );
    tx.execute(modes).rows().one().await.unwrap()
}

fn text((level, read_only, deferrable): (&str, &str, &str)) -> (String, String, String) {
    (level.into(), read_only.into(), deferrable.into())
}

#[tokio::test]
async fn each_isolation_level_reaches_postgres() {
    let db = connect("").await;

    for (options, level) in [
        (TransactionOptions::read_uncommitted(), "read uncommitted"),
        (TransactionOptions::read_committed(), "read committed"),
        (TransactionOptions::repeatable_read(), "repeatable read"),
        (TransactionOptions::serializable(), "serializable"),
    ] {
        assert_eq!(modes(&db, options).await, text((level, "off", "off")));
    }
}

#[tokio::test]
async fn an_option_that_is_not_set_keeps_the_default_of_the_connection() {
    let db = connect(
        "set default_transaction_isolation = 'serializable';
        set default_transaction_read_only = on;
        set default_transaction_deferrable = on;",
    )
    .await;

    let unset = modes(&db, TransactionOptions::new()).await;
    let opposite = TransactionOptions::read_committed()
        .read_write()
        .not_deferrable();

    assert_eq!(unset, text(("serializable", "on", "on")));
    assert_eq!(
        modes(&db, opposite).await,
        text(("read committed", "off", "off"))
    );
}

#[tokio::test]
async fn the_options_end_with_their_transaction() {
    let db = connect("").await;

    let options = TransactionOptions::serializable().read_only().deferrable();
    db.begin_with(options)
        .await
        .unwrap()
        .commit()
        .await
        .unwrap();

    // The pool has one connection, so this is the same one.
    let next = modes(&db, TransactionOptions::new()).await;
    assert_eq!(next, text(("read committed", "off", "off")));
}

#[derive(Debug, PartialEq, Table)]
#[table(schema = "transaction_snapshot", name = "numbers")]
struct Number {
    id: i32,
}

// snapshot.ts:18, run by node-postgres.test.ts:656
#[tokio::test]
async fn transaction_snapshot_isolates_the_transaction() {
    // Two connections must see the table, so it cannot be a temporary one.
    let db = connect(
        "drop schema if exists transaction_snapshot cascade;
        create schema transaction_snapshot;
        create table transaction_snapshot.numbers (id integer);
        insert into transaction_snapshot.numbers values (1);",
    )
    .await;
    let peer = connect("").await;

    // Postgres gives a serializable transaction only the snapshot of another
    // serializable one.
    let exporting = peer
        .begin_with(TransactionOptions::serializable())
        .await
        .unwrap();
    let (snapshot,): (String,) = exporting
        .execute(sql!("select pg_export_snapshot()"))
        .rows()
        .one()
        .await
        .unwrap();
    db.insert(numbers).values(&Number { id: 2 }).await.unwrap();

    let ids = async |options| {
        db.transaction_with(options, async |tx| {
            let query = tx.select((numbers.id,)).from(numbers);
            query.order_by(numbers.id).all().await
        })
        .await
        .unwrap()
    };
    let repeatable_read = ids(TransactionOptions::repeatable_read_from(&snapshot)).await;
    let serializable = ids(TransactionOptions::serializable_from(&snapshot)).await;
    let without_snapshot = ids(TransactionOptions::repeatable_read()).await;

    db.execute(sql!("drop schema transaction_snapshot cascade"))
        .await
        .unwrap();
    assert_eq!(repeatable_read, [(1,)]);
    assert_eq!(serializable, [(1,)]);
    assert_eq!(without_snapshot, [(1,), (2,)]);
}

// snapshot.ts:54, run by node-postgres.test.ts:660
#[tokio::test]
async fn transaction_snapshot_rejects_a_malformed_id() {
    let db = connect("").await;

    let options = TransactionOptions::repeatable_read_from("not-a-snapshot");
    let result = db
        .transaction_with(options, async |_| Ok::<_, Error>(()))
        .await;

    assert_postgres_error(
        result.unwrap_err(),
        r#"invalid snapshot identifier: "not-a-snapshot""#,
    );
    // `begin` itself worked, so the failure must also end the transaction.
    db.execute(sql!("select 1")).await.unwrap();
}

// snapshot.ts:61, run by node-postgres.test.ts:664
#[tokio::test]
async fn transaction_snapshot_does_not_let_the_id_inject_sql() {
    let db = connect("create temporary table snapshot_injection (id integer)").await;

    // The backslash would end the quoted text early if only quotes were escaped.
    for snapshot in [
        "x'; drop table snapshot_injection; --",
        r"x\'; drop table snapshot_injection; --",
    ] {
        let options = TransactionOptions::repeatable_read_from(snapshot);
        let error = db.begin_with(options).await.unwrap_err();
        assert_postgres_error(
            error,
            &format!(r#"invalid snapshot identifier: "{snapshot}""#),
        );
    }

    let count = sql!("select count(*) from snapshot_injection");
    let (count,): (i64,) = db.execute(count).rows().one().await.unwrap();
    assert_eq!(count, 0);
}
