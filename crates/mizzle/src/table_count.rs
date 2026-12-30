//! [`TableCount`]: the row count of one table or view, Drizzle's `db.$count(table)`.

use core::future::{Future, IntoFuture};
use core::pin::Pin;

use crate::select_clauses::SelectClauses;
use crate::type_rules::OuterTables;
use crate::{
    Condition, Correlated, Expr, FromSet, ReadableTable, Select, SelectBuilder, Session, Table,
    Value, count,
};

/// Counts the rows of the table `S` on the database `D`. Created by
/// [`Session::count`], and runs when awaited.
///
/// In another query, [`as_value`](TableCount::as_value) makes it one value.
///
/// It is `Clone`, so one count can run several times.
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
/// async fn added_meanwhile<D: Session>(db: &D) -> Result<i64, D::Error> {
///     let user_count = db.count(users);
///     let before = user_count.clone().await?;
///     Ok(user_count.await? - before)
/// }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a count does nothing until it is awaited or rendered with `to_sql`"]
pub struct TableCount<S, D> {
    query: Select<S, D, (Expr<i64, S>,)>,
}

impl<T: ReadableTable, D> TableCount<T, D> {
    pub(crate) fn new(database: D, table: T) -> Self {
        Self {
            query: SelectBuilder::new(database, (count(),)).from(table),
        }
    }
}

impl<S: FromSet, D> TableCount<S, D> {
    /// Counts only the rows that match `condition`, Drizzle's second argument
    /// of `$count`. It follows [`Select::where_`]: a second call joins its
    /// condition to the first with `and`, and an empty one adds nothing.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     age: i32,
    /// }
    ///
    /// async fn adults<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     db.count(users).where_(gte(users.age, 18)).await
    /// }
    /// ```
    pub fn where_(mut self, condition: Condition<S>) -> Self {
        self.query = self.query.where_(condition);
        self
    }

    /// Lets the count use the columns of `table`, a table of the query around
    /// it, as [`Select::correlated_with`] does. Call it before
    /// [`where_`](Self::where_). The result is only for
    /// [`as_value`](Self::as_value).
    pub fn correlated_with<O: Table>(self, table: O) -> TableCount<Correlated<S, O>, ()> {
        // `count(*)` names no table, so it is the same list in any FROM set.
        let clauses = self.query.correlated_with(table).into_clauses();
        TableCount {
            query: Select::from_clauses((), clauses),
        }
    }

    /// Makes the count one value of another query, such as a field of its
    /// list. Unlike [`Select::as_value`] it is not an `Option`, because a count
    /// is never `NULL`.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "customers")]
    /// struct Customer {
    ///     id: i32,
    ///     name: String,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     customer_id: i32,
    /// }
    ///
    /// async fn best_customers<D: Session>(db: &D) -> Result<Vec<(String, i64)>, D::Error> {
    ///     let order_count = db
    ///         .count(orders)
    ///         .correlated_with(customers)
    ///         .where_(eq(orders.customer_id, customers.id))
    ///         .as_value()
    ///         .as_("order_count");
    ///     db.select((customers.name, order_count.clone()))
    ///         .from(customers)
    ///         .order_by(desc(order_count))
    ///         .limit(10)
    ///         .all()
    ///         .await
    /// }
    /// ```
    pub fn as_value<O, I>(self) -> Expr<i64, O>
    where
        S::Outer: OuterTables<O, I>,
    {
        Expr::new(self.query.into_subquery())
    }

    /// Renders the query, as [`Select::to_sql`] does.
    ///
    /// ```no_run
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     age: i32,
    /// }
    ///
    /// // `select count(*) from "users" where "users"."age" >= $1`
    /// fn adults_sql<D: Session>(db: &D) -> String {
    ///     db.count(users).where_(gte(users.age, 18)).to_sql().0
    /// }
    /// ```
    #[must_use]
    pub fn to_sql(&self) -> (String, Vec<Value>) {
        self.query.to_sql()
    }

    pub(crate) fn into_clauses(self) -> SelectClauses {
        self.query.into_clauses()
    }
}

/// Awaiting the count runs it and returns the number of rows. The future is
/// boxed and `Send`, as for every builder of a [`Session`].
impl<'a, T, D> IntoFuture for TableCount<T, &'a D>
where
    T: Table + 'a,
    D: Session,
{
    type Output = Result<i64, D::Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let (count,) = self.query.one().await?;
            Ok(count)
        })
    }
}
