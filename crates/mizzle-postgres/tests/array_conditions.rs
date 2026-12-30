//! `array_contains`, `array_contained` and `array_overlaps` on Postgres: which
//! rows match, for each kind of column and right side.

mod common;

use common::connect;
use mizzle::QueryError;
use mizzle::prelude::*;
use mizzle_postgres::{Database, Error};

#[derive(Debug, Clone, PartialEq, IntoValue, FromValue)]
enum Mood {
    Happy,
    Sad,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    tags: Vec<String>,
    short_tags: Option<Vec<String>>,
    votes: Vec<Option<i32>>,
    moods: Vec<Mood>,
}

async fn connect_with_posts() -> Database {
    connect(
        "create type pg_temp.mood as enum ('happy', 'sad');
        create temporary table posts (
            id integer primary key,
            tags text[] not null,
            short_tags varchar(10)[],
            votes integer[] not null,
            moods pg_temp.mood[] not null
        );
        insert into posts values
            (1, '{rust,sql}', '{rust}', '{1,2}', '{happy}'),
            (2, '{rust}', null, '{null,3}', '{happy,sad}'),
            (3, '{}', '{}', '{}', '{}');",
    )
    .await
}

#[expect(clippy::unwrap_used, reason = "a failed query fails the test loudly")]
async fn matching_ids(db: &Database, condition: Condition<PostTable>) -> Vec<i32> {
    let rows = db
        .select((posts.id,))
        .from(posts)
        .where_(condition)
        .order_by(posts.id)
        .all()
        .await
        .unwrap();
    rows.into_iter().map(|(id,)| id).collect()
}

#[tokio::test]
async fn each_operator_matches_its_rows() {
    let db = connect_with_posts().await;
    let both = ["sql", "rust"];

    let contains = array_contains(posts.tags, both);
    assert_eq!(matching_ids(&db, contains).await, [1]);
    let contained = array_contained(posts.tags, ["rust", "go"]);
    assert_eq!(matching_ids(&db, contained).await, [2, 3]);
    let overlaps = array_overlaps(posts.tags, both);
    assert_eq!(matching_ids(&db, overlaps).await, [1, 2]);

    let inlined = array_contains(posts.tags, both).inline_params();
    assert_eq!(matching_ids(&db, inlined).await, [1]);
}

#[tokio::test]
async fn columns_of_every_kind_match() {
    let db = connect_with_posts().await;

    // `NULL` in the column matches neither the condition nor its opposite.
    let nullable = || array_contains(posts.short_tags, ["rust"]);
    assert_eq!(matching_ids(&db, nullable()).await, [1]);
    assert_eq!(matching_ids(&db, not(nullable())).await, [3]);

    let with_null_elements = array_overlaps(posts.votes, [2, 3]);
    assert_eq!(matching_ids(&db, with_null_elements).await, [1, 2]);
    let null_in_the_list = array_overlaps(posts.votes, [None::<i32>]);
    assert_eq!(matching_ids(&db, null_in_the_list).await, [0; 0]);

    let enums = array_contains(posts.moods, [Mood::Sad]);
    assert_eq!(matching_ids(&db, enums).await, [2]);
}

#[tokio::test]
async fn the_right_side_can_be_an_expression_or_a_subquery() {
    let db = connect_with_posts().await;

    let expression = array_overlaps(posts.tags, sql!("array[{}, 'go']", "sql"));
    assert_eq!(matching_ids(&db, expression).await, [1]);

    let tags_of_second = select((posts.tags,)).from(posts).where_(eq(posts.id, 2));
    let subquery = array_contains(posts.tags, tags_of_second);
    assert_eq!(matching_ids(&db, subquery).await, [1, 2]);
}

#[tokio::test]
async fn an_empty_list_is_refused_and_its_sql_text_is_invalid() {
    let db = connect_with_posts().await;
    let no_tags = Vec::<String>::new;

    let query = db
        .delete(posts)
        .where_(array_contains(posts.tags, no_tags()));
    let (sql, _) = query.to_sql();
    let error = query.await.unwrap_err();
    assert!(
        matches!(error, Error::Query(QueryError::EmptyArray)),
        "{error}"
    );

    let error = db.execute_raw(&sql, &[]).await.unwrap_err();
    assert!(error.to_string().contains("syntax error"), "{error}");
    assert_eq!(db.count(posts).await.unwrap(), 3);
}

/// The text of a refused select is invalid too, whatever clause follows.
#[tokio::test]
async fn no_clause_completes_an_empty_list() {
    let db = connect_with_posts().await;
    let query = || {
        let no_tags = Vec::<String>::new();
        select(())
            .from(posts)
            .where_(array_contains(posts.tags, no_tags))
    };

    for (sql, _) in [
        query().to_sql(),
        query().group_by(posts.id).to_sql(),
        query().order_by(posts.id).to_sql(),
        query().for_(RowLock::update()).to_sql(),
        query().union(query()).to_sql(),
        query().comment("posts").to_sql(),
    ] {
        let error = db.execute_raw(&sql, &[]).await.unwrap_err();
        assert!(error.to_string().contains("syntax error"), "{sql}: {error}");
    }
}
