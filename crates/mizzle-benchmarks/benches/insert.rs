//! Inserts of mizzle against raw tokio-postgres, sqlx and diesel (spec, Speed).
//!
//! The raw side prepares its statement once, as `prepare_cached` would, so it
//! never builds the SQL text. mizzle and sqlx build it for every insert, diesel
//! only for an insert of several rows. Run with `mise run bench`.

#![expect(
    clippy::expect_used,
    reason = "a benchmark without its database cannot run"
)]

use criterion::{Criterion, criterion_group, criterion_main};
use mizzle::prelude::*;
use mizzle_benchmarks::{Connections, Order, connect, orders, with_diesel, with_sqlx};
use mizzle_postgres::tokio_postgres::types::ToSql;

/// Without the primary key, every run can insert the same rows, and no index
/// slows down as the table grows.
const DROP_PRIMARY_KEY: &str = "alter table orders drop constraint orders_pkey";

fn new_orders(count: i64) -> Vec<Order> {
    let new_order = |id| Order {
        id,
        status: "placed".to_owned(),
        total_cents: id * 100,
        note: (id % 2 == 0).then(|| "gift".to_owned()),
    };
    (1..=count).map(new_order).collect()
}

/// `insert into .. values ($1, $2, $3, $4), ($5, ..)`, as mizzle writes it.
fn insert_sql(row_count: usize) -> String {
    let row = |index| {
        let first = index * 4 + 1;
        format!(
            "(${}, ${}, ${}, ${})",
            first,
            first + 1,
            first + 2,
            first + 3
        )
    };
    let rows: Vec<String> = (0..row_count).map(row).collect();
    format!(
        r#"insert into "orders" ("id", "status", "total_cents", "note") values {}"#,
        rows.join(", ")
    )
}

fn order_params(rows: &[Order]) -> Vec<&(dyn ToSql + Sync)> {
    let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(rows.len() * 4);
    for row in rows {
        params.extend([
            &row.id as &(dyn ToSql + Sync),
            &row.status,
            &row.total_cents,
            &row.note,
        ]);
    }
    params
}

fn compare_inserts(c: &mut Criterion, name: &str, rows: &[Order]) {
    let Connections {
        runtime,
        raw,
        db,
        mut sqlx,
        mut diesel,
    } = connect(DROP_PRIMARY_KEY);
    let sql = insert_sql(rows.len());
    let statement = runtime
        .block_on(raw.prepare(&sql))
        .expect("statement prepares");

    // Every side must write every row, or the numbers compare different work.
    assert_eq!(insert(orders).values(rows).to_sql().0, sql);
    let raw_count = runtime
        .block_on(raw.execute(&statement, &order_params(rows)))
        .expect("insert runs");
    let mizzle_count = runtime
        .block_on(async { db.insert(orders).values(rows).await })
        .expect("insert runs");
    let sqlx_count = runtime.block_on(with_sqlx::insert(&mut sqlx, rows));
    let diesel_count = with_diesel::insert(&mut diesel, rows);
    assert_eq!(
        [raw_count, mizzle_count, sqlx_count, diesel_count],
        [rows.len() as u64; 4]
    );

    let mut group = c.benchmark_group(name);
    group.bench_function("tokio-postgres", |b| {
        b.iter(|| {
            runtime.block_on(async {
                raw.execute(&statement, &order_params(rows))
                    .await
                    .expect("insert runs")
            })
        });
    });
    group.bench_function("mizzle", |b| {
        b.iter(|| {
            runtime.block_on(async { db.insert(orders).values(rows).await.expect("insert runs") })
        });
    });
    group.bench_function("sqlx", |b| {
        b.iter(|| runtime.block_on(with_sqlx::insert(&mut sqlx, rows)));
    });
    group.bench_function("diesel", |b| {
        b.iter(|| with_diesel::insert(&mut diesel, rows));
    });
    group.finish();
}

fn insert_1_row(c: &mut Criterion) {
    compare_inserts(c, "insert 1 row", &new_orders(1));
}

fn insert_1000_rows(c: &mut Criterion) {
    compare_inserts(c, "insert 1000 rows", &new_orders(1000));
}

criterion_group!(benches, insert_1_row, insert_1000_rows);
criterion_main!(benches);
