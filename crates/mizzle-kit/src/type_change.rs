//! Whether a column can get another type without a loss, for the question of
//! `generate`. A cast that fails on some value counts as safe, because then the migration
//! changes nothing. Any change that is not listed here needs a confirmation.

use crate::entity::ColumnEntity;

/// The digits after the second of a timestamp without a number of its own.
const DEFAULT_SECOND_DIGITS: i32 = 6;

/// Whether every value that the cast from the type of `old` to that of `new` accepts
/// stays the same value.
pub(crate) fn keeps_every_value(old: &ColumnEntity, new: &ColumnEntity) -> bool {
    use SqlType::{
        Boolean, Char, Date, Double, Enum, Integer, Numeric, Real, Text, Timestamp, TimestampTz,
        Uuid, Varchar,
    };

    if old.dimensions != new.dimensions {
        return false;
    }
    match (SqlType::of(old), SqlType::of(new)) {
        // A number that is too large is an error, but one with more scale is rounded.
        (Integer, Integer) => true,
        (Integer, Numeric { scale }) => scale.is_none_or(|scale| scale >= 0),
        (Numeric { .. }, Numeric { scale: None }) => true,
        (Numeric { scale: Some(old) }, Numeric { scale: Some(new) }) => new >= old,
        (Real, Double) => true,

        // The spaces at the end of a `char` have no meaning. Those of a `varchar` do, so
        // it cannot become a `char`.
        (Text | Varchar { .. } | Char { .. }, Text) => true,
        (Varchar { length: old } | Char { length: old }, Varchar { length: new })
        | (Char { length: old }, Char { length: new }) => new >= old,
        (Integer | Numeric { .. } | Uuid | Boolean | Enum, Text) => true,
        // The cast fails on a text that is not a label of the new enum.
        (Text | Varchar { .. } | Char { .. } | Enum, Enum) => true,

        (Timestamp { digits: old }, Timestamp { digits: new })
        | (TimestampTz { digits: old }, TimestampTz { digits: new }) => new >= old,
        // Not to or from a type with a time zone: that depends on the zone of the session.
        (Date, Timestamp { .. }) => true,

        (old, new) => old == new,
    }
}

/// A Postgres type, as far as [`keeps_every_value`] has to know it.
#[derive(Debug, PartialEq)]
enum SqlType {
    /// Every size, and the serials.
    Integer,
    /// Without a scale it stores every digit.
    Numeric {
        scale: Option<i32>,
    },
    Real,
    Double,
    /// Also a `varchar` without a length.
    Text,
    Varchar {
        length: i32,
    },
    Char {
        length: i32,
    },
    Boolean,
    Uuid,
    /// Whatever its name and its labels are.
    Enum,
    Date,
    Timestamp {
        digits: i32,
    },
    TimestampTz {
        digits: i32,
    },
    Other(String),
}

impl SqlType {
    fn of(column: &ColumnEntity) -> Self {
        // An enum can have the name of another type, in quotes.
        if column.is_enum() {
            Self::Enum
        } else {
            Self::parse(&column.sql_type)
        }
    }

    fn parse(sql_type: &str) -> Self {
        let sql_type = sql_type.to_ascii_lowercase();
        let (name, options) = split_options(&sql_type);
        let digits = options.first().copied().unwrap_or(DEFAULT_SECOND_DIGITS);
        match name.as_str() {
            "smallint" | "int2" | "integer" | "int" | "int4" | "bigint" | "int8"
            | "smallserial" | "serial" | "bigserial" => Self::Integer,
            "numeric" | "decimal" => Self::Numeric {
                scale: match options.as_slice() {
                    [] => None,
                    [_precision] => Some(0),
                    [_precision, scale, ..] => Some(*scale),
                },
            },
            "real" | "float4" => Self::Real,
            "double precision" | "float8" => Self::Double,
            "text" => Self::Text,
            "varchar" | "character varying" => match options.first() {
                Some(&length) => Self::Varchar { length },
                None => Self::Text,
            },
            "char" | "character" => Self::Char {
                length: options.first().copied().unwrap_or(1),
            },
            "boolean" | "bool" => Self::Boolean,
            "uuid" => Self::Uuid,
            "date" => Self::Date,
            "timestamp" | "timestamp without time zone" => Self::Timestamp { digits },
            "timestamptz" | "timestamp with time zone" => Self::TimestampTz { digits },
            _ => Self::Other(sql_type),
        }
    }
}

/// `numeric(10,2)` as `numeric` and its numbers. The options can stand inside the name:
/// `timestamp(3) with time zone`.
fn split_options(sql_type: &str) -> (String, Vec<i32>) {
    let Some((start, rest)) = sql_type.split_once('(') else {
        return (sql_type.to_owned(), Vec::new());
    };
    let (options, end) = rest.split_once(')').unwrap_or((rest, ""));
    let options = options
        .split(',')
        .filter_map(|option| option.trim().parse().ok())
        .collect();
    (format!("{}{end}", start.trim_end()), options)
}
