//! [`Database::transaction_with_retries`]: runs a transaction again after a
//! conflict with another one.
//!
//! `work` returns an error of the caller's type, which may not say that Postgres
//! found a conflict. So the [`Connection`](crate::connection::Connection)
//! remembers it. A failed commit is judged by its own error alone: without an
//! answer of Postgres, the writes may be saved.

use std::hash::{BuildHasher, RandomState};
use std::time::Duration;

use tokio::time::sleep;

use crate::{Database, Error, Transaction, TransactionOptions};

/// Drizzle's numbers. Without a pause, a transaction can lose against the same
/// others again and again.
const FIRST_PAUSE: Duration = Duration::from_millis(1);
const LONGEST_PAUSE: Duration = Duration::from_millis(100);

impl Database {
    /// [`transaction_with`](Self::transaction_with) that runs `work` again, in a
    /// new transaction, when Postgres aborts the transaction because of a
    /// conflict with another one. After `max_retries` more runs you get the error
    /// of the last one.
    ///
    /// Two errors of Postgres are such a conflict:
    ///
    /// - a serialization failure, from any query or the commit of a
    ///   [`repeatable_read`](TransactionOptions::repeatable_read) or
    ///   [`serializable`](TransactionOptions::serializable) transaction
    /// - a deadlock, with any isolation level: two transactions wait for each
    ///   other, and Postgres aborts one of them
    ///
    /// Any other error ends it at once, also a commit that got no answer, because
    /// its writes may be saved.
    ///
    /// Return the error of a query that fails on `tx`. When `work` ignores a
    /// conflict there and returns `Ok`, the commit fails, and `work` does not run
    /// again.
    ///
    /// **`work` can run more than once.** A rollback undoes only what it did with
    /// `tx`. Send an email, call another service or write with the `Database`
    /// after this method returns, not in `work`.
    ///
    /// Each run gets its own clone of `work`, so that it starts from nothing. A
    /// closure that changes a variable outside does not compile: return the value
    /// instead. An `async move` closure can hold only what is `Clone`. Without
    /// `move` it borrows, and then any value will do.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error, TransactionOptions};
    ///
    /// #[derive(Table)]
    /// #[table(name = "seats")]
    /// struct Seat {
    ///     id: i32,
    ///     taken: bool,
    /// }
    ///
    /// /// Takes a seat while fewer than 100 are taken, also when others do the
    /// /// same at this moment.
    /// async fn take(db: &Database, id: i32) -> Result<bool, Error> {
    ///     let options = TransactionOptions::serializable();
    ///     db.transaction_with_retries(options, 5, async |tx| {
    ///         if tx.count(seats).where_(eq(seats.taken, true)).await? >= 100 {
    ///             return Ok(false);
    ///         }
    ///         let seat = tx.update(seats).set(seats.taken, true);
    ///         Ok(seat.where_(eq(seats.id, id)).await? == 1)
    ///     })
    ///     .await
    /// }
    /// ```
    ///
    /// Before the next run it waits, for 1 ms at first and then twice as long each
    /// time, up to 100 ms, and up to a quarter more at random. It holds no
    /// connection while it waits. The pause needs tokio's timer, which
    /// `#[tokio::main]` turns on: a runtime of your own needs `enable_time`.
    ///
    /// When `work` handles a conflict itself, in a nested transaction, and then
    /// returns `Err` for another reason, it runs again too. With a snapshot of
    /// another transaction, as in
    /// [`repeatable_read_from`](TransactionOptions::repeatable_read_from), each run
    /// sees the same old data, so a retry seldom helps.
    ///
    /// # Panics
    ///
    /// When it has to wait in a tokio runtime without a timer.
    pub async fn transaction_with_retries<T, E>(
        &self,
        options: TransactionOptions,
        max_retries: u32,
        work: impl AsyncFnOnce(&mut Transaction) -> Result<T, E> + Clone,
    ) -> Result<T, E>
    where
        E: From<Error>,
    {
        for retry in 1..=max_retries {
            match self.run_once(options.clone(), work.clone()).await {
                Ok(value) => return Ok(value),
                Err(failed) if failed.by_conflict => sleep(pause_before(retry)).await,
                Err(failed) => return Err(failed.error),
            }
        }
        // The last run returns its error, also that of a conflict.
        self.transaction_with(options, work).await
    }
}

/// Why a transaction saved nothing, or why nobody knows whether it did.
pub(crate) struct FailedTransaction<E> {
    pub(crate) error: E,
    /// Whether it saved nothing because of a conflict with another transaction.
    pub(crate) by_conflict: bool,
}

/// `begin` or `commit` failed.
impl<E: From<Error>> From<Error> for FailedTransaction<E> {
    fn from(error: Error) -> Self {
        Self {
            by_conflict: error.is_conflict(),
            error: error.into(),
        }
    }
}

/// How long to wait before the `retry`-th retry, from 1. The random part keeps two
/// transactions that conflicted from meeting again.
fn pause_before(retry: u32) -> Duration {
    let doubled = FIRST_PAUSE.saturating_mul(2_u32.saturating_pow(retry - 1));
    let pause = doubled.min(LONGEST_PAUSE);
    // Each `RandomState` has other keys, so this needs no crate for random numbers.
    let percent = RandomState::new().hash_one(()) % 26;
    pause + pause.mul_f64(percent as f64 / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pause_doubles_up_to_a_limit() {
        for (retry, milliseconds) in [(1, 1), (2, 2), (3, 4), (7, 64), (8, 100), (u32::MAX, 100)] {
            let shortest = Duration::from_millis(milliseconds);
            let pause = pause_before(retry);
            assert!(
                pause >= shortest && pause <= shortest.mul_f64(1.25),
                "{pause:?} before retry {retry}"
            );
        }
    }

    #[test]
    fn a_part_of_the_pause_is_random() {
        let first = pause_before(8);
        assert!((0..100).any(|_| pause_before(8) != first));
    }
}
