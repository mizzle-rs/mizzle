//! SQL text and parameters of `insert(table).values(..)` and `.returning()`,
//! rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's `buildInsertQuery`
//! (`drizzle-orm/src/pg-core/dialect.ts:629`): every column of the table in
//! field order, one `($1, $2)` group per row, and a `returning` list of
//! unqualified columns, as for a single-table select (`dialect.ts:269`).

mod common;

use common::{OrderId, OrderStatus};
use mizzle::prelude::*;

#[derive(Debug, Clone, Table)]
#[table(schema = "shop", name = "orders")]
struct Order {
    #[column(primary_key)]
    id: OrderId,
    status: OrderStatus,
    total_cents: i64,
    note: Option<String>,
}

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

fn order(id: i64, note: Option<&str>) -> Order {
    Order {
        id: OrderId(id),
        status: OrderStatus::Placed,
        total_cents: 1000 + id,
        note: note.map(str::to_owned),
    }
}

#[test]
fn insert_one_row_lists_every_column() {
    let user = User {
        id: 1,
        name: "John".to_owned(),
    };

    let (sql, params) = insert(users).values(&user).to_sql();

    assert_eq!(sql, r#"insert into "users" ("id", "name") values ($1, $2)"#);
    assert_eq!(params, [Value::I32(1), Value::Text("John".to_owned())]);
}

#[test]
fn many_parameters_are_numbered_in_order() {
    let rows = vec![
        User {
            id: 1,
            name: "John".to_owned()
        };
        5_001
    ];

    let (sql, params) = insert(users).values(&rows).to_sql();

    let groups: Vec<String> = (1..=5_001)
        .map(|row| format!("(${}, ${})", row * 2 - 1, row * 2))
        .collect();
    let expected = format!(
        r#"insert into "users" ("id", "name") values {}"#,
        groups.join(", ")
    );
    // Not `assert_eq!`, which would print 60 kB of SQL.
    assert!(sql == expected, "a parameter has the wrong number");
    assert_eq!(params.len(), 10_002);
}

#[test]
fn insert_qualifies_the_table_with_its_schema() {
    let (sql, params) = insert(orders).values(&order(7, None)).to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4)"#
    );
    assert_eq!(
        params,
        [
            Value::I64(7),
            Value::Text("placed".to_owned()),
            Value::I64(1007),
            Value::Null,
        ]
    );
}

#[test]
fn insert_many_rows_numbers_parameters_across_rows() {
    let rows = [order(1, Some("gift")), order(2, None)];

    let (sql, params) = insert(orders).values(&rows).to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4), ($5, $6, $7, $8)"#
    );
    assert_eq!(
        params,
        [
            Value::I64(1),
            Value::Text("placed".to_owned()),
            Value::I64(1001),
            Value::Text("gift".to_owned()),
            Value::I64(2),
            Value::Text("placed".to_owned()),
            Value::I64(1002),
            Value::Null,
        ]
    );
}

#[test]
fn insert_accepts_a_vec_and_a_slice_of_rows() {
    let rows = vec![order(1, None), order(2, None)];
    let expected = insert(orders)
        .values(&[order(1, None), order(2, None)])
        .to_sql();

    assert_eq!(insert(orders).values(&rows).to_sql(), expected);
    assert_eq!(insert(orders).values(rows.as_slice()).to_sql(), expected);
}

#[test]
fn insert_returning_lists_every_column_unqualified() {
    let (sql, params) = insert(orders).values(&order(7, None)).returning().to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4) returning "id", "status", "total_cents", "note""#
    );
    assert_eq!(params.len(), 4);
}

#[test]
fn partial_row_renders_default_for_unset_columns() {
    let row = PartialRow::new(orders)
        .set(orders.status, OrderStatus::Placed)
        .set(orders.total_cents, 1000);

    let (sql, params) = insert(orders).values(&row).to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values (default, $1, $2, default)"#
    );
    assert_eq!(params, [Value::Text("placed".to_owned()), Value::I64(1000)]);
}

#[test]
fn partial_row_with_nothing_set_is_all_defaults() {
    let (sql, params) = insert(users).values(&PartialRow::new(users)).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, default)"#
    );
    assert_eq!(params, []);
}

#[test]
fn partial_rows_number_parameters_across_rows() {
    let rows = [
        PartialRow::new(users).set(users.name, "John"),
        PartialRow::new(users),
        PartialRow::new(users)
            .set(users.id, 3)
            .set(users.name, "Jack"),
    ];

    let (sql, params) = insert(users).values(&rows).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1), (default, default), ($2, $3)"#
    );
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::I32(3),
            Value::Text("Jack".to_owned()),
        ]
    );
}

#[test]
fn partial_row_set_twice_keeps_the_last_value() {
    let row = PartialRow::new(users)
        .set(users.name, "John")
        .set(users.name, "Jane".to_owned());

    let (_, params) = insert(users).values(&row).to_sql();

    assert_eq!(params, [Value::Text("Jane".to_owned())]);
}

#[test]
fn partial_row_sets_a_nullable_column_to_null() {
    let row = PartialRow::new(orders).set(orders.note, None);

    let (sql, params) = insert(orders).values(&row).returning().to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values (default, default, default, $1) returning "id", "status", "total_cents", "note""#
    );
    assert_eq!(params, [Value::Null]);
}

#[test]
fn partial_row_takes_a_sql_expression_as_a_value() {
    // Drizzle's `values({ name: sql`${'John'}` })`, common-pt1.ts:978
    let row = PartialRow::new(users).set(users.name, sql!("{}", "John"));

    let (sql, params) = insert(users).values(&row).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1)"#
    );
    assert_eq!(params, [Value::Text("John".to_owned())]);
}

#[test]
fn a_sql_expression_without_arguments_renders_as_written() {
    // Drizzle's `values({ name: sql`'Jo   h     n'` })`, common-pt1.ts:1088
    let row = PartialRow::new(users).set(users.name, sql!("'Jo   h     n'"));

    let (sql, params) = insert(users).values(&row).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, 'Jo   h     n')"#
    );
    assert_eq!(params, []);
}

#[test]
fn sql_values_number_their_parameters_across_rows() {
    let rows = [
        PartialRow::new(users)
            .set(users.id, 1)
            .set(users.name, sql!("lower({})", "JOHN")),
        PartialRow::new(users).set(users.name, "Jane"),
    ];

    let (sql, params) = insert(users).values(&rows).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values ($1, lower($2)), (default, $3)"#
    );
    assert_eq!(
        params,
        [
            Value::I32(1),
            Value::Text("JOHN".to_owned()),
            Value::Text("Jane".to_owned()),
        ]
    );
}

#[test]
fn an_empty_sql_value_is_null() {
    let row = PartialRow::new(users).set(users.name, sql!(""));

    let (sql, params) = insert(users).values(&row).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1)"#
    );
    assert_eq!(params, [Value::Null]);
}

#[test]
fn returning_columns_lists_only_those_columns_unqualified() {
    let (sql, params) = insert(orders)
        .values(&order(7, None))
        .returning_columns((orders.id, orders.total_cents))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4) returning "id", "total_cents""#
    );
    assert_eq!(params.len(), 4);
}

#[test]
fn returning_columns_keeps_the_order_they_are_listed_in() {
    let row = PartialRow::new(users).set(users.name, "John");

    let (sql, params) = insert(users)
        .values(&row)
        .returning_columns((users.name, users.id))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1) returning "name", "id""#
    );
    assert_eq!(params, [Value::Text("John".to_owned())]);
}

#[test]
fn returning_one_column_takes_a_one_element_tuple() {
    let (sql, _) = insert(users)
        .values(&PartialRow::new(users))
        .returning_columns((users.id,))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, default) returning "id""#
    );
}

// Drizzle renders a `sql` field of the returning table with its columns
// unqualified (`dialect.ts:334`).
#[test]
fn returning_columns_takes_a_typed_sql_expression() {
    let row = PartialRow::new(users).set(users.name, "John");

    let query: InsertReturning<UserTable, (String,)> = insert(users)
        .values(&row)
        .returning_columns((sql!(String, "upper({})", users.name),));
    let (sql, params) = query.to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1) returning upper("name")"#
    );
    assert_eq!(params, [Value::Text("John".to_owned())]);
}

#[test]
fn returning_columns_mixes_columns_and_expressions_and_numbers_their_parameters() {
    let query: InsertReturning<OrderTable, (OrderId, i64)> = insert(orders)
        .values(&order(7, None))
        .returning_columns((orders.id, sql!("{} + {}", orders.total_cents, 5_i64)));
    let (sql, params) = query.to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4) returning "id", "total_cents" + $5"#
    );
    assert_eq!(params.len(), 5);
    assert_eq!(params[4], Value::I64(5));
}

#[test]
fn returning_an_empty_expression_renders_null() {
    let (sql, _) = insert(users)
        .values(&PartialRow::new(users))
        .returning_columns((users.id, and([])))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, default) returning "id", null"#
    );
}

// Expected on-conflict SQL follows Drizzle's `onConflictDoNothing` and
// `onConflictDoUpdate` (`drizzle-orm/src/pg-core/query-builders/insert.ts:485`
// and `:531`): target names joined by `,` with no space, the `set` list in
// table column order (`dialect.ts:163`), and the clause before `returning`.

#[test]
fn on_conflict_do_nothing_without_a_target() {
    let row = User {
        id: 1,
        name: "John".to_owned(),
    };

    let (sql, params) = insert(users)
        .values(&row)
        .on_conflict_do_nothing(DoNothing::any())
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values ($1, $2) on conflict do nothing"#
    );
    assert_eq!(params, [Value::I32(1), Value::Text("John".to_owned())]);
}

#[test]
fn on_conflict_do_nothing_with_a_target_column() {
    let (sql, _) = insert(users)
        .values(&PartialRow::new(users).set(users.name, "John"))
        .on_conflict_do_nothing(DoNothing::target(users.id))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1) on conflict ("id") do nothing"#
    );
}

#[test]
fn on_conflict_composite_target_and_its_where_follow_the_values() {
    let (sql, params) = insert(orders)
        .values(&order(7, None))
        .on_conflict_do_nothing(
            DoNothing::target((orders.id, orders.status)).target_where(gt(orders.total_cents, 0)),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4) on conflict ("id","status") where "shop"."orders"."total_cents" > $5 do nothing"#
    );
    assert_eq!(params.len(), 5);
    assert_eq!(params[4], Value::I64(0));
}

#[test]
fn on_conflict_target_expressions_are_in_parentheses() {
    let row = PartialRow::new(users).set(users.name, "John");
    let target_sql = |conflict| {
        let insert = insert(users).values(&row).on_conflict_do_nothing(conflict);
        let (sql, _) = insert.to_sql();
        sql.split_once("on conflict ").unwrap().1.to_owned()
    };

    let lower_name = || sql!(String, "lower({})", users.name);
    assert_eq!(
        target_sql(DoNothing::target(lower_name())),
        r#"((lower("users"."name"))) do nothing"#
    );
    assert_eq!(
        target_sql(DoNothing::target((users.id, lower_name()))),
        r#"("id",(lower("users"."name"))) do nothing"#
    );
}

#[test]
fn on_conflict_with_an_empty_target_expression_does_not_match_every_conflict() {
    let (sql, _) = insert(users)
        .values(&PartialRow::new(users).set(users.name, "John"))
        .on_conflict_do_nothing(DoNothing::target(and([])))
        .to_sql();

    // Postgres rejects `()`. Without it, any conflict would skip the row.
    assert!(sql.ends_with("on conflict (()) do nothing"), "{sql}");
}

#[test]
fn on_conflict_do_update_sets_the_given_columns() {
    let row = User {
        id: 1,
        name: "John".to_owned(),
    };

    let (sql, params) = insert(users)
        .values(&row)
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, "John1"))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values ($1, $2) on conflict ("id") do update set "name" = $3"#
    );
    assert_eq!(
        params,
        [
            Value::I32(1),
            Value::Text("John".to_owned()),
            Value::Text("John1".to_owned()),
        ]
    );
}

#[test]
fn on_conflict_do_update_sets_columns_in_table_order() {
    let (sql, params) = insert(users)
        .values(&PartialRow::new(users))
        .on_conflict_do_update(
            DoUpdate::target(users.name)
                .set(users.name, "Jane")
                .set(users.id, 2),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, default) on conflict ("name") do update set "id" = $1, "name" = $2"#
    );
    assert_eq!(params, [Value::I32(2), Value::Text("Jane".to_owned())]);
}

#[test]
fn on_conflict_do_update_with_target_where_and_set_where() {
    let (sql, params) = insert(users)
        .values(&PartialRow::new(users).set(users.name, "John"))
        .on_conflict_do_update(
            DoUpdate::target(users.id)
                .target_where(gt(users.id, 10))
                .set(users.name, "Updated")
                .set_where(eq(users.name, "Old")),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1) on conflict ("id") where "users"."id" > $2 do update set "name" = $3 where "users"."name" = $4"#
    );
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::I32(10),
            Value::Text("Updated".to_owned()),
            Value::Text("Old".to_owned()),
        ]
    );
}

#[test]
fn a_second_set_where_joins_the_first_with_and() {
    let (sql, params) = insert(users)
        .values(&PartialRow::new(users).set(users.name, "John"))
        .on_conflict_do_update(
            DoUpdate::target(users.id)
                .set(users.name, "Updated")
                .set_where(eq(users.name, "Old"))
                .set_where(gt(users.id, 10)),
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1) on conflict ("id") do update set "name" = $2 where (("users"."name" = $3) and ("users"."id" > $4))"#
    );
    assert_eq!(params[2..], [Value::Text("Old".to_owned()), Value::I32(10)]);
}

#[test]
fn on_conflict_comes_before_returning() {
    let insert_users = || insert(users).values(&PartialRow::new(users));

    let (all, _) = insert_users()
        .on_conflict_do_nothing(DoNothing::any())
        .returning()
        .to_sql();
    let (some, _) = insert_users()
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, "John"))
        .returning_columns((users.id,))
        .to_sql();

    assert_eq!(
        all,
        r#"insert into "users" ("id", "name") values (default, default) on conflict do nothing returning "id", "name""#
    );
    assert_eq!(
        some,
        r#"insert into "users" ("id", "name") values (default, default) on conflict ("id") do update set "name" = $1 returning "id""#
    );
}

#[test]
fn a_second_on_conflict_replaces_the_first() {
    let (sql, _) = insert(users)
        .values(&PartialRow::new(users))
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, "John"))
        .on_conflict_do_nothing(DoNothing::any())
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, default) on conflict do nothing"#
    );
}

#[test]
fn on_conflict_do_update_sets_a_column_from_excluded() {
    // Drizzle's `set: { name: sql`excluded.${sql.identifier(table.name.name)}` }`,
    // common-pt1.ts:1683
    let (sql, params) = insert(users)
        .values(&PartialRow::new(users).set(users.name, "John1"))
        .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, excluded(users.name)))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values (default, $1) on conflict ("id") do update set "name" = excluded."name""#
    );
    assert_eq!(params, [Value::Text("John1".to_owned())]);
}

#[test]
fn on_conflict_do_update_takes_sql_over_the_existing_row_and_excluded() {
    let (sql, params) = insert(orders)
        .values(&order(7, None))
        .on_conflict_do_update(DoUpdate::target(orders.id).set(
            orders.total_cents,
            sql!(
                "{} + {} + {}",
                orders.total_cents,
                excluded(orders.total_cents),
                1
            ),
        ))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "shop"."orders" ("id", "status", "total_cents", "note") values ($1, $2, $3, $4) on conflict ("id") do update set "total_cents" = "shop"."orders"."total_cents" + excluded."total_cents" + $5"#
    );
    assert_eq!(params[4], Value::I32(1));
}
