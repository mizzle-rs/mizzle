//! [`IntoValue`] and [`FromValue`] for [`serde_json::Value`], the value of
//! `json` and `jsonb` columns, behind the `serde_json` feature.
//!
//! A value travels as its JSON text in [`Value::Json`]. A JSON `null` is a
//! value (`json!(null)`, stored as the JSON text `null`), while SQL `NULL`
//! is `None` in an `Option<serde_json::Value>` field.
//!
//! ```
//! use mizzle::{FromValue, IntoValue, Value, ValueRef};
//! use serde_json::json;
//!
//! assert_eq!(json!({ "a": 1 }).into_value(), Value::Json(r#"{"a":1}"#.to_owned()));
//! assert_eq!(serde_json::Value::from_value(ValueRef::Json("[1, 2]")), Ok(json!([1, 2])));
//! ```

use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

impl IntoValue for serde_json::Value {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("jsonb"));

    fn into_value(self) -> Value {
        // `Display` writes compact JSON and cannot fail for a `Value`.
        Value::Json(self.to_string())
    }
}

impl FromValue for serde_json::Value {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        let ValueRef::Json(text) = value else {
            return Err(FromValueError::wrong_type("json", value));
        };
        serde_json::from_str(text)
            .map_err(|error| FromValueError::Invalid(format!("the value is not JSON: {error}")))
    }
}
