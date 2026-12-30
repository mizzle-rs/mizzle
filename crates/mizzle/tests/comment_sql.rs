//! The comment that `.comment(..)` puts at the end of a query: its text, and
//! its place in each kind of query. The cases with a source are from Drizzle's
//! `drizzle-orm/tests/sqlcommenter.test.ts`.

use mizzle::QueryComment;
use mizzle::prelude::*;

#[derive(Debug, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
}

#[derive(Debug, Table)]
#[table(subquery, name = "ids")]
struct Id {
    #[expect(dead_code, reason = "only the derive output is used")]
    id: i32,
}

/// What a comment adds to the SQL of a query.
fn rendered(comment: impl Into<QueryComment>) -> String {
    let (plain, _) = select(()).from(users).to_sql();
    let (sql, _) = select(()).from(users).comment(comment).to_sql();
    sql.replacen(&plain, "", 1)
}

// drizzle-orm/tests/sqlcommenter.test.ts:4, :48, :66, :74
#[test]
fn tags_are_percent_encoded() {
    assert_eq!(rendered([("route", "/users")]), " /*route='%2Fusers'*/");
    assert_eq!(
        rendered([("email", "john@example.com")]),
        " /*email='john%40example.com'*/"
    );
    assert_eq!(rendered([("tricky", "a,b=c")]), " /*tricky='a%2Cb%3Dc'*/");
    assert_eq!(rendered([("user id", "123")]), " /*user%20id='123'*/");
}

// JavaScript's `encodeURIComponent("zażółć")`.
#[test]
fn a_letter_outside_ascii_is_encoded_as_its_utf_8_bytes() {
    assert_eq!(
        rendered([("name", "zażółć")]),
        " /*name='za%C5%BC%C3%B3%C5%82%C4%87'*/"
    );
}

// drizzle-orm/tests/sqlcommenter.test.ts:12
#[test]
fn tags_are_sorted_by_key() {
    assert_eq!(rendered([("b", "2"), ("a", "1")]), " /*a='1',b='2'*/");
}

// drizzle-orm/tests/sqlcommenter.test.ts:21, :82, :92
#[test]
fn empty_tags_and_comments_are_left_out() {
    assert_eq!(rendered([("a", "1"), ("e", "")]), " /*a='1'*/");
    assert_eq!(
        rendered(vec![("count", 42), ("d", 0)]),
        " /*count='42',d='0'*/"
    );
    assert_eq!(rendered([("e", "")]), "");
    assert_eq!(rendered(Vec::<(String, String)>::new()), "");
    assert_eq!(rendered(""), "");
}

// drizzle-orm/tests/sqlcommenter.test.ts:41, :49, :57, :97, :106
#[test]
fn a_tag_cannot_close_the_comment_or_its_quotes() {
    assert_eq!(rendered([("name", "O'Reilly")]), r" /*name='O\'Reilly'*/");
    assert_eq!(
        rendered([("attack", "abc*/DROP TABLE users--")]),
        " /*attack='abc*%2FDROP%20TABLE%20users--'*/"
    );
    assert_eq!(rendered([("*/", "1")]), " /**%2F='1'*/");
}

// drizzle-orm/tests/sqlcommenter.test.ts:223, and the string of :128
#[test]
fn a_text_cannot_close_the_comment_or_open_another() {
    assert_eq!(rendered("com*/*//*ment"), " /*com* / * // *ment*/");
    assert_eq!(rendered(String::from("somestr*/")), " /*somestr* / */");
}

// Drizzle renders `/*users/*/`, where Postgres reads the last `/*` as a second,
// nested comment that never ends.
#[test]
fn a_text_that_ends_in_a_slash_does_not_open_another_comment() {
    assert_eq!(rendered("/users/"), " /*/users/ */");
}

#[test]
fn the_comment_is_the_last_part_of_a_query() {
    let user = User {
        id: 1,
        name: "John".to_owned(),
    };

    let (sql, _) = select((users.id,))
        .from(users)
        .comment("jobs")
        .limit(1)
        .for_(RowLock::update())
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id" from "users" limit $1 for update /*jobs*/"#
    );

    let (sql, _) = insert(users)
        .values(&user)
        .comment("jobs")
        .on_conflict_do_nothing(DoNothing::any())
        .returning()
        .to_sql();
    assert_eq!(
        sql,
        r#"insert into "users" ("id", "name") values ($1, $2) on conflict do nothing returning "id", "name" /*jobs*/"#
    );

    let (sql, _) = update(users)
        .set(users.name, "Jane")
        .comment("jobs")
        .where_(eq(users.id, 1))
        .returning_columns((users.id,))
        .to_sql();
    assert_eq!(
        sql,
        r#"update "users" set "name" = $1 where "users"."id" = $2 returning "id" /*jobs*/"#
    );

    let (sql, _) = delete(users)
        .comment("jobs")
        .where_(eq(users.id, 1))
        .returning()
        .to_sql();
    assert_eq!(
        sql,
        r#"delete from "users" where "users"."id" = $1 returning "id", "name" /*jobs*/"#
    );
}

#[test]
fn a_second_comment_replaces_the_first() {
    let (sql, _) = select(()).from(users).comment("a").comment("b").to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users" /*b*/"#);
}

#[test]
fn the_comment_of_a_nested_query_stays_inside_its_parentheses() {
    let all_ids = || select((users.id,)).from(users).comment("inner");

    let (sql, _) = all_ids().union(all_ids()).comment("outer").to_sql();
    assert_eq!(
        sql,
        r#"(select "id" from "users" /*inner*/) union (select "id" from "users" /*inner*/) /*outer*/"#
    );

    let (sql, _) = with([all_ids().as_cte(ids)])
        .select(())
        .from(cte(ids))
        .comment("outer")
        .to_sql();
    assert_eq!(
        sql,
        r#"with "ids" as (select "id" from "users" /*inner*/) select "ids"."id" from "ids" /*outer*/"#
    );
}
