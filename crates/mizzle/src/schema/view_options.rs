//! [`ViewOptions`] and [`StorageParameters`]: what Drizzle's `.with({ .. })` takes for a
//! view and for a materialized view (`drizzle-orm/src/pg-core/view.ts:18`, `:186`).

/// The options of a [`View`](crate::View), for [`View::with`](crate::View::with). An option
/// that is `None` has the default of Postgres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ViewOptions {
    /// Refuses an insert or an update through the view whose row the view would not show.
    /// mizzle does not write to views, so this is for other clients. Postgres refuses it for
    /// a view that cannot be written to, for example one with a join.
    pub check_option: Option<CheckOption>,
    /// Runs the conditions of the view before those of a query that reads it, so that a
    /// function in the query never sees a row that the view hides. Set it on a view that
    /// hides rows from somebody. It can make queries slower.
    pub security_barrier: Option<bool>,
    /// Reads the tables with the permissions of the user who runs the query, and not with
    /// those of the owner of the view. Row level security follows the same user.
    pub security_invoker: Option<bool>,
}

/// Which conditions [`ViewOptions::check_option`] checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOption {
    /// Those of the view, and those of a view under it that has a check option itself.
    Local,
    /// Those of the view and of every view under it.
    Cascaded,
}

/// How Postgres stores and vacuums a [`MaterializedView`](crate::MaterializedView), for
/// [`MaterializedView::with`](crate::MaterializedView::with). A parameter that is `None` has
/// the default of Postgres.
///
/// The [documentation of Postgres][postgres] has the allowed values. Postgres refuses a
/// migration with another one.
///
/// [postgres]: https://www.postgresql.org/docs/current/sql-createtable.html#SQL-CREATETABLE-STORAGE-PARAMETERS
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StorageParameters {
    /// How full Postgres makes each page, in percent.
    pub fillfactor: Option<i32>,
    /// The length of a row in bytes from which Postgres stores long values elsewhere.
    pub toast_tuple_target: Option<i32>,
    /// How many workers a parallel scan of the view gets.
    pub parallel_workers: Option<i32>,
    /// Whether autovacuum cleans the view.
    pub autovacuum_enabled: Option<bool>,
    /// Whether a vacuum cleans the indexes of the view too.
    pub vacuum_index_cleanup: Option<VacuumIndexCleanup>,
    /// Whether a vacuum gives empty pages at the end back to the operating system.
    pub vacuum_truncate: Option<bool>,
    /// How many dead rows start an autovacuum, in addition to the scale factor.
    pub autovacuum_vacuum_threshold: Option<i32>,
    /// Which part of the rows has to be dead before an autovacuum, such as `0.2`.
    pub autovacuum_vacuum_scale_factor: Option<f64>,
    /// How long autovacuum sleeps when it reached its cost limit, in milliseconds.
    pub autovacuum_vacuum_cost_delay: Option<f64>,
    /// The cost after which autovacuum sleeps.
    pub autovacuum_vacuum_cost_limit: Option<i32>,
    /// The age in transactions from which a vacuum freezes a row.
    pub autovacuum_freeze_min_age: Option<i32>,
    /// The age in transactions at which autovacuum runs to freeze rows, also when it is off.
    pub autovacuum_freeze_max_age: Option<i32>,
    /// The age in transactions from which a vacuum reads the whole view.
    pub autovacuum_freeze_table_age: Option<i32>,
    /// `autovacuum_freeze_min_age` for multixacts, the ids of row locks that several
    /// transactions share.
    pub autovacuum_multixact_freeze_min_age: Option<i32>,
    /// `autovacuum_freeze_max_age` for multixacts.
    pub autovacuum_multixact_freeze_max_age: Option<i32>,
    /// `autovacuum_freeze_table_age` for multixacts.
    pub autovacuum_multixact_freeze_table_age: Option<i32>,
    /// Logs each autovacuum that takes at least this many milliseconds. `-1` logs none.
    pub log_autovacuum_min_duration: Option<i32>,
    /// Whether logical decoding can read the view as if it were a catalog table.
    pub user_catalog_table: Option<bool>,
}

/// When a vacuum cleans the indexes, for [`StorageParameters::vacuum_index_cleanup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VacuumIndexCleanup {
    /// When there are enough dead rows.
    Auto,
    /// Never.
    Off,
    /// Always.
    On,
}
