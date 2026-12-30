//! [`LongStatements`]: limits the memory that Postgres needs for long prepared statements.
//!
//! `in_array` has one parameter per value, so each length of a list is another statement.
//! Postgres holds about 17 times the SQL text for each, and the number of statements per
//! connection says nothing about their size.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use deadpool_postgres::StatementCache;

/// A text from this length on, in bytes, counts as long.
const LONG: usize = 4 * 1024;

/// How much text the long statements of a pool can have together, about 140 MB in Postgres.
const MAX_TOTAL: usize = 8 * 1024 * 1024;

/// The long statements that the connections of a pool keep, oldest first.
#[derive(Debug, Default)]
pub(crate) struct LongStatements(Mutex<VecDeque<(Weak<StatementCache>, String)>>);

impl LongStatements {
    /// Adds the statement that a connection now has in its `cache`. The oldest ones leave their
    /// caches until the rest fits.
    pub(crate) fn add(&self, cache: &Arc<StatementCache>, sql: &str) {
        if sql.len() < LONG {
            return;
        }
        let mut statements = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        statements.push_back((Arc::downgrade(cache), sql.to_owned()));
        let mut total: usize = statements.iter().map(|(_, sql)| sql.len()).sum();
        while total > MAX_TOTAL {
            let Some((cache, sql)) = statements.pop_front() else {
                return;
            };
            total -= sql.len();
            if let Some(cache) = cache.upgrade() {
                cache.remove(&sql, &[]);
            }
        }
    }
}
