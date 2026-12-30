//! Selects that run on Postgres and decode rows into structs.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect, decode_error, postgres_error};
use mizzle::FromValueError;
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error};

/// An rct-shaped table: a newtype id and an enum stored as text.
mod shop {
    use mizzle::{FromValue, IntoValue, Table};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, IntoValue, FromValue)]
    pub struct OrderId(pub i64);

    #[derive(Debug, Clone, Copy, PartialEq, Eq, IntoValue, FromValue)]
    pub enum OrderStatus {
        Placed,
        Shipped,
    }

    #[derive(Debug, Clone, PartialEq, Table)]
    #[table(name = "orders")]
    pub struct Order {
        #[column(primary_key)]
        id: OrderId,
        status: OrderStatus,
        total_cents: i64,
        note: Option<String>,
        created_at: i64,
    }

    impl Order {
        pub fn id(&self) -> OrderId {
            self.id
        }

        pub fn note(&self) -> Option<&str> {
            self.note.as_deref()
        }
    }

    pub const CREATE_ORDERS: &str = "
        create temporary table orders (
            id bigint primary key,
            status text not null,
            total_cents bigint not null,
            note text,
            created_at bigint not null
        );
        insert into orders values
            (1, 'placed', 500, null, 10),
            (2, 'placed', 1500, 'gift', 20),
            (3, 'shipped', 2500, null, 30),
            (4, 'placed', 3000, null, 40);
    ";
}

/// The number, `boolean` and text types. `all_types.rs` has every type.
mod types {
    use mizzle::Table;

    #[derive(Debug, Clone, PartialEq, Table)]
    #[table(name = "all_types")]
    pub struct AllTypes {
        pub small: i16,
        pub int: i32,
        pub big: i64,
        pub real: f32,
        pub double: f64,
        pub flag: bool,
        pub text: String,
        pub varchar: String,
        pub missing: Option<String>,
    }

    pub const CREATE_ALL_TYPES: &str = "
        create temporary table all_types (
            small smallint not null,
            int integer not null,
            big bigint not null,
            real real not null,
            double double precision not null,
            flag boolean not null,
            text text not null,
            varchar varchar(20) not null,
            missing text
        );
        insert into all_types values (-2, 7, 1099511627776, 1.5, -0.25, true, 'John', 'Jane', null);
    ";
}

/// Tables whose Rust field types do not match their Postgres columns.
#[expect(
    dead_code,
    reason = "decoding these fails, so their fields are never read"
)]
mod mismatched {
    use mizzle::Table;

    /// `id` is `integer` in Postgres.
    #[derive(Debug, Table)]
    #[table(name = "users")]
    pub struct User {
        pub id: i64,
    }

    /// `id` is `inet` in Postgres, which `ValueRef` has no variant for.
    #[derive(Debug, Table)]
    #[table(name = "tokens")]
    pub struct Token {
        pub id: String,
    }
}

/// A table in its own Postgres schema.
mod qualified {
    use mizzle::Table;

    #[derive(Debug, PartialEq, Table)]
    #[table(schema = "mizzle_select_test", name = "items")]
    pub struct Item {
        pub id: i32,
        pub name: String,
    }
}

use mismatched::{tokens, users};
use qualified::{Item, items};
use shop::{CREATE_ORDERS, Order, OrderId, OrderStatus, orders};
use types::{AllTypes, CREATE_ALL_TYPES, all_types};

fn ids(rows: &[Order]) -> Vec<i64> {
    rows.iter().map(|order| order.id().0).collect()
}

#[tokio::test]
async fn select_from_returns_every_row_decoded_into_the_struct() {
    let db = connect(CREATE_ORDERS).await;

    let rows: Vec<Order> = db
        .select(())
        .from(orders)
        .order_by(orders.id)
        .all()
        .await
        .unwrap();

    assert_eq!(ids(&rows), [1, 2, 3, 4]);
    assert_eq!(rows[1].note(), Some("gift"));
    assert_eq!(rows[0].note(), None);
}

#[tokio::test]
async fn where_order_by_and_limit_filter_and_sort_on_the_server() {
    let db = connect(CREATE_ORDERS).await;

    let placed = db
        .select(())
        .from(orders)
        .where_(and([
            eq(orders.status, OrderStatus::Placed),
            gt(orders.total_cents, 1000),
        ]))
        .order_by(desc(orders.created_at))
        .limit(10)
        .all()
        .await
        .unwrap();

    assert_eq!(ids(&placed), [4, 2]);
}

#[tokio::test]
async fn a_second_sort_key_orders_the_ties_of_the_first() {
    let db = connect(CREATE_ORDERS).await;

    let rows = db
        .select(())
        .from(orders)
        .order_by((desc(orders.status), desc(orders.total_cents)))
        .all()
        .await
        .unwrap();
    assert_eq!(ids(&rows), [3, 4, 2, 1]);

    let keys = vec![asc(orders.status), asc(orders.total_cents)];
    let rows = db
        .select(())
        .from(orders)
        .order_by(keys)
        .all()
        .await
        .unwrap();
    assert_eq!(ids(&rows), [1, 2, 4, 3]);
}

#[tokio::test]
async fn an_sql_sort_key_sorts_by_its_value() {
    let db = connect(CREATE_ORDERS).await;
    // The distance from 2000 is 1500, 500, 500 and 1000 for the ids 1 to 4.
    let distance = || sql!(i64, "abs({} - {}::bigint)", orders.total_cents, 2000_i64);

    let nearest_first = db
        .select(())
        .from(orders)
        .order_by((distance(), orders.id))
        .all()
        .await
        .unwrap();
    assert_eq!(ids(&nearest_first), [2, 3, 4, 1]);

    // `false` sorts before `true`, so the order with a note comes first.
    let farthest_first = db
        .select(())
        .from(orders)
        .where_(gt(orders.id, OrderId(1)))
        .order_by((is_null(orders.note), desc(distance())))
        .limit(3)
        .all()
        .await
        .unwrap();
    assert_eq!(ids(&farthest_first), [2, 4, 3]);
}

// The `amountSql` half of Drizzle's `order by aliased cast columns`
// (`integration-tests/tests/pg/common-pt1.ts:359`), with the name written in
// the SQL.
#[tokio::test]
async fn a_name_written_in_sql_is_a_sort_key() {
    let db = connect(CREATE_ORDERS).await;

    let rows = db
        .select((
            orders.id,
            sql!(i64, "{} % 1000 as remainder", orders.total_cents),
        ))
        .from(orders)
        .order_by((desc(sql!(i64, "remainder")), desc(orders.id)))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (OrderId(3), 500),
            (OrderId(2), 500),
            (OrderId(1), 500),
            (OrderId(4), 0),
        ]
    );
}

#[tokio::test]
async fn limit_caps_the_row_count() {
    let db = connect(CREATE_ORDERS).await;

    let rows = db
        .select(())
        .from(orders)
        .order_by(asc(orders.id))
        .limit(2)
        .all()
        .await
        .unwrap();

    assert_eq!(ids(&rows), [1, 2]);
}

#[tokio::test]
async fn a_newtype_parameter_selects_by_primary_key() {
    let db = connect(CREATE_ORDERS).await;

    let rows = db
        .select(())
        .from(orders)
        .where_(eq(orders.id, OrderId(3)))
        .all()
        .await
        .unwrap();

    assert_eq!(ids(&rows), [3]);
}

#[tokio::test]
async fn like_ilike_and_between_filter_on_the_server() {
    let db = connect(CREATE_ORDERS).await;
    let select_ids = async |condition: Condition<shop::OrderTable>| {
        let rows = db
            .select(())
            .from(orders)
            .where_(condition)
            .order_by(orders.id)
            .all()
            .await
            .unwrap();
        ids(&rows)
    };

    assert_eq!(select_ids(like(orders.note, "GI%")).await, [] as [i64; 0]);
    assert_eq!(select_ids(ilike(orders.note, "GI%")).await, [2]);
    // A `NULL` note matches neither a pattern nor its negation.
    assert_eq!(select_ids(not_like(orders.note, "x%")).await, [2]);
    assert_eq!(
        select_ids(not_ilike(orders.note, "G%")).await,
        [] as [i64; 0]
    );
    // Both bounds are inclusive.
    assert_eq!(
        select_ids(between(orders.total_cents, 1500, 2500)).await,
        [2, 3]
    );
    assert_eq!(
        select_ids(not_between(orders.total_cents, 1500, 2500)).await,
        [1, 4]
    );
}

// Drizzle's SQL finds the opposite rows (decision #114).
#[tokio::test]
async fn is_null_of_a_negated_condition_finds_the_unknown_rows() {
    let db = connect(CREATE_ORDERS).await;
    let is_no_gift = || not(eq(orders.note, Some("gift".to_owned())));
    let find = |condition| {
        db.select(())
            .from(orders)
            .where_(condition)
            .order_by(orders.id)
            .all()
    };

    // `null = 'gift'` is neither true nor false.
    let unknown = find(is_null(is_no_gift())).await.unwrap();
    assert_eq!(ids(&unknown), [1, 3, 4]);
    let known = find(is_not_null(is_no_gift())).await.unwrap();
    assert_eq!(ids(&known), [2]);
}

#[tokio::test]
async fn a_sql_condition_and_a_sql_operand_run_on_the_server() {
    let db = connect(CREATE_ORDERS).await;

    let rows = db
        .select(())
        .from(orders)
        .where_(and([
            sql!("{} % 1000 = {}", orders.total_cents, 500_i64),
            // Without the cast Postgres reads `$2 - 25` as `integer`, which
            // an `i64` cannot bind to.
            gt(orders.created_at, sql!("{}::bigint - 25", 40_i64)),
        ]))
        .order_by(orders.id)
        .all()
        .await
        .unwrap();

    // Totals 500, 1500, 2500 end in 500, and created_at 20, 30, 40 exceed 15.
    assert_eq!(ids(&rows), [2, 3]);
}

#[tokio::test]
async fn a_hostile_string_in_sql_is_a_value_not_sql() {
    let db = connect(CREATE_ORDERS).await;
    // The payload of Drizzle's `snapshot.ts:64`, aimed at this table.
    let payload = "x'; drop table orders; --";

    let matched = db
        .select(())
        .from(orders)
        .where_(sql!("{} = {}", orders.note, payload))
        .all()
        .await
        .unwrap();
    let all = db.select(()).from(orders).all().await.unwrap();

    assert_eq!(ids(&matched), [] as [i64; 0]);
    assert_eq!(all.len(), 4);
}

#[tokio::test]
async fn numbers_booleans_and_texts_are_bound_and_decoded() {
    let db = connect(CREATE_ALL_TYPES).await;

    let rows = db
        .select(())
        .from(all_types)
        .where_(and([
            eq(all_types.small, -2),
            eq(all_types.int, 7),
            eq(all_types.big, 1 << 40),
            eq(all_types.real, 1.5),
            eq(all_types.double, -0.25),
            eq(all_types.flag, true),
            eq(all_types.text, "John"),
            eq(all_types.varchar, "Jane"),
        ]))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [AllTypes {
            small: -2,
            int: 7,
            big: 1 << 40,
            real: 1.5,
            double: -0.25,
            flag: true,
            text: "John".to_owned(),
            varchar: "Jane".to_owned(),
            missing: None,
        }]
    );
}

#[tokio::test]
async fn a_schema_qualified_table_runs() {
    // A real schema, unlike the temporary tables: the transaction is never
    // committed, so the schema disappears with the connection.
    let db = connect(
        "begin;
         create schema mizzle_select_test;
         create table mizzle_select_test.items (id integer primary key, name text not null);
         insert into mizzle_select_test.items values (1, 'pen'), (2, 'ink');",
    )
    .await;

    let rows = db
        .select(())
        .from(items)
        .where_(eq(items.name, "ink"))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [Item {
            id: 2,
            name: "ink".to_owned()
        }]
    );
}

#[tokio::test]
async fn a_field_type_that_does_not_match_the_column_is_a_decode_error() {
    let db = connect(
        "create temporary table users (id integer primary key);
         insert into users values (1);",
    )
    .await;

    let error = db.select(()).from(users).all().await.unwrap_err();

    let error = decode_error(error);
    assert_eq!(error.column(), "id");
    assert_eq!(
        error.reason(),
        &FromValueError::WrongType {
            expected: "bigint",
            found: "integer"
        }
    );
}

#[tokio::test]
async fn a_tuple_decode_error_names_the_postgres_column() {
    let db = connect("").await;

    let error = db
        .query_raw::<(i64,)>("select 1::integer as total", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(error.column(), "total");
}

#[tokio::test]
async fn an_unsupported_postgres_type_is_a_decode_error() {
    let db = connect(
        "create temporary table tokens (id inet primary key);
         insert into tokens values ('127.0.0.1');",
    )
    .await;

    let error = db.select(()).from(tokens).all().await.unwrap_err();

    let error = decode_error(error);
    assert_eq!(
        error.reason(),
        &FromValueError::UnsupportedType("inet".to_owned())
    );
}

#[tokio::test]
async fn a_missing_table_is_a_postgres_error() {
    let db = connect("").await;

    let error = db.select(()).from(orders).all().await.unwrap_err();

    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_TABLE));
}

#[tokio::test]
async fn a_parameter_of_the_wrong_type_is_a_postgres_error() {
    // The Rust field says `i64`, Postgres infers `integer` for the parameter.
    let db = connect("create temporary table users (id integer primary key);").await;

    let error = db
        .select(())
        .from(users)
        .where_(eq(users.id, 1))
        .all()
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot convert between the Rust type `i64` and the Postgres type `int4`",
    );
}

#[tokio::test]
async fn a_select_runs_inside_tokio_spawn_with_a_cloned_database() {
    // Fixed point 5: query futures are `Send` and can outlive the caller's
    // stack frame when they own a handle to the database.
    let db = connect(CREATE_ORDERS).await;

    let task_db = db.clone();
    let task = tokio::spawn(async move {
        task_db
            .select(())
            .from(orders)
            .where_(eq(orders.status, OrderStatus::Shipped))
            .all()
            .await
    });

    let rows = task.await.unwrap().unwrap();
    assert_eq!(ids(&rows), [3]);
}

#[tokio::test]
async fn a_handler_that_borrows_the_database_returns_a_send_future() {
    // An axum handler needs exactly this: a `Send` future that may borrow.
    // The bound is checked here without pulling axum in.
    fn assert_send<T: Send>(_: &T) {}
    async fn handler(db: &Database) -> Result<Vec<Order>, Error> {
        db.select(())
            .from(orders)
            .where_(eq(orders.id, OrderId(1)))
            .all()
            .await
    }
    let db = connect(CREATE_ORDERS).await;

    let future = handler(&db);
    assert_send(&future);

    assert_eq!(ids(&future.await.unwrap()), [1]);
}
