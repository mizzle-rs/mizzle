//! Inserts, updates and deletes as CTEs: `with "moved" as (delete from ..
//! returning ..) ..`. Each `as_cte` here makes a [`Cte`], as
//! [`Select::as_cte`](crate::Select::as_cte) does for a select.
//!
//! With `returning`, a table value names the CTE and the columns that the query
//! after it reads. Without, the CTE has no rows, so an [`Alias`] is its name and
//! [`cte`](crate::cte()) does not take it.

use crate::cte::CteQuery;
use crate::type_rules::{CteTable, DescribesRows};
use crate::{
    Alias, Cte, Delete, DeleteReturning, FromSet, Insert, InsertReturning, SelectRow, Table,
    Update, UpdateReturning,
};

impl<T: Table, D> Insert<T, D> {
    /// Makes the insert a CTE without rows, which runs beside the query after
    /// it, as [`Delete::as_cte`] does.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "outbox")]
    /// struct Message {
    ///     order_id: i32,
    /// }
    ///
    /// struct Sent;
    ///
    /// impl Alias for Sent {
    ///     const NAME: &'static str = "sent";
    /// }
    ///
    /// let message = insert(outbox).values(&Message { order_id: 1 });
    /// let (sql, _) = with([message.as_cte(Sent)]).insert(orders).values(&Order { id: 1 }).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "sent" as (insert into "outbox" ("order_id") values ($1)) insert into "orders" ("id") values ($2)"#
    /// );
    /// ```
    pub fn as_cte<A: Alias>(self, _name: A) -> Cte {
        Cte::new(A::NAME, CteQuery::Insert(self.into_clauses()))
    }
}

impl<T: Table, R, D> InsertReturning<T, R, D> {
    /// Makes the insert a CTE, whose rows are the inserted ones. It works as
    /// [`DeleteReturning::as_cte`]. An insert of no rows is a CTE without rows.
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
    /// #[derive(Table)]
    /// #[table(subquery, name = "added")]
    /// struct Added {
    ///     id: i32,
    /// }
    ///
    /// let john = PartialRow::new(users).set(users.name, "John");
    /// let john = insert(users).values(&john).returning_columns((users.id,)).as_cte(added);
    /// let (sql, _) = with([john]).select(()).from(cte(added)).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "added" as (insert into "users" ("id", "name") values (default, $1) returning "id") select "added"."id" from "added""#
    /// );
    /// ```
    pub fn as_cte<C>(self, _table: C) -> Cte
    where
        C: CteTable + DescribesRows<R>,
    {
        Cte::described_by::<C>(CteQuery::Insert(self.into_clauses()))
    }
}

impl<T: Table, D, S: FromSet> Update<T, D, S> {
    /// Makes the update a CTE without rows, which runs beside the query after
    /// it, as [`Delete::as_cte`] does.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "products")]
    /// struct Product {
    ///     id: i32,
    ///     stock: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "sales")]
    /// struct Sale {
    ///     product_id: i32,
    /// }
    ///
    /// struct Taken;
    ///
    /// impl Alias for Taken {
    ///     const NAME: &'static str = "taken";
    /// }
    ///
    /// let take_one = update(products)
    ///     .set(products.stock, sql!("{} - 1", products.stock))
    ///     .where_(eq(products.id, 7));
    /// let (sql, _) = with([take_one.as_cte(Taken)])
    ///     .insert(sales)
    ///     .values(&Sale { product_id: 7 })
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "taken" as (update "products" set "stock" = "products"."stock" - 1 where "products"."id" = $1) insert into "sales" ("product_id") values ($2)"#
    /// );
    /// ```
    pub fn as_cte<A: Alias>(self, _name: A) -> Cte {
        Cte::new(A::NAME, CteQuery::Update(self.into_clauses()))
    }
}

impl<T: Table, R, D, S: FromSet> UpdateReturning<T, R, D, S> {
    /// Makes the update a CTE, whose rows are the updated ones, with their new
    /// values. It works as [`DeleteReturning::as_cte`].
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "jobs")]
    /// struct Job {
    ///     id: i32,
    ///     attempts: i32,
    /// }
    ///
    /// struct Retried;
    ///
    /// impl Alias for Retried {
    ///     const NAME: &'static str = "retried";
    /// }
    ///
    /// let retried = jobs.cte_alias::<Retried>();
    /// let retry = update(jobs)
    ///     .set(jobs.attempts, sql!("{} + 1", jobs.attempts))
    ///     .returning()
    ///     .as_cte(retried);
    /// let (sql, _) = with([retry]).select(()).from(cte(retried)).order_by(retried.id).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "retried" as (update "jobs" set "attempts" = "jobs"."attempts" + 1 returning "id", "attempts") select "retried"."id", "retried"."attempts" from "retried" order by "retried"."id""#
    /// );
    /// ```
    ///
    /// After a [`from`](crate::UpdateBuilder::from), list the columns with
    /// [`returning_columns`](Update::returning_columns) and describe them with
    /// one `#[table(subquery)]` struct.
    pub fn as_cte<C>(self, _table: C) -> Cte
    where
        R: SelectRow<S>,
        C: CteTable + DescribesRows<R::Row>,
    {
        Cte::described_by::<C>(CteQuery::Update(self.into_clauses()))
    }
}

impl<T: Table, D> Delete<T, D> {
    /// Makes the delete a CTE without rows, for
    /// [`Session::with`](crate::Session::with): it runs beside the query after
    /// it, in one statement. `name` is an [`Alias`]. No query can read the CTE.
    /// For that, call [`returning`](Self::returning) first.
    ///
    /// Postgres runs a write only as a CTE of the outermost query, not of a
    /// subquery.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "carts")]
    /// struct Cart {
    ///     id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     cart_id: i32,
    /// }
    ///
    /// struct Emptied;
    ///
    /// impl Alias for Emptied {
    ///     const NAME: &'static str = "emptied";
    /// }
    ///
    /// let empty_cart = delete(carts).where_(eq(carts.id, 1));
    /// let (sql, _) = with([empty_cart.as_cte(Emptied)])
    ///     .insert(orders)
    ///     .values(&Order { cart_id: 1 })
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"with "emptied" as (delete from "carts" where "carts"."id" = $1) insert into "orders" ("cart_id") values ($2)"#
    /// );
    /// ```
    pub fn as_cte<A: Alias>(self, _name: A) -> Cte {
        Cte::new(A::NAME, CteQuery::Delete(self.into_clauses()))
    }
}

impl<T: Table, R, D> DeleteReturning<T, R, D> {
    /// Makes the delete a CTE, whose rows are the deleted ones. Pass it to
    /// [`Session::with`](crate::Session::with), and read it with
    /// [`cte`](crate::cte()).
    ///
    /// `table` names the CTE and its columns, as for
    /// [`Select::as_cte`](crate::Select::as_cte): for whole rows a
    /// [`cte_alias`](crate::CteAlias) of the table, for
    /// [`returning_columns`](Delete::returning_columns) the table value of a
    /// `#[table(subquery)]` struct.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "carts")]
    /// struct Cart {
    ///     id: i32,
    /// }
    ///
    /// struct Deleted;
    ///
    /// impl Alias for Deleted {
    ///     const NAME: &'static str = "deleted";
    /// }
    ///
    /// async fn count_deleted<D: Session>(db: &D) -> Result<i64, D::Error> {
    ///     let deleted = carts.cte_alias::<Deleted>();
    ///     let old = db.delete(carts).where_(lt(carts.id, 100)).returning();
    ///     let query = db.with([old.as_cte(deleted)]).select((count(),)).from(cte(deleted));
    ///     let (number,) = query.one().await?;
    ///     Ok(number)
    /// }
    /// ```
    ///
    /// Three things to know about a write in a CTE:
    ///
    /// - It runs to its end, also when the query after it reads only some of
    ///   its rows, or none.
    /// - The query after it sees every table as it was before the write. Read
    ///   the changed rows from the CTE.
    /// - Postgres runs it only as a CTE of the outermost query, not of a
    ///   subquery.
    pub fn as_cte<C>(self, _table: C) -> Cte
    where
        C: CteTable + DescribesRows<R>,
    {
        Cte::described_by::<C>(CteQuery::Delete(self.into_clauses()))
    }
}
