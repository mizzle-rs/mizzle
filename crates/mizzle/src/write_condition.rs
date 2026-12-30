//! [`WriteCondition`]: which rows an update, a delete or an upsert changes.
//!
//! A select ignores an empty condition, such as `and` of no filters, as Drizzle
//! does. A write would then change every row because a filter is missing, so it
//! remembers the empty condition and refuses to run.

use crate::sql::SqlWriter;
use crate::{Condition, Sql, and};

/// The condition from `where_` of an update or a delete, or from `set_where` of
/// an upsert.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WriteCondition {
    /// No call gave a condition: the write changes every row.
    EveryRow,
    /// The write changes the rows that match.
    Matching(Sql),
    /// A filter is missing: a call got an empty condition, or a query that the
    /// write reads did. Awaiting the write is
    /// [`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition).
    Empty,
}

impl WriteCondition {
    /// The condition after one more call. Unlike [`and`], it is empty when
    /// either side is, so no later call hides a missing filter. A subquery that
    /// got an empty condition makes `condition` empty too, because it can match
    /// every row.
    pub(crate) fn and<S>(self, condition: Condition<S>) -> Self {
        let Some(added) = condition.into_sql() else {
            return Self::Empty;
        };
        if added.has_unfiltered_subquery() {
            return Self::Empty;
        }
        match self {
            Self::EveryRow => Self::Matching(added),
            Self::Matching(earlier) => {
                let both: Condition<S> = and([Condition::new(earlier), Condition::new(added)]);
                both.into_sql().map_or(Self::Empty, Self::Matching)
            }
            Self::Empty => Self::Empty,
        }
    }

    /// Whether a filter is missing, so that the write must not run.
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    /// Appends ` where <condition>`, or nothing for every row. After an empty
    /// condition the text ends with `where`, which Postgres rejects, so running
    /// it by hand cannot change every row either.
    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        match self {
            Self::EveryRow => {}
            Self::Matching(condition) => {
                writer.push_str(" where ");
                writer.push_sql(condition);
            }
            Self::Empty => writer.push_str(" where "),
        }
    }
}
