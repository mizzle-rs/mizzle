//! `Schema` and `define`: the list of tables that the migrations are generated
//! from.

use mizzle::prelude::*;
use mizzle::{Schema, define};

#[derive(Table)]
#[table(schema = "shop", name = "orders")]
struct Order {
    #[column(primary_key)]
    id: i64,
}

#[derive(Table)]
#[table(name = "outbox")]
struct OutboxEvent {
    #[column(primary_key)]
    id: i64,
    payload: String,
}

#[test]
fn a_schema_lists_its_tables_in_order() {
    let schema = Schema::new().table(orders).table(define(outbox));

    let names: Vec<_> = schema
        .tables()
        .iter()
        .map(|table| (table.info.schema, table.info.name))
        .collect();
    assert_eq!(names, [(Some("shop"), "orders"), (None, "outbox")]);
    assert_eq!(schema.tables()[1].info.columns, <OutboxEventTable>::COLUMNS);
}

#[test]
fn define_names_the_primary_key() {
    let schema = Schema::new()
        .table(define(orders).primary_key_name("orders_pk"))
        .table(define(outbox));

    let names: Vec<_> = schema
        .tables()
        .iter()
        .map(|table| table.primary_key_name.as_deref())
        .collect();
    assert_eq!(names, [Some("orders_pk"), None]);
}
