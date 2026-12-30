//! [`SelectRow`]: how the rows of a select decode, and those that an update
//! returns. [`query_rows`] and [`stream_rows`] run a query and decode them.
//! [`WholeRows`] is for the structs of the tables. The tuples of a column list,
//! field by field, are in `row_field.rs`.

use crate::table_info::column_count;
use crate::{DatabaseRow, DecodeError, FromRow, FromSet, ParamRef, RowStream, Session};

/// How the rows of a [`Select`](crate::Select) of `()`, and of an update's
/// [`returning`](crate::Update::returning), decode: each one into
/// [`FromSet::Row`], the structs of its tables.
///
/// ```
/// use mizzle::WholeRows;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// let query: UpdateReturning<UserTable, WholeRows> = update(users).set(users.id, 1).returning();
/// ```
#[derive(Debug, Clone, Copy)]
pub struct WholeRows;

/// How a query from the FROM set `S` decodes its rows: [`WholeRows`], the tuple
/// of [`RowField`](crate::RowField)s of a [column list](crate::Selection::Row),
/// [`WithMany`](crate::WithMany) after `with_many`, or
/// [`Combined`](crate::Combined) after a set operator. For a select,
/// [`ListInScope::Rows`](crate::type_rules::ListInScope::Rows) picks it.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{SelectRow, WholeRows};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// fn decodes_into<S, R: SelectRow<S, Row = T>, T>() {}
/// decodes_into::<UserTable, WholeRows, User>();
/// decodes_into::<UserTable, (i32,), (i32,)>();
/// ```
pub trait SelectRow<S> {
    /// What one result row decodes into.
    type Row;

    /// How many columns of the row it reads.
    const COLUMN_COUNT: usize;

    /// Decodes one result row.
    ///
    /// # Errors
    ///
    /// When a column does not decode into its value.
    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError>;
}

impl<S: FromSet> SelectRow<S> for WholeRows {
    type Row = S::Row;

    const COLUMN_COUNT: usize = column_count(S::TABLES);

    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
        S::decode_row(row)
    }
}

/// Runs a query from the FROM set `S` and decodes its rows as `R` says.
pub(crate) async fn query_rows<S, R, D>(
    database: &D,
    sql: &str,
    params: &[ParamRef<'_>],
) -> Result<Vec<R::Row>, D::Error>
where
    R: SelectRow<S, Row: Send>,
    D: Session,
{
    let rows = database.query_raw::<DecodedRow<S, R>>(sql, params).await?;
    // Unwrapping a one-field struct reuses the vector's allocation.
    Ok(rows.into_iter().map(|row| row.0).collect())
}

/// As [`query_rows`], but returns the rows one by one.
pub(crate) async fn stream_rows<'a, S, R, D>(
    database: &'a D,
    sql: &str,
    params: &[ParamRef<'_>],
) -> Result<RowStream<'a, R::Row, D::Error>, D::Error>
where
    S: 'static,
    R: SelectRow<S, Row: Send> + 'static,
    D: Session,
{
    let rows = database.stream_raw::<DecodedRow<S, R>>(sql, params);
    Ok(rows.await?.map(|row| row.0))
}

/// A row decoded by [`SelectRow::decode_row`], so a [`Session`] can decode it
/// through [`FromRow`].
pub(crate) struct DecodedRow<S, R: SelectRow<S>>(pub(crate) R::Row);

impl<S, R: SelectRow<S>> FromRow for DecodedRow<S, R> {
    const COLUMN_COUNT: usize = R::COLUMN_COUNT;

    fn from_row(row: &impl DatabaseRow) -> Result<Self, DecodeError> {
        R::decode_row(row).map(DecodedRow)
    }
}
