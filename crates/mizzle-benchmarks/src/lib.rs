//! What the benchmarks in `benches/` share: the tables, and a connection for
//! each library.
//!
//! The benchmarks of `select.rs` and `insert.rs` run the same work with four
//! libraries:
//!
//! - tokio-postgres, the driver of mizzle, with rows mapped by hand. The
//!   budget in `docs/spec.md` compares mizzle with this one.
//! - mizzle, which takes its connection from a pool of one for every query.
//! - sqlx, in [`with_sqlx`].
//! - diesel, in [`with_diesel`].
//!
//! Only mizzle pays for a pool. Each library has its own connection and its own
//! temporary tables, filled by the same SQL.
//!
//! They need the database from `mise run db:up`, and libpq for diesel. Run them
//! with `mise run bench`.

#![expect(
    clippy::expect_used,
    reason = "a benchmark without its database cannot run"
)]

pub mod with_diesel;
pub mod with_sqlx;

use diesel::PgConnection as DieselConnection;
use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::{self, Client, NoTls};
use sqlx::PgConnection as SqlxConnection;
use tokio::runtime::{Builder, Runtime};

#[derive(
    Debug,
    PartialEq,
    Table,
    sqlx::FromRow,
    diesel::Queryable,
    diesel::Selectable,
    diesel::Insertable,
)]
#[table(name = "orders")]
#[diesel(table_name = with_diesel::orders, check_for_backend(diesel::pg::Pg))]
// `NULL` for a `None`, as mizzle writes it. diesel never caches an insert that
// can have a `DEFAULT` in its place.
#[diesel(treat_none_as_default_value = false)]
pub struct Order {
    pub id: i64,
    pub status: String,
    pub total_cents: i64,
    pub note: Option<String>,
}

#[derive(Debug, PartialEq, Table, diesel::Queryable, diesel::Selectable)]
#[table(name = "lines")]
#[diesel(table_name = with_diesel::lines, check_for_backend(diesel::pg::Pg))]
pub struct Line {
    pub id: i64,
    pub order_id: i64,
    pub product: String,
    pub quantity: i32,
}

pub const SELECT_BY_ID: &str =
    r#"select "id", "status", "total_cents", "note" from "orders" where "orders"."id" = $1"#;

pub const SELECT_ALL: &str = r#"select "id", "status", "total_cents", "note" from "orders""#;

pub const SELECT_ORDERS_WITH_LINES: &str = r#"select "orders"."id", "orders"."status", "orders"."total_cents", "orders"."note", "lines"."id", "lines"."order_id", "lines"."product", "lines"."quantity" from "orders" left join "lines" on "lines"."order_id" = "orders"."id""#;

const CREATE_TABLES: &str = "
    create temporary table orders (
        id bigint primary key,
        status text not null,
        total_cents bigint not null,
        note text
    );
    create temporary table lines (
        id bigint primary key,
        order_id bigint not null,
        product text not null,
        quantity integer not null
    );
";

/// A connection for each library, and the runtime that the async ones need.
pub struct Connections {
    pub runtime: Runtime,
    pub raw: Client,
    pub db: Database,
    pub sqlx: SqlxConnection,
    pub diesel: DieselConnection,
}

/// Opens the connections, each with its own tables, filled by the SQL in `seed`.
pub fn connect(seed: &str) -> Connections {
    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime starts");
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is set in mise.toml");
    let create_and_fill = format!("{CREATE_TABLES} {seed}");
    Connections {
        raw: runtime.block_on(connect_raw(&url, &create_and_fill)),
        db: runtime.block_on(connect_mizzle(&url, &create_and_fill)),
        sqlx: runtime.block_on(with_sqlx::connect(&url, &create_and_fill)),
        diesel: with_diesel::connect(&url, &create_and_fill),
        runtime,
    }
}

async fn connect_raw(url: &str, create_and_fill: &str) -> Client {
    let (client, connection) = tokio_postgres::connect(url, NoTls)
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    tokio::spawn(connection);
    client
        .batch_execute(create_and_fill)
        .await
        .expect("the tables are created");
    client
}

async fn connect_mizzle(url: &str, create_and_fill: &str) -> Database {
    let config = url.parse().expect("DATABASE_URL is a valid URL");
    let pool = Pool::builder(Manager::new(config, NoTls))
        .max_size(1)
        .build()
        .expect("the pool settings are valid");
    let client = pool
        .get()
        .await
        .expect("cannot connect: start Postgres with `mise run db:up`");
    client
        .batch_execute(create_and_fill)
        .await
        .expect("the tables are created");
    Database::new(pool)
}
