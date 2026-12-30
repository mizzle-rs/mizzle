//! Lateral joins: the SQL text and parameters, rendered with `to_sql()` and
//! no database.
//!
//! Drizzle renders `<type> join lateral (<query>) "name" on <condition>`
//! (`drizzle-orm/src/pg-core/dialect.ts:403`).

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: i32,
        name: String,
    }

    #[derive(Table)]
    #[table(name = "posts")]
    pub struct Post {
        id: i32,
        title: Option<String>,
        author_id: i32,
    }

    /// The columns that the subquery of `result-parity.ts:137` lists.
    #[derive(Table)]
    #[table(subquery, name = "sq")]
    pub struct TitleAndId {
        title: Option<String>,
        id: i32,
    }

    #[derive(Table)]
    #[table(subquery, name = "named_posts")]
    pub struct NamedPost {
        id: i32,
        name: Option<String>,
        never_null: String,
    }

    #[derive(Table)]
    #[table(name = "comments")]
    pub struct Comment {
        id: i32,
        post_id: i32,
    }

    #[derive(Table)]
    #[table(subquery, name = "comment_counts")]
    pub struct CommentCount {
        comments: i64,
    }
}

use tables::{
    CommentCount, Post, TitleAndIdTable, User, UserTable, comment_counts, comments, named_posts,
    posts, sq, users,
};

struct Sub;

impl Alias for Sub {
    const NAME: &'static str = "sub";
}

/// The posts of each user, for a lateral join.
fn posts_of_user() -> Subquery<TitleAndIdTable, (UserTable, ())> {
    select((posts.title, posts.id))
        .from(posts)
        .correlated_with(users)
        .where_(eq(posts.author_id, users.id))
        .as_(sq)
}

const POSTS_OF_USER: &str = r#"(select "posts"."title", "posts"."id" from "posts" where "posts"."author_id" = "users"."id") "sq""#;

// drizzle-orm/type-tests/pg/result-parity.ts:144
#[test]
fn left_join_lateral_of_a_correlated_subquery() {
    let query = select((users.name, sq.id))
        .from(users)
        .left_join_lateral(posts_of_user(), sql!("true"));

    assert_row::<(String, Option<i32>), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"select "users"."name", "sq"."id" from "users" left join lateral {POSTS_OF_USER} on true"#
        )
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:150
#[test]
fn inner_join_lateral_of_a_correlated_subquery() {
    let query = select((users.name, sq.id))
        .from(users)
        .inner_join_lateral(posts_of_user(), sql!("true"));

    assert_row::<(String, i32), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"select "users"."name", "sq"."id" from "users" inner join lateral {POSTS_OF_USER} on true"#
        )
    );
}

// drizzle-orm/type-tests/pg/result-parity.ts:155
#[test]
fn cross_join_lateral_of_a_correlated_subquery() {
    let query = select((users.name, sq.id))
        .from(users)
        .cross_join_lateral(posts_of_user());

    assert_row::<(String, i32), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        format!(
            r#"select "users"."name", "sq"."id" from "users" cross join lateral {POSTS_OF_USER}"#
        )
    );
}

// drizzle-orm/type-tests/pg/select.ts:1342, :1403, :1463
#[test]
fn lateral_joins_of_whole_rows() {
    let sub = posts.alias::<Sub>();
    let every_post = || select(()).from(posts).as_(sub);

    let left = select(())
        .from(users)
        .left_join_lateral(every_post(), sql!("true"));
    let inner = select(())
        .from(users)
        .inner_join_lateral(every_post(), sql!("true"));
    let cross = select(()).from(users).cross_join_lateral(every_post());

    assert_row::<(User, Option<Post>), _, _, _>(&left);
    assert_row::<(User, Post), _, _, _>(&inner);
    assert_row::<(User, Post), _, _, _>(&cross);
    assert_eq!(
        cross.to_sql().0,
        r#"select "users"."id", "users"."name", "sub"."id", "sub"."title", "sub"."author_id" from "users" cross join lateral (select "posts"."id", "posts"."title", "posts"."author_id" from "posts") "sub""#
    );
}

// drizzle-orm/type-tests/pg/select.ts:1368, :1429, :1488
#[test]
fn lateral_joins_of_a_subquery_without_outer_columns() {
    let sub = posts.alias::<Sub>();
    let every_post = || select(()).from(posts).as_(sub);
    let start = || select((users.id, sub.id)).from(users);

    let left = start().left_join_lateral(every_post(), sql!("true"));
    let inner = start().inner_join_lateral(every_post(), sql!("true"));
    let cross = start().cross_join_lateral(every_post());

    assert_row::<(i32, Option<i32>), _, _, _>(&left);
    assert_row::<(i32, i32), _, _, _>(&inner);
    assert_row::<(i32, i32), _, _, _>(&cross);
}

// The second subquery uses a column of the first one.
#[test]
fn a_lateral_join_reads_an_earlier_lateral_join() {
    let comments_of_post = select((count(),))
        .from(comments)
        .correlated_with(sq)
        .where_(and([eq(comments.post_id, sq.id), gt(comments.id, 7)]));
    let query = select(())
        .from(users)
        .left_join_lateral(posts_of_user(), gt(sq.id, 5))
        .left_join_lateral(comments_of_post.as_(comment_counts), sql!("true"))
        .where_(eq(users.id, 9));

    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "users"."id", "users"."name", "sq"."title", "sq"."id", "comment_counts"."comments" from "users" left join lateral (select "posts"."title", "posts"."id" from "posts" where "posts"."author_id" = "users"."id") "sq" on "sq"."id" > $1 left join lateral (select count(*) as "comments" from "comments" where (("comments"."post_id" = "sq"."id") and ("comments"."id" > $2))) "comment_counts" on true where "users"."id" = $3"#
    );
    assert_eq!(params, [Value::I32(5), Value::I32(7), Value::I32(9)]);
}

// A table on the left of the join can already be an `Option`.
#[test]
fn a_lateral_subquery_uses_an_outer_joined_table() {
    let comments_of_post = select((count(),))
        .from(comments)
        .correlated_with(posts)
        .where_(eq(comments.post_id, posts.id));
    let query = select(())
        .from(posts)
        .right_join(users, eq(posts.author_id, users.id))
        .cross_join_lateral(comments_of_post.as_(comment_counts));

    assert_row::<(Option<Post>, User, CommentCount), _, _, _>(&query);
}

// The subquery does not know whether `users` is an `Option` in the query around it.
#[test]
fn a_listed_column_of_an_outer_table_is_an_option_unless_the_sql_names_its_type() {
    let never_null = sql!(String, "{}", users.name).as_("never_null");
    let posts_of_user = select((posts.id, users.name, never_null))
        .from(posts)
        .correlated_with(users)
        .where_(eq(posts.author_id, users.id));
    let query = select((named_posts.name, named_posts.never_null))
        .from(users)
        .cross_join_lateral(posts_of_user.as_(named_posts));

    assert_row::<(Option<String>, String), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "named_posts"."name", "named_posts"."never_null" from "users" cross join lateral (select "posts"."id", "users"."name", "users"."name" as "never_null" from "posts" where "posts"."author_id" = "users"."id") "named_posts""#
    );
}
