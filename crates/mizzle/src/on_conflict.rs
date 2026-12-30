//! What an insert does when a row conflicts with an existing one:
//! [`DoNothing`] and [`DoUpdate`], Drizzle's `onConflictDoNothing` and
//! `onConflictDoUpdate` configs, with [`excluded`] for the row that was not
//! inserted, rendered as an `on conflict` clause by
//! [`Insert::on_conflict_do_nothing`](crate::Insert::on_conflict_do_nothing)
//! and [`Insert::on_conflict_do_update`](crate::Insert::on_conflict_do_update).

use core::marker::PhantomData;

use crate::cell::RowCells;
use crate::sql::SqlWriter;
use crate::type_rules::{ColumnValue, Settable};
use crate::write_condition::WriteCondition;
use crate::{Column, Condition, Expr, PartialRow, Sql, Table};

/// The key of a unique index or constraint of table `T`, as
/// [`DoNothing::target`] and [`DoUpdate::target`] take it: a column, an
/// [`Expr`] for an index on an expression, or a tuple of 1 to 12 of these for
/// a composite key.
///
/// Nothing else gives the type of a [`sql!`](crate::sql!) here, so name it:
/// `sql!(String, "lower({})", users.email)`. Postgres looks for an index on the
/// same expression. As in [`DoNothing::target_where`], a value in it must be
/// inlined with [`inline_params`](Expr::inline_params), or the index stops
/// matching after five runs. A [placeholder](crate::Placeholder) cannot be
/// inlined, so do not use one here.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     email: String,
///     name: String,
/// }
///
/// // For `create unique index on users (lower(email))`.
/// let rename = DoUpdate::target(sql!(String, "lower({})", users.email))
///     .set(users.name, excluded(users.name));
/// let row = User { email: "John@example.com".to_owned(), name: "John".to_owned() };
/// let (sql, _) = insert(users).values(&row).on_conflict_do_update(rename).to_sql();
/// assert!(sql.ends_with(
///     r#"on conflict ((lower("users"."email"))) do update set "name" = excluded."name""#
/// ));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a conflict target of `{T}`",
    label = "expected a column of the inserted table, a `sql!` expression, or a tuple of 1 to 12 of these"
)]
pub trait ConflictTarget<T> {
    /// Appends the columns and expressions to `list`, separated by `,` from
    /// each other and from those already in it.
    fn append_to(self, list: &mut Sql);
}

impl<T, V, K> ConflictTarget<T> for Column<T, V, K> {
    fn append_to(self, list: &mut Sql) {
        push_separator(list);
        list.push_identifier(self.name());
    }
}

impl<T, V> ConflictTarget<T> for Expr<V, T> {
    fn append_to(self, list: &mut Sql) {
        push_separator(list);
        // Postgres needs the parentheses around anything but a function call.
        // An empty expression leaves `()`, which Postgres rejects: without a
        // target, any conflict would count.
        list.push_text("(");
        list.append(self.into_sql().unwrap_or_default());
        list.push_text(")");
    }
}

/// Appends `,` without a space, as Drizzle joins the target's columns.
fn push_separator(list: &mut Sql) {
    if !list.is_empty() {
        list.push_text(",");
    }
}

// `ConflictTarget` for tuples of 1 to 12 columns or expressions. Each element
// is `index Key`.
macro_rules! tuple_conflict_target {
    ($($index:tt $key:ident),+) => {
        impl<T, $($key: ConflictTarget<T>),+> ConflictTarget<T> for ($($key,)+) {
            fn append_to(self, list: &mut Sql) {
                $(self.$index.append_to(list);)+
            }
        }
    };
}

tuple_conflict_target!(0 K0);
tuple_conflict_target!(0 K0, 1 K1);
tuple_conflict_target!(0 K0, 1 K1, 2 K2);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8, 9 K9);
tuple_conflict_target!(0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8, 9 K9, 10 K10);
tuple_conflict_target!(
    0 K0, 1 K1, 2 K2, 3 K3, 4 K4, 5 K5, 6 K6, 7 K7, 8 K8, 9 K9, 10 K10, 11 K11
);

/// Skip the rows that conflict: `on conflict do nothing`.
///
/// Without a target, any unique index or constraint counts. With one, only
/// that one does, and [`target_where`](Self::target_where) picks a partial
/// unique index.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// let john = User { id: 1, name: "John".to_owned() };
/// let (sql, _) = insert(users)
///     .values(&john)
///     .on_conflict_do_nothing(DoNothing::target(users.id))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"insert into "users" ("id", "name") values ($1, $2) on conflict ("id") do nothing"#
/// );
/// ```
#[derive(Debug, Clone)]
#[must_use = "a conflict action does nothing until it is passed to `on_conflict_do_nothing`"]
pub struct DoNothing<T> {
    clause: OnConflict,
    table: PhantomData<fn() -> T>,
}

impl<T: Table> DoNothing<T> {
    /// Skips a row that conflicts on any unique index or constraint:
    /// `on conflict do nothing`.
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
    /// let (sql, _) = insert(users)
    ///     .values(&User { id: 1 })
    ///     .on_conflict_do_nothing(DoNothing::any())
    ///     .to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("id") values ($1) on conflict do nothing"#);
    /// ```
    pub fn any() -> Self {
        Self {
            clause: OnConflict::new(None, None),
            table: PhantomData,
        }
    }

    /// Skips a row that conflicts on the unique index or constraint over
    /// `key`: a column, an expression, or a tuple of them
    /// ([`ConflictTarget`]).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "memberships")]
    /// struct Membership {
    ///     user_id: i32,
    ///     group_id: i32,
    /// }
    ///
    /// let row = Membership { user_id: 1, group_id: 2 };
    /// let (sql, _) = insert(memberships)
    ///     .values(&row)
    ///     .on_conflict_do_nothing(DoNothing::target((memberships.user_id, memberships.group_id)))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "memberships" ("user_id", "group_id") values ($1, $2) on conflict ("user_id","group_id") do nothing"#
    /// );
    /// ```
    pub fn target(key: impl ConflictTarget<T>) -> Self {
        Self {
            clause: OnConflict::new(Some(target_sql(key)), None),
            table: PhantomData,
        }
    }

    /// Picks a partial unique index: the condition must imply the index's
    /// `where`, Drizzle's `where` of `onConflictDoNothing`. Ignored without
    /// a target, as in Drizzle.
    ///
    /// Postgres matches the condition against the index when it plans the
    /// statement. A value in it is a `$n` parameter, which stops matching
    /// once Postgres switches the cached statement to a generic plan (after
    /// five runs), so call [`inline_params`](crate::Expr::inline_params) on a
    /// condition with a value: `eq(accounts.status, "active").inline_params()`.
    /// A [placeholder](crate::Placeholder) stays a parameter even then, so in a
    /// prepared query write the value itself.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "accounts")]
    /// struct Account {
    ///     id: i32,
    ///     email: String,
    ///     version: i32,
    ///     archived_version: i32,
    /// }
    ///
    /// let conflict = DoNothing::target(accounts.email)
    ///     .target_where(gt(accounts.version, accounts.archived_version));
    /// let (sql, _) = insert(accounts)
    ///     .values(&PartialRow::new(accounts).set(accounts.email, "john@example.com"))
    ///     .on_conflict_do_nothing(conflict)
    ///     .to_sql();
    /// assert!(sql.ends_with(
    ///     r#"on conflict ("email") where "accounts"."version" > "accounts"."archived_version" do nothing"#
    /// ));
    /// ```
    pub fn target_where(mut self, condition: Condition<T>) -> Self {
        self.clause.target_where = condition.into_sql();
        self
    }

    pub(crate) fn into_clause(self) -> OnConflict {
        self.clause
    }
}

/// Update the existing row instead: `on conflict (..) do update set ..`.
/// Drizzle's `onConflictDoUpdate({ target, set, targetWhere, setWhere })`.
///
/// Postgres needs a target, so this starts from [`DoUpdate::target`]. Each
/// [`set`](Self::set) writes one column, as
/// [`PartialRow::set`](crate::PartialRow::set) does. At least one column
/// must be set: with none the SQL ends after `set`, and Postgres rejects it.
/// A column with an
/// [`on_update_fn`](derive@crate::Table#values-from-a-function) that is not set
/// gets the value of its function, as in an update.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// let john = User { id: 1, name: "John".to_owned() };
/// let (sql, params) = insert(users)
///     .values(&john)
///     .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, "John1"))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"insert into "users" ("id", "name") values ($1, $2) on conflict ("id") do update set "name" = $3"#
/// );
/// assert_eq!(params[2], Value::Text("John1".to_owned()));
/// ```
#[derive(Debug, Clone)]
#[must_use = "a conflict action does nothing until it is passed to `on_conflict_do_update`"]
pub struct DoUpdate<T> {
    target: Sql,
    target_where: Option<Sql>,
    set: PartialRow<T>,
    set_where: WriteCondition,
}

impl<T: Table> DoUpdate<T> {
    /// Updates the row that conflicts on the unique index or constraint
    /// over `key`: a column, an expression, or a tuple of them
    /// ([`ConflictTarget`]). Follow it with [`set`](Self::set).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// let update: DoUpdate<UserTable> = DoUpdate::target(users.id).set(users.name, "John");
    /// ```
    pub fn target(key: impl ConflictTarget<T>) -> Self {
        Self {
            target: target_sql(key),
            target_where: None,
            set: PartialRow::empty(),
            set_where: WriteCondition::EveryRow,
        }
    }

    /// Picks a partial unique index, as [`DoNothing::target_where`] does,
    /// with the same advice: inline the values of the condition.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "accounts")]
    /// struct Account {
    ///     email: String,
    ///     version: i32,
    ///     archived_version: i32,
    /// }
    ///
    /// let update = DoUpdate::target(accounts.email)
    ///     .target_where(gt(accounts.version, accounts.archived_version))
    ///     .set(accounts.version, 1);
    /// let row = PartialRow::new(accounts).set(accounts.email, "john@example.com");
    /// let (sql, _) = insert(accounts).values(&row).on_conflict_do_update(update).to_sql();
    /// assert!(sql.ends_with(
    ///     r#"on conflict ("email") where "accounts"."version" > "accounts"."archived_version" do update set "version" = $2"#
    /// ));
    /// ```
    pub fn target_where(mut self, condition: Condition<T>) -> Self {
        self.target_where = condition.into_sql();
        self
    }

    /// Sets `column` of the existing row to `value`, by the same rules as
    /// [`PartialRow::set`](crate::PartialRow::set). [`excluded`] takes the
    /// value from the row that was not inserted, and the table's columns in
    /// a [`sql!`](crate::sql!) are those of the existing row. The `set` list
    /// renders in the table's column order, whatever order the calls come
    /// in.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    ///     note: Option<String>,
    /// }
    ///
    /// let update = DoUpdate::target(users.id)
    ///     .set(users.note, None)
    ///     .set(users.name, "John");
    /// let row = PartialRow::new(users).set(users.name, "John");
    /// let (sql, _) = insert(users).values(&row).on_conflict_do_update(update).to_sql();
    /// assert!(sql.ends_with(r#"do update set "name" = $2, "note" = $3"#));
    /// ```
    pub fn set<V, K: Settable>(
        mut self,
        column: Column<T, V, K>,
        value: impl ColumnValue<V, T>,
    ) -> Self {
        self.set = self.set.set(column, value);
        self
    }

    /// Updates the existing row only when `condition` holds for it:
    /// `do update set .. where ..`, Drizzle's `setWhere` (and its deprecated
    /// `where`). A row that fails it is neither inserted nor updated. A
    /// second call joins its condition to the first with
    /// [`and`](crate::and), as for [`Update::where_`](crate::Update::where_).
    ///
    /// An empty condition, such as `and` of no filters, is an error when the
    /// insert is awaited
    /// ([`QueryError::EmptyCondition`](crate::QueryError::EmptyCondition)),
    /// also next to a call with a real one, so a missing filter never
    /// overwrites a row it was meant to guard.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    ///     version: i32,
    /// }
    ///
    /// let update = DoUpdate::target(users.id)
    ///     .set(users.name, "Updated")
    ///     .set_where(eq(users.version, 1));
    /// let row = User { id: 1, name: "John".to_owned(), version: 2 };
    /// let (sql, params) = insert(users).values(&row).on_conflict_do_update(update).to_sql();
    /// assert!(sql.ends_with(r#"do update set "name" = $4 where "users"."version" = $5"#));
    /// assert_eq!(params[4], Value::I32(1));
    /// ```
    pub fn set_where(mut self, condition: Condition<T>) -> Self {
        self.set_where = self.set_where.and(condition);
        self
    }

    pub(crate) fn into_clause(self) -> OnConflict {
        let mut set = self.set.into_cells();
        set.fill_for_update();
        // As in an update: the row would get the wrong value.
        let set_where = if set.has_unfiltered_subquery() {
            WriteCondition::Empty
        } else {
            self.set_where
        };
        let mut clause = OnConflict::new(Some(self.target), self.target_where);
        clause.update = Some(UpdateAction { set, set_where });
        clause
    }
}

/// The value `column` would have had in the row that conflicted and was not
/// inserted: `excluded."name"`. Use it in [`DoUpdate::set`], directly or
/// inside a [`sql!`](crate::sql!). Postgres knows `excluded` only in the
/// `do update` part of an insert.
///
/// Drizzle has no helper for this: its tests write
/// `` sql`excluded.${sql.identifier(table.name.name)}` ``.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
///     visits: i32,
/// }
///
/// let update = DoUpdate::target(users.id)
///     .set(users.name, excluded(users.name))
///     .set(users.visits, sql!("{} + 1", users.visits));
/// let row = User { id: 1, name: "John".to_owned(), visits: 1 };
/// let (sql, _) = insert(users).values(&row).on_conflict_do_update(update).to_sql();
/// assert!(sql.ends_with(
///     r#"do update set "name" = excluded."name", "visits" = "users"."visits" + 1"#
/// ));
/// ```
pub fn excluded<T: Table, V, K>(column: Column<T, V, K>) -> Expr<V, T> {
    let mut sql = Sql::default();
    sql.push_text("excluded.");
    sql.push_identifier(column.name());
    Expr::new(sql)
}

/// The list between the parentheses of `on conflict (..)`.
fn target_sql<T>(key: impl ConflictTarget<T>) -> Sql {
    let mut list = Sql::default();
    key.append_to(&mut list);
    list
}

/// The `on conflict` clause of either action, as [`Insert`](crate::Insert)
/// stores it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OnConflict {
    /// The columns and expressions of the target. `None` for any conflict.
    target: Option<Sql>,
    target_where: Option<Sql>,
    /// `None` renders `do nothing`.
    update: Option<UpdateAction>,
}

#[derive(Debug, Clone, PartialEq)]
struct UpdateAction {
    set: RowCells,
    set_where: WriteCondition,
}

impl OnConflict {
    fn new(target: Option<Sql>, target_where: Option<Sql>) -> Self {
        Self {
            target,
            target_where,
            update: None,
        }
    }

    /// The condition of `do update set .. where`. `do nothing` has none.
    pub(crate) fn set_where(&self) -> Option<&WriteCondition> {
        self.update.as_ref().map(|update| &update.set_where)
    }

    /// Appends ` on conflict ..`, as Drizzle's `insert.ts:485` and `:531`
    /// build it.
    pub(crate) fn write_sql<'a>(&'a self, writer: &mut SqlWriter<'a>) {
        writer.push_str(" on conflict");
        if let Some(target) = &self.target {
            writer.push_str(" (");
            writer.push_sql(target);
            writer.push_str(")");
            if let Some(condition) = &self.target_where {
                writer.push_str(" where ");
                writer.push_sql(condition);
            }
        }
        let Some(update) = &self.update else {
            writer.push_str(" do nothing");
            return;
        };
        writer.push_str(" do update set ");
        writer.push_assignments(update.set.assignments());
        update.set_where.write_sql(writer);
    }
}
