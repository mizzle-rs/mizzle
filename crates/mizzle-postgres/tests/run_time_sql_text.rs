//! Strings that become part of the SQL text at run time, identifiers and
//! comments, read by Postgres. A hostile one changes nothing around it.

mod common;

use common::{connect, postgres_error};
use mizzle::QueryComment;
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;
use mizzle_postgres::{Database, Error};

#[derive(Debug, PartialEq, Table)]
#[table(name = "notes")]
struct Note {
    id: i32,
    body: String,
}

const NOTES: &str = r#"
    create temporary table notes (id integer primary key, body text not null);
    insert into notes values (1, 'b'), (2, 'a');
    create temporary table "we""ird; --" (id integer);
    insert into "we""ird; --" values (7);
"#;

#[tokio::test]
async fn an_identifier_names_a_table_or_a_column() {
    let db = connect(NOTES).await;

    let odd_name = String::from(r#"we"ird; --"#);
    let query = sql!("select id from {}", identifier(odd_name));
    let (id,): (i32,) = db.execute(query).rows().one().await.unwrap();
    assert_eq!(id, 7);

    let sort_key = sql!(String, "{}", identifier("body"));
    let sorted = db.select((notes.id,)).from(notes);
    assert_eq!(sorted.order_by(sort_key).all().await.unwrap(), [(2,), (1,)]);
}

#[tokio::test]
async fn a_hostile_identifier_is_one_unknown_name() {
    let db = connect(NOTES).await;

    let hostile = identifier(r#"notes"; drop table notes; --"#);
    let error = db
        .execute(sql!("select * from {}", hostile))
        .await
        .unwrap_err();
    let error = postgres_error(error);
    assert_eq!(error.code(), Some(&SqlState::UNDEFINED_TABLE));
    assert_eq!(db.count(notes).await.unwrap(), 2);

    // A zero byte would end the SQL text early, so the driver refuses it.
    let cut_off = sql!("select * from {}", identifier("notes\0"));
    assert!(db.execute(cut_off).await.is_err());
}

#[tokio::test]
async fn no_comment_changes_the_query() {
    let db = connect(NOTES).await;
    let texts = [
        "/users/",
        "/*",
        "*/",
        "*",
        "/",
        "**/",
        "/*/",
        "*/*",
        "//**//",
        "--",
        "'",
        "$1",
        "a\nb",
        "*/ drop table notes; /*",
    ];

    for text in texts {
        let as_text = count_with_comment(&db, text.into()).await.unwrap();
        assert_eq!(as_text, 2, "the text `{text}`");
        let as_tag = count_with_comment(&db, [(text, text)].into())
            .await
            .unwrap();
        assert_eq!(as_tag, 2, "the tag `{text}`");
    }
}

/// Counts the notes with the comment in a subquery and after the query.
async fn count_with_comment(db: &Database, comment: QueryComment) -> Result<usize, Error> {
    let every_id = select((notes.id,)).from(notes);
    let every_id = every_id.comment(comment.clone());
    let query = db
        .select(())
        .from(notes)
        .where_(in_array(notes.id, every_id));
    Ok(query.comment(comment).all().await?.len())
}
