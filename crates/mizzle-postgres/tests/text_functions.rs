//! `concat` and the `substring` functions on Postgres, for nullable and
//! `varchar` columns. Drizzle's own case is in `common_pt1.rs`.

mod common;

use common::connect;
use mizzle::prelude::*;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
    nickname: Option<String>,
}

const CREATE_USERS: &str = "create temporary table users (
    id integer primary key,
    name varchar(20) not null,
    nickname text
);
insert into users values (1, 'Johnathan', 'Johnny'), (2, 'Zoë', null);";

#[tokio::test]
async fn a_null_text_gives_none() {
    let db = connect(CREATE_USERS).await;

    let rows = db
        .select((
            concat(users.nickname, "!"),
            substring_for(users.nickname, 2),
        ))
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    let some = |text: &str| Some(text.to_owned());
    assert_eq!(rows, [(some("Johnny!"), some("Jo")), (None, None)]);
}

#[tokio::test]
async fn a_null_argument_reads_as_none_with_a_named_type() {
    let db = connect(CREATE_USERS).await;
    let both = || concat(users.name, users.nickname);

    let error = db.select((both(),)).from(users).all().await.unwrap_err();
    assert!(error.to_string().contains("NULL"), "{error}");

    let rows = db
        .select((sql!(Option<String>, "{}", both()),))
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, [(Some("JohnathanJohnny".to_owned()),), (None,)]);
}

#[tokio::test]
async fn a_pattern_that_does_not_match_gives_none() {
    let db = connect(CREATE_USERS).await;

    let rows = db
        .select((
            substring_from_pattern(users.name, "^J(oh)"),
            substring_similar(users.name, r##"#"Z_#"_"##, "#"),
        ))
        .from(users)
        .order_by(users.id)
        .all()
        .await
        .unwrap();

    let some = |text: &str| Some(text.to_owned());
    assert_eq!(rows, [(some("oh"), None), (None, some("Zo"))]);
}

#[tokio::test]
async fn positions_count_characters_from_one() {
    let db = connect(CREATE_USERS).await;

    let rows = db
        .select((
            substring_from(users.name, 3),
            substring_from(users.name, 100),
            substring_from_for(users.name, 0, 2),
        ))
        .from(users)
        .where_(eq(users.id, 2))
        .all()
        .await
        .unwrap();

    assert_eq!(rows, [("ë".to_owned(), String::new(), "Z".to_owned())]);
}
