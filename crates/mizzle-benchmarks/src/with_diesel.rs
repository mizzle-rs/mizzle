//! The queries of the benchmarks with diesel and its own connection, which
//! blocks the thread.
//!
//! diesel writes its own SQL, with the same meaning as mizzle's. It caches
//! each statement except an insert of several rows, which Postgres parses again
//! every time.

use diesel::connection::SimpleConnection;
use diesel::prelude::*;

use crate::{Line, Order};

diesel::table! {
    orders (id) {
        id -> BigInt,
        status -> Text,
        total_cents -> BigInt,
        note -> Nullable<Text>,
    }
}

diesel::table! {
    lines (id) {
        id -> BigInt,
        order_id -> BigInt,
        product -> Text,
        quantity -> Integer,
    }
}

diesel::allow_tables_to_appear_in_same_query!(orders, lines);

pub(crate) fn connect(url: &str, create_and_fill: &str) -> PgConnection {
    let mut connection =
        PgConnection::establish(url).expect("cannot connect: start Postgres with `mise run db:up`");
    connection
        .batch_execute(create_and_fill)
        .expect("the tables are created");
    connection
}

pub fn select_by_id(connection: &mut PgConnection, id: i64) -> Vec<Order> {
    orders::table
        .filter(orders::id.eq(id))
        .select(Order::as_select())
        .load(connection)
        .expect("query runs")
}

pub fn select_all(connection: &mut PgConnection) -> Vec<Order> {
    orders::table
        .select(Order::as_select())
        .load(connection)
        .expect("query runs")
}

pub fn select_orders_with_lines(connection: &mut PgConnection) -> Vec<(Order, Option<Line>)> {
    orders::table
        .left_join(lines::table.on(lines::order_id.eq(orders::id)))
        .select((Order::as_select(), Option::<Line>::as_select()))
        .load(connection)
        .expect("query runs")
}

/// Returns how many rows it wrote.
pub fn insert(connection: &mut PgConnection, rows: &[Order]) -> u64 {
    let insert = diesel::insert_into(orders::table);
    let written = match rows {
        // diesel caches the statement of a row, but not of a slice with one row.
        [row] => insert.values(row).execute(connection),
        rows => insert.values(rows).execute(connection),
    };
    written.expect("insert runs") as u64
}
