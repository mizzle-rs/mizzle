//! Running a whole query written in [`sql!`](crate::sql!), Drizzle's
//! ``db.execute(sql`..`)``.
//!
//! 1. [`Session::execute`](crate::Session::execute) gives an [`Execute`].
//!    Awaited, it returns a number of rows.
//! 2. [`Execute::rows`] gives an [`ExecuteRows`], which returns the rows. A
//!    tuple reads them by position, as Drizzle's mode `arrays`, and a struct by
//!    column name ([`RowByName`]), as the mode `objects`.

use core::future::Future;
use core::marker::PhantomData;
use core::pin::Pin;

use crate::row_count::{at_most_one, exactly_one};
use crate::sql::{Query, SqlWriter};
use crate::type_rules::SqlQuery;
use crate::{
    DatabaseRow, DecodeError, Expr, FromRow, FromValueError, ParamRef, QueryError, RowStream,
    Session, Sql, Value, ValueRef,
};

impl Expr<(), SqlQuery> {
    /// Renders a whole query written in [`sql!`](crate::sql!): the SQL text
    /// with `$1`, `$2` and so on for the parameters, and the parameters in that
    /// order. Touches no database. To run it, pass it to
    /// [`Session::execute`](crate::Session::execute).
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
    /// let (sql, params) = sql!("select * from {} where {}", users, eq(users.id, 1)).to_sql();
    /// assert_eq!(sql, r#"select * from "users" where "users"."id" = $1"#);
    /// assert_eq!(params, [Value::I32(1)]);
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        let mut writer = SqlWriter::new();
        writer.push_sql(self.as_sql());
        writer.into_owned()
    }
}

/// A query written in [`sql!`](crate::sql!) that runs on the database `D`.
/// Created by [`Session::execute`](crate::Session::execute).
///
/// Awaited, it returns the number of rows that Postgres reports: those that an
/// insert, an update or a delete changed, or that a select found. For the rows
/// themselves, call [`rows`](Self::rows).
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "sessions")]
/// struct LoginSession {
///     id: i32,
/// }
///
/// async fn empty_table<D: Session>(db: &D) -> Result<(), D::Error> {
///     db.execute(sql!("truncate {}", sessions)).await?;
///     Ok(())
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited"]
pub struct Execute<D> {
    database: D,
    query: Sql,
}

impl<D> Execute<D> {
    pub(crate) fn new(database: D, query: Expr<(), SqlQuery>) -> Self {
        Self {
            database,
            query: query.into_sql().unwrap_or_default(),
        }
    }

    /// Returns the rows of the query, each decoded into `R`.
    ///
    /// - A struct with `#[derive(Table)]` reads each field from the column of
    ///   the same name. The order of the columns does not matter, and further
    ///   columns are ignored. When no column has the name, or several have it,
    ///   the query does not run and returns an error. For rows that are no table
    ///   of the database, write `#[table(subquery, name = "..")]`.
    /// - A tuple of 1 to 16 values reads the columns by position. Further columns
    ///   are ignored. When the query returns fewer, it does not run and returns
    ///   [`QueryError::TooFewColumns`](crate::QueryError::TooFewColumns).
    ///
    /// So a `delete` without `returning`, which has no columns, does not run
    /// either, for a struct and for a tuple.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i32,
    ///     total: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "ranked")]
    /// struct Ranked {
    ///     id: i32,
    ///     place: i64,
    /// }
    ///
    /// async fn ranking<D: Session>(db: &D) -> Result<Vec<Ranked>, D::Error> {
    ///     let query = sql!(
    ///         "select id, rank() over (order by {} desc) as place from {}",
    ///         orders.total,
    ///         orders
    ///     );
    ///     db.execute(query).rows().await
    /// }
    ///
    /// async fn biggest_total<D: Session>(db: &D) -> Result<Option<i32>, D::Error> {
    ///     let query = sql!("select max({}) from {}", orders.total, orders);
    ///     let (total,) = db.execute(query).rows().one().await?;
    ///     Ok(total)
    /// }
    /// ```
    pub fn rows<R: FromRow + Send>(self) -> ExecuteRows<R, D> {
        ExecuteRows {
            execute: self,
            row: PhantomData,
        }
    }

    /// What to send to the database.
    ///
    /// Refuses a write with a subquery that got an empty condition: it would
    /// change more rows than its author may expect. An empty condition of the
    /// query itself leaves `where` with nothing after it, which Postgres
    /// rejects.
    pub(crate) fn to_query(&self) -> Result<Query<'_>, QueryError> {
        if self.query.has_write_word() && self.query.has_unfiltered_subquery() {
            return Err(QueryError::EmptyCondition);
        }
        let mut writer = SqlWriter::new();
        writer.push_sql(&self.query);
        writer.into_query()
    }
}

/// A query written in [`sql!`](crate::sql!) that returns its rows, each decoded
/// into `R`. Created by [`Execute::rows`].
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// async fn postgres_version<D: Session>(db: &D) -> Result<String, D::Error> {
///     let (version,) = db.execute(sql!("select version()")).rows().one().await?;
///     Ok(version)
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a query does nothing until it is awaited"]
pub struct ExecuteRows<R, D> {
    execute: Execute<D>,
    row: PhantomData<fn() -> R>,
}

impl<R, D> ExecuteRows<R, D> {
    pub(crate) fn to_query(&self) -> Result<Query<'_>, QueryError> {
        self.execute.to_query()
    }
}

impl<'a, R, D> ExecuteRows<R, &'a D>
where
    R: FromRow + Send,
    D: Session,
{
    /// Runs the query and returns its only row. No row is
    /// [`QueryError::NoRow`](crate::QueryError::NoRow), and several are
    /// [`QueryError::TooManyRows`](crate::QueryError::TooManyRows).
    ///
    /// The rows are counted after the query ran, so an error does not undo a
    /// write. Run it in a transaction to roll it back.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn next_number<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     let query = sql!("select nextval('invoice_numbers')");
    ///     let (number,) = db.execute(query).rows().one().await?;
    ///     Ok(number)
    /// }
    /// ```
    pub async fn one(self) -> Result<R, D::Error> {
        Ok(exactly_one(self.await?)?)
    }

    /// Runs the query and returns its only row, or `None` without one. Several
    /// rows are [`QueryError::TooManyRows`](crate::QueryError::TooManyRows),
    /// which, as with [`one`](Self::one), does not undo a write.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn table_size<D: Session>(db: &D, name: &str) -> Result<Option<i64>, D::Error> {
    ///     let query = sql!("select pg_table_size(oid) from pg_class where relname = {}", name);
    ///     let size: Option<(i64,)> = db.execute(query).rows().optional().await?;
    ///     Ok(size.map(|(bytes,)| bytes))
    /// }
    /// ```
    pub async fn optional(self) -> Result<Option<R>, D::Error> {
        Ok(at_most_one(self.await?)?)
    }

    /// Runs the query and returns its rows one by one, as
    /// [`Select::stream`](crate::Select::stream) does. [`RowStream`] says what the
    /// stream does to its connection.
    ///
    /// Read a write, such as a `delete .. returning`, until `try_next` returns
    /// `None`. Outside a transaction, a write whose stream is dropped earlier may
    /// be saved or not.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// async fn print_plan<D: Session>(db: &D) -> Result<(), D::Error> {
    ///     let query = sql!("explain select * from generate_series(1, 10)");
    ///     let mut lines = db.execute(query).rows::<(String,)>().stream().await?;
    ///     while let Some((line,)) = lines.try_next().await? {
    ///         println!("{line}");
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub async fn stream(self) -> Result<RowStream<'a, R, D::Error>, D::Error>
    where
        R: 'static,
    {
        let (sql, params) = self.to_query()?.ready_to_send()?;
        stream_rows_by_name(self.execute.database, &sql, &params).await
    }
}

/// Awaiting runs the query and returns the number of rows. The future is boxed
/// and `Send`, as for every builder of a [`Session`].
impl<'a, D: Session> IntoFuture for Execute<&'a D> {
    type Output = Result<u64, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let (sql, params) = self.to_query()?.ready_to_send()?;
            self.database.execute_raw(&sql, &params).await
        })
    }
}

/// Awaiting runs the query and returns its rows.
impl<'a, R, D> IntoFuture for ExecuteRows<R, &'a D>
where
    R: FromRow + Send + 'a,
    D: Session,
{
    type Output = Result<Vec<R>, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let (sql, params) = self.to_query()?.ready_to_send()?;
            query_rows_by_name(self.execute.database, &sql, &params).await
        })
    }
}

/// Runs a query written by hand and decodes its rows as [`ReadByName`] says.
pub(crate) async fn query_rows_by_name<R, D>(
    database: &D,
    sql: &str,
    params: &[ParamRef<'_>],
) -> Result<Vec<R>, D::Error>
where
    R: FromRow + Send,
    D: Session,
{
    let rows = database.query_raw::<ReadByName<R>>(sql, params).await?;
    Ok(rows.into_iter().map(|ReadByName(row)| row).collect())
}

/// As [`query_rows_by_name`], but returns the rows one by one.
pub(crate) async fn stream_rows_by_name<'a, R, D>(
    database: &'a D,
    sql: &str,
    params: &[ParamRef<'_>],
) -> Result<RowStream<'a, R, D::Error>, D::Error>
where
    R: FromRow + Send + 'static,
    D: Session,
{
    let rows = database.stream_raw::<ReadByName<R>>(sql, params).await?;
    Ok(rows.map(|ReadByName(row)| row))
}

/// A row whose columns are read by name when `R` names them. The columns of a
/// builder's query are already in the order of the fields. Those of a query
/// written by hand need not be, and two columns of the same type in another
/// order would be swapped without an error.
struct ReadByName<R>(R);

impl<R: FromRow> FromRow for ReadByName<R> {
    // `find_columns` refuses a query that lacks a name. The number of names says
    // nothing more, because two fields can read the same column.
    const COLUMN_COUNT: usize = if R::COLUMN_NAMES.is_empty() {
        R::COLUMN_COUNT
    } else {
        0
    };

    fn find_columns<'a>(
        names: impl Iterator<Item = &'a str> + Clone,
    ) -> Result<Vec<usize>, DecodeError> {
        let find = |name: &&str| {
            position_of(name, names.clone()).map_err(|reason| DecodeError::new(name, reason))
        };
        R::COLUMN_NAMES.iter().map(find).collect()
    }

    /// For a driver that does not call `find_columns`: slower, with the same
    /// result.
    fn from_row(row: &impl DatabaseRow) -> Result<Self, DecodeError> {
        let names = (0..)
            .map(|index| row.column_name(index))
            .take_while(|name| !name.is_empty());
        Self::from_row_at(row, &Self::find_columns(names)?)
    }

    fn from_row_at(row: &impl DatabaseRow, positions: &[usize]) -> Result<Self, DecodeError> {
        if R::COLUMN_NAMES.is_empty() {
            return R::from_row(row).map(Self);
        }
        R::from_row(&RowByName { row, positions }).map(Self)
    }
}

/// The place in `columns` of the only one called `name`.
fn position_of<'a>(
    name: &str,
    mut columns: impl Iterator<Item = &'a str>,
) -> Result<usize, FromValueError> {
    let Some(position) = columns.position(|column| column == name) else {
        return Err(FromValueError::Invalid(
            "the query returned no column of this name".to_owned(),
        ));
    };
    // `position` stopped behind the column that it found.
    if columns.any(|column| column == name) {
        return Err(FromValueError::Invalid(
            "the query returned several columns of this name".to_owned(),
        ));
    }
    Ok(position)
}

/// The columns of `row` in the order in which a struct reads them.
struct RowByName<'a, D> {
    row: &'a D,
    /// The place in `row` of each column that the struct reads.
    positions: &'a [usize],
}

impl<D: DatabaseRow> RowByName<'_, D> {
    fn position(&self, index: usize) -> Option<usize> {
        self.positions.get(index).copied()
    }
}

impl<D: DatabaseRow> DatabaseRow for RowByName<'_, D> {
    fn value(&self, index: usize) -> Result<ValueRef<'_>, FromValueError> {
        match self.position(index) {
            Some(position) => self.row.value(position),
            None => Err(FromValueError::Invalid(format!(
                "the row has no column {index}"
            ))),
        }
    }

    fn column_name(&self, index: usize) -> &str {
        self.position(index)
            .map_or("", |position| self.row.column_name(position))
    }
}
