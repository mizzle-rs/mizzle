//! SQL text and parameters of the condition functions, rendered through
//! `select(()).from(..).where_(..).to_sql()` with no database.
//!
//! Expected SQL follows Drizzle's `sql/expressions/conditions.ts`: a
//! comparison is `column <op> value` (`:68`), `and`/`or` wrap each of two or
//! more conditions in parentheses and drop empty ones (`:92`, `:126`), a
//! single condition renders bare (`:138`), `not` wraps its condition
//! (`:195`), `in_array` lists its values in parentheses or renders `1 = 0`
//! when there are none (`:298`), `is_null` is `(column is null)` (`:380`),
//! and `like` and `between` render bare (`:556`, `:486`).

use mizzle::prelude::*;

#[derive(Debug, Clone, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Debug, Clone, Table)]
#[table(name = "sessions_0")]
struct Session0 {
    #[column(primary_key)]
    id: i32,
    #[column(name = "userId")]
    user_id: i32,
    name: String,
}

#[derive(Debug, Clone, Table)]
#[table(name = "accounts")]
struct Account {
    verified: bool,
}

const USERS_SELECT: &str = r#"select "id", "name" from "users""#;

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

#[test]
fn comparisons_render_their_operator() {
    let cases: [(Condition<UserTable>, &str); 6] = [
        (eq(users.id, 1), "="),
        (ne(users.id, 1), "<>"),
        (gt(users.id, 1), ">"),
        (gte(users.id, 1), ">="),
        (lt(users.id, 1), "<"),
        (lte(users.id, 1), "<="),
    ];
    for (condition, operator) in cases {
        let (clause, params) = where_clause(condition);
        assert_eq!(clause, format!(r#"where "users"."id" {operator} $1"#));
        assert_eq!(params, [Value::I32(1)]);
    }
}

#[test]
fn comparisons_take_a_column_on_the_right() {
    let (clause, params) = where_clause(lte(users.id, users.id));
    assert_eq!(clause, r#"where "users"."id" <= "users"."id""#);
    assert_eq!(params, []);
}

#[test]
fn and_wraps_each_of_three_conditions_in_parentheses() {
    let (clause, params) = where_clause(and([
        eq(users.id, 1),
        ne(users.name, "John"),
        lt(users.id, 10),
    ]));
    assert_eq!(
        clause,
        r#"where (("users"."id" = $1) and ("users"."name" <> $2) and ("users"."id" < $3))"#
    );
    assert_eq!(
        params,
        [
            Value::I32(1),
            Value::Text("John".to_owned()),
            Value::I32(10)
        ]
    );
}

#[test]
fn or_wraps_each_condition_in_parentheses() {
    let (clause, _) = where_clause(or([eq(users.id, 1), eq(users.id, 2)]));
    assert_eq!(
        clause,
        r#"where (("users"."id" = $1) or ("users"."id" = $2))"#
    );
}

#[test]
fn and_or_of_one_condition_render_it_bare() {
    // drizzle-orm/src/sql/expressions/conditions.ts:138
    let (with_and, _) = where_clause(and([eq(users.id, 1)]));
    let (with_or, _) = where_clause(or([eq(users.id, 1)]));
    assert_eq!(with_and, r#"where "users"."id" = $1"#);
    assert_eq!(with_or, r#"where "users"."id" = $1"#);
}

#[test]
fn an_empty_and_renders_no_where_clause() {
    let (sql, params) = select(()).from(users).where_(and([])).to_sql();
    assert_eq!(sql, USERS_SELECT);
    assert_eq!(params, []);
    let (sql, _) = select(()).from(users).where_(or([and([])])).to_sql();
    assert_eq!(sql, USERS_SELECT);
}

// Drizzle drops it, and the query then finds more rows (#197).
#[test]
fn an_or_of_an_empty_list_matches_nothing() {
    let no_ids: [i32; 0] = [];
    let one_of_the_ids = || or(no_ids.map(|id| eq(users.id, id)));

    let (clause, _) = where_clause(one_of_the_ids());
    assert_eq!(clause, "where 1 = 0");
    let (clause, _) = where_clause(and([eq(users.name, "John"), one_of_the_ids()]));
    assert_eq!(clause, r#"where (("users"."name" = $1) and (1 = 0))"#);
}

#[test]
fn and_or_drop_empty_conditions() {
    let (clause, params) = where_clause(and([
        and([]),
        eq(users.id, 1),
        or([and([])]),
        eq(users.name, "John"),
    ]));
    assert_eq!(
        clause,
        r#"where (("users"."id" = $1) and ("users"."name" = $2))"#
    );
    assert_eq!(params, [Value::I32(1), Value::Text("John".to_owned())]);
}

#[test]
fn and_takes_a_vec_built_from_optional_filters() {
    let name: Option<&str> = Some("John");
    let min_id: Option<i32> = None;
    let mut filters = Vec::new();
    if let Some(name) = name {
        filters.push(eq(users.name, name));
    }
    if let Some(min_id) = min_id {
        filters.push(gt(users.id, min_id));
    }
    let (sql, params) = select(()).from(users).where_(and(filters)).to_sql();
    assert_eq!(sql, format!(r#"{USERS_SELECT} where "users"."name" = $1"#));
    assert_eq!(params, [Value::Text("John".to_owned())]);
}

#[test]
fn a_condition_applies_only_if_its_flag_is_set() {
    let (clause, params) = where_clause(eq(users.id, 1).if_(true));
    assert_eq!(clause, r#"where "users"."id" = $1"#);
    assert_eq!(params, [Value::I32(1)]);

    let (clause, params) = where_clause(eq(users.id, 1).if_(false));
    assert_eq!(clause, "");
    assert!(params.is_empty());
}

#[test]
fn and_nests_or() {
    let (clause, _) = where_clause(and([
        or([eq(users.id, 1), eq(users.id, 2)]),
        eq(users.name, "John"),
    ]));
    assert_eq!(
        clause,
        r#"where (((("users"."id" = $1) or ("users"."id" = $2))) and ("users"."name" = $3))"#
    );
}

#[test]
fn not_wraps_its_condition_in_parentheses() {
    // drizzle-orm/tests/sql-builder.test.ts:29
    let (clause, _) = where_clause(not(eq(users.id, 1)));
    assert_eq!(clause, r#"where not ("users"."id" = $1)"#);
}

// drizzle-orm/tests/sql-builder.test.ts:36
// Drizzle negates an `integer` there, which Postgres refuses. Here the column
// must be a `bool`.
#[test]
fn not_conditions_not_wrapped_in_parentheses_for_non_sql() {
    let (sql, _) = select(())
        .from(accounts)
        .where_(not(accounts.verified))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "verified" from "accounts" where not "accounts"."verified""#
    );
}

// Postgres reads `not a is null` as `not (a is null)` (decision #114).
#[test]
fn a_not_of_a_column_gets_parentheses_as_an_operand() {
    let (sql, _) = select(())
        .from(accounts)
        .where_(is_null(not(accounts.verified)))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "verified" from "accounts" where ((not "accounts"."verified") is null)"#
    );

    let written_by_hand = sql!(bool, "not {}", accounts.verified);
    let (same_sql, _) = select(())
        .from(accounts)
        .where_(is_null(written_by_hand))
        .to_sql();
    assert_eq!(same_sql, sql);

    let written_by_hand = sql!(bool, "not {}", accounts.verified);
    let (sql, _) = select(())
        .from(accounts)
        .where_(eq(accounts.verified, written_by_hand))
        .to_sql();
    assert!(sql.ends_with(r#""accounts"."verified" = (not "accounts"."verified")"#));
}

#[test]
fn not_of_an_empty_condition_is_empty() {
    // drizzle-orm/tests/sql-builder.test.ts:65
    let (sql, _) = select(()).from(users).where_(not(and([]))).to_sql();
    assert_eq!(sql, USERS_SELECT);
}

#[test]
fn delete_composition_of_not_and_or_and() {
    // integration-tests/tests/pg/common-pt2.ts:2814, the query's SQL
    let (sql, params) = delete(sessions_0)
        .where_(and([
            eq(sessions_0.id, 1),
            eq(sessions_0.user_id, 1),
            not(or([
                eq(sessions_0.name, "Default Session"),
                eq(sessions_0.name, "Base Scramble"),
            ])),
        ]))
        .to_sql();
    assert_eq!(
        sql,
        r#"delete from "sessions_0" where (("sessions_0"."id" = $1) and ("sessions_0"."userId" = $2) and (not ((("sessions_0"."name" = $3) or ("sessions_0"."name" = $4)))))"#
    );
    assert_eq!(params.len(), 4);
}

#[test]
fn in_array_lists_one_parameter_per_value() {
    // drizzle-orm/src/sql/expressions/conditions.ts:303, rendered as sql.ts:401
    let (clause, params) = where_clause(in_array(users.id, [1, 2, 3]));
    assert_eq!(clause, r#"where "users"."id" in ($1, $2, $3)"#);
    assert_eq!(params, [Value::I32(1), Value::I32(2), Value::I32(3)]);
}

#[test]
fn not_in_array_lists_one_parameter_per_value() {
    let (clause, params) = where_clause(not_in_array(users.name, vec!["John", "Jane"]));
    assert_eq!(clause, r#"where "users"."name" not in ($1, $2)"#);
    assert_eq!(
        params,
        [
            Value::Text("John".to_owned()),
            Value::Text("Jane".to_owned())
        ]
    );
}

#[test]
fn in_array_takes_columns() {
    let (clause, params) = where_clause(in_array(users.id, [users.id]));
    assert_eq!(clause, r#"where "users"."id" in ("users"."id")"#);
    assert_eq!(params, []);
}

#[test]
fn empty_in_array_is_never_true_and_empty_not_in_array_always() {
    // drizzle-orm/src/sql/expressions/conditions.ts:298, :346
    let no_ids: [i32; 0] = [];
    let (in_clause, in_params) = where_clause(in_array(users.id, no_ids));
    let (not_in_clause, _) = where_clause(not_in_array(users.id, Vec::<i32>::new()));
    assert_eq!(in_clause, "where 1 = 0");
    assert_eq!(in_params, []);
    assert_eq!(not_in_clause, "where 1 = 1");
}

#[derive(Debug, Clone, Table)]
#[table(name = "table_where_is_null")]
struct TableWhereIsNull {
    col1: Option<bool>,
    col2: Option<String>,
}

#[test]
fn is_null_and_is_not_null_wrap_their_test_in_parentheses() {
    // drizzle-orm/src/sql/expressions/conditions.ts:380, :400
    let (sql, _) = select(())
        .from(table_where_is_null)
        .where_(and([
            is_null(table_where_is_null.col2),
            is_not_null(table_where_is_null.col1),
        ]))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "col1", "col2" from "table_where_is_null" where ((("table_where_is_null"."col2" is null)) and (("table_where_is_null"."col1" is not null)))"#
    );
}

#[test]
fn a_condition_compares_with_a_boolean_column() {
    let (sql, params) = select(())
        .from(table_where_is_null)
        .where_(ne(
            table_where_is_null.col1,
            is_not_null(table_where_is_null.col2),
        ))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "col1", "col2" from "table_where_is_null" where "table_where_is_null"."col1" <> ("table_where_is_null"."col2" is not null)"#
    );
    assert_eq!(params, []);
}

#[test]
fn an_empty_condition_compares_as_null() {
    // Drizzle binds `and()`'s `undefined` as a parameter: conditions.ts:17
    let (sql, params) = select(())
        .from(table_where_is_null)
        .where_(eq(table_where_is_null.col1, and([])))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "col1", "col2" from "table_where_is_null" where "table_where_is_null"."col1" = $1"#
    );
    assert_eq!(params, [Value::Null]);
}

#[test]
fn pattern_matches_render_their_operator_without_parentheses() {
    // drizzle-orm/src/sql/expressions/conditions.ts:556, :578, :601, :623
    let cases: [(Condition<UserTable>, &str); 4] = [
        (like(users.name, "%John%"), "like"),
        (not_like(users.name, "%John%"), "not like"),
        (ilike(users.name, "%John%"), "ilike"),
        (not_ilike(users.name, "%John%"), "not ilike"),
    ];
    for (condition, operator) in cases {
        let (clause, params) = where_clause(condition);
        assert_eq!(clause, format!(r#"where "users"."name" {operator} $1"#));
        assert_eq!(params, [Value::Text("%John%".to_owned())]);
    }
}

#[test]
fn like_takes_a_nullable_text_column_and_a_column_pattern() {
    let (sql, params) = select(())
        .from(table_where_is_null)
        .where_(like(table_where_is_null.col2, String::from("J%")))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "col1", "col2" from "table_where_is_null" where "table_where_is_null"."col2" like $1"#
    );
    assert_eq!(params, [Value::Text("J%".to_owned())]);

    let (clause, params) = where_clause(ilike(users.name, users.name));
    assert_eq!(clause, r#"where "users"."name" ilike "users"."name""#);
    assert_eq!(params, []);
}

#[test]
fn between_and_not_between_send_both_bounds_as_parameters() {
    // drizzle-orm/src/sql/expressions/conditions.ts:486, :527
    let (clause, params) = where_clause(between(users.id, 1, 10));
    assert_eq!(clause, r#"where "users"."id" between $1 and $2"#);
    assert_eq!(params, [Value::I32(1), Value::I32(10)]);

    let (clause, params) = where_clause(not_between(users.id, 1, 10));
    assert_eq!(clause, r#"where "users"."id" not between $1 and $2"#);
    assert_eq!(params, [Value::I32(1), Value::I32(10)]);
}

#[test]
fn between_takes_a_value_and_a_column_as_bounds() {
    let (clause, params) = where_clause(between(users.id, 1, users.id));
    assert_eq!(clause, r#"where "users"."id" between $1 and "users"."id""#);
    assert_eq!(params, [Value::I32(1)]);
}

// Drizzle renders `(not (..) is null)`, which Postgres reads as
// `not ((..) is null)` (decision #114).
#[test]
fn not_on_the_left_of_an_operator_gets_parentheses() {
    let is_john = || eq(users.name, "John");
    let not_john = r#"(not ("users"."name" = $1))"#;
    let cases: [(Condition<UserTable>, &str); 7] = [
        (is_null(not(is_john())), "({} is null)"),
        (is_not_null(not(is_john())), "({} is not null)"),
        (is_null(and([not(is_john())])), "({} is null)"),
        (gt(not(is_john()), false), "{} > $2"),
        (in_array(not(is_john()), [true, false]), "{} in ($2, $3)"),
        (between(not(is_john()), false, true), "{} between $2 and $3"),
        (not(is_null(not(is_john()))), "not (({} is null))"),
    ];
    for (condition, expected) in cases {
        let (clause, _) = where_clause(condition);
        assert_eq!(
            clause,
            format!("where {}", expected.replace("{}", not_john))
        );
    }
}

// Drizzle renders the operand as it is, and Postgres then refuses the query or reads
// the operators in another order (decision #177).
#[test]
fn a_condition_as_an_operand_gets_parentheses() {
    let is_john = || eq(users.name, "John");
    let john = r#"("users"."name" = $1)"#;
    let cases: [(Condition<UserTable>, &str); 9] = [
        (is_null(is_john()), "({} is null)"),
        (is_null(and([is_john()])), "({} is null)"),
        (is_null(is_john().if_(true)), "({} is null)"),
        (gte(is_john(), true), "{} >= $2"),
        (in_array(is_john(), [true, false]), "{} in ($2, $3)"),
        (between(is_john(), false, true), "{} between $2 and $3"),
        (
            eq(is_john(), eq(users.id, 1)),
            r#"{} = ("users"."id" = $2)"#,
        ),
        (
            eq(is_john(), not(eq(users.id, 1))),
            r#"{} = (not ("users"."id" = $2))"#,
        ),
        (
            between(is_john(), is_null(users.id), like(users.name, "J%")),
            r#"{} between ("users"."id" is null) and ("users"."name" like $2)"#,
        ),
    ];
    for (condition, expected) in cases {
        let (clause, _) = where_clause(condition);
        assert_eq!(clause, format!("where {}", expected.replace("{}", john)));
    }
}

#[test]
fn an_operand_with_its_own_parentheses_gets_no_more() {
    let either = || or([eq(users.id, 1), eq(users.id, 2)]);
    let (clause, _) = where_clause(is_null(either()));
    assert_eq!(
        clause,
        r#"where ((("users"."id" = $1) or ("users"."id" = $2)) is null)"#
    );
    let (clause, _) = where_clause(is_null(is_null(users.id)));
    assert_eq!(clause, r#"where (("users"."id" is null) is null)"#);
}

// Awaiting these is an error (`empty_condition.rs`). The rendered text is
// incomplete on purpose, so running it by hand cannot change every row.
#[test]
fn empty_conditions_leave_the_where_of_update_and_delete_incomplete() {
    let (update_sql, _) = update(users)
        .set(users.name, "Jane")
        .where_(and([]))
        .to_sql();
    let (delete_sql, _) = delete(users).where_(or([and([])])).to_sql();
    assert_eq!(update_sql, r#"update "users" set "name" = $1 where "#);
    assert_eq!(delete_sql, r#"delete from "users" where "#);
}

// Drizzle's conditions take any `SQLWrapper` on the left
// (`sql/expressions/conditions.ts`), so an expression works like a column.
#[test]
fn every_condition_takes_an_expression_on_the_left() {
    let length = || sql!(i32, "length({})", users.name);
    let lower = || sql!(String, "lower({})", users.name);
    let conditions: [(Condition<_>, &str); 16] = [
        (eq(length(), 1), r#"length("users"."name") = $1"#),
        (ne(length(), 1), r#"length("users"."name") <> $1"#),
        (gt(length(), 1), r#"length("users"."name") > $1"#),
        (gte(length(), 1), r#"length("users"."name") >= $1"#),
        (lt(length(), 1), r#"length("users"."name") < $1"#),
        (
            lte(length(), users.id),
            r#"length("users"."name") <= "users"."id""#,
        ),
        (
            in_array(length(), [1, 2]),
            r#"length("users"."name") in ($1, $2)"#,
        ),
        (
            not_in_array(length(), [1]),
            r#"length("users"."name") not in ($1)"#,
        ),
        (is_null(length()), r#"(length("users"."name") is null)"#),
        (
            is_not_null(length()),
            r#"(length("users"."name") is not null)"#,
        ),
        (like(lower(), "j%"), r#"lower("users"."name") like $1"#),
        (
            not_like(lower(), "j%"),
            r#"lower("users"."name") not like $1"#,
        ),
        (ilike(lower(), "j%"), r#"lower("users"."name") ilike $1"#),
        (
            not_ilike(lower(), "j%"),
            r#"lower("users"."name") not ilike $1"#,
        ),
        (
            between(length(), 1, 9),
            r#"length("users"."name") between $1 and $2"#,
        ),
        (
            not_between(length(), 1, 9),
            r#"length("users"."name") not between $1 and $2"#,
        ),
    ];

    for (condition, expected) in conditions {
        let (sql, _) = select(()).from(users).where_(condition).to_sql();
        assert_eq!(sql.split_once(" where ").unwrap().1, expected);
    }
}
