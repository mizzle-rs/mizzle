//! How many rows `one` and `optional` accept, for every query that returns rows:
//! a select, a write with `returning`, and [`Execute::rows`](crate::Execute::rows).
//! Both methods send the same SQL as the query that returns every row, and check
//! the rows that came back.

use crate::QueryError;

/// The only row, for `one`.
pub(crate) fn exactly_one<R>(rows: Vec<R>) -> Result<R, QueryError> {
    at_most_one(rows)?.ok_or(QueryError::NoRow)
}

/// The only row, or `None` without one, for `optional`.
pub(crate) fn at_most_one<R>(mut rows: Vec<R>) -> Result<Option<R>, QueryError> {
    if rows.len() > 1 {
        return Err(QueryError::TooManyRows { count: rows.len() });
    }
    Ok(rows.pop())
}
