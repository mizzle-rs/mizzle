//! Selects of mizzle against raw tokio-postgres, sqlx and diesel (spec, Speed).
//!
//! The raw side prepares its statement once, as `prepare_cached` would, and
//! maps rows into the same struct by hand. sqlx and diesel run the queries that
//! the spec names. Run with `mise run bench`, and with
//! `cargo bench -p mizzle-benchmarks --all-features` to measure tracing too.

#![expect(
    clippy::expect_used,
    reason = "a benchmark without its database cannot run"
)]

use criterion::{Criterion, criterion_group, criterion_main};
use mizzle::prelude::*;
use mizzle_benchmarks::{
    Connections, Line, Order, SELECT_ALL, SELECT_BY_ID, SELECT_ORDERS_WITH_LINES, connect, lines,
    orders, with_diesel, with_sqlx,
};
use mizzle_postgres::tokio_postgres::Row;
use mizzle_postgres::tokio_postgres::types::{FromSql, Type};

/// A row of 20 columns, because finding columns by name costs more in a wide row.
#[derive(Debug, Table)]
#[table(name = "invoices")]
struct Invoice {
    id: i64,
    customer_id: i64,
    order_id: i64,
    number: i64,
    net_cents: i64,
    tax_cents: i64,
    total_cents: i64,
    paid_cents: i64,
    discount_cents: i64,
    shipping_cents: i64,
    currency_id: i64,
    country_id: i64,
    seller_id: i64,
    address_id: i64,
    contact_id: i64,
    contract_id: i64,
    period_id: i64,
    batch_id: i64,
    revision: i64,
    version: i64,
}

/// The columns stand in another order than the fields of `Invoice`.
const SEED_1000_INVOICES: &str = "
    create temporary table invoices as
    select id as version, id as revision, id as batch_id, id as period_id, id as contract_id,
        id as contact_id, id as address_id, id as seller_id, id as country_id, id as currency_id,
        id as shipping_cents, id as discount_cents, id as paid_cents, id as total_cents,
        id as tax_cents, id as net_cents, id as number, id as order_id, id as customer_id, id
    from generate_series(1::bigint, 1000) as id;
";

const SEED_1000_ORDERS: &str = "
    insert into orders
    select id, 'placed', id * 100, case when id % 2 = 0 then 'gift' end
    from generate_series(1, 1000) as id;
";

/// `analyze`, because Postgres never collects statistics on a temporary table
/// by itself, and both sides must get the same join plan.
const SEED_100_ORDERS_WITH_10_LINES: &str = "
    insert into orders
    select id, 'placed', id * 100, case when id % 2 = 0 then 'gift' end
    from generate_series(1, 100) as id;
    insert into lines
    select id, (id - 1) / 10 + 1, 'product ' || id, 1
    from generate_series(1, 1000) as id;
    analyze orders, lines;
";

const SELECT_ORDERS_WITH_NESTED_LINES: &str = r#"select "id", "status", "total_cents", "note", array(select row("lines"."id", "lines"."order_id", "lines"."product", "lines"."quantity") from "lines" where "lines"."order_id" = "orders"."id") from "orders""#;

fn order_from_row(row: &Row) -> Order {
    Order {
        id: row.get(0),
        status: row.get(1),
        total_cents: row.get(2),
        note: row.get(3),
    }
}

/// `None` for an order without lines, whose line columns are all `NULL`.
fn order_and_line_from_row(row: &Row) -> (Order, Option<Line>) {
    let line_id: Option<i64> = row.get(4);
    let line = line_id.map(|id| Line {
        id,
        order_id: row.get(5),
        product: row.get(6),
        quantity: row.get(7),
    });
    (order_from_row(row), line)
}

/// The lines of one order, decoded by hand from Postgres's binary `record[]`.
struct NestedLines(Vec<Line>);

type ReadError = Box<dyn std::error::Error + Sync + Send>;

impl<'a> FromSql<'a> for NestedLines {
    fn from_sql(_: &Type, mut raw: &'a [u8]) -> Result<Self, ReadError> {
        let dimensions = take_i32(&mut raw)?;
        take(&mut raw, 8)?; // whether there is a `NULL`, and the type of the elements
        if dimensions == 0 {
            return Ok(Self(Vec::new()));
        }
        let count = take_i32(&mut raw)?;
        take(&mut raw, 4)?; // the first index
        (0..count)
            .map(|_| line_from_record(&mut raw))
            .collect::<Result<_, _>>()
            .map(Self)
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::RECORD_ARRAY
    }
}

fn line_from_record(raw: &mut &[u8]) -> Result<Line, ReadError> {
    take(raw, 8)?; // the length of the record and the number of its fields
    Ok(Line {
        id: i64::from_sql(&Type::INT8, take_field(raw)?)?,
        order_id: i64::from_sql(&Type::INT8, take_field(raw)?)?,
        product: String::from_sql(&Type::TEXT, take_field(raw)?)?,
        quantity: i32::from_sql(&Type::INT4, take_field(raw)?)?,
    })
}

/// The bytes of a field, after the id of its type and its length.
fn take_field<'a>(raw: &mut &'a [u8]) -> Result<&'a [u8], ReadError> {
    take(raw, 4)?;
    let length = take_i32(raw)?;
    take(raw, usize::try_from(length)?)
}

fn take_i32(raw: &mut &[u8]) -> Result<i32, ReadError> {
    Ok(i32::from_be_bytes(take(raw, 4)?.try_into()?))
}

fn take<'a>(raw: &mut &'a [u8], length: usize) -> Result<&'a [u8], ReadError> {
    raw.split_off(..length)
        .ok_or_else(|| "the value ends too early".into())
}

fn select_by_primary_key(c: &mut Criterion) {
    let Connections {
        runtime,
        raw,
        db,
        mut sqlx,
        mut diesel,
    } = connect(SEED_1000_ORDERS);
    let statement = runtime
        .block_on(raw.prepare(SELECT_BY_ID))
        .expect("statement prepares");

    // Every side must read the same rows, or the numbers compare different work.
    let query = select(()).from(orders).where_(eq(orders.id, 500_i64));
    assert_eq!(query.to_sql().0, SELECT_BY_ID);
    let raw_rows = runtime
        .block_on(raw.query(&statement, &[&500_i64]))
        .expect("query runs");
    let raw_orders: Vec<Order> = raw_rows.iter().map(order_from_row).collect();
    let mizzle_orders = runtime
        .block_on(async {
            let query = db.select(()).from(orders);
            query.where_(eq(orders.id, 500_i64)).all().await
        })
        .expect("query runs");
    assert_eq!(raw_orders.len(), 1);
    assert_eq!(mizzle_orders, raw_orders);
    let sqlx_orders = runtime.block_on(with_sqlx::select_by_id(&mut sqlx, 500));
    assert_eq!(sqlx_orders, raw_orders);
    assert_eq!(with_diesel::select_by_id(&mut diesel, 500), raw_orders);

    let mut group = c.benchmark_group("select by primary key");
    group.bench_function("tokio-postgres", |b| {
        b.iter(|| {
            runtime.block_on(async {
                let rows = raw
                    .query(&statement, &[&500_i64])
                    .await
                    .expect("query runs");
                rows.iter().map(order_from_row).collect::<Vec<_>>()
            })
        });
    });
    group.bench_function("mizzle", |b| {
        b.iter(|| {
            runtime.block_on(async {
                db.select(())
                    .from(orders)
                    .where_(eq(orders.id, 500_i64))
                    .all()
                    .await
                    .expect("query runs")
            })
        });
    });
    // Without a subscriber, the case above measures the feature on its own.
    #[cfg(feature = "tracing")]
    tracing::subscriber::with_default(tracing_subscriber::fmt().finish(), || {
        group.bench_function("mizzle with a tracing subscriber", |b| {
            b.iter(|| {
                runtime.block_on(async {
                    db.select(())
                        .from(orders)
                        .where_(eq(orders.id, 500_i64))
                        .all()
                        .await
                        .expect("query runs")
                })
            });
        });
    });
    group.bench_function("sqlx", |b| {
        b.iter(|| runtime.block_on(with_sqlx::select_by_id(&mut sqlx, 500)));
    });
    group.bench_function("diesel", |b| {
        b.iter(|| with_diesel::select_by_id(&mut diesel, 500));
    });
    group.finish();
}

fn select_1000_rows(c: &mut Criterion) {
    let Connections {
        runtime,
        raw,
        db,
        mut sqlx,
        mut diesel,
    } = connect(SEED_1000_ORDERS);
    let statement = runtime
        .block_on(raw.prepare(SELECT_ALL))
        .expect("statement prepares");

    // As in `select_by_primary_key`: the same rows on every side.
    assert_eq!(select(()).from(orders).to_sql().0, SELECT_ALL);
    let raw_rows = runtime
        .block_on(raw.query(&statement, &[]))
        .expect("query runs");
    let mizzle_rows = runtime
        .block_on(async { db.select(()).from(orders).all().await })
        .expect("query runs");
    let raw_orders: Vec<Order> = raw_rows.iter().map(order_from_row).collect();
    assert_eq!(raw_orders.len(), 1000);
    assert_eq!(mizzle_rows, raw_orders);
    let sqlx_orders = runtime.block_on(with_sqlx::select_all(&mut sqlx));
    assert_eq!(sqlx_orders, raw_orders);
    assert_eq!(with_diesel::select_all(&mut diesel), raw_orders);

    let mut group = c.benchmark_group("select 1000 rows");
    group.bench_function("tokio-postgres", |b| {
        b.iter(|| {
            runtime.block_on(async {
                let rows = raw.query(&statement, &[]).await.expect("query runs");
                rows.iter().map(order_from_row).collect::<Vec<_>>()
            })
        });
    });
    group.bench_function("mizzle", |b| {
        b.iter(|| {
            runtime.block_on(async { db.select(()).from(orders).all().await.expect("query runs") })
        });
    });
    group.bench_function("mizzle stream", |b| {
        b.iter(|| {
            runtime.block_on(async {
                let query = db.select(()).from(orders);
                let mut rows = query.stream().await.expect("query runs");
                let mut read = Vec::new();
                while let Some(order) = rows.try_next().await.expect("row arrives") {
                    read.push(order);
                }
                read
            })
        });
    });
    group.bench_function("sqlx", |b| {
        b.iter(|| runtime.block_on(with_sqlx::select_all(&mut sqlx)));
    });
    group.bench_function("diesel", |b| {
        b.iter(|| with_diesel::select_all(&mut diesel));
    });
    group.finish();
}

fn join_100_orders_with_10_lines(c: &mut Criterion) {
    let Connections {
        runtime,
        raw,
        db,
        mut sqlx,
        mut diesel,
    } = connect(SEED_100_ORDERS_WITH_10_LINES);
    let statement = runtime
        .block_on(raw.prepare(SELECT_ORDERS_WITH_LINES))
        .expect("statement prepares");
    let select_with_mizzle = || {
        db.select(())
            .from(orders)
            .left_join(lines, eq(lines.order_id, orders.id))
    };

    // As in `select_by_primary_key`: the same rows on every side. Their order
    // is the same too, unless Postgres joins the tables in another way.
    assert_eq!(select_with_mizzle().to_sql().0, SELECT_ORDERS_WITH_LINES);
    let raw_rows = runtime
        .block_on(raw.query(&statement, &[]))
        .expect("query runs");
    let raw_pairs: Vec<_> = raw_rows.iter().map(order_and_line_from_row).collect();
    let mizzle_pairs = runtime
        .block_on(async { select_with_mizzle().all().await })
        .expect("query runs");
    assert_eq!(raw_pairs.len(), 1000);
    assert_eq!(mizzle_pairs, raw_pairs);
    let sqlx_pairs = runtime.block_on(with_sqlx::select_orders_with_lines(&mut sqlx));
    assert_eq!(sqlx_pairs, raw_pairs);
    let diesel_pairs = with_diesel::select_orders_with_lines(&mut diesel);
    assert_eq!(diesel_pairs, raw_pairs);

    let mut group = c.benchmark_group("join 100 orders with 10 lines each");
    group.bench_function("tokio-postgres", |b| {
        b.iter(|| {
            runtime.block_on(async {
                let rows = raw.query(&statement, &[]).await.expect("query runs");
                rows.iter().map(order_and_line_from_row).collect::<Vec<_>>()
            })
        });
    });
    group.bench_function("mizzle", |b| {
        b.iter(|| {
            runtime.block_on(async { select_with_mizzle().all().await.expect("query runs") })
        });
    });
    group.bench_function("sqlx", |b| {
        b.iter(|| runtime.block_on(with_sqlx::select_orders_with_lines(&mut sqlx)));
    });
    group.bench_function("diesel", |b| {
        b.iter(|| with_diesel::select_orders_with_lines(&mut diesel));
    });
    group.finish();
}

/// The rows of `join_100_orders_with_10_lines`, with the lines of each order in a
/// list.
fn nest_10_lines_in_100_orders(c: &mut Criterion) {
    let seed = format!("create index on lines (order_id); {SEED_100_ORDERS_WITH_10_LINES}");
    let Connections {
        runtime, raw, db, ..
    } = connect(&seed);
    let statement = runtime
        .block_on(raw.prepare(SELECT_ORDERS_WITH_NESTED_LINES))
        .expect("statement prepares");
    let order_with_lines = |row: &Row| (order_from_row(row), row.get::<_, NestedLines>(4).0);
    let select_with_mizzle = || {
        db.select(())
            .from(orders)
            .with_many(lines, eq(lines.order_id, orders.id))
    };

    // Both sides must run the same SQL and read every line.
    assert_eq!(
        select_with_mizzle().to_sql().0,
        SELECT_ORDERS_WITH_NESTED_LINES
    );
    let raw_rows = runtime
        .block_on(raw.query(&statement, &[]))
        .expect("query runs");
    let raw_lines = raw_rows.iter().flat_map(|row| order_with_lines(row).1);
    let mizzle_rows = runtime
        .block_on(async { select_with_mizzle().all().await })
        .expect("query runs");
    let mizzle_lines = mizzle_rows
        .iter()
        .flat_map(|(_, lines_of_order)| lines_of_order);
    assert_eq!((raw_lines.count(), mizzle_lines.count()), (1000, 1000));

    let mut group = c.benchmark_group("nest 10 lines in each of 100 orders");
    group.bench_function("tokio-postgres", |b| {
        b.iter(|| {
            runtime.block_on(async {
                let rows = raw.query(&statement, &[]).await.expect("query runs");
                rows.iter().map(order_with_lines).collect::<Vec<_>>()
            })
        });
    });
    group.bench_function("mizzle", |b| {
        b.iter(|| {
            runtime.block_on(async { select_with_mizzle().all().await.expect("query runs") })
        });
    });
    group.finish();
}

/// The same rows of mizzle, read by position from a builder's query and by name
/// from one written by hand.
fn read_1000_rows_of_20_columns(c: &mut Criterion) {
    let Connections { runtime, db, .. } = connect(SEED_1000_INVOICES);
    let select_star = || db.execute(sql!("select * from {}", invoices)).rows();

    let by_name: Vec<Invoice> = runtime
        .block_on(async { select_star().await })
        .expect("query runs");
    assert_eq!(by_name.len(), 1000);

    let mut group = c.benchmark_group("read 1000 rows of 20 columns");
    group.bench_function("by position", |b| {
        b.iter(|| {
            runtime.block_on(async {
                db.select(())
                    .from(invoices)
                    .all()
                    .await
                    .expect("query runs")
            })
        });
    });
    group.bench_function("by name", |b| {
        b.iter(|| {
            runtime.block_on(async {
                let rows: Vec<Invoice> = select_star().await.expect("query runs");
                rows
            })
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    select_by_primary_key,
    select_1000_rows,
    read_1000_rows_of_20_columns,
    join_100_orders_with_10_lines,
    nest_10_lines_in_100_orders
);
criterion_main!(benches);
