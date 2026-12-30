//! What the domain crate can check without a driver: the SQL of a query on its
//! table, and its value types. `examples/rct-orders-service` runs such queries.

use mizzle::prelude::*;
use rct_orders::domain::{OrderStatus, orders};

#[test]
fn the_core_table_renders_schema_qualified_sql() {
    let (sql, params) = select(())
        .from(orders)
        .where_(eq(orders.status, OrderStatus::Placed))
        .order_by(desc(orders.created_at))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "status", "created_at", "updated_at", "version" from "orders"."orders" where "orders"."orders"."status" = $1 order by "orders"."orders"."created_at" desc"#
    );
    assert_eq!(params, [Value::Text("placed".to_owned())]);
}

#[test]
fn an_unknown_status_label_is_an_error_not_a_panic() {
    let error = OrderStatus::from_value(ValueRef::Text("lost")).unwrap_err();

    assert_eq!(error.to_string(), "`OrderStatus` has no label `lost`");
}
