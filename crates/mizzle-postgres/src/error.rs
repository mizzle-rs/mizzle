//! [`Error`]: why a query on [`Database`](crate::Database) failed, and
//! [`PostgresError`]: the failures while running it, with its SQL.

use std::error::Error as _;

use deadpool_postgres::PoolError;
use mizzle::{DecodeError, QueryError};
use thiserror::Error;
use tokio_postgres::error::{DbError, SqlState};

/// Why a query failed: while getting a connection from the pool, in
/// tokio-postgres or Postgres, while decoding a row into its struct, or in a
/// check of the query builder.
///
/// ```no_run
/// use mizzle::prelude::*;
/// use mizzle_postgres::{Database, Error};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// async fn count_users(db: &Database) -> usize {
///     match db.select(()).from(users).all().await {
///         Ok(rows) => rows.len(),
///         Err(Error::Pool(error)) => panic!("no connection: {error}"),
///         Err(Error::Postgres(error)) => panic!("query failed: {error}"),
///         Err(Error::Decode(error)) => panic!("column {} does not fit: {error}", error.column()),
///         Err(Error::Query(error)) => panic!("query check failed: {error}"),
///         Err(error) => panic!("{error}"),
///     }
/// }
/// ```
///
/// To find out which constraint a write broke, ask
/// [`is_unique_violation`](Self::is_unique_violation),
/// [`is_foreign_key_violation`](Self::is_foreign_key_violation) or
/// [`is_check_violation`](Self::is_check_violation). [`is_conflict`](Self::is_conflict)
/// says whether to run a transaction again.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The pool gave no connection: connecting failed, the wait timed out, or
    /// the pool is closed.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// Running the query failed: the connection broke, Postgres rejected the
    /// SQL, or a parameter's Rust type does not match the Postgres type.
    #[error(transparent)]
    Postgres(#[from] PostgresError),
    /// A result row did not decode into its struct, or the query lacks a column
    /// that the struct reads by name. In the second case it did not run.
    #[error(transparent)]
    Decode(#[from] DecodeError),
    /// The query was refused before it ran, such as a delete with an empty
    /// condition or a query that returns too few columns, or it returned a number
    /// of rows that `one` or `optional` does not allow. In the second case it ran,
    /// and a write is not undone.
    #[error(transparent)]
    Query(#[from] QueryError),
}

impl Error {
    /// Whether a write failed because its value is taken: `constraint` is the
    /// name of a primary key, a unique constraint or a unique index.
    ///
    /// Without a name of your own, Postgres calls them `users_pkey` and
    /// `users_email_key`. Only the name is compared, not the table.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error};
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     email: String,
    /// }
    ///
    /// /// Returns whether the email address was still free.
    /// async fn sign_up(db: &Database, user: &User) -> Result<bool, Error> {
    ///     match db.insert(users).values(user).await {
    ///         Ok(_) => Ok(true),
    ///         Err(error) if error.is_unique_violation("users_email_key") => Ok(false),
    ///         Err(error) => Err(error),
    ///     }
    /// }
    /// ```
    ///
    /// In a transaction, Postgres refuses every query after a failed one. To
    /// go on after a violation, run the write in a nested
    /// [`transaction`](crate::Transaction::transaction).
    #[must_use]
    pub fn is_unique_violation(&self, constraint: &str) -> bool {
        self.broken_constraint(&[SqlState::UNIQUE_VIOLATION]) == Some(constraint)
    }

    /// Whether a write failed because of the foreign key `constraint`: the row
    /// it points to does not exist, or a row that you delete or change is still
    /// in use.
    ///
    /// Without a name of your own, Postgres calls it `orders_user_id_fkey`,
    /// after the table and column that point to the other table. A deferred
    /// foreign key fails the [`commit`](crate::Transaction::commit), not the
    /// write.
    ///
    /// ```no_run
    /// # use mizzle_postgres::Error;
    /// fn message(error: &Error) -> &'static str {
    ///     if error.is_foreign_key_violation("orders_user_id_fkey") {
    ///         "this user still has orders"
    ///     } else {
    ///         "something went wrong"
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn is_foreign_key_violation(&self, constraint: &str) -> bool {
        // Postgres 18 and later use the second code for `on delete restrict`.
        let codes = [
            SqlState::FOREIGN_KEY_VIOLATION,
            SqlState::RESTRICT_VIOLATION,
        ];
        self.broken_constraint(&codes) == Some(constraint)
    }

    /// Whether a write failed because a value breaks the rule of the `check`
    /// named `constraint`, of a table or of a domain.
    ///
    /// Without a name of your own, Postgres calls the check of one column
    /// `users_age_check`.
    ///
    /// ```no_run
    /// # use mizzle_postgres::Error;
    /// fn is_too_young(error: &Error) -> bool {
    ///     error.is_check_violation("users_age_check")
    /// }
    /// ```
    #[must_use]
    pub fn is_check_violation(&self, constraint: &str) -> bool {
        self.broken_constraint(&[SqlState::CHECK_VIOLATION]) == Some(constraint)
    }

    /// The name of the constraint, when Postgres reported one of `codes`.
    fn broken_constraint(&self, codes: &[SqlState]) -> Option<&str> {
        let Self::Postgres(error) = self else {
            return None;
        };
        let db_error = error.as_db_error()?;
        if !codes.contains(db_error.code()) {
            return None;
        }
        db_error.constraint()
    }

    /// Whether Postgres gave up the transaction because of a conflict with another
    /// one: a serialization failure or a deadlock. Nothing was saved, and running
    /// the transaction again, from its first query on, can help.
    ///
    /// [`transaction_with_retries`](crate::Database::transaction_with_retries)
    /// does that by itself. Use this method for a transaction from
    /// [`begin`](crate::Database::begin):
    ///
    /// ```no_run
    /// use mizzle_postgres::{Database, Error};
    ///
    /// /// Tries a second time when another transaction was in the way.
    /// async fn place_order(db: &Database) -> Result<(), Error> {
    ///     match place_order_once(db).await {
    ///         Err(error) if error.is_conflict() => place_order_once(db).await,
    ///         result => result,
    ///     }
    /// }
    ///
    /// async fn place_order_once(db: &Database) -> Result<(), Error> {
    ///     let tx = db.begin().await?;
    ///     // The queries.
    ///     tx.commit().await
    /// }
    /// ```
    #[must_use]
    pub fn is_conflict(&self) -> bool {
        matches!(self, Self::Postgres(error) if error.is_conflict())
    }
}

/// A query that failed in Postgres or tokio-postgres, with its SQL.
///
/// The message is Postgres's message and the SQL:
///
/// ```text
/// duplicate key value violates unique constraint "users_email_key" (failed query: insert into "users" ("id", "email") values ($1, $2))
/// ```
///
/// It leaves out the parameters and Postgres's `DETAIL` line, because both
/// contain row values, such as an email address. Two ways to print the error
/// do include `DETAIL`: its `Debug` form, and its
/// [`source`](std::error::Error::source), which is the whole
/// [`tokio_postgres::Error`]. Postgres's message itself can quote a value that
/// it could not read, such as an unknown enum label.
///
/// For a broken constraint, [`enum@Error`] has methods such as
/// [`is_unique_violation`](Error::is_unique_violation). Any other error has a
/// code to match on:
///
/// ```no_run
/// use mizzle_postgres::Error;
/// use mizzle_postgres::tokio_postgres::error::SqlState;
///
/// /// Whether Postgres stopped the query, for example at `statement_timeout`.
/// fn was_stopped(error: &Error) -> bool {
///     matches!(error, Error::Postgres(error)
///         if error.code() == Some(&SqlState::QUERY_CANCELED))
/// }
/// ```
#[derive(Debug, Error)]
#[error("{} (failed query: {sql})", problem(.source))]
pub struct PostgresError {
    sql: String,
    source: tokio_postgres::Error,
}

impl PostgresError {
    pub(crate) fn new(sql: &str, source: tokio_postgres::Error) -> Self {
        Self {
            sql: sql.to_owned(),
            source,
        }
    }

    /// The SQL that failed, with `$1`, `$2` and so on for its parameters.
    ///
    /// ```no_run
    /// # use mizzle_postgres::Error;
    /// fn report(error: &Error) {
    ///     if let Error::Postgres(error) = error {
    ///         eprintln!("code {:?} from `{}`", error.code(), error.sql());
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn sql(&self) -> &str {
        &self.sql
    }

    /// Postgres's error code, or `None` when the error did not come from
    /// Postgres. The example on [`PostgresError`] matches on it.
    #[must_use]
    pub fn code(&self) -> Option<&SqlState> {
        self.source.code()
    }

    /// Everything Postgres said about the error, such as the column, the
    /// `DETAIL` and the `HINT`, or `None` when the error did not come from
    /// Postgres.
    ///
    /// ```no_run
    /// # use mizzle_postgres::PostgresError;
    /// /// The column that a `not null` error is about.
    /// fn column(error: &PostgresError) -> Option<&str> {
    ///     error.as_db_error()?.column()
    /// }
    /// ```
    #[must_use]
    pub fn as_db_error(&self) -> Option<&DbError> {
        self.source.as_db_error()
    }

    /// See [`Error::is_conflict`].
    pub(crate) fn is_conflict(&self) -> bool {
        let codes = [
            SqlState::T_R_SERIALIZATION_FAILURE,
            SqlState::T_R_DEADLOCK_DETECTED,
        ];
        self.code().is_some_and(|code| codes.contains(code))
    }
}

/// What went wrong. tokio-postgres's own message is only `db error` for an
/// error from Postgres, and leaves out the cause of any other.
fn problem(error: &tokio_postgres::Error) -> String {
    if let Some(db_error) = error.as_db_error() {
        return db_error.message().to_owned();
    }
    match error.source() {
        Some(cause) => format!("{error}: {cause}"),
        None => error.to_string(),
    }
}
