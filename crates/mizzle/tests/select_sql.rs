//! SQL text and parameters of `select(()).from().where_().order_by().limit()`,
//! rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's renderer: the select list of a single table
//! is unqualified (`drizzle-orm/src/pg-core/dialect.ts:269`), columns elsewhere
//! are qualified with schema and table (`drizzle-orm/src/sql/sql.ts:197`),
//! `and` wraps each condition in parentheses
//! (`drizzle-orm/src/sql/expressions/conditions.ts:92`), and `limit` is a
//! parameter (`dialect.ts:538`).

mod common;

use common::{OrderId, OrderStatus};
use mizzle::prelude::*;

/// An rct-shaped table in a schema, and two plain ones.
#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod shop {
    use super::{OrderId, OrderStatus};
    use mizzle::Table;

    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    pub struct Order {
        #[column(primary_key)]
        id: OrderId,
        status: OrderStatus,
        total_cents: i64,
        discount_cents: i64,
        note: Option<String>,
        created_at: i64,
    }

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(name = "odd\"table", ident = odd)]
    pub struct Odd {
        #[column(name = "odd\"column")]
        value: i32,
    }
}

use shop::{odd, orders, users};

const ORDERS_SELECT: &str = r#"select "id", "status", "total_cents", "discount_cents", "note", "created_at" from "shop"."orders""#;

#[test]
fn select_lists_every_column_unqualified() {
    let (sql, params) = select(()).from(users).to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users""#);
    assert_eq!(params, []);
}

#[test]
fn select_from_a_schema_qualifies_the_table() {
    let (sql, params) = select(()).from(orders).to_sql();
    assert_eq!(sql, ORDERS_SELECT);
    assert_eq!(params, []);
}

#[test]
fn where_eq_binds_the_value_as_a_parameter() {
    let (sql, params) = select(())
        .from(users)
        .where_(eq(users.name, "John"))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" where "users"."name" = $1"#
    );
    assert_eq!(params, [Value::Text("John".to_owned())]);
}

#[test]
fn where_on_a_schema_table_qualifies_the_column_with_the_schema() {
    let (sql, params) = select(())
        .from(orders)
        .where_(eq(orders.id, OrderId(7)))
        .to_sql();
    assert_eq!(
        sql,
        format!(r#"{ORDERS_SELECT} where "shop"."orders"."id" = $1"#)
    );
    assert_eq!(params, [Value::I64(7)]);
}

#[test]
fn and_wraps_each_condition_in_parentheses() {
    let (sql, params) = select(())
        .from(orders)
        .where_(and([
            eq(orders.status, OrderStatus::Placed),
            gt(orders.total_cents, 1000),
        ]))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{ORDERS_SELECT} where (("shop"."orders"."status" = $1) and ("shop"."orders"."total_cents" > $2))"#
        )
    );
    assert_eq!(params, [Value::Text("placed".to_owned()), Value::I64(1000)]);
}

#[test]
fn comparing_two_columns_binds_no_parameter() {
    let (sql, params) = select(())
        .from(orders)
        .where_(gt(orders.total_cents, orders.discount_cents))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{ORDERS_SELECT} where "shop"."orders"."total_cents" > "shop"."orders"."discount_cents""#
        )
    );
    assert_eq!(params, []);
}

#[test]
fn an_optional_column_compares_with_an_option() {
    let (sql, params) = select(())
        .from(orders)
        .where_(eq(orders.note, Some("gift".to_owned())))
        .to_sql();
    assert_eq!(
        sql,
        format!(r#"{ORDERS_SELECT} where "shop"."orders"."note" = $1"#)
    );
    assert_eq!(params, [Value::Text("gift".to_owned())]);
}

#[test]
fn a_second_where_joins_the_first_with_and() {
    let (sql, params) = select(())
        .from(users)
        .where_(eq(users.name, "John"))
        .where_(or([eq(users.id, 1), eq(users.id, 2)]))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" where (("users"."name" = $1) and ((("users"."id" = $2) or ("users"."id" = $3))))"#
    );
    assert_eq!(
        params,
        [Value::Text("John".to_owned()), Value::I32(1), Value::I32(2)]
    );
}

#[test]
fn an_empty_where_keeps_the_other_conditions_of_a_select() {
    let filtered = r#"select "id", "name" from "users" where "users"."id" = $1"#;

    let empty_last = select(())
        .from(users)
        .where_(eq(users.id, 1))
        .where_(and([]));
    assert_eq!(empty_last.to_sql().0, filtered);

    let empty_first = select(())
        .from(users)
        .where_(and([]))
        .where_(eq(users.id, 1));
    assert_eq!(empty_first.to_sql().0, filtered);
}

#[test]
fn order_by_a_column_renders_the_qualified_column() {
    let (sql, _) = select(()).from(users).order_by(users.name).to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" order by "users"."name""#
    );
}

#[test]
fn order_by_asc_and_desc_append_the_direction() {
    let (ascending, _) = select(()).from(users).order_by(asc(users.name)).to_sql();
    let (descending, _) = select(()).from(users).order_by(desc(users.name)).to_sql();
    assert_eq!(
        ascending,
        r#"select "id", "name" from "users" order by "users"."name" asc"#
    );
    assert_eq!(
        descending,
        r#"select "id", "name" from "users" order by "users"."name" desc"#
    );
}

// Drizzle's `orderBy(asc(cars.year), desc(cars.price))`
// (`drizzle-orm/src/pg-core/query-builders/select.ts:985`).
#[test]
fn order_by_a_tuple_sorts_by_each_key_in_order() {
    let (sql, _) = select(())
        .from(orders)
        .order_by((
            orders.status,
            desc(orders.total_cents),
            asc(orders.created_at),
        ))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{ORDERS_SELECT} order by "shop"."orders"."status", "shop"."orders"."total_cents" desc, "shop"."orders"."created_at" asc"#
        )
    );
}

#[test]
fn order_by_a_list_built_at_run_time() {
    let mut keys = vec![desc(users.name)];
    keys.push(asc(users.id));
    let (sql, _) = select(()).from(users).order_by(keys).to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" order by "users"."name" desc, "users"."id" asc"#
    );
}

// Drizzle has this only for the keys of an index (`t.name.desc().nullsLast()`).
#[test]
fn a_sort_key_says_where_nulls_go() {
    let (sql, _) = select(())
        .from(users)
        .order_by((desc(users.name).nulls_last(), asc(users.id).nulls_first()))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" order by "users"."name" desc nulls last, "users"."id" asc nulls first"#
    );

    let (sql, _) = select(())
        .from(users)
        .order_by(desc(and([])).nulls_last())
        .to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users""#);
}

#[test]
fn order_by_an_empty_list_renders_no_order_by() {
    let no_keys: Vec<OrderBy<_>> = Vec::new();
    let (sql, _) = select(()).from(users).order_by(no_keys).to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users""#);
}

#[test]
fn a_run_time_list_inside_a_tuple_joins_the_other_keys() {
    let query =
        |keys: Vec<OrderBy<_>>| select(()).from(users).order_by((keys, users.id)).to_sql().0;
    assert_eq!(
        query(vec![desc(users.name)]),
        r#"select "id", "name" from "users" order by "users"."name" desc, "users"."id""#
    );
    assert_eq!(
        query(Vec::new()),
        r#"select "id", "name" from "users" order by "users"."id""#
    );
}

#[test]
fn a_second_order_by_replaces_every_key_of_the_first() {
    let (sql, _) = select(())
        .from(users)
        .order_by((users.name, users.id))
        .order_by(desc(users.id))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" order by "users"."id" desc"#
    );
}

// Drizzle's `asc(column: AnyColumn | SQLWrapper)`
// (`drizzle-orm/src/sql/expressions/select.ts:24`, `desc` at `:44`).
#[test]
fn order_by_an_sql_expression_alone_and_with_a_direction() {
    let query = |keys: Vec<OrderBy<_>>| select(()).from(users).order_by(keys).to_sql().0;
    let (plain, _) = select(())
        .from(users)
        .order_by(sql!(String, "lower({})", users.name))
        .to_sql();
    assert_eq!(
        plain,
        r#"select "id", "name" from "users" order by lower("users"."name")"#
    );
    assert_eq!(
        query(vec![
            asc(sql!(String, "lower({})", users.name)),
            desc(sql!(i32, "length({})", users.name)),
        ]),
        r#"select "id", "name" from "users" order by lower("users"."name") asc, length("users"."name") desc"#
    );
}

#[test]
fn an_sql_sort_key_joins_columns_in_a_tuple_and_numbers_its_parameters() {
    let (sql, params) = select(())
        .from(orders)
        .where_(gt(orders.total_cents, 1000))
        .order_by((
            desc(sql!(
                i64,
                "coalesce({}, {}::bigint)",
                orders.discount_cents,
                5_i64
            )),
            orders.id,
        ))
        .limit(10)
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{ORDERS_SELECT} where "shop"."orders"."total_cents" > $1 order by coalesce("shop"."orders"."discount_cents", $2::bigint) desc, "shop"."orders"."id" limit $3"#
        )
    );
    assert_eq!(params, [Value::I64(1000), Value::I64(5), Value::I64(10)]);
}

#[test]
fn a_condition_is_a_sort_key() {
    let (sql, _) = select(())
        .from(orders)
        .order_by((is_null(orders.note), desc(is_not_null(orders.note))))
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{ORDERS_SELECT} order by ("shop"."orders"."note" is null), ("shop"."orders"."note" is not null) desc"#
        )
    );
}

// Drizzle renders the direction alone here, which Postgres rejects.
#[test]
fn an_empty_expression_adds_no_sort_key() {
    let (none, _) = select(())
        .from(users)
        .order_by((and([]), desc(and([]))))
        .to_sql();
    assert_eq!(none, r#"select "id", "name" from "users""#);

    let (sql, _) = select(())
        .from(users)
        .order_by((asc(and([])), users.id, and([]), desc(users.name)))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" order by "users"."id", "users"."name" desc"#
    );
}

#[test]
fn limit_is_a_parameter() {
    let (sql, params) = select(()).from(users).limit(10).to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users" limit $1"#);
    assert_eq!(params, [Value::I64(10)]);
}

#[test]
fn full_chain_numbers_parameters_in_clause_order() {
    let (sql, params) = select(())
        .from(orders)
        .where_(and([
            eq(orders.status, OrderStatus::Placed),
            gt(orders.total_cents, 1000),
        ]))
        .order_by(desc(orders.created_at))
        .limit(10)
        .to_sql();
    assert_eq!(
        sql,
        format!(
            r#"{ORDERS_SELECT} where (("shop"."orders"."status" = $1) and ("shop"."orders"."total_cents" > $2)) order by "shop"."orders"."created_at" desc limit $3"#
        )
    );
    assert_eq!(
        params,
        [
            Value::Text("placed".to_owned()),
            Value::I64(1000),
            Value::I64(10)
        ]
    );
}

#[test]
fn to_sql_twice_gives_the_same_query() {
    let query = select(())
        .from(users)
        .where_(eq(users.name, "John"))
        .limit(1);
    assert_eq!(query.to_sql(), query.to_sql());
}

#[test]
fn double_quotes_in_names_are_doubled() {
    let (sql, _) = select(()).from(odd).where_(eq(odd.value, 1)).to_sql();
    assert_eq!(
        sql,
        r#"select "odd""column" from "odd""table" where "odd""table"."odd""column" = $1"#
    );
}
