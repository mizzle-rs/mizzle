//! Lists of rows inside each row, `with_many`, rendered with `to_sql()` and no
//! database. What the rows decode into is checked by `assert_row`.
//!
//! Drizzle writes these lists as JSON in a lateral join
//! (`drizzle-orm/src/pg-core/dialect.ts:81`), so the SQL here is our own.

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::{Alias, FromValue, IntoValue, Table};

    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "post_status")]
    pub enum PostStatus {
        Draft,
        Published,
    }

    /// Stored as `text`.
    #[derive(Clone, IntoValue, FromValue)]
    pub enum Language {
        English,
        Polish,
    }

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: i32,
        name: String,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(name = "posts")]
    pub struct Post {
        id: i32,
        user_id: i32,
        title: Option<String>,
    }

    #[derive(Table)]
    #[table(schema = "blog", name = "articles")]
    pub struct Article {
        id: i32,
        author_id: i32,
        status: PostStatus,
        old_statuses: Option<Vec<PostStatus>>,
        language: Language,
    }

    #[derive(Table)]
    #[table(name = "cities")]
    pub struct City {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(subquery, name = "titles")]
    pub struct Title {
        user_id: i32,
        title: Option<String>,
    }

    pub struct Friend;

    impl Alias for Friend {
        const NAME: &'static str = "friend";
    }
}

use tables::{
    Article, City, Friend, Post, PostStatus, Title, User, articles, cities, posts, titles, users,
};

#[test]
fn a_table_gives_whole_rows() {
    let query = select(())
        .from(users)
        .with_many(posts, eq(posts.user_id, users.id));

    assert_eq!(
        query.to_sql(),
        (
            r#"select "id", "name", "city_id", array(select row("posts"."id", "posts"."user_id", "posts"."title") from "posts" where "posts"."user_id" = "users"."id") from "users""#.to_owned(),
            vec![]
        )
    );
    assert_row::<(User, Vec<Post>), _, _, _>(&query);
}

#[test]
fn a_subquery_and_a_cte_give_whole_rows_too() {
    let user_and_title = || select((posts.user_id, posts.title)).from(posts);

    let of_subquery = select((users.id,))
        .from(users)
        .with_many(user_and_title().as_(titles), eq(titles.user_id, users.id));
    assert_eq!(
        of_subquery.to_sql().0,
        r#"select "id", array(select row("titles"."user_id", "titles"."title") from (select "posts"."user_id", "posts"."title" from "posts") "titles" where "titles"."user_id" = "users"."id") from "users""#
    );
    assert_row::<((i32,), Vec<Title>), _, _, _>(&of_subquery);

    let of_cte = with([user_and_title().as_cte(titles)])
        .select((users.id,))
        .from(users)
        .with_many(cte(titles), eq(titles.user_id, users.id));
    assert_eq!(
        of_cte.to_sql().0,
        r#"with "titles" as (select "user_id", "title" from "posts") select "id", array(select row("titles"."user_id", "titles"."title") from "titles" where "titles"."user_id" = "users"."id") from "users""#
    );
    assert_row::<((i32,), Vec<Title>), _, _, _>(&of_cte);
}

#[test]
fn both_sides_can_list_columns() {
    let query = select((users.id, users.name)).from(users).with_many(
        select((posts.title,)).from(posts),
        eq(posts.user_id, users.id),
    );

    assert_eq!(
        query.to_sql().0,
        r#"select "id", "name", array(select row("posts"."title") from "posts" where "posts"."user_id" = "users"."id") from "users""#
    );
    assert_row::<((i32, String), Vec<(Option<String>,)>), _, _, _>(&query);
}

#[test]
fn an_enum_in_the_list_is_cast_to_text() {
    let whole_rows = select((users.id,))
        .from(users)
        .with_many(articles, eq(articles.author_id, users.id));
    assert_eq!(
        whole_rows.to_sql().0,
        r#"select "id", array(select row("blog"."articles"."id", "blog"."articles"."author_id", "blog"."articles"."status"::text, "blog"."articles"."old_statuses"::text[], "blog"."articles"."language") from "blog"."articles" where "blog"."articles"."author_id" = "users"."id") from "users""#
    );

    // Only a column on its own: an expression can need the enum itself.
    let newest = sql!(Option<PostStatus>, "max({})::text", articles.status);
    let listed = select((users.id,)).from(users).with_many(
        select((articles.status, newest))
            .from(articles)
            .group_by(articles.status)
            .order_by(articles.status),
        eq(articles.author_id, users.id),
    );
    assert_eq!(
        listed.to_sql().0,
        r#"select "id", array(select row("blog"."articles"."status"::text, max("blog"."articles"."status")::text) from "blog"."articles" where "blog"."articles"."author_id" = "users"."id" group by "blog"."articles"."status" order by "blog"."articles"."status") from "users""#
    );
}

#[test]
fn an_enum_of_an_alias_and_of_a_table_in_the_list_is_cast_too() {
    let of_friend = articles.alias::<Friend>();
    let query = select((users.id,)).from(users).with_many(
        select((of_friend, (of_friend.id, of_friend.status))).from(of_friend),
        eq(of_friend.author_id, users.id),
    );

    assert_eq!(
        query.to_sql().0,
        r#"select "id", array(select row("friend"."id", "friend"."author_id", "friend"."status"::text, "friend"."old_statuses"::text[], "friend"."language", "friend"."id", "friend"."status"::text) from "blog"."articles" "friend" where "friend"."author_id" = "users"."id") from "users""#
    );
    assert_row::<((i32,), Vec<(Article, (i32, PostStatus))>), _, _, _>(&query);
}

#[test]
fn the_clauses_of_the_list_and_of_the_query_stay_apart() {
    let two_newest = select(())
        .from(posts)
        .where_(ne(posts.id, 7))
        .where_(gt(posts.id, 1))
        .order_by(desc(posts.id))
        .limit(2);
    let (sql, params) = select((users.id,))
        .from(users)
        .where_(gt(users.id, 3))
        .with_many(two_newest, eq(posts.user_id, users.id))
        .where_(lt(users.id, 4))
        .order_by(users.name)
        .limit(5)
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", array(select row("posts"."id", "posts"."user_id", "posts"."title") from "posts" where (("posts"."user_id" = "users"."id") and ((("posts"."id" <> $1) and ("posts"."id" > $2)))) order by "posts"."id" desc limit $3) from "users" where (("users"."id" > $4) and ("users"."id" < $5)) order by "users"."name" limit $6"#
    );
    assert_eq!(
        params,
        [
            Value::I32(7),
            Value::I32(1),
            Value::I64(2),
            Value::I32(3),
            Value::I32(4),
            Value::I64(5)
        ]
    );
}

#[test]
fn both_sides_can_have_joins() {
    let friend = users.alias::<Friend>();
    // The condition can use every table before `with_many`.
    let query = select(())
        .from(users)
        .left_join(cities, eq(users.city_id, cities.id))
        .with_many(
            select(())
                .from(posts)
                .left_join(friend, eq(friend.id, posts.id)),
            and([eq(posts.user_id, users.id), eq(posts.title, cities.name)]),
        );

    assert_eq!(
        query.to_sql().0,
        r#"select "users"."id", "users"."name", "users"."city_id", "cities"."id", "cities"."name", array(select row("posts"."id", "posts"."user_id", "posts"."title", "friend"."id", "friend"."name", "friend"."city_id") from "posts" left join "users" "friend" on "friend"."id" = "posts"."id" where (("posts"."user_id" = "users"."id") and ("posts"."title" = "cities"."name"))) from "users" left join "cities" on "users"."city_id" = "cities"."id""#
    );
    assert_row::<((User, Option<City>), Vec<(Post, Option<User>)>), _, _, _>(&query);
}

#[test]
fn a_join_can_follow() {
    let query = select(())
        .from(users)
        .with_many(posts, eq(posts.user_id, users.id))
        .left_join(cities, eq(users.city_id, cities.id));

    assert_eq!(
        query.to_sql().0,
        r#"select "users"."id", "users"."name", "users"."city_id", "cities"."id", "cities"."name", array(select row("posts"."id", "posts"."user_id", "posts"."title") from "posts" where "posts"."user_id" = "users"."id") from "users" left join "cities" on "users"."city_id" = "cities"."id""#
    );
    assert_row::<((User, Option<City>), Vec<Post>), _, _, _>(&query);
}

#[test]
fn a_second_list_goes_around_the_first() {
    let query = select((users.id,))
        .from(users)
        .with_many(posts, eq(posts.user_id, users.id))
        .with_many(
            select((articles.id,)).from(articles),
            eq(articles.author_id, users.id),
        );

    assert_eq!(
        query.to_sql().0,
        r#"select "id", array(select row("posts"."id", "posts"."user_id", "posts"."title") from "posts" where "posts"."user_id" = "users"."id"), array(select row("blog"."articles"."id") from "blog"."articles" where "blog"."articles"."author_id" = "users"."id") from "users""#
    );
    assert_row::<(((i32,), Vec<Post>), Vec<(i32,)>), _, _, _>(&query);
}

/// Without a condition every user would get every post, so Postgres has to
/// refuse the text, as it refuses a join without one.
#[test]
fn an_empty_condition_is_not_left_out() {
    let of_nobody = select((users.id,))
        .from(users)
        .with_many(select(()).from(posts).where_(gt(posts.id, 1)), and([]));

    assert_eq!(
        of_nobody.to_sql().0,
        r#"select "id", array(select row("posts"."id", "posts"."user_id", "posts"."title") from "posts" where ) from "users""#
    );
}
