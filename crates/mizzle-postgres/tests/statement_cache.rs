//! Prepared statements are cached per connection (spec, Speed): running the
//! same SQL again reuses the statement instead of preparing it again. The number
//! of statements that a connection holds is limited, and those that no longer fit
//! a changed table are prepared again.

mod common;

use common::{connect, pool_builder, postgres_error, test_config};
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::deadpool_postgres::Pool;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error};

#[derive(Debug, Table)]
#[table(name = "items")]
struct Item {
    id: i32,
}

/// The statements this connection has prepared and still holds.
#[derive(Debug, Table)]
#[table(schema = "pg_catalog", name = "pg_prepared_statements", ident = prepared)]
struct Prepared {
    statement: String,
}

#[tokio::test]
async fn the_same_query_is_prepared_once_per_connection() {
    let db = connect(
        "create temporary table items (id integer primary key);
         insert into items values (1), (2);",
    )
    .await;

    for id in [1, 2, 1] {
        db.select(())
            .from(items)
            .where_(eq(items.id, id))
            .all()
            .await
            .unwrap();
    }
    let (sql, _) = db.select(()).from(items).where_(eq(items.id, 1)).to_sql();
    let statements = db.select(()).from(prepared).all().await.unwrap();

    let matching = statements.iter().filter(|row| row.statement == sql).count();
    assert_eq!(matching, 1, "prepared statements: {statements:?}");
}

// A comment, such as a request id, makes the SQL of each query different.
#[tokio::test]
async fn a_connection_holds_a_limited_number_of_statements() {
    let db = connect("create temporary table items (id integer primary key);").await;

    for request in 0..600 {
        let query = db.select(()).from(items).comment([("request", request)]);
        query.all().await.unwrap();
    }

    let statements = db.select(()).from(prepared).all().await.unwrap();
    assert!(
        statements.len() <= 257,
        "{} prepared statements",
        statements.len()
    );
}

// What a migration does to a service that keeps running.
#[tokio::test]
async fn a_query_fails_only_once_after_its_table_changed() {
    let db = connect(
        "create temporary table items (id integer primary key);
         insert into items values (1);",
    )
    .await;
    let select_star = async || {
        let query = sql!("select * from {}", items);
        db.execute(query).rows::<Item>().one().await
    };
    let count_rows = async || db.execute(sql!("select * from {}", items)).await;
    select_star().await.unwrap();

    db.execute(sql!("alter table items add column name text"))
        .await
        .unwrap();
    let error = postgres_error(select_star().await.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::FEATURE_NOT_SUPPORTED));
    assert_eq!(select_star().await.unwrap().id, 1);

    db.execute(sql!("alter table items drop column name"))
        .await
        .unwrap();
    count_rows().await.unwrap_err();
    assert_eq!(count_rows().await.unwrap(), 1);
}

#[tokio::test]
async fn a_stream_fails_only_once_after_its_table_changed() {
    let db = connect(
        "create temporary table items (id integer primary key);
         insert into items values (1);",
    )
    .await;
    let first_id = async || {
        let query = sql!("select * from {}", items);
        let mut rows = db.execute(query).rows::<Item>().stream().await?;
        let first = rows.try_next().await?;
        while rows.try_next().await?.is_some() {}
        Ok::<_, Error>(first.map(|item| item.id))
    };
    first_id().await.unwrap();

    db.execute(sql!("alter table items add column name text"))
        .await
        .unwrap();
    let error = postgres_error(first_id().await.unwrap_err());

    assert_eq!(error.code(), Some(&SqlState::FEATURE_NOT_SUPPORTED));
    assert_eq!(first_id().await.unwrap(), Some(1));
}

// The new version of a service can start before its migration.
#[tokio::test]
async fn a_query_that_lacked_a_column_works_after_the_column_is_added() {
    let db = connect(
        "create temporary table items (id integer primary key);
         insert into items values (1);",
    )
    .await;
    let select_star = async || {
        let query = sql!("select * from {}", items);
        let rows = db.execute(query).rows::<(i32, Option<String>)>();
        rows.one().await
    };
    let error = select_star().await.unwrap_err();
    assert!(
        matches!(error, Error::Query(QueryError::TooFewColumns { .. })),
        "{error:?}"
    );

    db.execute(sql!("alter table items add column name text"))
        .await
        .unwrap();

    assert_eq!(select_star().await.unwrap(), (1, None));
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "items", ident = named_items)]
struct NamedItem {
    name: Option<String>,
    id: i32,
}

// As above, for a struct, which looks for the column by its name.
#[tokio::test]
async fn a_struct_that_lacked_a_column_is_read_after_the_column_is_added() {
    let db = connect(
        "create temporary table items (id integer primary key);
         insert into items values (1);",
    )
    .await;
    let select_star = async || {
        let query = sql!("select * from {}", named_items);
        db.execute(query).rows::<NamedItem>().one().await
    };
    let error = select_star().await.unwrap_err();
    assert!(matches!(error, Error::Decode(_)), "{error:?}");

    db.execute(sql!("alter table items add column name text"))
        .await
        .unwrap();

    let expected = NamedItem { name: None, id: 1 };
    assert_eq!(select_star().await.unwrap(), expected);
}

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
enum Status {
    Placed,
    Paid,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
    status: Status,
}

/// A service with one open connection, and the migrations that run while it
/// keeps it.
struct RunningService {
    pool: Pool,
    db: Database,
}

#[expect(clippy::expect_used, reason = "test setup fails the test loudly")]
impl RunningService {
    async fn start(setup: &str) -> Self {
        let pool = pool_builder(test_config())
            .max_size(1)
            .build()
            .expect("the pool settings are valid");
        let db = Database::new(pool.clone());
        let service = Self { pool, db };
        service.migrate(setup).await;
        service
    }

    /// Runs on the connection of the service, which alone sees its temporary
    /// tables, but not through the statements that the service keeps.
    async fn migrate(&self, sql: &str) {
        let client = self.pool.get().await.expect("the database runs");
        client.batch_execute(sql).await.expect("the migration runs");
    }

    async fn paid_orders(&self) -> Result<Vec<Order>, Error> {
        let query = self.db.select(()).from(orders);
        query.where_(eq(orders.status, Status::Paid)).all().await
    }

    async fn add_order(&self, order: &Order) -> Result<u64, Error> {
        self.db.insert(orders).values(order).await
    }

    async fn order(&self, id: i64) -> Result<Order, Error> {
        let query = self.db.select(()).from(orders);
        query.where_(eq(orders.id, id)).one().await
    }
}

const PAID_ORDER: Order = Order {
    id: 1,
    status: Status::Paid,
};

/// What the kit writes when a label of an enum is removed.
const CREATE_STATUS_AGAIN: &str = "
    alter table orders alter column status type text;
    drop type pg_temp.status;
    create type pg_temp.status as enum ('placed', 'paid');
    alter table orders alter column status type pg_temp.status
        using status::pg_temp.status;";

const CREATE_ORDERS_WITH_ENUM: &str = "
    create type pg_temp.status as enum ('placed', 'paid', 'lost');
    create temporary table orders (id bigint not null, status pg_temp.status not null);";

#[tokio::test]
async fn a_condition_fails_only_once_after_its_enum_was_created_again() {
    let service = RunningService::start(CREATE_ORDERS_WITH_ENUM).await;
    service.add_order(&PAID_ORDER).await.unwrap();
    service.paid_orders().await.unwrap();

    service.migrate(CREATE_STATUS_AGAIN).await;

    let error = postgres_error(service.paid_orders().await.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::INTERNAL_ERROR), "{error}");
    assert_eq!(service.paid_orders().await.unwrap(), [PAID_ORDER]);
    // One failure is enough for every query of the connection.
    assert_eq!(service.add_order(&PAID_ORDER).await.unwrap(), 1);
}

const TEXT_TO_ENUM: &str = "
    create type pg_temp.status as enum ('placed', 'paid');
    alter table orders alter column status type pg_temp.status
        using status::pg_temp.status;";

const CREATE_ORDERS_WITH_TEXT: &str =
    "create temporary table orders (id bigint not null, status text not null);";

#[tokio::test]
async fn a_condition_fails_only_once_after_its_text_became_an_enum() {
    let service = RunningService::start(CREATE_ORDERS_WITH_TEXT).await;
    service.add_order(&PAID_ORDER).await.unwrap();
    service.paid_orders().await.unwrap();

    service.migrate(TEXT_TO_ENUM).await;

    let error = postgres_error(service.paid_orders().await.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_FUNCTION), "{error}");
    assert_eq!(service.paid_orders().await.unwrap(), [PAID_ORDER]);
}

#[tokio::test]
async fn an_insert_fails_only_once_after_its_text_became_an_enum() {
    let service = RunningService::start(CREATE_ORDERS_WITH_TEXT).await;
    service.add_order(&PAID_ORDER).await.unwrap();

    service.migrate(TEXT_TO_ENUM).await;

    let error = postgres_error(service.add_order(&PAID_ORDER).await.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::DATATYPE_MISMATCH), "{error}");
    assert_eq!(service.add_order(&PAID_ORDER).await.unwrap(), 1);
}

// The new version of a service that starts before its migration ran. Its `i64`
// does not fit the old `integer`, which tokio-postgres finds before it sends
// the query, so the error has no code.
#[tokio::test]
async fn a_query_works_after_its_integer_became_a_bigint() {
    let service = RunningService::start(
        "create temporary table orders (id integer not null, status text not null);
         insert into orders values (1, 'paid');",
    )
    .await;
    let error = postgres_error(service.order(1).await.unwrap_err());
    assert_eq!(error.code(), None, "{error}");

    service
        .migrate("alter table orders alter column id type bigint")
        .await;

    assert_eq!(service.order(1).await.unwrap(), PAID_ORDER);
}

// Its SQL is wrong for the table as it is, so no other statement is too old.
#[tokio::test]
async fn a_query_that_cannot_be_prepared_keeps_the_other_statements() {
    let service = RunningService::start(CREATE_ORDERS_WITH_TEXT).await;
    service.paid_orders().await.unwrap();
    let count_statements = async || service.db.count(prepared).await.unwrap();
    let before = count_statements().await;

    let wrong = service.db.execute(sql!("select 1 = 'a'::text"));
    let error = postgres_error(wrong.await.unwrap_err());

    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_FUNCTION), "{error}");
    assert_eq!(count_statements().await, before);
}

// The length of the list makes each SQL text different, and Postgres keeps much memory for each.
#[tokio::test]
async fn a_pool_holds_a_limited_length_of_long_statements() {
    let db = connect("create temporary table items (id integer primary key);").await;

    for length in 20_000..20_100 {
        let ids: Vec<i32> = (0..length).collect();
        let query = db.select(()).from(items).where_(in_array(items.id, ids));
        query.all().await.unwrap();
    }

    let statements = db.select(()).from(prepared).all().await.unwrap();
    let total: usize = statements.iter().map(|row| row.statement.len()).sum();
    // The limit is 8 MiB, and most of it is used.
    assert!((7_000_000..8_500_000).contains(&total), "{total} bytes");
}
