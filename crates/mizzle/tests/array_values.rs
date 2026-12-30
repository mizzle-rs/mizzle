//! Array values without a database: a `Vec<T>` becomes `Value::Array`, one
//! value per element and one nested `Array` per extra dimension, and reads
//! back from an `ArrayRef`, a view of Postgres's binary array form.

use mizzle::prelude::*;
use mizzle::{ArrayRef, FromValue, FromValueError, IntoValue, ValueRef};

/// Postgres's binary array: dimension count, has-NULL flag, element type
/// OID, the length and lower bound of each dimension, then each element as
/// its length (-1 for NULL) and its bytes.
#[expect(clippy::unwrap_used, reason = "test data fails the test loudly")]
fn binary_array(dimensions: &[i32], elements: &[Option<&[u8]>]) -> Vec<u8> {
    let ndim = i32::try_from(dimensions.len()).unwrap();
    let has_null = i32::from(elements.iter().any(Option::is_none));
    let mut raw = Vec::new();
    raw.extend(ndim.to_be_bytes());
    raw.extend(has_null.to_be_bytes());
    raw.extend(23_u32.to_be_bytes());
    for length in dimensions {
        raw.extend(length.to_be_bytes());
        raw.extend(1_i32.to_be_bytes());
    }
    for element in elements {
        match element {
            Some(bytes) => {
                raw.extend(i32::try_from(bytes.len()).unwrap().to_be_bytes());
                raw.extend(*bytes);
            }
            None => raw.extend((-1_i32).to_be_bytes()),
        }
    }
    raw
}

fn read_i32(raw: &[u8]) -> Result<ValueRef<'_>, FromValueError> {
    let bytes: [u8; 4] = raw
        .try_into()
        .map_err(|_| FromValueError::Invalid("an integer has 4 bytes".to_owned()))?;
    Ok(ValueRef::I32(i32::from_be_bytes(bytes)))
}

fn read_text(raw: &[u8]) -> Result<ValueRef<'_>, FromValueError> {
    std::str::from_utf8(raw)
        .map(ValueRef::Text)
        .map_err(|error| FromValueError::Invalid(error.to_string()))
}

fn int4(value: i32) -> [u8; 4] {
    value.to_be_bytes()
}

fn read<T: FromValue>(raw: &[u8], read_element: mizzle::ReadElement) -> Result<T, FromValueError> {
    let array = ArrayRef::from_binary(raw, read_element)?;
    T::from_value(ValueRef::Array(array))
}

#[test]
fn vectors_are_array_values() {
    assert_eq!(
        vec![1, 2].into_value(),
        Value::Array(vec![Value::I32(1), Value::I32(2)])
    );
    assert_eq!(
        vec![Some("a"), None].into_value(),
        Value::Array(vec![Value::Text("a".to_owned()), Value::Null])
    );
    assert_eq!(
        vec![vec![1_i64], vec![2]].into_value(),
        Value::Array(vec![
            Value::Array(vec![Value::I64(1)]),
            Value::Array(vec![Value::I64(2)]),
        ])
    );
    assert_eq!(Vec::<i32>::new().into_value(), Value::Array(Vec::new()));
    assert_eq!(None::<Vec<i32>>.into_value(), Value::Null);
}

#[test]
fn bytes_stay_bytea_beside_arrays() {
    assert_eq!(vec![1_u8, 2].into_value(), Value::Bytes(vec![1, 2]));
    assert_eq!(
        vec![vec![1_u8], vec![2]].into_value(),
        Value::Array(vec![Value::Bytes(vec![1]), Value::Bytes(vec![2])])
    );
}

#[test]
fn a_one_dimensional_array_reads_into_a_vector() {
    let (one, two, three) = (int4(1), int4(2), int4(3));
    let raw = binary_array(&[3], &[Some(&one), Some(&two), Some(&three)]);

    let array = ArrayRef::from_binary(&raw, read_i32).unwrap();
    assert_eq!(array.len(), 3);
    assert!(!array.is_empty());
    assert_eq!(read::<Vec<i32>>(&raw, read_i32), Ok(vec![1, 2, 3]));
}

#[test]
fn a_two_dimensional_array_reads_into_nested_vectors() {
    let raw = binary_array(
        &[2, 2],
        &[
            Some(b"meeting"),
            Some(b"lunch"),
            Some(b"training"),
            Some(b""),
        ],
    );

    assert_eq!(ArrayRef::from_binary(&raw, read_text).unwrap().len(), 2);
    assert_eq!(
        read::<Vec<Vec<String>>>(&raw, read_text),
        Ok(vec![
            vec!["meeting".to_owned(), "lunch".to_owned()],
            vec!["training".to_owned(), String::new()],
        ])
    );
}

#[test]
fn null_elements_read_into_options() {
    let one = int4(1);
    let raw = binary_array(&[2], &[Some(&one), None]);

    assert_eq!(
        read::<Vec<Option<i32>>>(&raw, read_i32),
        Ok(vec![Some(1), None])
    );
    assert_eq!(
        read::<Vec<i32>>(&raw, read_i32),
        Err(FromValueError::UnexpectedNull)
    );
}

#[test]
fn an_empty_array_reads_as_an_empty_vector() {
    let raw = binary_array(&[], &[]);

    let array = ArrayRef::from_binary(&raw, read_i32).unwrap();
    assert_eq!(array.len(), 0);
    assert!(array.is_empty());
    assert_eq!(read::<Vec<i32>>(&raw, read_i32), Ok(Vec::new()));
    assert_eq!(read::<Vec<Vec<i32>>>(&raw, read_i32), Ok(Vec::new()));
}

#[test]
fn dimensions_must_match_the_rust_type() {
    let (one, two) = (int4(1), int4(2));
    let flat = binary_array(&[2], &[Some(&one), Some(&two)]);
    let nested = binary_array(&[1, 2], &[Some(&one), Some(&two)]);

    assert_eq!(
        read::<Vec<i32>>(&nested, read_i32),
        Err(FromValueError::WrongType {
            expected: "integer",
            found: "array"
        })
    );
    assert_eq!(
        read::<Vec<Vec<i32>>>(&flat, read_i32),
        Err(FromValueError::WrongType {
            expected: "array",
            found: "integer"
        })
    );
    assert_eq!(
        read::<i32>(&flat, read_i32),
        Err(FromValueError::WrongType {
            expected: "integer",
            found: "array"
        })
    );
    assert_eq!(
        Vec::<i32>::from_value(ValueRef::I32(1)),
        Err(FromValueError::WrongType {
            expected: "array",
            found: "integer"
        })
    );
    assert_eq!(Option::<Vec<i32>>::from_value(ValueRef::Null), Ok(None));
}

#[test]
fn malformed_arrays_are_invalid() {
    let one = int4(1);
    let mut truncated_element = binary_array(&[1], &[Some(&one)]);
    truncated_element.pop();
    let mut missing_element = binary_array(&[2], &[Some(&one)]);
    missing_element.extend(int4(4));
    let mut negative_dimensions = binary_array(&[], &[]);
    negative_dimensions[..4].copy_from_slice(&(-1_i32).to_be_bytes());

    for raw in [
        vec![0, 0, 0],
        binary_array(&[2], &[])[..16].to_vec(),
        negative_dimensions,
    ] {
        let result = ArrayRef::from_binary(&raw, read_i32);
        assert!(matches!(result, Err(FromValueError::Invalid(_))), "{raw:?}");
    }
    for raw in [truncated_element, missing_element] {
        let result = read::<Vec<i32>>(&raw, read_i32);
        assert!(matches!(result, Err(FromValueError::Invalid(_))), "{raw:?}");
    }
}

// 28 bytes with the dimensions `[2147483647, 0]` would ask for two billion empty
// `Vec`s. This test uses small numbers, so that it can fail without taking all
// memory.
#[test]
fn a_length_of_zero_among_several_dimensions_is_invalid() {
    for dimensions in [vec![3, 0], vec![0, 3], vec![3, 0, 2], vec![3, 2, 0]] {
        let raw = binary_array(&dimensions, &[]);
        let result = ArrayRef::from_binary(&raw, read_i32);
        assert!(
            matches!(result, Err(FromValueError::Invalid(_))),
            "{dimensions:?}"
        );
    }
}

// Postgres sends an empty `int2vector` like this, and an empty `integer[]` without
// dimensions.
#[test]
fn one_dimension_of_length_zero_is_an_empty_array() {
    let raw = binary_array(&[0], &[]);
    assert_eq!(read::<Vec<i32>>(&raw, read_i32), Ok(vec![]));
}

#[derive(Table)]
#[table(name = "employees")]
struct Employee {
    name: String,
    pay_by_quarter: Vec<i32>,
}

#[test]
fn an_array_is_a_query_parameter() {
    let (sql, params) = select(())
        .from(employees)
        .where_(eq(employees.pay_by_quarter, vec![1, 2]))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "name", "pay_by_quarter" from "employees" where "employees"."pay_by_quarter" = $1"#
    );
    assert_eq!(params, [Value::Array(vec![Value::I32(1), Value::I32(2)])]);
}

#[test]
fn an_array_is_an_argument_of_sql() {
    let any_of: Condition<EmployeeTable> =
        sql!("{} = any({})", employees.name, vec!["John", "Carol"]);
    let (sql, params) = select(()).from(employees).where_(any_of).to_sql();

    assert_eq!(
        sql,
        r#"select "name", "pay_by_quarter" from "employees" where "employees"."name" = any($1)"#
    );
    assert_eq!(
        params,
        [Value::Array(vec![
            Value::Text("John".to_owned()),
            Value::Text("Carol".to_owned()),
        ])]
    );
}
