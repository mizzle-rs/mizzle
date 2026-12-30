//! `with_many` on Postgres: a list of rows in each row of a select. The SQL is
//! tested in `mizzle/tests/with_many_sql.rs`, and the cases of Drizzle are in
//! `common_rqb.rs`, `common_pt1.rs` and `common_pt2.rs`. Setup and isolation are
//! described in `common/mod.rs`.

mod common;

use common::{assert_postgres_error, connect, decode_error};
use mizzle::NestedRows;
use mizzle::prelude::*;
use mizzle_postgres::Database;

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum Status {
    Published,
    Draft,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    user_id: i32,
    title: Option<String>,
    status: Status,
    old_statuses: Vec<Status>,
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "comments")]
struct Comment {
    id: i32,
    post_id: i32,
}

/// The enum sorts `published` before `draft`, a text the other way round.
async fn database() -> Database {
    connect(
        "create type pg_temp.status as enum ('published', 'draft');
         create temporary table users (id integer primary key, name text not null);
         create temporary table posts (
            id integer primary key,
            user_id integer not null,
            title text,
            status pg_temp.status not null,
            old_statuses pg_temp.status[] not null
         );
         create temporary table comments (id integer primary key, post_id integer not null);
         insert into users values (1, 'John'), (2, 'Jane'), (3, 'Jack');
         insert into posts values
            (10, 1, 'First', 'draft', '{}'),
            (11, 1, null, 'published', '{draft,published}'),
            (12, 3, 'Third', 'draft', '{draft}');
         insert into comments values (100, 10), (101, 10), (102, 12);",
    )
    .await
}

fn user(id: i32, name: &str) -> User {
    User {
        id,
        name: name.to_owned(),
    }
}

fn first_post() -> Post {
    Post {
        id: 10,
        user_id: 1,
        title: Some("First".to_owned()),
        status: Status::Draft,
        old_statuses: vec![],
    }
}

fn post_without_title() -> Post {
    Post {
        id: 11,
        user_id: 1,
        title: None,
        status: Status::Published,
        old_statuses: vec![Status::Draft, Status::Published],
    }
}

fn third_post() -> Post {
    Post {
        id: 12,
        user_id: 3,
        title: Some("Third".to_owned()),
        status: Status::Draft,
        old_statuses: vec![Status::Draft],
    }
}

#[tokio::test]
async fn each_row_has_its_own_list() {
    let db = database().await;

    let rows: Vec<(User, Vec<Post>)> = db
        .select(())
        .from(users)
        .with_many(
            select(()).from(posts).order_by(posts.id),
            eq(posts.user_id, users.id),
        )
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (user(1, "John"), vec![first_post(), post_without_title()]),
            (user(2, "Jane"), vec![]),
            (user(3, "Jack"), vec![third_post()]),
        ]
    );
}

#[tokio::test]
async fn a_list_sorts_by_the_enum_and_not_by_its_text() {
    let db = database().await;

    let (_, statuses) = db
        .select((users.id,))
        .from(users)
        .where_(eq(users.id, 1))
        .with_many(
            select((posts.status,)).from(posts).order_by(posts.status),
            eq(posts.user_id, users.id),
        )
        .one()
        .await
        .unwrap();

    assert_eq!(statuses, [(Status::Published,), (Status::Draft,)]);
}

#[tokio::test]
async fn a_limit_in_the_list_counts_for_each_row() {
    let db = database().await;

    let newest_post = select((posts.id,))
        .from(posts)
        .order_by(desc(posts.id))
        .limit(1);
    let rows = db
        .select((users.id,))
        .from(users)
        .with_many(newest_post, eq(posts.user_id, users.id))
        .order_by(desc(users.id))
        .limit(2)
        .offset(1)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [((2,), vec![]), ((1,), vec![(11,)])]);
}

#[tokio::test]
async fn an_offset_in_the_list_counts_for_each_row() {
    let db = database().await;

    let all_but_the_newest = select((posts.id,))
        .from(posts)
        .order_by(desc(posts.id))
        .offset(1);
    let rows = db
        .select((users.id,))
        .from(users)
        .with_many(all_but_the_newest, eq(posts.user_id, users.id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [((1,), vec![(10,)]), ((2,), vec![]), ((3,), vec![])]);
}

/// A filter on a joined table would drop the users without such a post.
#[tokio::test]
async fn a_filter_in_the_list_keeps_every_row() {
    let db = database().await;

    let published = select((posts.id,))
        .from(posts)
        .where_(eq(posts.status, Status::Published));
    let rows = db
        .select((users.id,))
        .from(users)
        .with_many(published, eq(posts.user_id, users.id))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [((1,), vec![(11,)]), ((2,), vec![]), ((3,), vec![])]);
}

#[tokio::test]
async fn joins_on_both_sides_and_two_lists() {
    let db = database().await;

    let rows = db
        .select(())
        .from(users)
        .left_join(posts, eq(posts.user_id, users.id))
        .with_many(
            select(()).from(comments).order_by(comments.id),
            eq(comments.post_id, posts.id),
        )
        .with_many(
            select((other_posts().id, comments.id))
                .from(other_posts())
                .left_join(comments, eq(comments.post_id, other_posts().id))
                .order_by((other_posts().id, comments.id)),
            eq(other_posts().user_id, users.id),
        )
        .where_(lt(users.id, 3))
        .order_by((users.id, posts.id))
        .all()
        .await
        .unwrap();

    let comment = |id, post_id| Comment { id, post_id };
    let posts_of_john = vec![(10, Some(100)), (10, Some(101)), (11, None)];
    assert_eq!(
        rows,
        [
            (
                (
                    (user(1, "John"), Some(first_post())),
                    vec![comment(100, 10), comment(101, 10)]
                ),
                posts_of_john.clone()
            ),
            (
                ((user(1, "John"), Some(post_without_title())), vec![]),
                posts_of_john
            ),
            (((user(2, "Jane"), None), vec![]), vec![]),
        ]
    );
}

/// The place of the list depends on how many columns each field before it has.
#[tokio::test]
async fn a_list_comes_after_tables_and_groups() {
    let db = database().await;

    let rows = db
        .select((
            users,
            (posts.id, posts.title),
            posts,
            (users.id, posts.id),
            sql!(i32, "{} + 1", users.id),
        ))
        .from(users)
        .left_join(posts, eq(posts.user_id, users.id))
        .with_many(
            select((comments, sql!(i32, "{} + 1", comments.id)))
                .from(comments)
                .order_by(comments.id),
            eq(comments.post_id, posts.id),
        )
        .where_(gt(users.id, 1))
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    let comment = Comment {
        id: 102,
        post_id: 12,
    };
    assert_eq!(
        rows,
        [
            ((user(2, "Jane"), None, None, (2, None), 3), vec![]),
            (
                (
                    user(3, "Jack"),
                    Some((12, Some("Third".to_owned()))),
                    Some(third_post()),
                    (3, Some(12)),
                    4
                ),
                vec![(comment, 103)]
            ),
        ]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(subquery, name = "titled_posts")]
struct TitledPost {
    user_id: i32,
    title: String,
}

/// A list of columns reads as tuples. A subquery names them in a struct.
#[tokio::test]
async fn a_subquery_gives_the_rows_of_the_list_a_struct() {
    let db = database().await;

    let titles = select((
        posts.user_id,
        sql!(String, "coalesce({}, 'Untitled')", posts.title),
    ))
    .from(posts)
    .as_(titled_posts);
    let rows: Vec<((i32,), Vec<TitledPost>)> = db
        .select((users.id,))
        .from(users)
        .with_many(
            select(()).from(titles).order_by(titled_posts.title),
            eq(titled_posts.user_id, users.id),
        )
        .where_(eq(users.id, 1))
        .all()
        .await
        .unwrap();

    let of_john = ["First", "Untitled"].map(|title| TitledPost {
        user_id: 1,
        title: title.to_owned(),
    });
    assert_eq!(rows, [((1,), Vec::from(of_john))]);
}

/// `with_many` does not nest (decision #174), so the inner list is SQL. It names
/// `posts.id` in its text, because `{}` would leave out the table there, and
/// Postgres would read `"id"` as that of the comment.
#[tokio::test]
async fn a_list_in_a_list_is_written_in_sql() {
    let db = database().await;

    let comment_ids = sql!(
        NestedRows<(i32,)>,
        "array(select row(comments.id) from comments where comments.post_id = {} order by comments.id)",
        posts.id
    );
    let rows = db
        .select((users.id,))
        .from(users)
        .with_many(
            select((posts.id, comment_ids))
                .from(posts)
                .order_by(posts.id),
            eq(posts.user_id, users.id),
        )
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [
            (
                (1,),
                vec![
                    (10, NestedRows(vec![(100,), (101,)])),
                    (11, NestedRows(vec![]))
                ]
            ),
            ((2,), vec![]),
            ((3,), vec![(12, NestedRows(vec![(102,)]))]),
        ]
    );
}

struct Other;

impl Alias for Other {
    const NAME: &'static str = "other";
}

fn other_posts() -> PostTable<Other> {
    posts.alias::<Other>()
}

#[derive(Placeholders)]
struct PostsAfter {
    user_id: i32,
    post_id: i32,
}

#[tokio::test]
async fn a_prepared_query_and_a_union_have_lists() {
    let db = database().await;

    let input = PostsAfter::placeholders();
    let later_posts = select((posts.id,))
        .from(posts)
        .where_(gt(posts.id, input.post_id));
    let query = select((users.name,))
        .from(users)
        .with_many(later_posts, eq(posts.user_id, users.id))
        .where_(eq(users.id, input.user_id))
        .prepare();
    let input = PostsAfter {
        user_id: 1,
        post_id: 10,
    };
    assert_eq!(
        query.execute(&db, input).await.unwrap(),
        [(("John".to_owned(),), vec![(11,)])]
    );

    let ids_of = |user_id: i32| {
        db.select((users.id,))
            .from(users)
            .where_(eq(users.id, user_id))
            .with_many(
                select((posts.id,)).from(posts).order_by(posts.id),
                eq(posts.user_id, users.id),
            )
    };
    let rows = ids_of(3)
        .union(ids_of(1))
        .union(ids_of(3))
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, [((1,), vec![(10,), (11,)]), ((3,), vec![(12,)])]);
}

#[tokio::test]
async fn an_empty_condition_is_a_postgres_error() {
    let db = database().await;

    let query = db.select(()).from(users).with_many(posts, and([]));

    assert_postgres_error(
        query.all().await.unwrap_err(),
        r#"syntax error at or near ")""#,
    );
}

#[derive(Debug, Table)]
#[table(name = "accounts")]
struct Account {
    owner_id: i32,
    #[column(sql_type = "email")]
    email: String,
}

/// The core does not know which columns are domains, so the caller casts one.
#[tokio::test]
async fn a_domain_in_the_list_needs_a_cast() {
    let db = connect(
        "create domain pg_temp.email as text;
         create temporary table users (id integer primary key, name text not null);
         create temporary table accounts (owner_id integer not null, email pg_temp.email not null);
         insert into users values (1, 'John');
         insert into accounts values (1, 'j@example.com');",
    )
    .await;

    let without_cast = db
        .select(())
        .from(users)
        .with_many(accounts, eq(accounts.owner_id, users.id))
        .all()
        .await;
    let error = decode_error(without_cast.unwrap_err());
    assert_eq!(error.column(), "accounts");
    assert!(
        error.to_string().contains("cannot decode column `email`"),
        "{error}"
    );

    let email = sql!(String, "{}::text", accounts.email);
    let (_, emails) = db
        .select(())
        .from(users)
        .with_many(
            select((email,)).from(accounts),
            eq(accounts.owner_id, users.id),
        )
        .one()
        .await
        .unwrap();
    assert_eq!(emails, [("j@example.com".to_owned(),)]);
}
