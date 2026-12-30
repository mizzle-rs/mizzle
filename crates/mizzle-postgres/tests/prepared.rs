//! Prepared queries on Postgres: what Drizzle has no test for. The ported cases
//! are in `common_pt1.rs` and `common_pt2.rs`.

mod common;

use common::{assert_postgres_error, connect};
use mizzle::prelude::*;
use mizzle_postgres::Error;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    title: Option<String>,
    tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
struct PostId(i32);

#[derive(Placeholders)]
struct NewPost {
    id: i32,
    title: Option<String>,
    tags: Vec<String>,
}

#[derive(Placeholders)]
struct ByTags {
    tags: Vec<String>,
}

#[derive(Placeholders)]
struct ById {
    id: PostId,
}

const CREATE_POSTS: &str = "create temporary table posts (
    id integer primary key,
    title text,
    tags text[] not null
);";

fn new_post(id: i32, title: Option<&str>, tags: &[&str]) -> NewPost {
    NewPost {
        id,
        title: title.map(str::to_owned),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
    }
}

fn insert_post() -> Prepared<NewPost, Insert<PostTable>> {
    let input = NewPost::placeholders();
    insert(posts)
        .columns((posts.id, posts.title, posts.tags))
        .values((input.id, input.title, input.tags))
        .prepare()
}

#[tokio::test]
async fn one_prepared_query_runs_on_the_pool_and_in_a_transaction() {
    let db = connect(CREATE_POSTS).await;
    let add = insert_post();
    let count = db.count(posts).prepare();

    add.execute(&db, new_post(1, None, &[])).await.unwrap();
    db.transaction(async |tx| {
        add.execute(tx, new_post(2, Some("Second"), &["rust"]))
            .await?;
        assert_eq!(count.execute(tx, ()).await?, 2);
        Ok::<_, Error>(())
    })
    .await
    .unwrap();

    let tx = db.begin().await.unwrap();
    add.execute(&tx, new_post(3, None, &[])).await.unwrap();
    assert_eq!(count.execute(&tx, ()).await.unwrap(), 3);
    tx.rollback().await.unwrap();

    assert_eq!(count.execute(&db, ()).await.unwrap(), 2);
}

#[tokio::test]
async fn a_list_in_a_placeholder_fits_an_array_operator_and_an_array_column() {
    let db = connect(CREATE_POSTS).await;
    let add = insert_post();
    for post in [
        new_post(1, None, &["rust", "sql"]),
        new_post(2, None, &["rust"]),
        new_post(3, None, &["go"]),
    ] {
        add.execute(&db, post).await.unwrap();
    }

    let input = ByTags::placeholders();
    let ids = || db.select((posts.id,)).from(posts).order_by(posts.id);
    let containing = ids()
        .where_(array_contains(posts.tags, input.tags))
        .prepare();
    let equal = ids().where_(eq(posts.tags, input.tags)).prepare();
    let by_tags = |tags: &[&str]| ByTags {
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
    };

    let found = containing.execute(&db, by_tags(&["rust"])).await.unwrap();
    assert_eq!(found, [(1,), (2,)]);
    let found = equal.execute(&db, by_tags(&["rust"])).await.unwrap();
    assert_eq!(found, [(2,)]);
}

#[tokio::test]
async fn one_and_optional_return_the_row() {
    #[derive(Debug, PartialEq, Table)]
    #[table(name = "posts", ident = typed_posts)]
    struct TypedPost {
        id: PostId,
        title: Option<String>,
    }

    let db = connect(CREATE_POSTS).await;
    let add = insert_post();
    let post = new_post(1, Some("First"), &[]);
    add.execute(&db, post).await.unwrap();

    let by_id = select(())
        .from(typed_posts)
        .where_(eq(typed_posts.id, ById::placeholders().id))
        .prepare();
    let first = TypedPost {
        id: PostId(1),
        title: Some("First".to_owned()),
    };
    let id = PostId(1);
    assert_eq!(by_id.one(&db, ById { id }).await.unwrap(), first);
    assert_eq!(by_id.optional(&db, ById { id }).await.unwrap(), Some(first));
    let id = PostId(2);
    assert_eq!(by_id.optional(&db, ById { id }).await.unwrap(), None);
}

#[tokio::test]
async fn a_list_for_a_nullable_column_has_optional_values() {
    #[derive(Placeholders)]
    struct ByTitles {
        titles: Vec<Option<String>>,
    }

    let db = connect(CREATE_POSTS).await;
    let add = insert_post();
    add.execute(&db, new_post(1, Some("First"), &[]))
        .await
        .unwrap();
    add.execute(&db, new_post(2, None, &[])).await.unwrap();

    let by_titles = db
        .select((posts.id,))
        .from(posts)
        .where_(in_array(posts.title, ByTitles::placeholders().titles))
        .prepare();
    let titles = vec![Some("First".to_owned()), None];
    let found = by_titles.execute(&db, ByTitles { titles }).await.unwrap();

    // `NULL` equals nothing, so it does not find the post without a title.
    assert_eq!(found, [(1,)]);
}

/// The docs of `target_where` say to write the value itself. After five runs
/// Postgres plans without the values, and `inline_params` cannot help, because a
/// placeholder has none yet.
#[tokio::test]
async fn a_placeholder_in_target_where_stops_finding_the_index() {
    let db = connect(CREATE_POSTS).await;
    db.execute(sql!(
        "create unique index on posts (title) where title = 'Unique'"
    ))
    .await
    .unwrap();
    let input = NewPost::placeholders();
    let taken = eq(posts.title, input.title).inline_params();
    let add = insert(posts)
        .columns((posts.id, posts.title, posts.tags))
        .values((input.id, input.title, input.tags))
        .on_conflict_do_nothing(DoNothing::target(posts.title).target_where(taken))
        .prepare();
    let run = |id| add.execute(&db, new_post(id, Some("Unique"), &[]));

    assert_eq!(run(1).await.unwrap(), 1);
    for id in 2..=5 {
        assert_eq!(run(id).await.unwrap(), 0);
    }
    assert_postgres_error(
        run(6).await.unwrap_err(),
        "no unique or exclusion constraint matching",
    );
}
