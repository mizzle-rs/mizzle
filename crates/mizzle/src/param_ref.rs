//! [`ParamRef`]: a query parameter as a [`Session`](crate::Session) gets it.

use crate::Value;

/// A parameter of a query, borrowed from the query. A driver gets a list of them
/// in the methods of [`Session`](crate::Session).
///
/// A text can come without a [`Value`]: an insert of many rows keeps their texts
/// in one buffer. It means the same as a [`Value::Text`].
///
/// ```
/// use mizzle::{ParamRef, Value};
///
/// let id = Value::I32(1);
/// let params: [ParamRef<'_>; 2] = [(&id).into(), "John".into()];
/// assert_eq!(params[1].to_value(), Value::Text("John".to_owned()));
/// ```
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ParamRef<'a> {
    /// A text, as [`Value::Text`].
    Text(&'a str),
    /// Any value, also a text.
    Value(&'a Value),
}

impl ParamRef<'_> {
    /// An owned copy of the parameter.
    #[must_use]
    pub fn to_value(self) -> Value {
        match self {
            Self::Text(text) => Value::Text(text.to_owned()),
            Self::Value(value) => value.clone(),
        }
    }
}

// A text equals the same text in a `Value`, because both mean the same parameter.
impl PartialEq for ParamRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Value(a), Self::Value(b)) => a == b,
            (Self::Text(text), Self::Value(value)) | (Self::Value(value), Self::Text(text)) => {
                matches!(value, Value::Text(owned) if owned == text)
            }
        }
    }
}

impl<'a> From<&'a Value> for ParamRef<'a> {
    fn from(value: &'a Value) -> Self {
        Self::Value(value)
    }
}

impl<'a> From<&'a str> for ParamRef<'a> {
    fn from(text: &'a str) -> Self {
        Self::Text(text)
    }
}
