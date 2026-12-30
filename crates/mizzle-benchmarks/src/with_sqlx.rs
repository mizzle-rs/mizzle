//! The queries of the benchmarks with sqlx, which caches each statement.
//!
//! The selects are the text that mizzle writes, because sqlx takes SQL as text.
//! Its checked macros are not used: they need the tables while they compile.

use sqlx::postgres::PgRow;
use sqlx::{AssertSqlSafe, Connection, PgConnection, QueryBuilder, Row};

use crate::{Line, Order, SELECT_ALL, SELECT_BY_ID, SELECT_ORDERS_WITH_LINES};

pub(crate) async fn connect(url: &str, create_and_fill: &str) -> PgConnection {
    let mut connection = PgConnection::connect(url)
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    sqlx::raw_sql(AssertSqlSafe(create_and_fill))
        .execute(&mut connection)
        .await
        .expect("the tables are created");
    connection
}

pub async fn select_by_id(connection: &mut PgConnection, id: i64) -> Vec<Order> {
    sqlx::query_as(SELECT_BY_ID)
        .bind(id)
        .fetch_all(connection)
        .await
        .expect("query runs")
}

pub async fn select_all(connection: &mut PgConnection) -> Vec<Order> {
    sqlx::query_as(SELECT_ALL)
        .fetch_all(connection)
        .await
        .expect("query runs")
}

pub async fn select_orders_with_lines(connection: &mut PgConnection) -> Vec<(Order, Option<Line>)> {
    sqlx::query(SELECT_ORDERS_WITH_LINES)
        .try_map(order_and_line_from_row)
        .fetch_all(connection)
        .await
        .expect("query runs")
}

/// By position, because `FromRow` finds columns by name, and both tables have
/// an `id`.
fn order_and_line_from_row(row: PgRow) -> sqlx::Result<(Order, Option<Line>)> {
    let order = Order {
        id: row.try_get(0)?,
        status: row.try_get(1)?,
        total_cents: row.try_get(2)?,
        note: row.try_get(3)?,
    };
    let line_id: Option<i64> = row.try_get(4)?;
    let Some(id) = line_id else {
        return Ok((order, None));
    };
    let line = Line {
        id,
        order_id: row.try_get(5)?,
        product: row.try_get(6)?,
        quantity: row.try_get(7)?,
    };
    Ok((order, Some(line)))
}

/// Returns how many rows it wrote.
pub async fn insert(connection: &mut PgConnection, rows: &[Order]) -> u64 {
    let mut query =
        QueryBuilder::new(r#"insert into "orders" ("id", "status", "total_cents", "note") "#);
    query.push_values(rows, |mut values, row| {
        values
            .push_bind(row.id)
            .push_bind(&row.status)
            .push_bind(row.total_cents)
            .push_bind(&row.note);
    });
    query
        .build()
        .execute(connection)
        .await
        .expect("insert runs")
        .rows_affected()
}
