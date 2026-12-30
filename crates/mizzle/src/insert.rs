//! The insert builder: [`insert`], [`InsertBuilder::values`] and
//! [`Insert::returning`], rendered as Drizzle's `PgDialect.buildInsertQuery`
//! does, and run when awaited if it was started from a [`Session`].
//!
//! A row is the table's own struct, which writes every column, or a
//! [`PartialRow`](crate::PartialRow), which leaves the columns it does not
//! set to their database default. [`ToRows`] is what both have in common.
//! Listing the columns to write lives in `insert_columns.rs`, inserting the rows
//! of a query in `insert_select.rs`, and what happens on a conflict with an
//! existing row in `on_conflict.rs`.

use core::future::{Future, IntoFuture};
use core::marker::PhantomData;
use core::pin::Pin;

use crate::comment::QueryComment;
use crate::cte::WithClause;
use crate::row_count::{at_most_one, exactly_one};
use crate::sql::SqlWriter;
use crate::type_rules::{OverridingSystemValue, SystemValue};
use crate::write_clauses::{InsertClauses, InsertSource, Returning};
use crate::{
    ColumnInfo, DoNothing, DoUpdate, FromRow, Identity, IdentityKind, InsertCells, Selection,
    Session, Sql, StoredTable, Table, TableInfo, Value, WholeRows,
};

/// Starts an insert into `table` that is only rendered, never run.
///
/// As with [`select`](crate::select()), this builds SQL without a database,
/// for [`Insert::to_sql`]. To run an insert, start it from a database with
/// [`Session::insert`].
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
/// let (sql, params) = insert(users).values(&john).to_sql();
/// assert_eq!(sql, r#"insert into "users" ("id", "name") values ($1, $2)"#);
/// assert_eq!(params, [Value::I32(1), Value::Text("John".to_owned())]);
/// ```
pub fn insert<T: StoredTable>(table: T) -> InsertBuilder<T> {
    InsertBuilder::new((), table)
}

/// An insert into table `T` that still needs its rows. Created by
/// [`insert`], or by [`Session::insert`] with the database `D` it will run on.
///
/// `C` is what the rows must be: whole rows of the table ([`WholeRows`], the
/// default), or after [`columns`](Self::columns) the tuple of the listed
/// columns' types. `O` says who fills the identity columns: Postgres
/// ([`SystemValue`], the default), or the insert after
/// [`overriding_system_value`](Self::overriding_system_value).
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
/// let builder: InsertBuilder<UserTable> = insert(users);
/// let query: Insert<UserTable> = builder.values(&User { id: 1 });
/// ```
#[derive(Debug, Clone)]
#[must_use = "an insert needs `.values(..)` or `.select(..)`"]
pub struct InsertBuilder<T, D = (), C = WholeRows, O = SystemValue> {
    database: D,
    with: WithClause,
    /// The columns to write, or `None` for every column of the table.
    columns: Option<Vec<&'static str>>,
    overriding_system_value: bool,
    table: PhantomData<fn() -> T>,
    types: PhantomData<fn() -> (C, O)>,
}

impl<T: Table, D> InsertBuilder<T, D> {
    pub(crate) fn new(database: D, _table: T) -> Self {
        Self {
            database,
            with: WithClause::default(),
            columns: None,
            overriding_system_value: false,
            table: PhantomData,
            types: PhantomData,
        }
    }

    pub(crate) fn with_ctes(mut self, with: WithClause) -> Self {
        self.with = with;
        self
    }

    /// Writes the values given for `generated always as identity` columns,
    /// which Postgres otherwise fills itself: `overriding system value`,
    /// Drizzle's `overridingSystemValue()`. Use it to restore or copy rows with
    /// their ids. Call it before [`columns`](Self::columns). A `generated`
    /// column stays out, because Postgres takes no value for it.
    ///
    /// The sequence behind the column does not move, so a later insert without
    /// this can generate an id that is already taken.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     #[column(generated_always_as_identity)]
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// let john = User { id: 7, name: "John".to_owned() };
    /// let (sql, _) = insert(users).overriding_system_value().values(&john).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "users" ("id", "name") overriding system value values ($1, $2)"#
    /// );
    /// ```
    pub fn overriding_system_value(
        mut self,
    ) -> InsertBuilder<T, D, WholeRows, OverridingSystemValue> {
        self.overriding_system_value = true;
        self.with_types()
    }
}

impl<T: Table, D, O> InsertBuilder<T, D, WholeRows, O> {
    /// Sets the columns to write, whose types are `C`.
    pub(crate) fn with_columns<C>(
        mut self,
        columns: Vec<&'static str>,
    ) -> InsertBuilder<T, D, C, O> {
        self.columns = Some(columns);
        self.with_types()
    }

    /// Sets the rows to insert: one row (`&row`) or many (`&[a, b]`,
    /// `&vec`, a slice). A row is the table's struct, which writes every
    /// column, or a [`PartialRow`](crate::PartialRow), which writes
    /// `default` for the columns it does not set. The rows are read here,
    /// so they can be dropped right after.
    ///
    /// The insert leaves out the columns that Postgres generates
    /// (`#[column(generated_always_as_identity)]` and `#[column(generated = ..)]`),
    /// whatever value the struct has for them. Read the generated values with
    /// [`returning`](Insert::returning). To write an identity column, call
    /// [`overriding_system_value`](Self::overriding_system_value) first.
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
    /// let rows = vec![User { id: 1 }, User { id: 2 }];
    /// let (sql, params) = insert(users).values(&rows).to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("id") values ($1), ($2)"#);
    /// assert_eq!(params, [Value::I32(1), Value::I32(2)]);
    /// ```
    ///
    /// Each value is one parameter, and Postgres takes at most 65535 of them in one
    /// query. An insert with more is refused
    /// ([`QueryError::TooManyParameters`](crate::QueryError::TooManyParameters)).
    /// Split a long list, in a transaction when all rows or none must be there:
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    /// }
    ///
    /// async fn insert_all<D: Session>(tx: &D, rows: &[User]) -> Result<(), D::Error> {
    ///     for chunk in rows.chunks(1000) {
    ///         tx.insert(users).values(chunk).await?;
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub fn values<R: ToRows<T> + ?Sized>(mut self, rows: &R) -> Insert<T, D> {
        let mut cells = InsertCells::default();
        rows.push_cells(&mut cells);
        let written = self.written_columns();
        if written.is_empty() {
            // An insert must write a column. `default` is the one value that
            // Postgres accepts for a generated column.
            cells.fill_with_defaults();
        } else if written.len() < T::COLUMNS.len() {
            let mut columns = T::COLUMNS.iter().cycle();
            cells.retain(|| columns.next().is_some_and(|column| self.writes(column)));
            self.columns = Some(written);
        }
        self.with_source(InsertSource::Values(cells))
    }
}

impl<T: Table, D, C, O> InsertBuilder<T, D, C, O> {
    /// The same insert, whose type says that it takes other rows (`C2`) or
    /// fills other columns (`O2`).
    fn with_types<C2, O2>(self) -> InsertBuilder<T, D, C2, O2> {
        InsertBuilder {
            database: self.database,
            with: self.with,
            columns: self.columns,
            overriding_system_value: self.overriding_system_value,
            table: PhantomData,
            types: PhantomData,
        }
    }

    /// Whether an insert without a column list writes `column`, Drizzle's
    /// `shouldDisableInsert`.
    fn writes(&self, column: &ColumnInfo) -> bool {
        match column.identity {
            Some(Identity {
                kind: IdentityKind::Always,
                ..
            }) => self.overriding_system_value,
            _ => column.generated_value.is_none(),
        }
    }

    /// The columns that an insert without a column list writes.
    fn written_columns(&self) -> Vec<&'static str> {
        T::COLUMNS
            .iter()
            .filter(|column| self.writes(column))
            .map(|column| column.name)
            .collect()
    }

    /// Inserts the rows of a query in [`sql!`](crate::sql!), into the listed
    /// columns or every column that is not generated.
    pub(crate) fn with_sql_query(mut self, query: Sql) -> Insert<T, D> {
        if self.columns.is_none() {
            self.columns = Some(self.written_columns());
        }
        self.with_source(InsertSource::Sql(query))
    }

    pub(crate) fn with_source(self, source: InsertSource) -> Insert<T, D> {
        Insert {
            database: self.database,
            clauses: InsertClauses {
                with: self.with,
                table: TableInfo::of::<T>(),
                columns: self.columns,
                overriding_system_value: self.overriding_system_value,
                source,
                on_conflict: None,
                returning: Returning::Nothing,
                comment: QueryComment::default(),
            },
            table: PhantomData,
        }
    }
}

/// One row or a list of rows for an insert into table `T`, as
/// [`InsertBuilder::values`] takes them.
///
/// A row is the table's struct, which `#[derive(Table)]` implements this
/// for, or a [`PartialRow<T>`](crate::PartialRow). A list is a slice, an
/// array or a `Vec` of rows.
///
/// ```
/// use mizzle::{InsertCells, PartialRow, Table, ToRows};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// let mut cells = InsertCells::default();
/// // The struct is a row of `users` and of every alias of it, so name the table.
/// let john = User { id: 1, name: "John".to_owned() };
/// ToRows::<UserTable>::push_cells(&john, &mut cells);
/// PartialRow::new(users).set(users.name, "Jane").push_cells(&mut cells);
/// assert_eq!(cells.len(), 4);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a row of table `{T}`, or a list of them",
    label = "expected the table's struct or a `PartialRow`, or a slice, array or `Vec` of them"
)]
pub trait ToRows<T> {
    /// Appends one cell per column, row after row.
    fn push_cells(&self, cells: &mut InsertCells);
}

impl<T: Table, R: ToRows<T>> ToRows<T> for [R] {
    fn push_cells(&self, cells: &mut InsertCells) {
        cells.reserve(self.len() * T::COLUMNS.len());
        for row in self {
            row.push_cells(cells);
        }
    }
}

impl<T: Table, R: ToRows<T>, const N: usize> ToRows<T> for [R; N] {
    fn push_cells(&self, cells: &mut InsertCells) {
        self.as_slice().push_cells(cells);
    }
}

impl<T: Table, R: ToRows<T>> ToRows<T> for Vec<R> {
    fn push_cells(&self, cells: &mut InsertCells) {
        self.as_slice().push_cells(cells);
    }
}

/// An insert into table `T` with its rows, or with the query that returns them.
///
/// `D` is the database the insert runs on, as for [`Select`](crate::Select).
/// Awaiting an insert started with [`Session::insert`] runs it and returns
/// the number of rows inserted. With no `values`, it returns `0` without
/// contacting the database, unless a [CTE](Insert::as_cte) in front of it
/// writes.
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// async fn add<D: Session>(db: &D, user: &User) -> Result<u64, D::Error> {
///     db.insert(users).values(user).await
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited or rendered with `to_sql`"]
pub struct Insert<T, D = ()> {
    database: D,
    clauses: InsertClauses,
    table: PhantomData<fn() -> T>,
}

impl<T: Table, D> Insert<T, D> {
    /// Skips the rows that conflict with existing ones:
    /// `on conflict do nothing`, Drizzle's `onConflictDoNothing`. Awaited
    /// without `returning`, the count leaves the skipped rows out.
    ///
    /// Call it before `returning`. A second `on_conflict_..` call replaces
    /// the first.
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
    ///     .returning()
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "users" ("id") values ($1) on conflict do nothing returning "id""#
    /// );
    /// ```
    pub fn on_conflict_do_nothing(mut self, action: DoNothing<T>) -> Self {
        self.clauses.on_conflict = Some(action.into_clause());
        self
    }

    /// Updates the existing row of each conflict instead of inserting:
    /// `on conflict (..) do update set ..`, Drizzle's `onConflictDoUpdate`.
    /// With `returning`, the updated rows come back beside the inserted
    /// ones.
    ///
    /// Call it before `returning`. A second `on_conflict_..` call replaces
    /// the first.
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
    ///     .on_conflict_do_update(DoUpdate::target(users.id).set(users.name, "John"))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "users" ("id", "name") values ($1, $2) on conflict ("id") do update set "name" = $3"#
    /// );
    /// ```
    pub fn on_conflict_do_update(mut self, action: DoUpdate<T>) -> Self {
        self.clauses.on_conflict = Some(action.into_clause());
        self
    }

    /// Puts a comment at the end of the insert, for Postgres's logs and
    /// monitoring: a text, or a list of keys and values (see
    /// [`QueryComment`]). A second call replaces the first. Call it before
    /// `returning`.
    ///
    /// A connection keeps a limited number of prepared statements, one per SQL
    /// text. With a value that is new for each query, such as a request id,
    /// Postgres prepares each query again.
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
    /// let (sql, _) = insert(users).values(&User { id: 1 }).comment("import").to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("id") values ($1) /*import*/"#);
    /// ```
    pub fn comment(mut self, comment: impl Into<QueryComment>) -> Self {
        self.clauses.comment = comment.into();
        self
    }

    /// Returns the inserted rows, every column decoded into the table's
    /// struct: `returning "id", "name"`. The rows include what the database
    /// filled in, such as values set by a trigger.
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
    /// let (sql, _) = insert(users).values(&john).returning().to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "users" ("id", "name") values ($1, $2) returning "id", "name""#
    /// );
    /// ```
    pub fn returning(self) -> InsertReturning<T, T::Row, D> {
        InsertReturning::new(self, Returning::EveryColumn)
    }

    /// Returns only the listed columns of the inserted rows, each row
    /// decoded into a tuple of their values: Drizzle's
    /// `.returning({ id: users.id, name: users.name })`. The list is a
    /// tuple of 1 to 16 columns of the table or [`sql!`](crate::sql!)
    /// expressions, rendered in list order with the columns unqualified,
    /// except in a `sql!` with a subquery, where they keep their table.
    /// For one column, write a one-element tuple: `(users.id,)`.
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
    /// let john = PartialRow::new(users).set(users.name, "John");
    /// let query: InsertReturning<UserTable, (i32, String)> =
    ///     insert(users).values(&john).returning_columns((users.id, users.name));
    /// let (sql, _) = query.to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"insert into "users" ("id", "name") values (default, $1) returning "id", "name""#
    /// );
    /// ```
    pub fn returning_columns<C, I>(self, columns: C) -> InsertReturning<T, C::Row, D>
    where
        C: Selection<T, I, Row: FromRow>,
    {
        InsertReturning::new(self, Returning::Columns(columns.into_sql()))
    }

    /// Renders the insert: the SQL text with `$1`, `$2` and so on for the
    /// parameters, and the parameters in that order. Touches no database. With
    /// no rows the text inserts the rows of `select where false`. After an empty
    /// [`DoUpdate::set_where`] it has nothing after `where`, which Postgres
    /// rejects.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(schema = "shop", name = "orders")]
    /// struct Order {
    ///     id: i64,
    /// }
    ///
    /// let (sql, params) = insert(orders).values(&[Order { id: 1 }, Order { id: 2 }]).to_sql();
    /// assert_eq!(sql, r#"insert into "shop"."orders" ("id") values ($1), ($2)"#);
    /// assert_eq!(params, [Value::I64(1), Value::I64(2)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut writer = SqlWriter::new();
        self.clauses.write_sql(&mut writer);
        writer.into_owned()
    }

    pub(crate) fn into_clauses(self) -> InsertClauses {
        self.clauses
    }
}

/// An insert into table `T` that returns the inserted rows, each decoded
/// into `R`: the table's struct, from [`Insert::returning`], or a tuple of
/// values, from [`Insert::returning_columns`].
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// async fn add<D: Session>(db: &D, user: &User) -> Result<Vec<User>, D::Error> {
///     db.insert(users).values(user).returning().await
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited or rendered with `to_sql`"]
pub struct InsertReturning<T, R, D = ()> {
    database: D,
    clauses: InsertClauses,
    types: PhantomData<fn() -> (T, R)>,
}

impl<T: Table, R, D> InsertReturning<T, R, D> {
    fn new(insert: Insert<T, D>, returning: Returning) -> Self {
        let mut clauses = insert.clauses;
        clauses.returning = returning;
        Self {
            database: insert.database,
            clauses,
            types: PhantomData,
        }
    }

    pub(crate) fn into_clauses(self) -> InsertClauses {
        self.clauses
    }

    /// Renders the insert with its `returning` list. Touches no database.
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
    /// let (sql, params) = insert(users).values(&User { id: 1 }).returning().to_sql();
    /// assert_eq!(sql, r#"insert into "users" ("id") values ($1) returning "id""#);
    /// assert_eq!(params, [Value::I32(1)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut writer = SqlWriter::new();
        self.clauses.write_sql(&mut writer);
        writer.into_owned()
    }
}

impl<T, R, D> InsertReturning<T, R, &D>
where
    T: Table,
    R: FromRow + Send,
    D: Session,
{
    /// Runs the insert and returns the only inserted row. No row is
    /// [`QueryError::NoRow`](crate::QueryError::NoRow), and several are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows).
    ///
    /// The rows are counted after the insert ran, so an error does not undo
    /// it. Run it in a transaction to roll it back.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// async fn add<D: Session>(db: &D, name: &str) -> Result<User, D::Error> {
    ///     let row = PartialRow::new(users).set(users.name, name);
    ///     db.insert(users).values(&row).returning().one().await
    /// }
    /// ```
    pub async fn one(self) -> Result<R, D::Error> {
        Ok(exactly_one(self.await?)?)
    }

    /// Runs the insert and returns the only inserted row, or `None` without one.
    /// Several rows are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows), which, as
    /// with [`one`](Self::one), does not undo the insert.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// /// Returns `None` when the id is taken.
    /// async fn add<D: Session>(db: &D, user: &User) -> Result<Option<User>, D::Error> {
    ///     let skip = DoNothing::target(users.id);
    ///     db.insert(users).values(user).on_conflict_do_nothing(skip).returning().optional().await
    /// }
    /// ```
    pub async fn optional(self) -> Result<Option<R>, D::Error> {
        Ok(at_most_one(self.await?)?)
    }
}

/// Awaiting an insert started from a database runs it and returns the
/// number of rows inserted. The future is boxed and `Send`, as for
/// every builder of a [`Session`].
impl<'a, T, D> IntoFuture for Insert<T, &'a D>
where
    T: Table + 'a,
    D: Session,
{
    type Output = Result<u64, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let Some(query) = self.clauses.to_query()? else {
                return Ok(0);
            };
            let (sql, params) = query.ready_to_send()?;
            self.database.execute_raw(&sql, &params).await
        })
    }
}

/// Awaiting an insert with `returning` runs it and returns the inserted
/// rows. With no rows to insert, it returns none, as for [`Insert`].
impl<'a, T, R, D> IntoFuture for InsertReturning<T, R, &'a D>
where
    T: Table + 'a,
    R: FromRow + Send + 'a,
    D: Session,
{
    type Output = Result<Vec<R>, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let Some(query) = self.clauses.to_query()? else {
                return Ok(Vec::new());
            };
            let (sql, params) = query.ready_to_send()?;
            self.database.query_raw(&sql, &params).await
        })
    }
}
