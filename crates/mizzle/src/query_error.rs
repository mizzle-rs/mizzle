//! [`QueryError`]: why a query failed for a reason that a builder found, not
//! the database.

use thiserror::Error;

/// The most parameters that Postgres takes in one query: its protocol counts them
/// in 16 bits.
pub(crate) const MAX_PARAMETERS: usize = 65_535;

/// Why a query failed although the database reported no error: the builder
/// refused to send it, a stream was in its way, or it returns too few columns for
/// the type of its rows, or a number of rows that [`one`](crate::Select::one) or
/// [`optional`](crate::Select::optional) does not allow.
///
/// Every [`Session::Error`](crate::Session::Error) converts from it, so a
/// driver returns it as one of its own errors.
///
/// ```
/// use mizzle::QueryError;
///
/// assert_eq!(
///     QueryError::EmptyCondition.to_string(),
///     "the condition passed to `where_` or `set_where` is empty: leave the call out to change every row"
/// );
/// assert_eq!(QueryError::NoRow.to_string(), "expected one row, got none");
/// assert_eq!(
///     QueryError::TooManyRows { count: 3 }.to_string(),
///     "expected at most one row, got 3"
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum QueryError {
    /// The `where_` of an update or a delete, or the
    /// [`set_where`](crate::DoUpdate::set_where) of an upsert, got an empty
    /// condition, such as [`and`](crate::and) of an empty list of filters.
    /// Running the query would change every row, or every row that the other
    /// `where_` or `set_where` calls match. An empty `where_` or `having` in a
    /// subquery that decides which rows an update or a delete changes, or in
    /// one of its CTEs, counts too, and so does one in the query of an
    /// [insert](crate::InsertBuilder::select) or in a value that any of them
    /// writes. When the write is itself a CTE, the
    /// query after it is refused, also a select.
    #[error(
        "the condition passed to `where_` or `set_where` is empty: leave the call out to change every row"
    )]
    EmptyCondition,
    /// The list passed to [`array_contains`](crate::array_contains),
    /// [`array_contained`](crate::array_contained) or
    /// [`array_overlaps`](crate::array_overlaps) is empty. Every array contains
    /// an empty list, so a forgotten value would match every row.
    #[error(
        "the list passed to `array_contains`, `array_contained` or `array_overlaps` is empty: it needs at least one value"
    )]
    EmptyArray,
    /// The query has a [placeholder](crate::Placeholder) and no value for it. It
    /// ran without [`prepare`](crate::Select::prepare), or the placeholder comes
    /// from another struct than the values of the run.
    #[error(
        "no value for the placeholder `{name}`: call `prepare` and run the query with the struct that has this field"
    )]
    MissingPlaceholderValue {
        /// The field of the [`Placeholders`](crate::Placeholders) struct.
        name: &'static str,
    },
    /// The query has more parameters than Postgres takes in one query, such as an
    /// insert of 40000 rows with two columns. It was not sent. The docs of
    /// [`values`](crate::InsertBuilder::values) and [`in_array`](crate::in_array)
    /// show what to do instead.
    #[error(
        "the query has {count} parameters, and Postgres takes at most {MAX_PARAMETERS}: \
         split its list into several queries, or send the list as one array"
    )]
    TooManyParameters {
        /// The number of parameters of the query.
        count: usize,
    },
    /// The query returns fewer columns than the type of its rows reads, such as
    /// `select 1` read into an `(i32, i32)`. It did not run.
    #[error(
        "too few columns: a row is read from at least {needed}, and the query returns {returned}"
    )]
    TooFewColumns {
        /// The fewest columns that a row is read from.
        needed: usize,
        /// The number of columns that the query returns.
        returned: usize,
    },
    /// The query was started in a transaction while a
    /// [`RowStream`](crate::RowStream) of the same transaction still had rows to
    /// read. It did not run: its answer would come after those rows, so it would
    /// wait forever. Read the stream to its end or drop it first.
    #[error(
        "the transaction has an open stream: read it to its end or drop it before the next query"
    )]
    OpenStream,
    /// `one` got no row. Use `optional` when that is a normal result.
    #[error("expected one row, got none")]
    NoRow,
    /// `one` or `optional` got several rows. The query ran, so an insert,
    /// update or delete has changed all of them.
    #[error("expected at most one row, got {count}")]
    TooManyRows {
        /// The number of rows the query returned.
        count: usize,
    },
}
