//! Lists of rows inside a row on Postgres, read as `NestedRows` from a
//! `record[]`. Every column type inside such a list is in the tests of the types,
//! through `one_list_of_rows/`. Setup and isolation are described in
//! `common/mod.rs`.

mod common;

use common::{connect, decode_error};
use mizzle::prelude::*;
use mizzle::{FromRow, NestedRows};
use mizzle_postgres::Database;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    user_id: i32,
    title: String,
    note: Option<String>,
}

const USERS_AND_POSTS: &str = "
    create temporary table users (id integer primary key, name text not null);
    create temporary table posts (
        id integer primary key,
        user_id integer not null,
        title text not null,
        note text
    );
    insert into users values (1, 'John'), (2, 'Jane'), (3, 'Jack');
    insert into posts values
        (10, 1, 'First', null), (11, 1, '', 'draft'), (12, 3, 'Third', '{\"(,)\"}');";

fn post(id: i32, user_id: i32, title: &str, note: Option<&str>) -> Post {
    Post {
        id,
        user_id,
        title: title.to_owned(),
        note: note.map(str::to_owned),
    }
}

#[tokio::test]
async fn each_row_has_its_list_of_rows() {
    let db = connect(USERS_AND_POSTS).await;

    let rows: Vec<(String, NestedRows<Post>)> = db
        .execute(sql!(
            "select name, (
                select coalesce(array_agg(row(p.id, p.user_id, p.title, p.note) order by p.id), '{{}}')
                from posts p where p.user_id = users.id
            ) from users order by id"
        ))
        .rows()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (
                "John".to_owned(),
                NestedRows(vec![
                    post(10, 1, "First", None),
                    post(11, 1, "", Some("draft")),
                ])
            ),
            ("Jane".to_owned(), NestedRows(vec![])),
            (
                "Jack".to_owned(),
                NestedRows(vec![post(12, 3, "Third", Some(r#"{"(,)"}"#))])
            ),
        ]
    );
}

#[tokio::test]
async fn a_list_can_be_in_a_column_list_and_null() {
    let db = connect(USERS_AND_POSTS).await;

    // In a select of one table, `{}` would write `users.id` as `"id"`, which is
    // the id of the post inside the subquery.
    let titles = sql!(
        Option<NestedRows<(String,)>>,
        "(select array_agg(row(title) order by posts.id) from posts where user_id = users.id)"
    );
    let rows = db
        .select((users.name, titles))
        .from(users)
        .where_(lt(users.id, 3))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    let of_john = NestedRows(vec![("First".to_owned(),), (String::new(),)]);
    assert_eq!(
        rows,
        [
            ("John".to_owned(), Some(of_john)),
            ("Jane".to_owned(), None),
        ]
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

/// An id with a list of rows, each a name with a list of numbers.
type ListOfLists = (i32, NestedRows<(String, Vec<i32>)>);

#[tokio::test]
async fn a_list_can_hold_lists() {
    let db = connect("").await;

    let rows: Vec<(NestedRows<ListOfLists>,)> = db
        .query_raw(
            "select array[
                row(1, array[row('a'::text, array[1, 2]), row('b'::text, '{}'::integer[])]),
                row(2, '{}'::record[])
            ]",
            &[],
        )
        .await
        .unwrap();

    let first = NestedRows(vec![("a".to_owned(), vec![1, 2]), ("b".to_owned(), vec![])]);
    assert_eq!(
        rows,
        [(NestedRows(vec![(1, first), (2, NestedRows(vec![]))]),)]
    );
}

/// A plain select turns a literal without a type into a `text`, and a `row(..)`
/// keeps it `unknown`.
#[tokio::test]
async fn a_literal_without_a_type_reads_as_in_a_plain_select() {
    type KindAndNull = (String, Option<i32>);
    let db = connect("").await;

    let plain: Vec<KindAndNull> = db.query_raw("select 'post', null", &[]).await.unwrap();
    let nested: Vec<(NestedRows<KindAndNull>,)> = db
        .query_raw("select array[row('post', null)]", &[])
        .await
        .unwrap();

    assert_eq!(plain, [("post".to_owned(), None)]);
    assert_eq!(nested, [(NestedRows(plain),)]);
}

/// The column and the reason of the error in the first row of the list that `sql`
/// returns.
#[expect(clippy::unwrap_used, clippy::panic, reason = "fails the test loudly")]
async fn nested_error<R>(db: &Database, sql: &str) -> (String, FromValueError)
where
    R: FromRow + Send + std::fmt::Debug,
{
    let result = db.query_raw::<(NestedRows<R>,)>(sql, &[]).await;
    let error = decode_error(result.unwrap_err());
    match error.reason() {
        FromValueError::Row(error) => (error.column().to_owned(), error.reason().clone()),
        other => panic!("expected an error in a row, got {other:?}"),
    }
}

/// A mood, an email, and a list of each.
type CastFields = (String, String, Vec<String>, Vec<String>);

/// `create type` and `create domain` give a type an id that only this database
/// knows. A plain column of these types reads, see `pg_enum.rs` and
/// `custom_type.rs`.
#[tokio::test]
async fn a_type_that_is_not_built_in_needs_a_cast() {
    let db = connect(
        "create type pg_temp.mood as enum ('happy', 'sad');
         create domain pg_temp.email as text;",
    )
    .await;

    for (value, sql_type) in [
        ("'happy'", "pg_temp.mood"),
        ("'j@example.com'", "pg_temp.email"),
        ("'{happy,sad}'", "pg_temp.mood[]"),
        ("'{j@example.com}'", "pg_temp.email[]"),
        ("null", "pg_temp.mood"),
    ] {
        let sql = format!("select array[row({value}::{sql_type})]");
        let (column, reason) = nested_error::<(Option<String>,)>(&db, &sql).await;
        let type_id = format!("select '{sql_type}'::regtype::oid::bigint");
        let type_id: Vec<(i64,)> = db.query_raw(&type_id, &[]).await.unwrap();

        assert_eq!(column, "f1", "{sql_type}");
        let type_id = u32::try_from(type_id[0].0).unwrap();
        assert_eq!(reason, FromValueError::UnknownType(type_id), "{sql_type}");
    }

    let rows: Vec<(NestedRows<CastFields>,)> = db
        .query_raw(
            "select array[row(
                'happy'::pg_temp.mood::text,
                'j@example.com'::pg_temp.email::text,
                '{happy,sad}'::pg_temp.mood[]::text[],
                '{j@example.com}'::pg_temp.email[]::text[]
            )]",
            &[],
        )
        .await
        .unwrap();
    let email = "j@example.com".to_owned();
    assert_eq!(
        rows,
        [(NestedRows(vec![(
            "happy".to_owned(),
            email.clone(),
            vec!["happy".to_owned(), "sad".to_owned()],
            vec![email],
        )]),)]
    );
}

#[tokio::test]
async fn a_field_that_does_not_decode_is_an_error_with_its_column() {
    let db = connect("").await;

    let another_type = "select array[row(1, 2::bigint, 'First'::text, null::text)]";
    assert_eq!(
        nested_error::<Post>(&db, another_type).await,
        (
            "user_id".to_owned(),
            FromValueError::WrongType {
                expected: "integer",
                found: "bigint"
            }
        )
    );
    assert_eq!(
        nested_error::<(String,)>(&db, "select array[row('::1'::inet)]").await,
        (
            "f1".to_owned(),
            FromValueError::UnsupportedType("inet".to_owned())
        )
    );

    // The message names the column of the result, then that of the inner row.
    let without_title = "select array[row(1, 2, null::text, null::text)] as posts";
    let result = db.query_raw::<(NestedRows<Post>,)>(without_title, &[]);
    let message = result.await.unwrap_err().to_string();
    assert!(
        message.contains("column `posts`: cannot decode column `title`: unexpected NULL"),
        "{message}"
    );
}
