//! A `sql!` in `from` or in a join, run on Postgres. Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::{connect, postgres_error};
use mizzle::prelude::*;

#[derive(Debug, PartialEq, Table)]
#[table(name = "products")]
struct Product {
    id: i32,
    price: i32,
    tags: Vec<String>,
}

/// The rows of `unnest`, whose column has the name of its table.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "tag")]
struct Tag {
    tag: String,
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "new_prices")]
struct NewPrice {
    product_id: i32,
    price: i32,
}

struct Cheapest;

impl Alias for Cheapest {
    const NAME: &'static str = "cheapest";
}

const PRODUCTS: &str = "
    create temporary table products (id integer not null, price integer not null, tags text[] not null);
    insert into products values (1, 100, '{new,red}'), (2, 200, '{}'), (3, 300, '{red}');
";

#[tokio::test]
async fn a_function_is_read_as_rows() {
    let db = connect("").await;
    let words = vec!["a".to_owned(), "b".to_owned()];

    let rows = db
        .select(())
        .from(sql!("unnest({}::text[])", words).as_table(tag))
        .order_by(desc(tag.tag))
        .all()
        .await
        .unwrap();

    let row = |text: &str| Tag {
        tag: text.to_owned(),
    };
    assert_eq!(rows, [row("b"), row("a")]);
}

#[tokio::test]
async fn a_lateral_function_reads_the_table_before_it() {
    let db = connect(PRODUCTS).await;

    let rows = db
        .select((products.id, tag))
        .from(products)
        .left_join_lateral(
            sql!("unnest({})", products.tags).as_table(tag),
            sql!("true"),
        )
        .order_by((products.id, tag.tag))
        .all()
        .await
        .unwrap();

    let row = |text: &str| {
        Some(Tag {
            tag: text.to_owned(),
        })
    };
    assert_eq!(
        rows,
        [(1, row("new")), (1, row("red")), (2, None), (3, row("red"))]
    );
}

#[tokio::test]
async fn an_alias_names_whole_rows_of_a_sql() {
    let db = connect(PRODUCTS).await;
    let cheapest = products.alias::<Cheapest>();
    let query = sql!(
        "(select * from {} order by price limit {})",
        products,
        1_i64
    );

    let rows = db
        .select(())
        .from(query.as_table(cheapest))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [Product {
            id: 1,
            price: 100,
            tags: vec!["new".to_owned(), "red".to_owned()],
        }]
    );
}

#[tokio::test]
async fn an_update_reads_the_values_of_a_sql() {
    let db = connect(PRODUCTS).await;
    let prices = sql!(
        "(select * from unnest({}::int[], {}::int[]) as v (product_id, price))",
        vec![1, 3],
        vec![110, 330]
    );

    let changed = db
        .update(products)
        .from(prices.as_table(new_prices))
        .set(products.price, new_prices.price)
        .where_(eq(products.id, new_prices.product_id))
        .await
        .unwrap();

    assert_eq!(changed, 2);
    let rows = db
        .select((products.id, products.price))
        .from(products)
        .order_by(products.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, [(1, 110), (2, 200), (3, 330)]);
}

// Without its table name, `"price"` in the inner list would be the price of
// the outer product, and every product would match.
#[tokio::test]
async fn a_missing_column_of_a_sql_is_an_error() {
    let db = connect(PRODUCTS).await;
    let no_price = sql!("(select 1 as product_id)").as_table(new_prices);
    let prices = select((new_prices.price,)).from(no_price);

    let error = db
        .select(())
        .from(products)
        .where_(in_array(products.price, prices))
        .all()
        .await
        .unwrap_err();

    let error = postgres_error(error);
    assert_eq!(
        error.code().map(|code| code.code()),
        Some("42703"),
        "undefined_column"
    );
}
