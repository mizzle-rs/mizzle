//! `concat` and the `substring` functions, rendered with `to_sql()` and no
//! database. Expected SQL follows Drizzle's `pg-core/expressions.ts`.

use mizzle::prelude::*;
use mizzle::type_rules::Text;

#[derive(Debug, Clone, IntoValue, FromValue)]
struct Email(String);

impl Text for Email {
    type Output = String;
}

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    first: String,
    last: Option<String>,
    email: Email,
    backup_email: Option<Email>,
}

/// The SQL of one listed expression and the parameters.
fn listed<V: FromValue>(expr: Expr<V, UserTable>) -> (String, Vec<Value>) {
    let (sql, params) = select((expr,)).from(users).to_sql();
    let field = sql
        .strip_prefix("select ")
        .and_then(|sql| sql.strip_suffix(r#" from "users""#))
        .unwrap_or(&sql)
        .to_owned();
    (field, params)
}

#[test]
fn concat_joins_a_text_a_column_or_an_expression() {
    let (sql, params) = listed(concat(users.first, "!"));
    assert_eq!(sql, r#""first" || $1"#);
    assert_eq!(params, ["!".into_value()]);

    assert_eq!(
        listed(concat(users.first, users.last)).0,
        r#""first" || "last""#
    );
    assert_eq!(
        listed(concat(users.first, sql!("'.'"))).0,
        r#""first" || '.'"#
    );
    assert_eq!(
        listed(concat(concat(users.first, " "), users.last)).0,
        r#""first" || $1 || "last""#
    );
}

#[test]
fn each_substring_function_renders_its_form() {
    let two = || Value::I32(2);

    let cases = [
        (
            listed(substring_from(users.first, 2)),
            r#"substring("first" from ($1)::integer)"#,
            vec![two()],
        ),
        (
            listed(substring_for(users.first, 2)),
            r#"substring("first" for ($1)::integer)"#,
            vec![two()],
        ),
        (
            listed(substring_from_for(users.first, 2, 3)),
            r#"substring("first" from ($1)::integer for ($2)::integer)"#,
            vec![two(), Value::I32(3)],
        ),
        (
            listed(substring_from_pattern(users.first, "a(.)")),
            r#"substring("first" from $1)"#,
            vec!["a(.)".into_value()],
        ),
        (
            listed(substring_similar(users.first, r##"%#"J_#"%"##, "#")),
            r#"substring("first" similar $1 escape $2)"#,
            vec![r##"%#"J_#"%"##.into_value(), "#".into_value()],
        ),
    ];
    for ((sql, params), expected_sql, expected_params) in cases {
        assert_eq!(sql, expected_sql);
        assert_eq!(params, expected_params);
    }
}

#[test]
fn positions_and_patterns_can_be_columns_and_expressions() {
    assert_eq!(
        listed(substring_from_for(
            users.first,
            sql!("{} * 1.5", users.id),
            users.id
        ))
        .0,
        r#"substring("first" from ("id" * 1.5)::integer for ("id")::integer)"#
    );
    assert_eq!(
        listed(substring_from_pattern(users.first, sql!("'a' || '(.)'"))).0,
        r#"substring("first" from 'a' || '(.)')"#
    );
}

#[test]
fn the_result_follows_the_nullability_of_the_text() {
    let _: Expr<String, UserTable> = concat(users.first, "!");
    let _: Expr<Option<String>, UserTable> = concat(users.last, "!");
    let _: Expr<String, UserTable> = concat(users.email, "!");
    let _: Expr<Option<String>, UserTable> = concat(users.backup_email, "!");

    let _: Expr<String, UserTable> = substring_from(users.first, 2);
    let _: Expr<Option<String>, UserTable> = substring_for(users.last, 2);

    // A pattern that does not match gives `NULL`.
    let _: Expr<Option<String>, UserTable> = substring_from_pattern(users.first, "a");
    let _: Expr<Option<String>, UserTable> = substring_similar(users.first, "a", "#");
}

#[test]
fn a_text_function_works_in_conditions_and_sort_keys() {
    let (sql, params) = select((users.id,))
        .from(users)
        .where_(and([
            eq(concat(users.first, " Doe"), "John Doe"),
            like(substring_from(users.first, 2), "o%"),
        ]))
        .order_by(desc(substring_for(users.first, 1)))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id" from "users" where (("users"."first" || $1 = $2) and (substring("users"."first" from ($3)::integer) like $4)) order by substring("users"."first" for ($5)::integer) desc"#
    );
    assert_eq!(params.len(), 5);
}

#[test]
fn like_takes_a_nullable_column_of_a_text_type() {
    let (sql, _) = select((users.id,))
        .from(users)
        .where_(like(users.backup_email, "%@example.com"))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id" from "users" where "users"."backup_email" like $1"#
    );
}
