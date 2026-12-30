//! [`RowLock`]: which rows a select locks and how, Drizzle's
//! `.for(strength, config)`
//! (`drizzle-orm/src/pg-core/query-builders/select.ts:1084`), rendered as a
//! `for update` clause by [`Select::for_`](crate::Select::for_).

use core::marker::PhantomData;

use crate::table_info::check_name_is_unique;
use crate::type_rules::{InScope, NeverWaits, Waits};
use crate::{FromSet, Sql, Table, TableInfo};

/// A lock on the rows that a query from the FROM set `S` returns, for
/// [`Select::for_`](crate::Select::for_).
///
/// Start with the strength. From the strongest to the weakest:
/// [`update`](Self::update), [`no_key_update`](Self::no_key_update),
/// [`share`](Self::share), [`key_share`](Self::key_share).
///
/// A query waits when another transaction holds a conflicting lock on a row.
/// [`no_wait`](Self::no_wait) makes it fail instead, and
/// [`skip_locked`](Self::skip_locked) leaves such rows out. Only one of the
/// two can be called: each turns `W` from [`Waits`] into [`NeverWaits`].
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "outbox")]
/// struct OutboxRow {
///     id: i64,
///     event: String,
/// }
///
/// /// The oldest events that no other relay is sending. The rows stay locked
/// /// until the transaction `tx` ends.
/// async fn claim<D: Session>(tx: &D) -> Result<Vec<OutboxRow>, D::Error> {
///     tx.select(())
///         .from(outbox)
///         .order_by(outbox.id)
///         .limit(100)
///         .for_(RowLock::update().skip_locked())
///         .all()
///         .await
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a lock does nothing until it is passed to `for_`"]
pub struct RowLock<S, W = Waits> {
    strength: &'static str,
    /// The names after `of`. Without any, the lock is on every table.
    tables: Vec<&'static str>,
    /// ` nowait`, ` skip locked`, or empty to wait.
    when_locked: &'static str,
    types: PhantomData<fn() -> (S, W)>,
}

impl<S> RowLock<S> {
    /// `for update`: for rows that this transaction will update or delete. No
    /// other transaction can change or lock them until it ends.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).for_(RowLock::update()).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" for update"#);
    /// ```
    pub fn update() -> Self {
        Self::new("update")
    }

    /// `for no key update`: like [`update`](Self::update), but other
    /// transactions can still insert rows with a foreign key to these. For
    /// updates that leave the key columns alone.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).for_(RowLock::no_key_update()).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" for no key update"#);
    /// ```
    pub fn no_key_update() -> Self {
        Self::new("no key update")
    }

    /// `for share`: no other transaction can change the rows, but several can
    /// hold this lock.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).for_(RowLock::share()).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" for share"#);
    /// ```
    pub fn share() -> Self {
        Self::new("share")
    }

    /// `for key share`: no other transaction can delete the rows or change
    /// their keys. Other changes are allowed.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).for_(RowLock::key_share()).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" for key share"#);
    /// ```
    pub fn key_share() -> Self {
        Self::new("key share")
    }

    fn new(strength: &'static str) -> Self {
        Self {
            strength,
            tables: Vec::new(),
            when_locked: "",
            types: PhantomData,
        }
    }

    /// `nowait`: the query fails when a row is locked, with the Postgres
    /// error `lock_not_available` (`55P03`).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).for_(RowLock::update().no_wait()).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" for update nowait"#);
    /// ```
    pub fn no_wait(self) -> RowLock<S, NeverWaits> {
        self.when_locked(" nowait")
    }

    /// `skip locked`: the query leaves out the rows that are locked. For
    /// tables used as a queue, because the result does not hold every
    /// matching row.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(()).from(users).for_(RowLock::update().skip_locked()).to_sql();
    /// assert_eq!(sql, r#"select "id" from "users" for update skip locked"#);
    /// ```
    pub fn skip_locked(self) -> RowLock<S, NeverWaits> {
        self.when_locked(" skip locked")
    }

    fn when_locked(self, when_locked: &'static str) -> RowLock<S, NeverWaits> {
        RowLock {
            strength: self.strength,
            tables: self.tables,
            when_locked,
            types: PhantomData,
        }
    }
}

impl<S: FromSet, W> RowLock<S, W> {
    /// `of table`: locks only the rows of this table. Call it again for each
    /// further table. Without it, the rows of every table are locked.
    ///
    /// Postgres cannot lock a table that an outer join can leave without a
    /// row, so a query with a `left_join` needs `of`:
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     city_id: Option<i32>,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "cities")]
    /// struct City {
    ///     id: i32,
    /// }
    ///
    /// let (sql, _) = select(())
    ///     .from(users)
    ///     .left_join(cities, eq(users.city_id, cities.id))
    ///     .for_(RowLock::update().of(users))
    ///     .to_sql();
    /// assert!(sql.ends_with(r#" for update of "users""#));
    /// ```
    ///
    /// The table must be in the query, and no other table there can have the
    /// same name, not even in another schema, because `of` takes no schema.
    /// Give one of the two an [alias](crate::Alias), or the build fails
    /// (`cargo build`, not `cargo check`).
    pub fn of<T: Table + InScope<S, I>, I>(mut self, _table: T) -> Self {
        const { check_name_is_unique::<S, T>() };
        let (_, name) = TableInfo::of::<T>().qualifier();
        self.tables.push(name);
        self
    }

    /// The clause, starting with a space: ` for update of "users" nowait`.
    pub(crate) fn into_sql(self) -> Sql {
        let mut sql = Sql::default();
        sql.push_text(" for ");
        sql.push_text(self.strength);
        for (index, table) in self.tables.into_iter().enumerate() {
            sql.push_text(if index == 0 { " of " } else { ", " });
            sql.push_identifier(table);
        }
        sql.push_text(self.when_locked);
        sql
    }
}
