//! [`SqlType`]: the Postgres type of a column, for migrations. [`PgEnum`] is the type of a
//! Postgres enum, which a migration creates.

use core::fmt;

/// The Postgres type of a column, such as `bigint` or `varchar(10)[]`.
///
/// A type names its own in [`IntoValue::SQL_TYPE`](crate::IntoValue::SQL_TYPE),
/// and [`ColumnInfo::sql_type`](crate::ColumnInfo::sql_type) holds that of a
/// column.
///
/// ```
/// use mizzle::{IntoValue, SqlType};
///
/// assert_eq!(<i64>::SQL_TYPE, Some(SqlType::new("bigint")));
/// assert_eq!(<Vec<i64>>::SQL_TYPE, Some(SqlType::new("bigint").array()));
/// assert_eq!(SqlType::new("bigint").array().to_string(), "bigint[]");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlType {
    /// The name with its options, without the brackets of an array. For an enum it is
    /// [`PgEnum::name`].
    pub name: &'static str,
    /// The enum, or `None` for any other type.
    pub pg_enum: Option<PgEnum>,
    /// How many dimensions an array has, 0 for any other type.
    pub dimensions: usize,
}

impl SqlType {
    /// The type `name`, written as in `create table`. An array is made with
    /// [`array`](Self::array), not with brackets in the name.
    ///
    /// ```
    /// use mizzle::SqlType;
    ///
    /// assert_eq!(SqlType::new("varchar(10)").to_string(), "varchar(10)");
    /// ```
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            pg_enum: None,
            dimensions: 0,
        }
    }

    /// The type of a Postgres enum. `#[pg_enum(name = "..")]` on a derived enum uses it.
    ///
    /// ```
    /// use mizzle::{PgEnum, SqlType};
    ///
    /// let order_status = SqlType::of_enum(PgEnum {
    ///     schema: Some("orders"),
    ///     name: "order_status",
    ///     labels: &["placed", "shipped"],
    /// });
    /// assert_eq!(order_status.to_string(), r#""orders"."order_status""#);
    /// ```
    #[must_use]
    pub const fn of_enum(pg_enum: PgEnum) -> Self {
        Self {
            name: pg_enum.name,
            pg_enum: Some(pg_enum),
            dimensions: 0,
        }
    }

    /// An array of this type, or one more dimension of an array.
    ///
    /// ```
    /// use mizzle::SqlType;
    ///
    /// assert_eq!(SqlType::new("text").array().array().to_string(), "text[][]");
    /// ```
    #[must_use]
    pub const fn array(self) -> Self {
        Self {
            dimensions: self.dimensions + 1,
            ..self
        }
    }
}

/// A Postgres enum: `create type "order_status" as enum ('placed', 'shipped')`.
///
/// Drizzle's `pgEnum('order_status', [..])`, and `pgSchema('orders').enum(..)` for one with a
/// schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PgEnum {
    /// The Postgres schema, or `None` for `public`.
    pub schema: Option<&'static str>,
    /// The name of the type. In `public` it cannot be that of a built-in type such as
    /// `interval`, which Postgres would use instead.
    pub name: &'static str,
    /// The labels, in the order in which Postgres sorts them.
    pub labels: &'static [&'static str],
}

/// The name with its schema, in quotes.
impl fmt::Display for PgEnum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(schema) = self.schema {
            write!(f, "\"{}\".", schema.replace('"', "\"\""))?;
        }
        write!(f, "\"{}\"", self.name.replace('"', "\"\""))
    }
}

/// The type as `create table` takes it.
impl fmt::Display for SqlType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.pg_enum {
            Some(pg_enum) => pg_enum.fmt(f)?,
            None => f.write_str(self.name)?,
        }
        for _ in 0..self.dimensions {
            f.write_str("[]")?;
        }
        Ok(())
    }
}
