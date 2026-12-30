//! SQL text and parameters of the `sql!` escape hatch, rendered through
//! `select(()).from(..).where_(..).to_sql()` with no database.
//!
//! Drizzle's `sql` template (`drizzle-orm/src/sql/sql.ts`) keeps its text
//! as is, renders a column qualified, nests another `sql` in place, and
//! sends every other value as a parameter. The `sql-builder.test.ts` cases
//! render with `inlineParams()`, so their values are in the text.

mod row_type;

use mizzle::prelude::*;
use mizzle::type_rules::Operand;
use mizzle::{Expr, Sql};
use row_type::assert_row;

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

const USERS_SELECT: &str = r#"select "id", "name" from "users""#;

#[derive(Debug, Clone, Table)]
#[table(schema = "shop", name = "orders")]
struct Order {
    id: i32,
}

struct Newest;

impl Alias for Newest {
    const NAME: &'static str = "newest";
}

/// The SQL after `where` and the parameters of `select(()).from(users)`.
fn where_clause(condition: Condition<UserTable>) -> (String, Vec<Value>) {
    let (sql, params) = select(()).from(users).where_(condition).to_sql();
    let clause = sql
        .strip_prefix(USERS_SELECT)
        .unwrap_or(&sql)
        .trim_start()
        .to_owned();
    (clause, params)
}

// drizzle-orm/tests/sql-builder.test.ts:15
#[test]
fn or_conditions_wrapped_in_parentheses() {
    let (clause, params) = where_clause(
        or([
            eq(users.id, 1),
            sql!("never").if_(false),
            sql!("users.id = post.user_id AND posts.is_deleted = false"),
        ])
        .inline_params(),
    );
    assert_eq!(
        clause,
        r#"where (("users"."id" = 1) or (users.id = post.user_id AND posts.is_deleted = false))"#
    );
    assert!(params.is_empty());
}

// drizzle-orm/tests/sql-builder.test.ts:22
#[test]
fn and_conditions_wrapped_in_parentheses() {
    let (clause, params) = where_clause(
        and([
            eq(users.id, 1),
            sql!("never").if_(false),
            sql!("users.id = post.user_id AND posts.is_deleted = false"),
        ])
        .inline_params(),
    );
    assert_eq!(
        clause,
        r#"where (("users"."id" = 1) and (users.id = post.user_id AND posts.is_deleted = false))"#
    );
    assert!(params.is_empty());
}

// drizzle-orm/tests/sql-builder.test.ts:29
#[test]
fn not_conditions_wrapped_in_parentheses_for_sql() {
    let condition = not(sql!("users.id = post.user_id AND posts.is_deleted = false"));
    let (clause, params) = where_clause(condition.inline_params());
    assert_eq!(
        clause,
        "where not (users.id = post.user_id AND posts.is_deleted = false)"
    );
    assert!(params.is_empty());
}

// drizzle-orm/tests/sql-builder.test.ts:43
#[test]
fn or_conditions_deep_filter_empty_queries() {
    let (clause, params) = where_clause(
        or([
            eq(users.id, 1),
            sql!("{}", sql!("never").if_(false)),
            sql!("users.id = post.user_id AND posts.is_deleted = false"),
        ])
        .inline_params(),
    );
    assert_eq!(
        clause,
        r#"where (("users"."id" = 1) or (users.id = post.user_id AND posts.is_deleted = false))"#
    );
    assert!(params.is_empty());
}

// drizzle-orm/tests/sql-builder.test.ts:54
#[test]
fn and_conditions_deep_filter_empty_queries() {
    let (clause, params) = where_clause(
        and([
            eq(users.id, 1),
            sql!("{}", sql!("never").if_(false)),
            sql!("users.id = post.user_id AND posts.is_deleted = false"),
        ])
        .inline_params(),
    );
    assert_eq!(
        clause,
        r#"where (("users"."id" = 1) and (users.id = post.user_id AND posts.is_deleted = false))"#
    );
    assert!(params.is_empty());
}

// drizzle-orm/tests/sql-builder.test.ts:65
// Drizzle's `not` returns `undefined`. Here it is empty, so no `where`.
#[test]
fn not_conditions_deep_filter_empty_queries() {
    let (clause, params) = where_clause(not(sql!("{}", sql!("never").if_(false))));
    assert_eq!(clause, "");
    assert!(params.is_empty());
}

#[test]
fn columns_render_qualified_and_values_become_parameters() {
    let (clause, params) =
        where_clause(sql!("{} = {} or {} > {}", users.name, "John", users.id, 3));
    assert_eq!(clause, r#"where "users"."name" = $1 or "users"."id" > $2"#);
    assert_eq!(params, [Value::Text("John".to_owned()), Value::I32(3)]);
}

#[test]
fn a_hostile_string_stays_a_parameter() {
    // The payload of Drizzle's `snapshot.ts:64`.
    let payload = "x'; drop table users; --";
    let (clause, params) = where_clause(sql!("{} = {}", users.name, payload));
    assert_eq!(clause, r#"where "users"."name" = $1"#);
    assert_eq!(params, [Value::Text(payload.to_owned())]);
}

#[test]
fn nested_expressions_render_in_place_and_number_parameters_in_order() {
    let id_is: Expr<bool, UserTable> = sql!("{} = {}", users.id, 1);
    let (clause, params) = where_clause(sql!("({}) and {} <> {}", id_is, users.name, "Jane"));
    assert_eq!(
        clause,
        r#"where ("users"."id" = $1) and "users"."name" <> $2"#
    );
    assert_eq!(params, [Value::I32(1), Value::Text("Jane".to_owned())]);
}

#[test]
fn an_identifier_is_quoted_and_is_no_parameter() {
    let column = String::from("name");
    let (clause, params) = where_clause(sql!(
        "{}.{} = {}",
        identifier("users"),
        identifier(column),
        "John"
    ));
    assert_eq!(clause, r#"where "users"."name" = $1"#);
    assert_eq!(params, [Value::Text("John".to_owned())]);
}

#[test]
fn doubled_braces_render_as_one_brace() {
    let (clause, _) = where_clause(sql!("{} = any('{{1,2}}')", users.id));
    assert_eq!(clause, r#"where "users"."id" = any('{1,2}')"#);
}

#[test]
fn a_trailing_comma_after_the_arguments_is_accepted() {
    let (clause, _) = where_clause(sql!("{} > {}", users.id, 1,));
    assert_eq!(clause, r#"where "users"."id" > $1"#);
}

#[test]
fn an_expression_is_the_right_side_of_a_comparison() {
    let (clause, params) = where_clause(lt(users.id, sql!("length({})", users.name)));
    assert_eq!(clause, r#"where "users"."id" < length("users"."name")"#);
    assert!(params.is_empty());
}

#[test]
fn a_typed_expression_names_its_type() {
    let length = sql!(i32, "length({})", users.name);
    let (clause, _) = where_clause(eq(users.id, length));
    assert_eq!(clause, r#"where "users"."id" = length("users"."name")"#);
}

#[test]
fn an_empty_expression_on_the_right_is_a_null_parameter() {
    let (clause, params) = where_clause(eq(users.id, sql!("")));
    assert_eq!(clause, r#"where "users"."id" = $1"#);
    assert_eq!(params, [Value::Null]);
}

/// A user type that renders itself, through the now public `Sql` and
/// `Operand`.
struct Lower(&'static str);

impl<S> Operand<String, S, Lower> for Lower {
    fn append_to(self, sql: &mut Sql) {
        sql.push_text("lower(");
        sql.push_param(Value::Text(self.0.to_owned()));
        sql.push_text(")");
    }
}

#[test]
fn a_user_type_implements_operand() {
    let (clause, params) = where_clause(eq(users.name, Lower("JOHN")));
    assert_eq!(clause, r#"where "users"."name" = lower($1)"#);
    assert_eq!(params, [Value::Text("JOHN".to_owned())]);
}

// Drizzle's rendering of a table in `sql` (`drizzle-orm/src/sql/sql.ts:257`).
#[test]
fn a_table_renders_as_its_name() {
    let (clause, params) = where_clause(sql!("exists (select 1 from {})", orders));
    assert_eq!(clause, r#"where exists (select 1 from "shop"."orders")"#);
    assert!(params.is_empty());

    let newest = orders.alias::<Newest>();
    let (clause, _) = where_clause(sql!("exists (select 1 from {} {})", orders, newest));
    assert_eq!(
        clause,
        r#"where exists (select 1 from "shop"."orders" "newest")"#
    );
}

// drizzle-orm/tests/sql-builder.test.ts:72 and :84
// Drizzle spreads a list in the template. Here `in_array` does, because a
// `Vec` in a `sql!` is one array parameter.
#[test]
fn sql_to_query_with_large_parameter_lists() {
    let ids = 0..150_000;
    let (clause, params) = where_clause(in_array(users.id, ids.clone()));

    assert!(clause.ends_with(", $149999, $150000)"));
    assert!(params.into_iter().eq(ids.map(Value::I32)));
}

#[expect(dead_code, reason = "only the derive output is used")]
#[derive(Table)]
#[table(subquery, name = "sq")]
struct NamedUser {
    id: i32,
    name: String,
}

// drizzle-orm/tests/sql-builder.test.ts:98
#[test]
fn a_subquery_as_an_argument() {
    let (sql, _) = sql!("{}", cte(sq)).to_sql();
    assert_eq!(sql, r#""sq""#);

    let query = select(()).from(users).where_(eq(users.id, 1));
    let named_query = select((users.id, users.name)).from(users);
    let (sql, _) = sql!("{}", named_query.as_(sq)).to_sql();
    assert_eq!(
        sql,
        r#"(select "users"."id", "users"."name" from "users") "sq""#
    );

    let newest = users.alias::<Newest>();
    let (sql, params) = sql!("select count(*) from {}", query.as_(newest)).to_sql();
    assert_eq!(
        sql,
        r#"select count(*) from (select "users"."id", "users"."name" from "users" where "users"."id" = $1) "newest""#
    );
    assert_eq!(params, [Value::I32(1)]);
}

/// A column with the name of a method of the table value.
#[expect(dead_code, reason = "only the derive output is used")]
#[derive(Table)]
#[table(subquery, name = "weird")]
struct Weird {
    alias: String,
}

// drizzle-orm/tests/sql-builder.test.ts:110
#[test]
fn a_column_with_the_name_of_a_method() {
    let (sql, _) = sql!("{}", weird.alias).to_sql();
    assert_eq!(sql, r#""weird"."alias""#);
}

/// Shows a number as text, Drizzle's `.mapWith((v) => String(v))`.
#[derive(Debug, PartialEq)]
struct Shown(String);

impl FromValue for Shown {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        i32::from_value(value).map(|number| Self(number.to_string()))
    }
}

// drizzle-orm/type-tests/pg/select.ts:1509, :1513, :1517 and :1534
// The type of the expression maps the value. `Option` handles `NULL`, so the
// mapping never sees it.
#[test]
fn a_type_of_your_own_maps_the_value_of_an_expression() {
    let query = select((
        sql!(Option<Shown>, "somequery").as_("sq1"),
        sql!(Shown, "somequery").as_("sq4"),
    ))
    .from(users);
    assert_row::<(Option<Shown>, Shown), _, _, _>(&query);

    let shown = Option::<Shown>::from_value(ValueRef::I32(5));
    assert_eq!(shown, Ok(Some(Shown("5".to_owned()))));
    assert_eq!(Option::<Shown>::from_value(ValueRef::Null), Ok(None));
}

// Drizzle keeps the text as it is, so its comment takes the `where` with it.
#[test]
fn a_line_comment_ends_with_its_text() {
    let query = update(users)
        .set(users.id, sql!("0 -- reset"))
        .where_(is_null(users.name));
    assert_eq!(
        query.to_sql().0,
        "update \"users\" set \"id\" = 0 -- reset\n where (\"users\".\"name\" is null)"
    );

    let (clause, _) = where_clause(sql!("{} = 1 -- the {}", users.id, 2));
    assert!(clause.ends_with("-- the $1\n"), "{clause}");
}

#[test]
fn two_minus_signs_do_not_become_a_comment() {
    let minus_one = sql!(i32, "-1");
    let (sql, _) = select((sql!(i32, "{} -{}", users.id, minus_one),))
        .from(users)
        .to_sql();
    assert_eq!(sql, r#"select "id" - -1 from "users""#);
}
