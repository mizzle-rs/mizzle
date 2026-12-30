//! [`IntoValue`] and [`FromValue`] for [`uuid::Uuid`], the value of `uuid`
//! columns, behind the `uuid` feature. A value travels as its 16 bytes in
//! [`Value::Uuid`].
//!
//! ```
//! use mizzle::{FromValue, IntoValue, Value, ValueRef};
//! use uuid::Uuid;
//!
//! let id = Uuid::from_u128(1);
//! assert_eq!(id.into_value(), Value::Uuid(*id.as_bytes()));
//! assert_eq!(Uuid::from_value(ValueRef::Uuid(*id.as_bytes())), Ok(id));
//! ```

use uuid::Uuid;

use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

impl IntoValue for Uuid {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("uuid"));

    fn into_value(self) -> Value {
        Value::Uuid(self.into_bytes())
    }
}

impl FromValue for Uuid {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Uuid(bytes) => Ok(Uuid::from_bytes(bytes)),
            other => Err(FromValueError::wrong_type("uuid", other)),
        }
    }
}
