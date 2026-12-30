//! `array_contains`, `array_contained` and `array_overlaps`, rendered with
//! `to_sql()` and no database, and refused with an empty list when it runs.
//!
//! Expected SQL follows Drizzle's `sql/expressions/conditions.ts:647`, `:702`
//! and `:757`: `column @> $1`, with the whole list as one parameter. Drizzle
//! throws for an empty list.

mod unreachable_database;

use std::fmt::Debug;
use std::future::IntoFuture;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle::type_rules::Array;
use unreachable_database::UnreachableDatabase;

#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
struct Labels(Vec<String>);

impl Array for Labels {
    type Element = String;
}

#[derive(Debug, Clone, Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    tags: Vec<String>,
    old_tags: Option<Vec<String>>,
    scores: Vec<i64>,
    votes: Vec<Option<i32>>,
    labels: Labels,
}

/// The SQL after `where` and the parameters.
fn where_clause(condition: Condition<PostTable>) -> (String, Vec<Value>) {
    let (sql, params) = select((posts.id,)).from(posts).where_(condition).to_sql();
    let clause = sql
        .strip_prefix(r#"select "id" from "posts" where "#)
        .unwrap_or(&sql)
        .to_owned();
    (clause, params)
}

fn texts<const N: usize>(values: [&str; N]) -> Value {
    Value::Array(values.map(IntoValue::into_value).to_vec())
}

#[test]
fn each_operator_sends_the_list_as_one_parameter() {
    let list = ["Typescript", "ORM"];
    for (condition, operator) in [
        (array_contains(posts.tags, list), "@>"),
        (array_contained(posts.tags, list), "<@"),
        (array_overlaps(posts.tags, list), "&&"),
    ] {
        let (clause, params) = where_clause(condition);
        assert_eq!(clause, format!(r#""posts"."tags" {operator} $1"#));
        assert_eq!(params, [texts(list)]);
    }
}

#[test]
fn a_list_holds_the_elements_of_the_column() {
    let (_, params) = where_clause(array_contains(posts.old_tags, vec!["a".to_owned()]));
    assert_eq!(params, [texts(["a"])]);

    let (_, params) = where_clause(array_contains(posts.scores, [1, 2]));
    assert_eq!(params, [vec![1_i64, 2].into_value()]);

    let (_, params) = where_clause(array_contains(posts.votes, 1..=2));
    assert_eq!(params, [vec![1, 2].into_value()]);

    let (_, params) = where_clause(array_contains(posts.labels, ["a"]));
    assert_eq!(params, [texts(["a"])]);
}

#[test]
fn the_right_side_can_be_a_column_an_expression_or_a_subquery() {
    let clause = |condition| where_clause(condition).0;

    assert_eq!(
        clause(array_contains(posts.tags, posts.old_tags)),
        r#""posts"."tags" @> "posts"."old_tags""#
    );
    assert_eq!(
        clause(array_overlaps(posts.old_tags, posts.labels)),
        r#""posts"."old_tags" && "posts"."labels""#
    );
    assert_eq!(
        clause(array_contained(posts.tags, sql!("array['a', 'b']"))),
        r#""posts"."tags" <@ array['a', 'b']"#
    );
    assert_eq!(
        clause(array_contains(
            posts.tags,
            select((posts.old_tags,))
                .from(posts)
                .where_(eq(posts.id, 1))
        )),
        r#""posts"."tags" @> (select "posts"."old_tags" from "posts" where "posts"."id" = $1)"#
    );
}

#[test]
fn the_left_side_can_be_an_expression() {
    let words = sql!(Vec<String>, "string_to_array({}, ' ')", "a b");
    let (clause, params) = where_clause(array_contains(words, ["a"]));
    assert_eq!(clause, "string_to_array($1, ' ') @> $2");
    assert_eq!(params, ["a b".into_value(), texts(["a"])]);
}

#[test]
fn a_list_can_be_inlined() {
    let (clause, params) = where_clause(array_contains(posts.tags, ["a", "b"]).inline_params());
    assert_eq!(clause, r#""posts"."tags" @> '{a,b}'"#);
    assert_eq!(params, []);
}

/// Fails unless running the query is refused because of the empty list.
fn assert_refused<T: Debug + PartialEq>(query: impl IntoFuture<Output = Result<T, QueryError>>) {
    let future = pin!(query.into_future());
    let result = future.poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(result, Poll::Ready(Err(QueryError::EmptyArray)));
}

const NO_TAGS: [&str; 0] = [];

#[test]
fn every_operator_refuses_an_empty_list() {
    let db = UnreachableDatabase;
    for condition in [
        array_contains(posts.tags, NO_TAGS),
        array_contained(posts.tags, NO_TAGS),
        array_overlaps(posts.tags, NO_TAGS),
    ] {
        assert_refused(db.select((posts.id,)).from(posts).where_(condition).all());
    }
}

#[test]
fn every_query_refuses_an_empty_list_wherever_it_stands() {
    let db = UnreachableDatabase;
    let no_tags = || array_contains(posts.tags, NO_TAGS);

    assert_refused(db.delete(posts).where_(no_tags()));
    assert_refused(
        db.delete(posts)
            .where_(or([eq(posts.id, 1), not(no_tags())]))
            .returning_columns((posts.id,)),
    );
    let update = || db.update(posts).set(posts.id, 1).where_(no_tags());
    assert_refused(update());
    assert_refused(update().returning_columns((posts.id,)));
    let with_no_tags = select((posts.id,)).from(posts).where_(no_tags());
    let insert = || {
        db.insert(posts)
            .select(select(()).from(posts).where_(no_tags()))
    };
    assert_refused(insert());
    assert_refused(insert().returning_columns((posts.id,)));
    assert_refused(
        db.select((posts.id,))
            .from(posts)
            .where_(in_array(posts.id, with_no_tags))
            .all(),
    );
    let query = || {
        sql!(
            "select id from {} where {}",
            posts,
            array_contains(posts.tags, NO_TAGS)
        )
    };
    assert_refused(db.execute(query()));
    assert_refused(db.execute(query()).rows::<(i32,)>());
    assert_refused(db.execute(query().inline_params()));
}

#[test]
fn an_empty_list_leaves_the_sql_text_incomplete() {
    let (clause, params) = where_clause(array_contains(posts.tags, NO_TAGS));
    assert_eq!(clause, r#""posts"."tags" @> "#);
    assert_eq!(params, []);
}

#[test]
fn if_leaves_out_an_empty_list() {
    let wanted = Vec::<String>::new();
    let has_wanted = !wanted.is_empty();
    let filter = and([
        eq(posts.id, 1),
        array_contains(posts.tags, wanted).if_(has_wanted),
    ]);
    assert_eq!(where_clause(filter).0, r#""posts"."id" = $1"#);
}
