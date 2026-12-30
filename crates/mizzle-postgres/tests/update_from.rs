//! `update .. from` on Postgres: which rows it changes, what it returns, and
//! which mistakes are errors. Drizzle's own cases are in `common_pt2.rs`.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use common::connect;
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::Error;

#[derive(Debug, PartialEq, Table)]
#[table(name = "products")]
struct Product {
    #[column(primary_key)]
    id: i32,
    stock: i32,
    supplier_id: Option<i32>,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "order_lines")]
struct OrderLine {
    product_id: i32,
    quantity: i32,
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "suppliers")]
struct Supplier {
    id: i32,
    name: String,
}

const SETUP: &str = "
    create temporary table products (id integer primary key, stock integer not null, supplier_id integer);
    create temporary table order_lines (product_id integer not null, quantity integer not null);
    create temporary table suppliers (id integer not null, name text not null);
    insert into products values (1, 10, null), (2, 20, null), (3, 30, null);
    insert into order_lines values (1, 4), (2, 5);
    insert into suppliers values (7, 'Acme');";

fn product(id: i32, stock: i32, supplier_id: Option<i32>) -> Product {
    Product {
        id,
        stock,
        supplier_id,
    }
}

#[tokio::test]
async fn only_rows_with_a_match_are_updated() {
    let db = connect(SETUP).await;

    let affected = db
        .update(products)
        .from(order_lines)
        .set(
            products.stock,
            sql!("{} - {}", products.stock, order_lines.quantity),
        )
        .where_(eq(order_lines.product_id, products.id))
        .await
        .unwrap();

    assert_eq!(affected, 2);
    let selected = db
        .select(())
        .from(products)
        .order_by(products.id)
        .all()
        .await;
    assert_eq!(
        selected.unwrap(),
        [
            product(1, 6, None),
            product(2, 15, None),
            product(3, 30, None)
        ]
    );
}

/// The updated row is there although the first FROM table has no match, so it
/// is not an `Option`. The missing table's column writes `NULL`.
#[tokio::test]
async fn a_right_join_leaves_the_updated_row_in_place() {
    let db = connect(SETUP).await;

    let row: (Product, Option<OrderLine>, Supplier) = db
        .update(products)
        .from(order_lines)
        .right_join(suppliers, eq(order_lines.product_id, suppliers.id))
        .set(products.supplier_id, order_lines.product_id)
        .where_(eq(products.id, 1))
        .returning()
        .one()
        .await
        .unwrap();

    let acme = Supplier {
        id: 7,
        name: "Acme".to_owned(),
    };
    assert_eq!(row, (product(1, 10, None), None, acme));
}

#[tokio::test]
async fn returning_columns_reads_every_table() {
    let db = connect(SETUP).await;

    let row: (i32, Supplier, Option<(i32, i32)>) = db
        .update(products)
        .from(suppliers)
        .left_join(order_lines, eq(order_lines.product_id, suppliers.id))
        .set(products.supplier_id, suppliers.id)
        .where_(eq(products.id, 3))
        .returning_columns((
            products.id,
            suppliers,
            (order_lines.product_id, order_lines.quantity),
        ))
        .optional()
        .await
        .unwrap()
        .unwrap();

    let acme = Supplier {
        id: 7,
        name: "Acme".to_owned(),
    };
    assert_eq!(row, (3, acme, None));
}

#[tokio::test]
async fn an_empty_condition_updates_nothing() {
    let db = connect(SETUP).await;

    let update = db
        .update(products)
        .from(order_lines)
        .set(products.stock, 0)
        .where_(and([]));
    let error = update.clone().await.unwrap_err();
    assert!(matches!(error, Error::Query(QueryError::EmptyCondition)));
    let error = update.returning().await.unwrap_err();
    assert!(matches!(error, Error::Query(QueryError::EmptyCondition)));

    let untouched = db.select(()).from(products).where_(eq(products.stock, 0));
    assert_eq!(untouched.all().await.unwrap(), []);
}

/// How many pieces of a product were ordered.
#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "ordered")]
struct Ordered {
    product_id: i32,
    pieces: Option<i64>,
}

/// The pieces ordered of each product, in lines of at least `quantity`.
fn pieces_in_lines_of(quantity: i32) -> Subquery<OrderedTable> {
    select((order_lines.product_id, sum(order_lines.quantity)))
        .from(order_lines)
        .where_(gte(order_lines.quantity, quantity))
        .group_by(order_lines.product_id)
        .as_(ordered)
}

// `update .. from order_lines` alone would subtract one of the two lines of
// product 1. The subquery adds them up first.
#[tokio::test]
async fn a_subquery_adds_up_several_matches() {
    let db = connect(SETUP).await;
    let line = OrderLine {
        product_id: 1,
        quantity: 3,
    };
    db.insert(order_lines).values(&line).await.unwrap();

    let mut rows: Vec<(Product, Ordered)> = db
        .update(products)
        .from(pieces_in_lines_of(1))
        .set(
            products.stock,
            sql!("{} - {}::integer", products.stock, ordered.pieces),
        )
        .where_(eq(ordered.product_id, products.id))
        .returning()
        .await
        .unwrap();

    rows.sort_by_key(|(product, _)| product.id);
    let ordered_pieces = |product_id, pieces| Ordered {
        product_id,
        pieces: Some(pieces),
    };
    assert_eq!(
        rows,
        [
            (product(1, 3, None), ordered_pieces(1, 7)),
            (product(2, 15, None), ordered_pieces(2, 5)),
        ]
    );
}

#[tokio::test]
async fn a_left_joined_subquery_without_a_match_is_none() {
    let db = connect(SETUP).await;

    let row: (i32, Option<Ordered>) = db
        .update(products)
        .from(suppliers)
        .left_join(
            pieces_in_lines_of(100),
            eq(ordered.product_id, suppliers.id),
        )
        .set(products.supplier_id, suppliers.id)
        .where_(eq(products.id, 3))
        .returning_columns((products.id, ordered))
        .one()
        .await
        .unwrap();

    assert_eq!(row, (3, None));
}
