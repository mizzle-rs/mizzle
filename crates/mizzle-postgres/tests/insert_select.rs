//! `insert ... select`, run on Postgres. Setup and isolation are described in
//! `common/mod.rs`. The cases ported from Drizzle are in `common_pt1.rs` and
//! `common_pt2.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "carts")]
struct Cart {
    id: i32,
    customer: String,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "customers")]
struct Customer {
    name: String,
    #[column(default = 0)]
    cart_count: i64,
    note: Option<String>,
}

struct Deleted;

impl Alias for Deleted {
    const NAME: &'static str = "deleted";
}

const CARTS: &str = "
    create temporary table carts (id integer not null, customer text not null);
    create temporary table customers (
        name text primary key,
        cart_count bigint not null default 0,
        note text default 'new'
    );
    insert into carts values (1, 'John'), (2, 'Jane'), (3, 'John');
";

fn customer(name: &str, cart_count: i64, note: Option<&str>) -> Customer {
    Customer {
        name: name.to_owned(),
        cart_count,
        note: note.map(str::to_owned),
    }
}

// The columns that the insert does not list get their defaults.
#[tokio::test]
async fn a_grouped_query_fills_the_listed_columns() {
    let db = connect(CARTS).await;
    let carts_per_customer = db
        .select((carts.customer, count()))
        .from(carts)
        .group_by(carts.customer)
        .order_by(carts.customer);

    let added = db
        .insert(customers)
        .columns((customers.name, customers.cart_count))
        .select(carts_per_customer)
        .returning()
        .await
        .unwrap();

    assert_eq!(
        added,
        [
            customer("Jane", 1, Some("new")),
            customer("John", 2, Some("new")),
        ]
    );
}

#[tokio::test]
async fn a_conflict_updates_from_the_row_of_the_query() {
    let db = connect(CARTS).await;
    db.insert(customers)
        .values(&customer("John", 7, None))
        .await
        .unwrap();
    let carts_per_customer = db
        .select((carts.customer, count()))
        .from(carts)
        .group_by(carts.customer);

    let written = db
        .insert(customers)
        .columns((customers.name, customers.cart_count))
        .select(carts_per_customer)
        .on_conflict_do_update(
            DoUpdate::target(customers.name)
                .set(customers.cart_count, excluded(customers.cart_count)),
        )
        .await
        .unwrap();

    assert_eq!(written, 2);
    let rows = db
        .select(())
        .from(customers)
        .order_by(customers.name)
        .all()
        .await;
    assert_eq!(
        rows.unwrap(),
        [customer("Jane", 1, Some("new")), customer("John", 2, None)]
    );
}

// Moves rows in one statement: the insert reads what the delete returned.
#[tokio::test]
async fn deleted_rows_are_inserted_into_another_table() {
    let db = connect(CARTS).await;
    let deleted = carts.cte_alias::<Deleted>();
    let delete_jane = delete(carts).where_(eq(carts.customer, "Jane")).returning();

    let moved = db
        .with([delete_jane.as_cte(deleted)])
        .insert(customers)
        .columns((customers.name, customers.note))
        .select(
            select((deleted.customer, sql!(Option<String>, "{}", "had a cart"))).from(cte(deleted)),
        )
        .await
        .unwrap();

    assert_eq!(moved, 1);
    let rows = db.select(()).from(customers).all().await.unwrap();
    assert_eq!(rows, [customer("Jane", 0, Some("had a cart"))]);
    let left = db.select((carts.id,)).from(carts).all().await.unwrap();
    assert_eq!(left, [(1,), (3,)]);
}

#[tokio::test]
async fn a_union_and_a_sql_query_fill_the_columns() {
    let db = connect(CARTS).await;
    let names = || select((carts.customer,)).from(carts);

    let from_union = db
        .insert(customers)
        .columns((customers.name,))
        .select(names().where_(eq(carts.id, 1)).union(names()))
        .await
        .unwrap();
    assert_eq!(from_union, 2);

    let from_sql = db
        .insert(customers)
        .select(sql!(
            "select customer || {}, 5, null from {} where {}",
            "!",
            carts,
            lt(carts.id, 3)
        ))
        .returning()
        .await
        .unwrap();
    assert_eq!(
        from_sql,
        [customer("John!", 5, None), customer("Jane!", 5, None)]
    );
}

#[tokio::test]
async fn a_query_without_rows_inserts_nothing() {
    let db = connect(CARTS).await;
    let nobody = || {
        let names = select((carts.customer,)).from(carts);
        db.insert(customers)
            .columns((customers.name,))
            .select(names.where_(eq(carts.id, 9)))
    };

    assert_eq!(nobody().await.unwrap(), 0);
    assert_eq!(nobody().returning().await.unwrap(), []);
}
