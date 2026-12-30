//! A whole query written in [`sql!`](crate::sql!) as a CTE, Drizzle's
//! ``db.$with('name', fields).as(sql`..`)``.
//!
//! The compiler does not read the text, so it checks less than for the queries
//! of the builders: see [`Expr::as_cte`]. For the other CTEs, see `cte.rs`.

use crate::cte::CteQuery;
use crate::type_rules::{CteTable, SqlQuery};
use crate::{Cte, Expr};

impl Expr<(), SqlQuery> {
    /// Makes a query written in [`sql!`](crate::sql!) a CTE, for SQL that the
    /// builders do not have. Pass it to
    /// [`Session::with`](crate::Session::with), and read it with
    /// [`cte`](crate::cte()).
    ///
    /// `table` names the CTE and its columns, as for
    /// [`Select::as_cte`](crate::Select::as_cte): the table value of a
    /// `#[table(subquery)]` struct, or
    /// [`table.cte_alias::<Name>()`](crate::CteAlias) for whole rows.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     customer_id: i32,
    ///     total: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "ranked")]
    /// struct Ranked {
    ///     customer_id: i32,
    ///     place: i64,
    /// }
    ///
    /// let query = sql!(
    ///     "select customer_id, rank() over (order by {} desc) as place from {} where {}",
    ///     orders.total,
    ///     orders,
    ///     gt(orders.total, 10)
    /// );
    /// let (sql, _) = with([query.as_cte(ranked)])
    ///     .select(())
    ///     .from(cte(ranked))
    ///     .where_(lte(ranked.place, 3))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "ranked" as (select customer_id, rank() over (order by "orders"."total" desc) as place from "orders" where "orders"."total" > $1) select "ranked"."customer_id", "ranked"."place" from "ranked" where "ranked"."place" <= $2"#
    /// );
    /// ```
    ///
    /// Two things that the compiler checks for the other queries are left to
    /// you:
    ///
    /// - The query must return the columns of `table`, by name and with the
    ///   same types. Otherwise Postgres or the decoding reports an error when
    ///   the query runs.
    /// - The query must name the tables of the columns that it uses. Columns of
    ///   any table compile.
    ///
    /// When the text contains the word `insert`, `update`, `delete` or `merge`,
    /// the query counts as a write: an empty condition in any CTE beside it, or
    /// in one of its subqueries, is an error, see [`With`](crate::With).
    pub fn as_cte<T: CteTable>(self, _table: T) -> Cte {
        Cte::described_by::<T>(CteQuery::Sql(self.into_sql().unwrap_or_default()))
    }
}
