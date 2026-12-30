//! The SQL of `insert ... select`. The first cases are the statements of
//! Drizzle's `type-tests/pg/insert.ts`, with the SQL of `buildInsertQuery`
//! (`drizzle-orm/src/pg-core/dialect.ts:629`).

use mizzle::prelude::*;

// The tables of `type-tests/pg/insert.ts:212`.
#[derive(Table)]
#[table(name = "users1")]
struct User1 {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    name: String,
    #[column(default = false)]
    admin: bool,
}

#[derive(Table)]
#[table(name = "users2")]
struct User2 {
    #[column(sql_type = "serial", primary_key)]
    id: i32,
    first_name: String,
    last_name: String,
    #[column(default = false)]
    admin: bool,
    phone_number: Option<String>,
}

struct Copied;

impl Alias for Copied {
    const NAME: &'static str = "copied";
}

// drizzle-orm/type-tests/pg/insert.ts:239
#[test]
fn listed_columns_come_from_the_columns_of_the_query() {
    let query = select((users2.first_name, users2.admin)).from(users2);
    let (sql, params) = insert(users1)
        .columns((users1.name, users1.admin))
        .select(query)
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users1" ("name", "admin") select "first_name", "admin" from "users2""#
    );
    assert!(params.is_empty());
}

// drizzle-orm/type-tests/pg/insert.ts:259
#[test]
fn a_named_expression_fills_a_column() {
    let full_name = sql!(
        String,
        "{} || ' ' || {}",
        users2.first_name,
        users2.last_name
    );
    let query = select((full_name.as_("name"), users2.admin)).from(users2);
    let (sql, _) = insert(users1)
        .columns((users1.name, users1.admin))
        .select(query)
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users1" ("name", "admin") select "first_name" || ' ' || "last_name" as "name", "admin" from "users2""#
    );
}

// drizzle-orm/type-tests/pg/insert.ts:274
#[test]
fn whole_rows_fill_every_column() {
    let (sql, _) = insert(users1).select(select(()).from(users1)).to_sql();

    assert_eq!(
        sql,
        r#"insert into "users1" ("id", "name", "admin") select "id", "name", "admin" from "users1""#
    );
}

// drizzle-orm/type-tests/pg/insert.ts:233 and :386
#[test]
fn a_query_in_sql_is_rendered_as_written() {
    let query = || sql!("select * from {} where {}", users1, eq(users1.name, "John"));

    let (sql, params) = insert(users1).select(query()).to_sql();
    assert_eq!(
        sql,
        r#"insert into "users1" ("id", "name", "admin") select * from "users1" where "users1"."name" = $1"#
    );
    assert_eq!(params, [Value::Text("John".to_owned())]);

    let (sql, _) = insert(users1)
        .columns((users1.name, users1.admin))
        .select(query())
        .to_sql();
    assert!(sql.starts_with(r#"insert into "users1" ("name", "admin") select * from "users1""#));
}

#[test]
fn a_value_that_is_never_null_fills_a_nullable_column() {
    let (sql, _) = insert(users2)
        .columns((users2.first_name, users2.last_name, users2.phone_number))
        .select(select((users1.name, users1.name, users1.name)).from(users1))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users2" ("first_name", "last_name", "phone_number") select "name", "name", "name" from "users1""#
    );
}

#[test]
fn parameters_are_numbered_through_every_clause() {
    let query = select((users2.id, sql!(String, "{}", "John"), users2.admin))
        .from(users2)
        .where_(gt(users2.id, 7))
        .limit(10);
    let (sql, params) = insert(users1)
        .columns((users1.id, users1.name, users1.admin))
        .select(query)
        .on_conflict_do_update(DoUpdate::target(users1.id).set(users1.name, "Jane"))
        .returning_columns((users1.id,))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users1" ("id", "name", "admin") select "id", $1, "admin" from "users2" where "users2"."id" > $2 limit $3 on conflict ("id") do update set "name" = $4 returning "id""#
    );
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::I32(7),
            Value::I64(10),
            Value::Text("Jane".to_owned()),
        ]
    );
}

#[test]
fn a_union_fills_the_columns() {
    let names = select((users1.name,)).from(users1);
    let first_names = select((users2.first_name,)).from(users2);
    let (sql, _) = insert(users1)
        .columns((users1.name,))
        .select(names.union(first_names))
        .to_sql();

    assert_eq!(
        sql,
        r#"insert into "users1" ("name") (select "name" from "users1") union (select "first_name" from "users2")"#
    );
}

#[test]
fn the_query_reads_a_cte_of_the_insert() {
    let copied = users1.cte_alias::<Copied>();
    let deleted = delete(users1).where_(eq(users1.admin, true)).returning();
    let (sql, _) = with([deleted.as_cte(copied)])
        .insert(users1)
        .select(select(()).from(cte(copied)))
        .to_sql();

    assert_eq!(
        sql,
        r#"with "copied" as (delete from "users1" where "users1"."admin" = $1 returning "id", "name", "admin") insert into "users1" ("id", "name", "admin") select "copied"."id", "copied"."name", "copied"."admin" from "copied""#
    );
}

#[test]
fn an_insert_of_a_query_is_a_cte() {
    let copied = users1.cte_alias::<Copied>();
    let copy = insert(users1).select(select(()).from(users1)).returning();
    let (sql, _) = with([copy.as_cte(copied)])
        .select((copied.id,))
        .from(cte(copied))
        .to_sql();

    assert_eq!(
        sql,
        r#"with "copied" as (insert into "users1" ("id", "name", "admin") select "id", "name", "admin" from "users1" returning "id", "name", "admin") select "copied"."id" from "copied""#
    );
}
