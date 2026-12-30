//! Arrays: a `Vec<T>` reads and writes an array column such as `integer[]`,
//! and a `Vec<Vec<T>>` a two-dimensional one such as `text[][]`.
//!
//! Writing, a `Vec<T>` becomes [`Value::Array`], one [`Value`] per element.
//! The driver encodes each element for the element type of the parameter.
//!
//! Reading, the driver hands over the column as an [`ArrayRef`], a view of
//! Postgres's binary array form, together with a [`ReadElement`] function
//! for the element type. The binary form is a header (dimension count, a
//! has-NULL flag, the element type's OID), the length and lower bound of
//! each dimension, then every element in row-major order as a 4-byte length
//! (-1 for `NULL`) and its bytes. Lower bounds are dropped: `'[0:1]={5,6}'`
//! reads as `vec![5, 6]`.

use std::fmt;

use crate::binary_form::{malformed, take_i32, take_value};
use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

/// Reads one array element from its binary form, as a driver does for a
/// column of the element type. `NULL` elements never reach it.
pub type ReadElement = for<'b> fn(&'b [u8]) -> Result<ValueRef<'b>, FromValueError>;

/// The length and lower bound of one dimension.
const DIMENSION_LEN: usize = 8;

/// An array column, or one sub-array of a multidimensional array, borrowed
/// from the driver's row in Postgres's binary form.
///
/// A driver builds it with [`from_binary`](ArrayRef::from_binary).
/// [`elements`](ArrayRef::elements) yields one [`ValueRef`] per entry of the
/// first dimension: an element, or a [`ValueRef::Array`] for each sub-array
/// when there are more dimensions. `Vec<T>`'s [`FromValue`] reads it, so a
/// `Vec<Vec<T>>` reads a two-dimensional array.
///
/// ```
/// use mizzle::{ArrayRef, FromValue, FromValueError, ValueRef};
///
/// fn read_i32(raw: &[u8]) -> Result<ValueRef<'_>, FromValueError> {
///     let bytes = raw.try_into().map_err(|_| FromValueError::Invalid("not an int4".into()))?;
///     Ok(ValueRef::I32(i32::from_be_bytes(bytes)))
/// }
///
/// // `{7,NULL}`: one dimension, has NULL, element type `int4` (OID 23),
/// // length 2 from index 1, then 4 bytes holding 7, then NULL.
/// let raw: Vec<u8> = [1, 1, 23, 2, 1, 4, 7, -1_i32]
///     .iter()
///     .flat_map(|number| number.to_be_bytes())
///     .collect();
///
/// let array = ArrayRef::from_binary(&raw, read_i32)?;
/// assert_eq!(array.len(), 2);
/// assert_eq!(Vec::<Option<i32>>::from_value(ValueRef::Array(array)), Ok(vec![Some(7), None]));
/// # Ok::<(), FromValueError>(())
/// ```
#[derive(Clone, Copy)]
pub struct ArrayRef<'a> {
    /// The length and lower bound of each dimension.
    dimensions: &'a [u8],
    /// The elements in row-major order, each a length and its bytes.
    elements: &'a [u8],
    read_element: ReadElement,
}

impl<'a> ArrayRef<'a> {
    /// Reads the header of an array in Postgres's binary form. Each element
    /// is read later, with `read_element`.
    ///
    /// # Errors
    ///
    /// [`FromValueError::Invalid`] when the header is cut short, has a negative
    /// dimension count or length, or has a length of 0 beside other dimensions.
    pub fn from_binary(raw: &'a [u8], read_element: ReadElement) -> Result<Self, FromValueError> {
        let mut rest = raw;
        let dimension_count = take_i32(&mut rest)?;
        let _has_null = take_i32(&mut rest)?;
        let _element_type = take_i32(&mut rest)?;
        let dimension_count = usize::try_from(dimension_count)
            .map_err(|_| malformed("its dimension count is negative"))?;
        let (dimensions, elements) = rest
            .split_at_checked(dimension_count.saturating_mul(DIMENSION_LEN))
            .ok_or_else(|| malformed("it ends early"))?;

        let mut lengths = dimensions;
        while !lengths.is_empty() {
            let length = take_i32(&mut lengths)?;
            let _lower_bound = take_i32(&mut lengths)?;
            if length < 0 {
                return Err(malformed("a dimension length is negative"));
            }
            // `[2147483647, 0]` would read as two billion empty `Vec`s from a few
            // bytes. Postgres sends a length of 0 only as the one dimension of an
            // empty `int2vector`.
            if length == 0 && dimension_count > 1 {
                return Err(malformed("one of several dimensions has length 0"));
            }
        }
        Ok(ArrayRef {
            dimensions,
            elements,
            read_element,
        })
    }

    /// The number of entries in the first dimension: elements, or
    /// sub-arrays when there are more dimensions. 0 for an empty array.
    #[must_use]
    pub fn len(&self) -> usize {
        first_length(self.dimensions)
    }

    /// Whether the array has no elements.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The entries of the first dimension in order: each element (with
    /// `NULL` as [`ValueRef::Null`]), or each sub-array as a
    /// [`ValueRef::Array`] when there are more dimensions.
    #[must_use]
    pub fn elements(&self) -> ArrayElements<'a> {
        ArrayElements {
            remaining: self.len(),
            inner_dimensions: self.dimensions.get(DIMENSION_LEN..).unwrap_or_default(),
            elements: self.elements,
            read_element: self.read_element,
        }
    }
}

impl fmt::Debug for ArrayRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArrayRef")
            .field("dimensions", &self.dimensions)
            .field("elements", &self.elements)
            .finish_non_exhaustive()
    }
}

// Compares the bytes only: function pointers have no reliable equality.
impl PartialEq for ArrayRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.dimensions == other.dimensions && self.elements == other.elements
    }
}

/// The iterator of [`ArrayRef::elements`].
#[derive(Debug, Clone)]
pub struct ArrayElements<'a> {
    remaining: usize,
    inner_dimensions: &'a [u8],
    elements: &'a [u8],
    read_element: ReadElement,
}

impl<'a> Iterator for ArrayElements<'a> {
    type Item = Result<ValueRef<'a>, FromValueError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        let item = if self.inner_dimensions.is_empty() {
            self.next_element()
        } else {
            self.next_sub_array()
        };
        if item.is_err() {
            self.remaining = 0;
        }
        Some(item)
    }
}

impl<'a> ArrayElements<'a> {
    fn next_element(&mut self) -> Result<ValueRef<'a>, FromValueError> {
        match take_value(&mut self.elements)? {
            Some(bytes) => (self.read_element)(bytes),
            None => Ok(ValueRef::Null),
        }
    }

    /// Skips over the elements of the next sub-array and returns a view of
    /// them.
    fn next_sub_array(&mut self) -> Result<ValueRef<'a>, FromValueError> {
        let count = element_count(self.inner_dimensions);
        let start = self.elements;
        for _ in 0..count {
            take_value(&mut self.elements)?;
        }
        let used = start.len() - self.elements.len();
        Ok(ValueRef::Array(ArrayRef {
            dimensions: self.inner_dimensions,
            elements: &start[..used],
            read_element: self.read_element,
        }))
    }
}

/// The length of the first dimension, 0 when there is none.
fn first_length(dimensions: &[u8]) -> usize {
    let mut dimensions = dimensions;
    take_i32(&mut dimensions)
        .ok()
        .and_then(|length| usize::try_from(length).ok())
        .unwrap_or(0)
}

/// The number of elements in an array of these dimensions.
fn element_count(dimensions: &[u8]) -> usize {
    dimensions
        .chunks(DIMENSION_LEN)
        .map(first_length)
        .fold(1, usize::saturating_mul)
}

/// A `Vec<T>` is an array of `T`, and a `Vec<Vec<T>>` a two-dimensional
/// one. `Vec<u8>` is the exception: it is `bytea`.
///
/// ```
/// use mizzle::{IntoValue, Value};
///
/// assert_eq!(vec![1, 2].into_value(), Value::Array(vec![Value::I32(1), Value::I32(2)]));
/// assert_eq!(vec![1_u8, 2].into_value(), Value::Bytes(vec![1, 2]));
/// ```
impl<T: IntoValue> IntoValue for Vec<T> {
    const SQL_TYPE: Option<SqlType> = match T::SQL_TYPE {
        Some(element) => Some(element.array()),
        None => None,
    };
    const LABELS: &'static [&'static str] = T::LABELS;

    fn into_value(self) -> Value {
        Value::Array(self.into_iter().map(IntoValue::into_value).collect())
    }
}

/// Reads an array with as many dimensions as there are nested `Vec`s. Any
/// other count is [`FromValueError::WrongType`]. `NULL` elements need
/// `Vec<Option<T>>`.
impl<T: FromValue> FromValue for Vec<T> {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Array(array) => array
                .elements()
                .map(|element| element.and_then(T::from_value))
                .collect(),
            other => Err(FromValueError::wrong_type("array", other)),
        }
    }
}
