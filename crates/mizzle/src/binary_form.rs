//! The pieces that Postgres's binary arrays and records are made of: a big-endian
//! `i32`, the id of a type, and a value as its length and bytes.

use crate::FromValueError;

/// Takes one value off the front of `bytes`: `None` for `NULL`, else its
/// bytes.
pub(crate) fn take_value<'a>(bytes: &mut &'a [u8]) -> Result<Option<&'a [u8]>, FromValueError> {
    let length = take_i32(bytes)?;
    if length == -1 {
        return Ok(None);
    }
    let length = usize::try_from(length).map_err(|_| malformed("a length is negative"))?;
    let (value, rest) = bytes
        .split_at_checked(length)
        .ok_or_else(|| malformed("it ends early"))?;
    *bytes = rest;
    Ok(Some(value))
}

/// Takes a big-endian `i32` off the front of `bytes`.
pub(crate) fn take_i32(bytes: &mut &[u8]) -> Result<i32, FromValueError> {
    take_four_bytes(bytes).map(i32::from_be_bytes)
}

/// Takes the id of a type (Postgres's `oid`) off the front of `bytes`.
pub(crate) fn take_type_id(bytes: &mut &[u8]) -> Result<u32, FromValueError> {
    take_four_bytes(bytes).map(u32::from_be_bytes)
}

fn take_four_bytes(bytes: &mut &[u8]) -> Result<[u8; 4], FromValueError> {
    let (head, rest) = bytes
        .split_first_chunk::<4>()
        .ok_or_else(|| malformed("it ends early"))?;
    *bytes = rest;
    Ok(*head)
}

/// The error for bytes that are not in Postgres's binary form.
pub(crate) fn malformed(reason: &str) -> FromValueError {
    FromValueError::Invalid(format!("malformed binary value: {reason}"))
}
