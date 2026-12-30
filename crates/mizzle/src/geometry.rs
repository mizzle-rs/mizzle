//! [`Point`] and [`Line`]: the values of `point` and `line` columns.

use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

/// A `point`: a position in a plane.
///
/// Postgres has no `=` for points and cannot sort them, so `eq`, `in_array`
/// and `order_by` with a `point` column are errors when the query runs. Its
/// own operators work in [`sql!`](crate::sql!): `~=` for the same point, and
/// `<->` for the distance.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::Point;
///
/// #[derive(Table)]
/// #[table(name = "shops")]
/// struct Shop {
///     id: i32,
///     position: Point,
/// }
///
/// let home = Point { x: 24.5, y: 49.6 };
/// let (sql, params) = select((shops.id,))
///     .from(shops)
///     .where_(lt(sql!(f64, "{} <-> {}", shops.position, home), 10.0))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id" from "shops" where "shops"."position" <-> $1 < $2"#
/// );
/// assert_eq!(params, [Value::Point(home), Value::F64(10.0)]);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    /// The horizontal coordinate.
    pub x: f64,
    /// The vertical coordinate.
    pub y: f64,
}

/// A `line`: the endless line of all points where `a * x + b * y + c = 0`.
///
/// Postgres refuses a line whose `a` and `b` are both zero. It compares lines
/// with `=`, so `eq` works, but it cannot sort them.
///
/// ```
/// use mizzle::{FromValue, IntoValue, Line, Value, ValueRef};
///
/// // y = 2x + 3
/// let line = Line { a: 2.0, b: -1.0, c: 3.0 };
///
/// assert_eq!(line.into_value(), Value::Line(line));
/// assert_eq!(Line::from_value(ValueRef::Line(line)), Ok(line));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// The factor of `x`.
    pub a: f64,
    /// The factor of `y`.
    pub b: f64,
    /// The constant.
    pub c: f64,
}

impl IntoValue for Point {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("point"));

    fn into_value(self) -> Value {
        Value::Point(self)
    }
}

impl IntoValue for Line {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("line"));

    fn into_value(self) -> Value {
        Value::Line(self)
    }
}

impl FromValue for Point {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Point(point) => Ok(point),
            other => Err(FromValueError::wrong_type("point", other)),
        }
    }
}

impl FromValue for Line {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Line(line) => Ok(line),
            other => Err(FromValueError::wrong_type("line", other)),
        }
    }
}
