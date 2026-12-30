//! The SQL of an insert into a table with generated columns. Drizzle leaves
//! them out, except after `overridingSystemValue()` (`shouldDisableInsert` in
//! `drizzle-orm/src/pg-core/dialect.ts:649`).

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

// The table of `type-tests/pg/tables.ts:56`.
#[derive(Table)]
#[table(name = "identity_columns_table", ident = identity_columns)]
struct IdentityColumns {
    #[column(generated = sql!("1"))]
    generated_col: i32,
    #[column(generated_always_as_identity)]
    always_as_identity: i32,
    #[column(generated_by_default_as_identity)]
    by_default_as_identity: i32,
    name: String,
}

fn row(name: &str) -> IdentityColumns {
    IdentityColumns {
        generated_col: 1,
        always_as_identity: 2,
        by_default_as_identity: 3,
        name: name.to_owned(),
    }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

// drizzle-orm/type-tests/pg/tables.ts:63 and :65
// Drizzle infers a row type for selects and one for inserts. Here both are the
// struct.
#[test]
fn an_insert_leaves_out_the_generated_columns() {
    assert_row::<IdentityColumns, _, _, _>(&select(()).from(identity_columns));

    let (sql, params) = insert(identity_columns)
        .values(&[row("John"), row("Jane")])
        .returning()
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "identity_columns_table" ("by_default_as_identity", "name") values ($1, $2), ($3, $4) returning "generated_col", "always_as_identity", "by_default_as_identity", "name""#
    );
    assert_eq!(
        params,
        [Value::I32(3), text("John"), Value::I32(3), text("Jane")]
    );
}

// drizzle-orm/type-tests/pg/insert.ts:284
#[test]
fn a_partial_row_leaves_out_the_generated_columns() {
    let partial = PartialRow::new(identity_columns)
        .set(identity_columns.by_default_as_identity, 4)
        .set(identity_columns.name, "fdf");
    let (sql, params) = insert(identity_columns).values(&partial).to_sql();

    assert_eq!(
        sql,
        r#"insert into "identity_columns_table" ("by_default_as_identity", "name") values ($1, $2)"#
    );
    assert_eq!(params, [Value::I32(4), text("fdf")]);
}

// drizzle-orm/type-tests/pg/tables.ts:67
#[test]
fn overriding_system_value_writes_the_identity_column() {
    let (sql, params) = insert(identity_columns)
        .overriding_system_value()
        .values(&row("John"))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "identity_columns_table" ("always_as_identity", "by_default_as_identity", "name") overriding system value values ($1, $2, $3)"#
    );
    assert_eq!(params, [Value::I32(2), Value::I32(3), text("John")]);
}

// drizzle-orm/type-tests/pg/insert.ts:291 and :341
#[test]
fn overriding_system_value_with_listed_columns() {
    let (sql, params) = insert(identity_columns)
        .overriding_system_value()
        .columns((identity_columns.name, identity_columns.always_as_identity))
        .values([("fdf", 2)])
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "identity_columns_table" ("name", "always_as_identity") overriding system value values ($1, $2)"#
    );
    assert_eq!(params, [text("fdf"), Value::I32(2)]);
}

#[test]
fn overriding_system_value_with_a_query() {
    let next = sql!(i32, "{} + 3", identity_columns.always_as_identity);
    let (sql, _) = insert(identity_columns)
        .overriding_system_value()
        .columns((identity_columns.always_as_identity, identity_columns.name))
        .select(select((next, identity_columns.name)).from(identity_columns))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "identity_columns_table" ("always_as_identity", "name") overriding system value select "always_as_identity" + 3, "name" from "identity_columns_table""#
    );
}

// Drizzle leaves the columns out here too, since it cannot read the query.
#[test]
fn a_sql_query_fills_the_columns_that_are_not_generated() {
    let (sql, _) = insert(identity_columns)
        .select(sql!("select 1, 'John'"))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "identity_columns_table" ("by_default_as_identity", "name") select 1, 'John'"#
    );
}

#[derive(Table)]
#[table(name = "tickets")]
struct Ticket {
    #[column(primary_key, generated_always_as_identity)]
    number: i64,
}

// Without a column, `values` would have nothing to write. Drizzle renders
// `insert into "tickets" () values ()`, which Postgres rejects.
#[test]
fn a_table_of_generated_columns_only_gets_their_defaults() {
    let (sql, params) = insert(tickets)
        .values(&[Ticket { number: 1 }, Ticket { number: 2 }])
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "tickets" ("number") values (default), (default)"#
    );
    assert!(params.is_empty());
}

// Reading a generated column needs nothing special.
#[test]
fn generated_columns_are_read_like_any_other() {
    let id = identity_columns.always_as_identity;
    let (sql, _) = select((id, identity_columns.generated_col.as_("one")))
        .from(identity_columns)
        .where_(and([in_array(id, [1, 2]), eq(id, id)]))
        .group_by((id, identity_columns.generated_col))
        .order_by((id, desc(id)))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "always_as_identity", "generated_col" as "one" from "identity_columns_table" where (("identity_columns_table"."always_as_identity" in ($1, $2)) and ("identity_columns_table"."always_as_identity" = "identity_columns_table"."always_as_identity")) group by "identity_columns_table"."always_as_identity", "identity_columns_table"."generated_col" order by "identity_columns_table"."always_as_identity", "identity_columns_table"."always_as_identity" desc"#
    );
}

#[test]
fn a_generated_column_can_be_a_conflict_target_and_an_excluded_value() {
    let conflict = DoUpdate::target((identity_columns.always_as_identity, identity_columns.name))
        .set(
            identity_columns.by_default_as_identity,
            excluded(identity_columns.always_as_identity),
        );
    let (sql, _) = insert(identity_columns)
        .values(&row("John"))
        .on_conflict_do_update(conflict)
        .to_sql();

    assert!(sql.ends_with(
        r#"on conflict ("always_as_identity","name") do update set "by_default_as_identity" = excluded."always_as_identity""#
    ));
}

#[test]
fn an_update_reads_a_generated_column() {
    let (sql, _) = update(identity_columns)
        .set(
            identity_columns.by_default_as_identity,
            identity_columns.generated_col,
        )
        .to_sql();

    assert_eq!(
        sql,
        r#"update "identity_columns_table" set "by_default_as_identity" = "identity_columns_table"."generated_col""#
    );
}

// The tables of `type-tests/pg/generated-columns.ts:6` and `:114`.
#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::prelude::*;

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        #[column(primary_key)]
        id: i32,
        first_name: Option<String>,
        last_name: Option<String>,
        email: String,
        #[column(generated = sql!("{} || ' ' || {}", users.first_name, users.last_name))]
        full_name: String,
        #[column(generated = sql!("upper({})", users.first_name))]
        upper_name: Option<String>,
    }

    #[derive(Table)]
    #[table(name = "users", ident = users2)]
    pub struct User2 {
        #[column(generated_by_default_as_identity)]
        id: i32,
        #[column(generated_always_as_identity)]
        id2: i32,
    }
}

use tables::{User, User2, users, users2};

// drizzle-orm/type-tests/pg/generated-columns.ts:23, :54 and :84
#[test]
fn a_select_reads_generated_columns_as_their_field_type() {
    assert_row::<User, _, _, _>(&select(()).from(users));

    let names = select((users.first_name, users.full_name, users.upper_name)).from(users);
    assert_row::<(Option<String>, String, Option<String>), _, _, _>(&names);
}

// drizzle-orm/type-tests/pg/generated-columns.ts:126 and :158
#[test]
fn a_select_reads_identity_columns_as_their_field_type() {
    assert_row::<User2, _, _, _>(&select(()).from(users2));
    assert_row::<(i32, i32), _, _, _>(&select((users2.id, users2.id2)).from(users2));
}

// drizzle-orm/type-tests/pg/generated-columns.ts:136 and :168
// That `id2` cannot be set is `compile_fail/partial_row_identity_column.rs`.
#[test]
fn an_insert_can_leave_out_or_set_a_by_default_identity() {
    let left_out = PartialRow::new(users2);
    let (sql, params) = insert(users2).values(&left_out).to_sql();
    assert_eq!(sql, r#"insert into "users" ("id") values (default)"#);
    assert!(params.is_empty());

    let given = PartialRow::new(users2).set(users2.id, 1);
    let (sql, params) = insert(users2).values(&given).to_sql();
    assert_eq!(sql, r#"insert into "users" ("id") values ($1)"#);
    assert_eq!(params, [Value::I32(1)]);
}
