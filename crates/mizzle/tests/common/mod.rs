//! Column types shared by the tests, shaped like rct's: a newtype id and an
//! enum stored as text, both with derived value impls.

use mizzle::{FromValue, IntoValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoValue, FromValue)]
pub struct OrderId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoValue, FromValue)]
pub enum OrderStatus {
    Placed,
    Shipped,
}
