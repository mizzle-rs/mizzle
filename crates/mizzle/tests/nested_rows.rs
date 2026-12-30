//! Rows inside a value without a database: `NestedRows` reads Postgres's
//! binary `record[]`, an array whose elements are rows.

use mizzle::prelude::*;
use mizzle::{ArrayRef, DatabaseRow, DecodeError, FromRow, NestedRows, RecordRef};

const INT4: u32 = 23;
const TEXT: u32 = 25;
/// The id of a type that `create type` made.
const MOOD: u32 = 16_384;

/// Reads the two types of the rows below, as a driver reads all of its own.
fn read_field(type_id: u32, raw: Option<&[u8]>) -> Result<ValueRef<'_>, FromValueError> {
    let invalid = |reason: &str| FromValueError::Invalid(reason.to_owned());
    match (type_id, raw) {
        (INT4 | TEXT, None) => Ok(ValueRef::Null),
        (INT4, Some(raw)) => raw
            .try_into()
            .map(|bytes| ValueRef::I32(i32::from_be_bytes(bytes)))
            .map_err(|_| invalid("an integer has 4 bytes")),
        (TEXT, Some(raw)) => std::str::from_utf8(raw)
            .map(ValueRef::Text)
            .map_err(|_| invalid("not UTF-8")),
        _ => Err(FromValueError::UnknownType(type_id)),
    }
}

fn read_record(raw: &[u8]) -> Result<ValueRef<'_>, FromValueError> {
    RecordRef::from_binary(raw, read_field).map(ValueRef::Record)
}

/// The length of a value and its bytes, or -1 for `NULL`.
#[expect(clippy::unwrap_used, reason = "test data fails the test loudly")]
fn with_length(value: Option<&[u8]>) -> Vec<u8> {
    let Some(bytes) = value else {
        return (-1_i32).to_be_bytes().to_vec();
    };
    let length = i32::try_from(bytes.len()).unwrap();
    [&length.to_be_bytes(), bytes].concat()
}

/// Postgres's binary record: the number of fields, then the type id, the
/// length and the bytes of each.
#[expect(clippy::unwrap_used, reason = "test data fails the test loudly")]
fn record(fields: &[(u32, Option<&[u8]>)]) -> Vec<u8> {
    let mut raw = i32::try_from(fields.len()).unwrap().to_be_bytes().to_vec();
    for (type_id, value) in fields {
        raw.extend(type_id.to_be_bytes());
        raw.extend(with_length(*value));
    }
    raw
}

/// Postgres's binary `record[]` with one dimension.
#[expect(clippy::unwrap_used, reason = "test data fails the test loudly")]
fn record_array(rows: &[Option<Vec<u8>>]) -> Vec<u8> {
    const RECORD: i32 = 2249;
    let length = i32::try_from(rows.len()).unwrap();
    let mut raw: Vec<u8> = [1, 1, RECORD, length, 1]
        .iter()
        .flat_map(|number| number.to_be_bytes())
        .collect();
    for row in rows {
        raw.extend(with_length(row.as_deref()));
    }
    raw
}

fn read<R: FromRow>(raw: &[u8]) -> Result<Vec<R>, FromValueError> {
    let array = ArrayRef::from_binary(raw, read_record)?;
    NestedRows::from_value(ValueRef::Array(array)).map(|NestedRows(rows)| rows)
}

/// The column and the reason of a row that did not decode.
#[expect(clippy::panic, reason = "another result fails the test loudly")]
fn field_error<T: std::fmt::Debug>(result: Result<T, FromValueError>) -> (String, FromValueError) {
    match result {
        Err(FromValueError::Row(error)) => (error.column().to_owned(), error.reason().clone()),
        other => panic!("expected an error in a row, got {other:?}"),
    }
}

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "posts")]
struct Post {
    id: i32,
    title: String,
    note: Option<String>,
}

fn post(id: i32, title: &str, note: Option<&str>) -> Post {
    Post {
        id,
        title: title.to_owned(),
        note: note.map(str::to_owned),
    }
}

fn post_record(id: i32, title: &str, note: Option<&str>) -> Vec<u8> {
    record(&[
        (INT4, Some(&id.to_be_bytes())),
        (TEXT, Some(title.as_bytes())),
        (TEXT, note.map(str::as_bytes)),
    ])
}

#[test]
fn records_read_into_structs_and_tuples() {
    let raw = record_array(&[
        Some(post_record(1, "First", None)),
        Some(post_record(2, "", Some("draft"))),
    ]);

    assert_eq!(
        read::<Post>(&raw),
        Ok(vec![post(1, "First", None), post(2, "", Some("draft"))])
    );
    assert_eq!(
        read::<(i32, String, Option<String>)>(&raw),
        Ok(vec![
            (1, "First".to_owned(), None),
            (2, String::new(), Some("draft".to_owned())),
        ])
    );
}

#[test]
fn an_empty_array_is_an_empty_list() {
    // `'{}'` has no dimensions.
    let raw = [0_i32, 0, 2249].map(i32::to_be_bytes).concat();

    assert_eq!(read::<Post>(&raw), Ok(vec![]));
}

#[test]
fn null_is_not_an_empty_list() {
    assert_eq!(
        NestedRows::<Post>::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(
        Option::<NestedRows<Post>>::from_value(ValueRef::Null),
        Ok(None)
    );
    assert_eq!(
        read::<Post>(&record_array(&[None])),
        Err(FromValueError::UnexpectedNull)
    );
}

#[test]
fn an_error_names_the_column_of_the_inner_row() {
    let without_title = record(&[
        (INT4, Some(&1_i32.to_be_bytes())),
        (TEXT, None),
        (TEXT, None),
    ]);
    let raw = record_array(&[Some(without_title)]);

    let result = read::<Post>(&raw);
    assert_eq!(
        result.as_ref().unwrap_err().to_string(),
        "cannot decode column `title`: unexpected NULL, decode a nullable column into `Option<_>`"
    );
    assert_eq!(
        field_error(result),
        ("title".to_owned(), FromValueError::UnexpectedNull)
    );
    // Postgres calls the fields of a row without names `f1`, `f2` and so on.
    assert_eq!(
        field_error(read::<(i32, String)>(&raw)),
        ("f2".to_owned(), FromValueError::UnexpectedNull)
    );
}

/// Reads its seventeenth column as the tuple of a column list does, which can have
/// more columns than fields when it lists a table.
#[derive(Debug, PartialEq)]
struct Seventeenth(String);

impl FromRow for Seventeenth {
    fn from_row(row: &impl DatabaseRow) -> Result<Self, DecodeError> {
        row.decode(16, row.column_name(16)).map(Self)
    }
}

#[test]
fn an_error_after_the_sixteenth_field_has_a_name() {
    let raw = record_array(&[Some(record(&[(TEXT, None); 17]))]);

    assert_eq!(
        field_error(read::<Seventeenth>(&raw)),
        ("f17 or later".to_owned(), FromValueError::UnexpectedNull)
    );
}

#[test]
fn an_unknown_type_is_an_error_also_for_null() {
    for value in [Some(b"happy".as_slice()), None] {
        let raw = record_array(&[Some(record(&[(MOOD, value)]))]);

        let (column, reason) = field_error(read::<(Option<String>,)>(&raw));
        assert_eq!(column, "f1");
        assert_eq!(reason, FromValueError::UnknownType(MOOD));
        assert!(reason.to_string().contains("16384"), "{reason}");
    }
}

#[test]
fn a_record_with_too_few_fields_is_an_error() {
    let raw = record_array(&[Some(record(&[(INT4, Some(&1_i32.to_be_bytes()))]))]);

    let missing = || FromValueError::Invalid("the record has too few fields: 1".to_owned());
    assert_eq!(
        field_error(read::<Post>(&raw)),
        ("title".to_owned(), missing())
    );
    assert_eq!(
        field_error(read::<(i32, i32)>(&raw)),
        ("f2".to_owned(), missing())
    );
}

#[test]
fn only_an_array_of_records_is_a_list_of_rows() {
    let raw = post_record(1, "First", None);
    let record = read_record(&raw).unwrap();

    assert_eq!(
        NestedRows::<Post>::from_value(record),
        Err(FromValueError::WrongType {
            expected: "array",
            found: "record"
        })
    );
    let integers = [1_i32, 0, 23, 1, 1, 4, 7].map(i32::to_be_bytes).concat();
    let integers = ArrayRef::from_binary(&integers, |_| Ok(ValueRef::I32(7))).unwrap();
    assert_eq!(
        NestedRows::<Post>::from_value(ValueRef::Array(integers)),
        Err(FromValueError::WrongType {
            expected: "record",
            found: "integer"
        })
    );
}

/// Reads its columns from the last to the first, and the first one twice.
#[derive(Debug, PartialEq)]
struct Backwards(Option<String>, String, i32, i32);

impl FromRow for Backwards {
    fn from_row(row: &impl DatabaseRow) -> Result<Self, DecodeError> {
        Ok(Self(
            row.decode(2, "note")?,
            row.decode(1, "title")?,
            row.decode(0, "id")?,
            row.decode(0, "id")?,
        ))
    }
}

#[test]
fn fields_can_be_read_in_any_order() {
    let raw = record_array(&[Some(post_record(1, "First", Some("draft")))]);

    assert_eq!(
        read::<Backwards>(&raw),
        Ok(vec![Backwards(
            Some("draft".to_owned()),
            "First".to_owned(),
            1,
            1
        )])
    );
}

#[test]
fn malformed_records_are_invalid() {
    let negative_count = (-1_i32).to_be_bytes().to_vec();
    for raw in [vec![0, 0], negative_count] {
        let result = RecordRef::from_binary(&raw, read_field);
        assert!(matches!(result, Err(FromValueError::Invalid(_))), "{raw:?}");
    }

    let whole = post_record(1, "First", Some("draft"));
    for length in 4..whole.len() {
        let raw = record_array(&[Some(whole[..length].to_vec())]);
        let (_, reason) = field_error(read::<Post>(&raw));
        assert!(matches!(reason, FromValueError::Invalid(_)), "{length}");
    }
}
