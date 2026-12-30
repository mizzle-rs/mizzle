//! `point` and `line` values without a database.

use mizzle::prelude::*;
use mizzle::{FromValue, FromValueError, IntoValue, Line, Point, ValueRef};

const POINT: Point = Point { x: 24.5, y: -49.6 };
const LINE: Line = Line {
    a: 1.0,
    b: -2.5,
    c: 3.0,
};

#[test]
fn a_point_and_a_line_keep_their_numbers() {
    assert_eq!(POINT.into_value(), Value::Point(POINT));
    assert_eq!(Point::from_value(ValueRef::Point(POINT)), Ok(POINT));
    assert_eq!(LINE.into_value(), Value::Line(LINE));
    assert_eq!(Line::from_value(ValueRef::Line(LINE)), Ok(LINE));
}

#[test]
fn a_point_and_a_line_read_only_their_own_type() {
    assert_eq!(
        Point::from_value(ValueRef::Line(LINE)),
        Err(FromValueError::WrongType {
            expected: "point",
            found: "line"
        })
    );
    assert_eq!(
        Line::from_value(ValueRef::Point(POINT)),
        Err(FromValueError::WrongType {
            expected: "line",
            found: "point"
        })
    );
    assert_eq!(
        Point::from_value(ValueRef::Null),
        Err(FromValueError::UnexpectedNull)
    );
    assert_eq!(Option::<Line>::from_value(ValueRef::Null), Ok(None));
}

#[test]
fn inlined_points_and_lines_are_quoted_with_a_cast() {
    let (sql, params) = select((
        sql!(Point, "{}", POINT).inline_params(),
        sql!(Line, "{}", LINE).inline_params(),
        sql!(Vec<Point>, "{}", vec![POINT]).inline_params(),
    ))
    .from(places)
    .to_sql();

    assert_eq!(
        sql,
        r#"select '(24.5,-49.6)'::point, '{1,-2.5,3}'::line, '{"(24.5,-49.6)"}' from "places""#
    );
    assert_eq!(params, []);
}

#[derive(Table)]
#[table(name = "places")]
struct Place {
    id: i32,
}
