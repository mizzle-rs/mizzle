//! [`TransactionOptions`]: how a transaction sees the writes of others, and
//! what it may do.

use mizzle::sql;

/// The options of a transaction, for
/// [`Database::begin_with`](crate::Database::begin_with),
/// [`Database::transaction_with`](crate::Database::transaction_with) and
/// [`Database::transaction_with_retries`](crate::Database::transaction_with_retries).
///
/// Start with the isolation level, then add the other options. Whatever you
/// leave out keeps the default of the connection, which in Postgres is a
/// `read committed`, `read write` transaction.
///
/// With `repeatable read` and `serializable`, Postgres can abort a transaction
/// because another one changed the same data. Any query or the commit then fails,
/// and nothing is saved. Use
/// [`transaction_with_retries`](crate::Database::transaction_with_retries), which
/// runs it again. A transaction from `begin_with` you run again yourself, when
/// [`Error::is_conflict`](crate::Error::is_conflict) says so.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[must_use = "options do nothing until a transaction begins with them"]
pub struct TransactionOptions {
    isolation_level: Option<&'static str>,
    access_mode: Option<&'static str>,
    deferrable: Option<bool>,
    /// Set only together with an isolation level that can use it.
    snapshot: Option<String>,
}

impl TransactionOptions {
    /// Options with the isolation level of the connection.
    pub fn new() -> Self {
        Self::default()
    }

    /// `isolation level read uncommitted`, which Postgres treats as
    /// [`read_committed`](Self::read_committed).
    pub fn read_uncommitted() -> Self {
        Self::with_isolation_level("read uncommitted")
    }

    /// `isolation level read committed`: each query sees what was committed
    /// before it began, so two queries can see different data.
    pub fn read_committed() -> Self {
        Self::with_isolation_level("read committed")
    }

    /// `isolation level repeatable read`: every query sees the data as it was
    /// at the first one.
    pub fn repeatable_read() -> Self {
        Self::with_isolation_level("repeatable read")
    }

    /// `isolation level serializable`: the result is as if the serializable
    /// transactions had run one after another.
    pub fn serializable() -> Self {
        Self::with_isolation_level("serializable")
    }

    /// [`repeatable_read`](Self::repeatable_read) that sees the same data as
    /// another transaction, Drizzle's option `snapshot`.
    ///
    /// The other transaction exports the snapshot with `pg_export_snapshot()`,
    /// and must still be open when this one begins.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    /// use mizzle_postgres::{Database, Error, Transaction, TransactionOptions};
    ///
    /// /// Two transactions that read the same data on two connections.
    /// async fn begin_two(db: &Database) -> Result<(Transaction, Transaction), Error> {
    ///     let first = db.begin_with(TransactionOptions::repeatable_read()).await?;
    ///     let export = sql!("select pg_export_snapshot()");
    ///     let (snapshot,): (String,) = first.execute(export).rows().one().await?;
    ///
    ///     let same_data = TransactionOptions::repeatable_read_from(snapshot);
    ///     let second = db.begin_with(same_data).await?;
    ///     Ok((first, second))
    /// }
    /// ```
    pub fn repeatable_read_from(snapshot: impl Into<String>) -> Self {
        Self {
            snapshot: Some(snapshot.into()),
            ..Self::repeatable_read()
        }
    }

    /// [`serializable`](Self::serializable) that sees the same data as another
    /// transaction, as [`repeatable_read_from`](Self::repeatable_read_from)
    /// does. Postgres requires that the other one is serializable too. When the
    /// other one is read-only, this one must be as well.
    pub fn serializable_from(snapshot: impl Into<String>) -> Self {
        Self {
            snapshot: Some(snapshot.into()),
            ..Self::serializable()
        }
    }

    /// `read only`: Postgres refuses writes, except to temporary tables.
    pub fn read_only(mut self) -> Self {
        self.access_mode = Some("read only");
        self
    }

    /// `read write`, for a connection whose default is `read only`.
    pub fn read_write(mut self) -> Self {
        self.access_mode = Some("read write");
        self
    }

    /// `deferrable`: the first query may wait, and after that the transaction
    /// can neither fail because of a conflict nor cause one. It has an effect
    /// only on a `serializable`, `read only` transaction, such as a long report.
    pub fn deferrable(mut self) -> Self {
        self.deferrable = Some(true);
        self
    }

    /// `not deferrable`, for a connection whose default is `deferrable`.
    pub fn not_deferrable(mut self) -> Self {
        self.deferrable = Some(false);
        self
    }

    fn with_isolation_level(level: &'static str) -> Self {
        Self {
            isolation_level: Some(level),
            ..Self::default()
        }
    }

    /// The SQL that begins a transaction with these options.
    pub(crate) fn begin_sql(&self) -> String {
        let mut begin = "begin".to_owned();
        if let Some(level) = self.isolation_level {
            begin.push_str(" isolation level ");
            begin.push_str(level);
        }
        if let Some(access_mode) = self.access_mode {
            begin.push(' ');
            begin.push_str(access_mode);
        }
        match self.deferrable {
            Some(true) => begin.push_str(" deferrable"),
            Some(false) => begin.push_str(" not deferrable"),
            None => {}
        }
        if let Some(snapshot) = &self.snapshot {
            // Postgres takes no parameter here, so the id is an escaped literal.
            let set_snapshot = sql!("; set transaction snapshot {}", snapshot.as_str());
            begin.push_str(&set_snapshot.inline_params().to_sql().0);
        }
        begin
    }
}
