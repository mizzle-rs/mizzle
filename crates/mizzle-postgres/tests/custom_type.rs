//! Custom types: user types with their own `IntoValue` and `FromValue`,
//! Drizzle's `customType` (decision #57). Setup and isolation are described
//! in `common/mod.rs`.

mod common;
mod one_list_of_rows;

use common::{connect, decode_error, postgres_error};
use mizzle::prelude::*;
use mizzle_postgres::tokio_postgres::error::SqlState;
use one_list_of_rows::read_as_one_list;

/// Drizzle's `taggedType` (`all-types.ts:2059`): a struct stored as `text`.
#[derive(Debug, Clone, PartialEq)]
struct Tagged {
    v: String,
}

impl IntoValue for Tagged {
    fn into_value(self) -> Value {
        Value::Text(self.v)
    }
}

impl FromValue for Tagged {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        String::from_value(value).map(|v| Tagged { v })
    }
}

/// Drizzle's `counterType` (`all-types.ts:2065`): a struct stored as
/// `bigint`.
#[derive(Debug, Clone, PartialEq)]
struct Counter {
    n: i64,
}

impl IntoValue for Counter {
    fn into_value(self) -> Value {
        Value::I64(self.n)
    }
}

impl FromValue for Counter {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        i64::from_value(value).map(|n| Counter { n })
    }
}

/// Drizzle's `customNullElementsTable` (`all-types.ts:2081`): arrays of
/// custom types with `NULL` elements.
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "custom_null_elements")]
struct CustomNullElements {
    #[column(primary_key)]
    id: i32,
    tagged: Vec<Option<Tagged>>,
    tagged_mtx: Vec<Vec<Option<Tagged>>>,
    counter: Vec<Option<Counter>>,
    tagged_json: Vec<Option<Tagged>>,
}

// `createCustomNullElements` (`all-types.ts:2101`), as a temporary table.
const CREATE_CUSTOM_NULL_ELEMENTS: &str = "create temporary table custom_null_elements (
    id integer primary key,
    tagged text[] not null,
    tagged_mtx text[][] not null,
    counter int8[] not null,
    tagged_json text[] not null
);";

fn tagged(v: &str) -> Option<Tagged> {
    Some(Tagged { v: v.to_owned() })
}

fn counter(n: i64) -> Option<Counter> {
    Some(Counter { n })
}

/// `customNullElementsData` (`all-types.ts:2113`).
fn custom_null_elements_data() -> [CustomNullElements; 2] {
    [
        CustomNullElements {
            id: 1,
            tagged: vec![tagged("a"), None, tagged("NULL")],
            tagged_mtx: vec![vec![tagged("a"), None], vec![None, tagged("b")]],
            counter: vec![counter(5_044_565_289_845_416_380), None, counter(-1)],
            tagged_json: vec![tagged("a"), None, tagged("b")],
        },
        CustomNullElements {
            id: 2,
            tagged: vec![None],
            tagged_mtx: vec![vec![None]],
            counter: vec![None],
            tagged_json: vec![None],
        },
    ]
}

// integration-tests/tests/pg/common-pt2.ts:4079, `assertCustomTypeNullArrayElements`
// (`all-types.ts:2130`), with one list in place of its relational query.
#[tokio::test]
async fn all_types_codecs_custom_type_null_array_elements() {
    let db = connect(CREATE_CUSTOM_NULL_ELEMENTS).await;
    let data = custom_null_elements_data();
    db.insert(custom_null_elements).values(&data).await.unwrap();

    // Drizzle selects `{ id }`: whole rows here, compared by id.
    let with_null_elements = db
        .select(())
        .from(custom_null_elements)
        .where_(sql!(
            "array_position({}, null) is not null \
             and array_position({}, null) is not null \
             and array_position({}, null) is not null",
            custom_null_elements.tagged,
            custom_null_elements.counter,
            custom_null_elements.tagged_json
        ))
        .order_by(custom_null_elements.id)
        .all()
        .await
        .unwrap();
    let ids: Vec<i32> = with_null_elements.iter().map(|row| row.id).collect();
    assert_eq!(ids, [1, 2]);

    let rows = db
        .select(())
        .from(custom_null_elements)
        .order_by(custom_null_elements.id)
        .all()
        .await
        .unwrap();
    assert_eq!(rows, data);
    let nested = read_as_one_list(&db, custom_null_elements, &[]).await;
    assert_eq!(nested.unwrap(), data);
}

#[tokio::test]
async fn postgres_stores_the_inner_values() {
    let db = connect(CREATE_CUSTOM_NULL_ELEMENTS).await;
    db.insert(custom_null_elements)
        .values(&custom_null_elements_data())
        .await
        .unwrap();

    let text: Vec<(String, String, String)> = db
        .query_raw(
            "select tagged::text, tagged_mtx::text, counter::text
             from custom_null_elements where id = 1",
            &[],
        )
        .await
        .unwrap();

    assert_eq!(
        text,
        [(
            r#"{a,NULL,"NULL"}"#.to_owned(),
            "{{a,NULL},{NULL,b}}".to_owned(),
            "{5044565289845416380,NULL,-1}".to_owned()
        )]
    );
}

#[tokio::test]
async fn a_custom_type_column_compares_with_a_value() {
    let db = connect(
        "create temporary table tags (id integer primary key, tag text not null);
         insert into tags values (1, 'a'), (2, 'b');",
    )
    .await;

    let rows = db
        .select(())
        .from(tags)
        .where_(eq(tags.tag, Tagged { v: "b".to_owned() }))
        .all()
        .await
        .unwrap();

    assert_eq!(
        rows,
        [Tag {
            id: 2,
            tag: Tagged { v: "b".to_owned() }
        }]
    );
}

#[derive(Debug, PartialEq, Table)]
#[table(name = "tags")]
struct Tag {
    #[column(primary_key)]
    id: i32,
    tag: Tagged,
}

/// A custom type that checks the stored value, as a `fromDriver` that
/// throws does.
#[derive(Debug, Clone, PartialEq)]
struct Email(String);

impl IntoValue for Email {
    fn into_value(self) -> Value {
        Value::Text(self.0)
    }
}

impl FromValue for Email {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let text = String::from_value(value)?;
        if !text.contains('@') {
            return Err(FromValueError::Invalid(format!("`{text}` is not an email")));
        }
        Ok(Email(text))
    }
}

#[tokio::test]
async fn a_value_the_custom_type_rejects_is_a_decode_error() {
    let db = connect("").await;

    let error = db
        .query_raw::<(Email,)>("select 'john'::text", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(
        error.reason(),
        &FromValueError::Invalid("`john` is not an email".to_owned())
    );
}

#[tokio::test]
async fn a_column_of_another_type_is_the_inner_types_decode_error() {
    let db = connect("").await;

    let error = db
        .query_raw::<(Counter,)>("select 1::integer", &[])
        .await
        .unwrap_err();

    let error = decode_error(error);
    assert_eq!(
        error.reason(),
        &FromValueError::WrongType {
            expected: "bigint",
            found: "integer"
        }
    );
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "accounts")]
struct Account {
    id: i32,
    email: Email,
    former_emails: Vec<Email>,
}

/// A domain is a Postgres type with a check on top of another type. The value
/// goes in and out as that other type, here `text`.
#[tokio::test]
async fn a_domain_column_is_written_and_read_as_its_base_type() {
    let db = connect(
        "create domain pg_temp.any_email as text check (value like '%@%');
         create domain pg_temp.email as pg_temp.any_email check (value = lower(value));
         create temporary table accounts (
             id integer primary key,
             email pg_temp.email not null,
             former_emails pg_temp.email[] not null
         );",
    )
    .await;
    let account = Account {
        id: 1,
        email: Email("john@example.com".to_owned()),
        former_emails: vec![Email("j@example.com".to_owned())],
    };

    let inserted = db.insert(accounts).values(&account).returning().one().await;
    assert_eq!(inserted.unwrap(), account);

    let shouted = Email("JOHN@EXAMPLE.COM".to_owned());
    let update = db.update(accounts).set(accounts.email, shouted);
    let error = postgres_error(update.await.unwrap_err());
    assert_eq!(error.code(), Some(&SqlState::CHECK_VIOLATION));
}
