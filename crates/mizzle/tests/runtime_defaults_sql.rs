//! The SQL of columns that a Rust function fills when a query leaves them out:
//! `#[column(default_fn = ..)]` and `#[column(on_update_fn = ..)]`, Drizzle's
//! `$defaultFn` and `$onUpdateFn` (`buildInsertQuery` and `buildUpdateSet` in
//! `drizzle-orm/src/pg-core/dialect.ts`).

use std::cell::Cell;

use mizzle::prelude::*;

thread_local! {
    static LAST_TOKEN: Cell<i32> = const { Cell::new(0) };
}

/// Counts its calls. Each test runs in its own thread, so it starts at 1.
fn next_token() -> i32 {
    LAST_TOKEN.set(LAST_TOKEN.get() + 1);
    LAST_TOKEN.get()
}

fn next_revision() -> Expr<i32, DocumentTable> {
    sql!("{} + 1", documents.revision)
}

fn editor() -> Option<String> {
    Some("system".to_owned())
}

#[derive(Clone, Table)]
#[table(name = "documents")]
struct Document {
    #[column(primary_key)]
    id: i32,
    #[column(default_fn = next_token)]
    token: i32,
    #[column(default = 1, on_update_fn = next_revision)]
    revision: i32,
    #[column(on_update_fn = editor)]
    edited_by: Option<String>,
    title: String,
}

fn document() -> Document {
    Document {
        id: 1,
        token: 50,
        revision: 7,
        edited_by: None,
        title: "Plan".to_owned(),
    }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

#[test]
fn an_insert_fills_the_columns_that_a_partial_row_leaves_out() {
    let row = PartialRow::new(documents).set(documents.title, "Plan");
    let (sql, params) = insert(documents).values(&row).to_sql();

    // `revision` has a default in the database, so its update function waits
    // for an update.
    assert_eq!(
        sql,
        r#"insert into "documents" ("id", "token", "revision", "edited_by", "title") values (default, $1, default, $2, $3)"#
    );
    assert_eq!(params, [Value::I32(1), text("system"), text("Plan")]);
}

#[test]
fn an_insert_calls_the_function_once_for_each_row() {
    let row = PartialRow::new(documents).set(documents.edited_by, None);
    let query = insert(documents).values(&[row.clone(), row]);

    let expected = [Value::I32(1), Value::Null, Value::I32(2), Value::Null];
    assert_eq!(query.to_sql().1, expected);
    assert_eq!(query.to_sql().1, expected, "rendering calls no function");
}

#[test]
fn an_insert_keeps_the_values_that_a_row_has() {
    let (_, params) = insert(documents).values(&document()).to_sql();
    assert_eq!(
        params,
        [
            Value::I32(1),
            Value::I32(50),
            Value::I32(7),
            Value::Null,
            text("Plan")
        ]
    );

    let row = PartialRow::new(documents)
        .set(documents.token, 9)
        .set(documents.edited_by, sql!("default"));
    let (sql, params) = insert(documents).values(&row).to_sql();
    assert!(sql.ends_with("values (default, $1, default, default, default)"));
    assert_eq!(params, [Value::I32(9)]);

    assert_eq!(LAST_TOKEN.get(), 0);
}

#[derive(Table)]
#[table(name = "drafts")]
struct Draft {
    #[column(default = 0, default_fn = next_token)]
    token: i32,
    #[column(on_update_fn = editor)]
    edited_by: Option<String>,
    title: String,
}

// As in Drizzle, whose column list is all that such an insert writes.
#[test]
fn an_insert_with_a_column_list_writes_only_the_list() {
    let (sql, _) = insert(drafts)
        .columns((drafts.title,))
        .values(("Plan",))
        .to_sql();

    assert_eq!(sql, r#"insert into "drafts" ("title") values ($1)"#);
    assert_eq!(LAST_TOKEN.get(), 0);
}

#[test]
fn an_update_fills_the_columns_that_it_does_not_set() {
    let query = update(documents)
        .set(documents.title, "Plan")
        .where_(eq(documents.id, 1));
    let expected = (
        r#"update "documents" set "revision" = "documents"."revision" + 1, "edited_by" = $1, "title" = $2 where "documents"."id" = $3"#,
        vec![text("system"), text("Plan"), Value::I32(1)],
    );

    let (sql, params) = query.to_sql();
    assert_eq!((sql.as_str(), params), expected);

    let (sql, params) = query.returning_columns((documents.id,)).to_sql();
    assert_eq!(sql, format!(r#"{} returning "id""#, expected.0));
    assert_eq!(params, expected.1);
}

#[test]
fn an_update_keeps_the_values_that_it_sets() {
    let (sql, params) = update(documents)
        .set(documents.edited_by, None)
        .set(documents.revision, 3)
        .to_sql();

    assert_eq!(
        sql,
        r#"update "documents" set "revision" = $1, "edited_by" = $2"#
    );
    assert_eq!(params, [Value::I32(3), Value::Null]);
}

// `drizzle-orm/src/pg-core/query-builders/insert.ts:542`.
#[test]
fn an_upsert_fills_the_columns_that_it_does_not_set() {
    let conflict = DoUpdate::target(documents.id).set(documents.title, excluded(documents.title));
    let (sql, _) = insert(documents)
        .values(&document())
        .on_conflict_do_update(conflict)
        .to_sql();

    assert!(
        sql.ends_with(
            r#"do update set "revision" = "documents"."revision" + 1, "edited_by" = $6, "title" = excluded."title""#
        ),
        "{sql}"
    );
}

#[derive(Table)]
#[table(subquery, name = "changed")]
struct Changed {
    #[expect(dead_code, reason = "only names a column")]
    id: i32,
}

#[test]
fn an_update_in_a_cte_fills_its_columns() {
    let change = update(documents)
        .set(documents.title, "Plan")
        .returning_columns((documents.id,))
        .as_cte(changed);
    let (sql, _) = with([change]).select(()).from(cte(changed)).to_sql();

    assert!(
        sql.starts_with(
            r#"with "changed" as (update "documents" set "revision" = "documents"."revision" + 1, "edited_by" = $1, "title" = $2 returning "id")"#
        ),
        "{sql}"
    );
}

fn new_key() -> String {
    "key".to_owned()
}

#[derive(Table)]
#[table(name = "test", ident = keyed)]
struct Keyed {
    #[column(primary_key, default_fn = new_key)]
    id: String,
}

// drizzle-orm/type-tests/pg/tables.ts:688
#[test]
fn a_key_from_a_function_can_be_left_out() {
    let left_out = PartialRow::new(keyed);
    let (sql, params) = insert(keyed).values(&left_out).to_sql();
    assert_eq!(sql, r#"insert into "test" ("id") values ($1)"#);
    assert_eq!(params, [text("key")]);

    let given = PartialRow::new(keyed).set(keyed.id, "mine");
    assert_eq!(insert(keyed).values(&given).to_sql().1, [text("mine")]);
}
