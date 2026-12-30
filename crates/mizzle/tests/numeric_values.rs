//! `numeric` values without a database: a `Numeric` holds the exact
//! decimal as text, as Drizzle's default `string` mode does, and converts to
//! and from Postgres's binary form (base-10000 digit groups).

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, Numeric, ValueRef};

#[expect(clippy::expect_used, reason = "test data fails the test loudly")]
fn numeric(text: &str) -> Numeric {
    text.parse().expect("valid numeric text")
}

#[test]
fn numeric_text_is_kept_as_postgres_prints_it() {
    assert_eq!(numeric("10.99").as_str(), "10.99");
    assert_eq!(numeric("1.50").as_str(), "1.50");
    assert_eq!(numeric("+1.5").as_str(), "1.5");
    assert_eq!(numeric("007.50").as_str(), "7.50");
    assert_eq!(numeric(".5").as_str(), "0.5");
    assert_eq!(numeric("5.").as_str(), "5");
    assert_eq!(numeric("-0.00").as_str(), "0.00");
    assert_eq!(numeric("nan").as_str(), "NaN");
    assert_eq!(numeric("-infinity").as_str(), "-Infinity");
    assert_eq!(numeric("12.34").to_string(), "12.34");
}

#[test]
fn numeric_rejects_text_that_is_not_a_plain_decimal() {
    for text in ["", "-", ".", "1e5", "1.2.3", " 1", "abc", "1_000", "0x1F"] {
        let error = text.parse::<Numeric>().unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("`{text}` is not a decimal number")
        );
    }
}

#[test]
fn numeric_rejects_more_digits_than_postgres_can_send() {
    let too_many_fraction_digits = format!("0.{}", "1".repeat(16_384));
    assert!(too_many_fraction_digits.parse::<Numeric>().is_err());
    let too_many_digits = "1".repeat(131_072 + 1);
    assert!(too_many_digits.parse::<Numeric>().is_err());
    let most_fraction_digits = format!("0.{}", "1".repeat(16_383));
    assert!(most_fraction_digits.parse::<Numeric>().is_ok());
}

/// The binary header: digit count, weight, sign, display scale.
fn header(ndigits: i16, weight: i16, sign: u16, dscale: u16) -> Vec<u8> {
    [
        ndigits.to_be_bytes(),
        weight.to_be_bytes(),
        sign.to_be_bytes(),
        dscale.to_be_bytes(),
    ]
    .concat()
}

fn binary(ndigits: i16, weight: i16, sign: u16, dscale: u16, digits: &[i16]) -> Vec<u8> {
    let mut bytes = header(ndigits, weight, sign, dscale);
    for digit in digits {
        bytes.extend_from_slice(&digit.to_be_bytes());
    }
    bytes
}

#[test]
fn numeric_binary_form_is_base_10000_digit_groups() {
    let cases = [
        ("10.99", binary(2, 0, 0, 2, &[10, 9900])),
        ("-1234567.0001", binary(3, 1, 0x4000, 4, &[123, 4567, 1])),
        ("0.0001", binary(1, -1, 0, 4, &[1])),
        ("10000", binary(1, 1, 0, 0, &[1])),
        ("0.00", binary(0, 0, 0, 2, &[])),
        ("0", binary(0, 0, 0, 0, &[])),
        ("NaN", binary(0, 0, 0xC000, 0, &[])),
        ("Infinity", binary(0, 0, 0xD000, 0, &[])),
        ("-Infinity", binary(0, 0, 0xF000, 0, &[])),
    ];
    for (text, bytes) in cases {
        assert_eq!(numeric(text).to_binary(), bytes, "{text} to binary");
        assert_eq!(
            Numeric::from_value(ValueRef::Numeric(&bytes)),
            Ok(numeric(text)),
            "{text} from binary"
        );
    }
}

#[test]
fn numeric_keeps_every_digit() {
    // Drizzle's `RQB v2 numeric precision preserved` value (`common-pt1.ts:2831`).
    let text = "1010101010101010101.202020020202020202022020";
    let bytes = numeric(text).to_binary();
    assert_eq!(
        Numeric::from_value(ValueRef::Numeric(&bytes))
            .unwrap()
            .as_str(),
        text
    );
}

#[test]
fn numeric_reads_only_numeric_columns() {
    assert_eq!(
        Numeric::from_value(ValueRef::Text("10.99")),
        Err(FromValueError::WrongType {
            expected: "numeric",
            found: "text"
        })
    );
    assert_eq!(
        Numeric::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<Numeric>::from_value(ValueRef::Null), Ok(None));
}

#[test]
fn malformed_binary_numeric_is_an_error() {
    let malformed = [
        vec![0, 1],
        binary(2, 0, 0, 0, &[1]),
        binary(1, 0, 0, 0, &[10_000]),
        binary(1, 0, 0x1234, 0, &[1]),
        binary(-1, 0, 0, 0, &[]),
    ];
    for bytes in malformed {
        assert!(
            matches!(
                Numeric::from_value(ValueRef::Numeric(&bytes)),
                Err(FromValueError::Invalid(_))
            ),
            "{bytes:?}"
        );
    }
}

#[derive(Table)]
#[table(name = "products")]
struct Product {
    id: i32,
    price: Numeric,
}

#[test]
fn numeric_is_a_query_parameter() {
    let (sql, params) = select(())
        .from(products)
        .where_(lt(products.price, numeric("10.99")))
        .to_sql();

    assert_eq!(
        sql,
        r#"select "id", "price" from "products" where "products"."price" < $1"#
    );
    assert_eq!(params, [numeric("10.99").into_value()]);
    assert_eq!(params, [Value::Numeric(numeric("10.99"))]);
}
