//! `numeric` columns on Postgres, read and written as `mizzle::Numeric`.
//! Setup and isolation are described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect};
use mizzle::Numeric;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "products")]
struct Product {
    id: i32,
    price: Numeric,
    discount: Option<Numeric>,
}

const CREATE_PRODUCTS: &str = "create temporary table products (
    id integer primary key,
    price numeric not null,
    discount numeric(10, 2)
);";

#[expect(clippy::expect_used, reason = "test data fails the test loudly")]
fn numeric(text: &str) -> Numeric {
    text.parse().expect("valid numeric text")
}

fn product(id: i32, price: &str) -> Product {
    Product {
        id,
        price: numeric(price),
        discount: None,
    }
}

#[tokio::test]
async fn numeric_values_round_trip() {
    let db = connect(CREATE_PRODUCTS).await;
    let rows = [
        // Drizzle's `RQB v2 numeric precision preserved` values (`common-pt1.ts:2831`).
        product(1, "302312.1010"),
        product(2, "1010101010101010101.202020020202020202022020"),
        product(3, "-0.0001"),
        product(4, "0.00"),
        product(5, "10000"),
        product(6, "NaN"),
        product(7, "Infinity"),
        product(8, "-Infinity"),
        Product {
            id: 9,
            price: numeric("2.50"),
            discount: Some(numeric("0.25")),
        },
    ];

    let inserted = db.insert(products).values(&rows).returning().await.unwrap();
    let selected = db
        .select(())
        .from(products)
        .order_by(products.id)
        .all()
        .await
        .unwrap();

    assert_eq!(inserted, rows);
    assert_eq!(selected, rows);
}

#[tokio::test]
async fn postgres_prints_the_same_numeric() {
    let db = connect(CREATE_PRODUCTS).await;
    let rows = [
        product(1, "302312.1010"),
        product(2, "-1234567.0001"),
        product(3, "0.0001"),
    ];
    db.insert(products).values(&rows).await.unwrap();

    let text: Vec<(String,)> = db
        .query_raw("select price::text from products order by id", &[])
        .await
        .unwrap();

    assert_eq!(
        text,
        [
            ("302312.1010".to_owned(),),
            ("-1234567.0001".to_owned(),),
            ("0.0001".to_owned(),)
        ]
    );
}

#[tokio::test]
async fn numeric_computed_by_postgres_reads_back() {
    let db = connect(CREATE_PRODUCTS).await;

    let rows: Vec<(Numeric, Numeric, Numeric)> = db
        .query_raw("select 1.10 * 3, 2::numeric / 3, round(1234.5678, -2)", &[])
        .await
        .unwrap();

    assert_eq!(
        rows,
        [(
            numeric("3.30"),
            numeric("0.66666666666666666667"),
            numeric("1200")
        )]
    );
}

#[tokio::test]
async fn a_numeric_column_with_a_scale_rounds_on_insert() {
    let db = connect(CREATE_PRODUCTS).await;
    let row = Product {
        id: 1,
        price: numeric("1"),
        discount: Some(numeric("0.125")),
    };

    let inserted = db.insert(products).values(&row).returning().await.unwrap();

    assert_eq!(inserted[0].discount, Some(numeric("0.13")));
}

#[tokio::test]
async fn a_numeric_column_compares_with_a_value() {
    let db = connect(CREATE_PRODUCTS).await;
    // Drizzle's `with ... update` prices (`common-pt1.ts:2389`).
    let rows = [
        product(1, "10.99"),
        product(2, "25.85"),
        product(3, "32.99"),
        product(4, "2.50"),
        product(5, "4.59"),
    ];
    db.insert(products).values(&rows).await.unwrap();

    let cheap = db
        .select(())
        .from(products)
        .where_(lt(products.price, numeric("15.474")))
        .order_by(products.id)
        .all()
        .await
        .unwrap();

    assert_eq!(cheap, [rows[0].clone(), rows[3].clone(), rows[4].clone()]);
}

#[tokio::test]
async fn a_numeric_parameter_for_a_text_column_is_a_postgres_error() {
    let db = connect("create temporary table notes (body text not null);").await;

    let error = db
        .query_raw::<(String,)>(
            "select body from notes where body = $1",
            &[(&numeric("1.5").into_value()).into()],
        )
        .await
        .unwrap_err();

    assert_postgres_error(
        error,
        "cannot bind a `numeric` value to a parameter of Postgres type `text`",
    );
}
