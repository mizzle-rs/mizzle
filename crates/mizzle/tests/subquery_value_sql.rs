//! A subquery as one value: in a column list, in a comparison and in an
//! update, rendered with `to_sql()` and no database.
//!
//! Drizzle renders one in a list as `(<query>) "name"`
//! (`drizzle-orm/src/pg-core/dialect.ts:369`). Here the name is optional, and
//! has an `as` before it like every other name.

mod unreachable_database;

use mizzle::prelude::*;
use unreachable_database::UnreachableDatabase;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "customers")]
    pub struct Customer {
        id: i32,
        name: String,
        best_order_cents: Option<i64>,
    }

    #[derive(Table)]
    #[table(name = "orders")]
    pub struct Order {
        id: i32,
        customer_id: i32,
        cents: i64,
        discount_cents: Option<i64>,
    }

    #[derive(Table)]
    #[table(subquery, name = "customer_totals")]
    pub struct CustomerTotal {
        id: i32,
        order_count: Option<i64>,
    }
}

use tables::{OrderTable, customer_totals, customers, orders};

/// The highest price among all orders.
fn highest_price() -> Select<OrderTable, (), (Expr<Option<i64>, OrderTable>,)> {
    select((max(orders.cents),)).from(orders)
}

/// What follows `where ` in the query.
fn where_text(sql: &str) -> &str {
    sql.split_once(" where ").map_or("", |(_, after)| after)
}

#[test]
fn a_correlated_subquery_in_a_list_can_be_named_and_sorted_by() {
    let order_count = select((count(),))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id))
        .as_value()
        .as_("order_count");
    let query = select((customers.name, order_count.clone()))
        .from(customers)
        .order_by(desc(order_count));

    assert_eq!(
        query.to_sql().0,
        r#"select "name", (select count(*) from "orders" where "orders"."customer_id" = "customers"."id") as "order_count" from "customers" order by "order_count" desc"#
    );
}

#[test]
fn a_value_is_one_option_also_of_a_nullable_column() {
    let query = select((
        select((orders.cents,)).from(orders).limit(1).as_value(),
        select((orders.discount_cents,))
            .from(orders)
            .limit(1)
            .as_value(),
    ))
    .from(customers);

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select (select "orders"."cents" from "orders" limit $1), (select "orders"."discount_cents" from "orders" limit $2) from "customers""#
    );
    assert_eq!(params, [Value::I64(1), Value::I64(1)]);
}

#[test]
fn a_comparison_takes_the_subquery_itself() {
    let highest = select(())
        .from(orders)
        .where_(gt(orders.cents, highest_price()));
    assert_eq!(
        where_text(&highest.to_sql().0),
        r#""orders"."cents" > (select max("orders"."cents") from "orders")"#
    );

    // A column that is not nullable, on both sides.
    let not_nullable = select((orders.cents,)).from(orders).limit(1);
    let same_price = select(())
        .from(orders)
        .where_(eq(orders.cents, not_nullable.clone()));
    assert_eq!(
        where_text(&same_price.to_sql().0),
        r#""orders"."cents" = (select "orders"."cents" from "orders" limit $1)"#
    );

    // A nullable left side.
    let best = select(())
        .from(customers)
        .where_(eq(customers.best_order_cents, not_nullable));
    assert_eq!(
        where_text(&best.to_sql().0),
        r#""customers"."best_order_cents" = (select "orders"."cents" from "orders" limit $1)"#
    );
}

#[test]
fn a_comparison_takes_a_correlated_or_combined_subquery() {
    let latest_order_id = select((max(orders.id),))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id));
    let (sql, _) = select(())
        .from(customers)
        .where_(lt(customers.id, latest_order_id))
        .to_sql();
    assert_eq!(
        where_text(&sql),
        r#""customers"."id" < (select max("orders"."id") from "orders" where "orders"."customer_id" = "customers"."id")"#
    );

    let ids = || select((orders.id,)).from(orders);
    let combined = ids().union(ids()).order_by(orders.id).limit(1);
    let (sql, _) = select(())
        .from(customers)
        .where_(eq(customers.id, combined))
        .to_sql();
    assert_eq!(
        where_text(&sql),
        r#""customers"."id" = ((select "orders"."id" from "orders") union (select "orders"."id" from "orders") order by "id" limit $1)"#
    );
}

#[test]
fn a_value_is_an_expression_for_sql_and_the_left_side() {
    let without_null = sql!(i64, "coalesce({}, 0)", highest_price().as_value());
    let query = select((without_null,))
        .from(customers)
        .where_(gt(highest_price().as_value(), Some(100)));

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select coalesce((select max("orders"."cents") from "orders"), 0) from "customers" where (select max("orders"."cents") from "orders") > $1"#
    );
    assert_eq!(params, [Value::I64(100)]);
}

#[test]
fn an_update_writes_a_value() {
    let best = select((max(orders.cents),))
        .from(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id));
    let (sql, _) = update(customers)
        .set(customers.best_order_cents, best.as_value())
        .to_sql();

    assert_eq!(
        sql,
        r#"update "customers" set "best_order_cents" = (select max("orders"."cents") from "orders" where "orders"."customer_id" = "customers"."id")"#
    );
}

// The value takes the name of its field in the struct of the subquery, as any
// other expression does.
#[test]
fn a_value_in_the_list_of_a_subquery_in_from_gets_the_name_of_its_field() {
    let totals = select((customers.id, highest_price().as_value())).from(customers);
    let (sql, _) = select(()).from(totals.as_(customer_totals)).to_sql();

    assert_eq!(
        sql,
        r#"select "customer_totals"."id", "customer_totals"."order_count" from (select "customers"."id", (select max("orders"."cents") from "orders") as "order_count" from "customers") "customer_totals""#
    );
}

#[test]
fn a_table_count_as_a_value_is_never_null() {
    let db = &UnreachableDatabase;
    let expensive = db.count(orders).where_(gt(orders.cents, 100));
    let of_customer = db
        .count(orders)
        .correlated_with(customers)
        .where_(eq(orders.customer_id, customers.id));

    let query =
        select((expensive.as_value(), of_customer.as_value().as_("orders"))).from(customers);

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select (select count(*) from "orders" where "orders"."cents" > $1), (select count(*) from "orders" where "orders"."customer_id" = "customers"."id") as "orders" from "customers""#
    );
    assert_eq!(params, [Value::I64(100)]);
}
