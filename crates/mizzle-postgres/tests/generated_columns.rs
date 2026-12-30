//! Inserts into tables with generated columns, run on Postgres. Setup and
//! isolation are described in `common/mod.rs`. The cases ported from Drizzle are
//! in `common_pt2.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "lines")]
struct Line {
    #[column(primary_key, generated_always_as_identity)]
    id: i64,
    price: i32,
    quantity: i32,
    #[column(generated = sql!("{} * {}", lines.price, lines.quantity))]
    total: i32,
}

const LINES: &str = "create temporary table lines (
    id bigint primary key generated always as identity,
    price integer not null,
    quantity integer not null default 1,
    total integer not null generated always as (price * quantity) stored
);";

fn line(id: i64, price: i32, quantity: i32, total: i32) -> Line {
    Line {
        id,
        price,
        quantity,
        total,
    }
}

// The computed column stays out, also when the insert writes the ids.
#[tokio::test]
async fn overriding_system_value_restores_rows_with_their_ids() {
    let db = connect(LINES).await;
    let saved = [line(7, 5, 2, 10), line(9, 3, 1, 3)];

    let restored = db
        .insert(lines)
        .overriding_system_value()
        .values(&saved)
        .returning()
        .await
        .unwrap();

    assert_eq!(restored, saved);
}

// Without a value for the id, the insert still takes the next one.
#[tokio::test]
async fn overriding_system_value_keeps_the_default_of_an_unset_id() {
    let db = connect(LINES).await;

    let added = db
        .insert(lines)
        .overriding_system_value()
        .values(&PartialRow::new(lines).set(lines.price, 5))
        .returning()
        .one()
        .await
        .unwrap();

    assert_eq!(added, line(1, 5, 1, 5));
}

#[tokio::test]
async fn an_upsert_leaves_the_generated_columns_to_postgres() {
    let db = connect(LINES).await;
    db.insert(lines).values(&line(0, 5, 2, 0)).await.unwrap();

    let updated = db
        .insert(lines)
        .overriding_system_value()
        .values(&line(1, 4, 3, 0))
        .on_conflict_do_update(
            DoUpdate::target(lines.id).set(lines.quantity, excluded(lines.quantity)),
        )
        .returning()
        .one()
        .await
        .unwrap();

    assert_eq!(updated, line(1, 5, 3, 15));
}

#[tokio::test]
async fn a_sql_query_fills_the_columns_that_are_not_generated() {
    let db = connect(LINES).await;

    let added = db
        .insert(lines)
        .select(sql!("select 5, {}::integer", 4))
        .returning()
        .await
        .unwrap();

    assert_eq!(added, [line(1, 5, 4, 20)]);
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "tickets")]
struct Ticket {
    #[column(primary_key, generated_always_as_identity)]
    number: i64,
}

#[tokio::test]
async fn a_table_of_generated_columns_only_takes_new_rows() {
    let db = connect(
        "create temporary table tickets (number bigint primary key generated always as identity);",
    )
    .await;
    let new = || PartialRow::new(tickets);

    let one = db.insert(tickets).values(&new()).returning().await.unwrap();
    let two = db
        .insert(tickets)
        .values(&[new(), new()])
        .returning()
        .await
        .unwrap();

    assert_eq!(one, [Ticket { number: 1 }]);
    assert_eq!(two, [Ticket { number: 2 }, Ticket { number: 3 }]);
}
