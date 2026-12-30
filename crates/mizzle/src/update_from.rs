//! `update .. from`: an update that reads other tables.
//! [`UpdateBuilder::from`] and the joins of [`UpdateFrom`], ported from
//! Drizzle's `PgUpdateBase.from` and its join methods
//! (`drizzle-orm/src/pg-core/query-builders/update.ts:487`).
//!
//! Each takes a table, a [`Subquery`](crate::Subquery) or a [`cte`](crate::cte()).
//!
//! Drizzle writes `.set(..).from(..)`. Here `from` and the joins come before
//! `set`, because a value in `set` can be a column of those tables, and Rust
//! checks each call with what it knows by then.
//!
//! [`UpdateFrom`] carries only the tables after `from` as its FROM set `F`,
//! without the updated table: Postgres does not let the `on` of these joins
//! name it. `set` moves the query to an [`Update`] over all the tables, which
//! [`UpdateSource`] computes.

use core::marker::PhantomData;

use crate::cte::WithClause;
use crate::join::push_join;
use crate::table_info::check_name_is_free;
use crate::type_rules::{ColumnValue, Settable};
use crate::{Column, Condition, FromItem, Join, Sql, Table, Update, UpdateBuilder, UpdateSource};

impl<T: Table, D> UpdateBuilder<T, D> {
    /// Adds a table or a [`Subquery`](crate::Subquery) that the update can
    /// read, in `set`, `where_` and `returning`: `update .. set .. from table`.
    /// Joins can follow it, and then [`set`](UpdateFrom::set).
    ///
    /// Say in `where_` which row of the table belongs to which updated row.
    /// Without that, or when several rows match, Postgres updates each row
    /// once, with the values of any one of the matches.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "products")]
    /// struct Product {
    ///     id: i32,
    ///     price: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "new_prices")]
    /// struct NewPrice {
    ///     product_id: i32,
    ///     price: i32,
    /// }
    ///
    /// let (sql, _) = update(products)
    ///     .from(new_prices)
    ///     .set(products.price, new_prices.price)
    ///     .where_(eq(new_prices.product_id, products.id))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"update "products" set "price" = "new_prices"."price" from "new_prices" where "new_prices"."product_id" = "products"."id""#
    /// );
    /// ```
    ///
    /// The updated table cannot stand in `from` under its own name. Give one
    /// of the two an [`Alias`](crate::Alias), or the build fails.
    ///
    /// A subquery can first add up several matches, so that each updated row
    /// has only one:
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "customers")]
    /// struct Customer {
    ///     id: i32,
    ///     order_count: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     customer_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "counts")]
    /// struct Count {
    ///     customer_id: i32,
    ///     orders: i64,
    /// }
    ///
    /// let orders_per_customer = select((orders.customer_id, count()))
    ///     .from(orders)
    ///     .group_by(orders.customer_id);
    /// let (sql, _) = update(customers)
    ///     .from(orders_per_customer.as_(counts))
    ///     .set(customers.order_count, counts.orders)
    ///     .where_(eq(counts.customer_id, customers.id))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"update "customers" set "order_count" = "counts"."orders" from (select "orders"."customer_id", count(*) as "orders" from "orders" group by "orders"."customer_id") "counts" where "counts"."customer_id" = "customers"."id""#
    /// );
    /// ```
    ///
    /// An empty condition in a subquery, here or in a join, is an error when
    /// the update is awaited, as in [`Update::where_`]: without its filter, the
    /// subquery can match more rows.
    pub fn from<A: FromItem>(self, item: A) -> UpdateFrom<T, A::Table, D> {
        const { check_name_is_free::<T, A::Table>() };
        let mut from = Sql::default();
        from.push_text(" from ");
        item.append_to(&mut from);
        UpdateFrom {
            database: self.database,
            with: self.with,
            from,
            tables: PhantomData,
        }
    }
}

/// An update of table `T` that reads the tables `F` and still needs a column
/// to set. Created by [`UpdateBuilder::from`].
///
/// `F` is a table, or a tuple of tables after joins, as for
/// [`Select`](crate::Select). The joins connect only these tables. Conditions
/// on the updated table go in [`Update::where_`]: Postgres rejects them in
/// the `on` of a join, and here they do not compile there.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     city_id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(name = "cities")]
/// struct City {
///     id: i32,
///     state_id: Option<i32>,
/// }
///
/// #[derive(Table)]
/// #[table(name = "states")]
/// struct State {
///     id: i32,
/// }
///
/// // Each row is `(User, City, Option<State>)`.
/// let (sql, _) = update(users)
///     .from(cities)
///     .left_join(states, eq(cities.state_id, states.id))
///     .set(users.city_id, cities.id)
///     .where_(eq(users.id, 1))
///     .returning()
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"update "users" set "city_id" = "cities"."id" from "cities" left join "states" on "cities"."state_id" = "states"."id" where "users"."id" = $1 returning "users"."id", "users"."city_id", "cities"."id", "cities"."state_id", "states"."id""#
/// );
/// ```
#[derive(Debug, Clone)]
#[must_use = "an update needs `.set(column, value)`"]
pub struct UpdateFrom<T, F, D = ()> {
    database: D,
    with: WithClause,
    /// ` from <table>` and every join clause, each starting with a space.
    from: Sql,
    tables: PhantomData<fn() -> (T, F)>,
}

impl<T: Table, F: UpdateSource<T>, D> UpdateFrom<T, F, D> {
    /// Sets `column` of the updated table to `value`: a value of the column's
    /// type, a column of any table of the update, or a [`sql!`](crate::sql!)
    /// expression over them. Chain [`Update::set`] for more columns.
    ///
    /// A column of an outer-joined table is `NULL` when that table has no
    /// matching row, and Postgres then rejects the update of a `not null`
    /// column.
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
    /// #[table(name = "order_lines")]
    /// struct OrderLine {
    ///     product_id: i32,
    ///     quantity: i32,
    /// }
    ///
    /// let left = sql!("{} - {}", products.stock, order_lines.quantity);
    /// let (sql, _) = update(products).from(order_lines).set(products.stock, left).to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"update "products" set "stock" = "products"."stock" - "order_lines"."quantity" from "order_lines""#
    /// );
    /// ```
    pub fn set<V, K: Settable, I>(
        self,
        column: Column<T, V, K>,
        value: impl ColumnValue<V, F::AllTables, I>,
    ) -> Update<T, D, F::AllTables> {
        Update::new(self.database, self.with, self.from).set(column, value)
    }

    /// `inner join table on condition`: only rows of the earlier `from`
    /// tables that match. See [`Select::inner_join`](crate::Select::inner_join).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     city_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "cities")]
    /// struct City {
    ///     id: i32,
    ///     state_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "states")]
    /// struct State {
    ///     id: i32,
    /// }
    ///
    /// let query: UpdateFrom<UserTable, (CityTable, StateTable)> = update(users)
    ///     .from(cities)
    ///     .inner_join(states, eq(cities.state_id, states.id));
    /// let (sql, _) = query.set(users.city_id, cities.id).to_sql();
    /// assert!(sql.ends_with(
    ///     r#" from "cities" inner join "states" on "cities"."state_id" = "states"."id""#
    /// ));
    /// ```
    pub fn inner_join<B: FromItem>(
        self,
        item: B,
        on: Condition<F::Inner>,
    ) -> UpdateFrom<T, F::Inner, D>
    where
        F: Join<B::Table>,
    {
        const { check_name_is_free::<F::AllTables, B::Table>() };
        self.join("inner", item, on.into_sql())
    }

    /// `left join table on condition`: every row of the earlier `from`
    /// tables, with the matching row of `B` or `None`. See
    /// [`Select::left_join`](crate::Select::left_join).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     city_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "cities")]
    /// struct City {
    ///     id: i32,
    ///     state_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "states")]
    /// struct State {
    ///     id: i32,
    /// }
    ///
    /// let query: UpdateFrom<UserTable, (CityTable, Option<StateTable>)> = update(users)
    ///     .from(cities)
    ///     .left_join(states, eq(cities.state_id, states.id));
    /// let (sql, _) = query.set(users.city_id, cities.id).to_sql();
    /// assert!(sql.ends_with(
    ///     r#" from "cities" left join "states" on "cities"."state_id" = "states"."id""#
    /// ));
    /// ```
    pub fn left_join<B: FromItem>(
        self,
        item: B,
        on: Condition<F::Left>,
    ) -> UpdateFrom<T, F::Left, D>
    where
        F: Join<B::Table>,
    {
        const { check_name_is_free::<F::AllTables, B::Table>() };
        self.join("left", item, on.into_sql())
    }

    /// `right join table on condition`: every row of `B`, with the matching
    /// rows of the earlier `from` tables or `None`. The updated table never
    /// becomes an `Option`, because it is not part of the join. See
    /// [`Select::right_join`](crate::Select::right_join).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     city_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "cities")]
    /// struct City {
    ///     id: i32,
    ///     state_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "states")]
    /// struct State {
    ///     id: i32,
    /// }
    ///
    /// let query: UpdateFrom<UserTable, (Option<CityTable>, StateTable)> = update(users)
    ///     .from(cities)
    ///     .right_join(states, eq(cities.state_id, states.id));
    /// let (sql, _) = query.set(users.city_id, cities.id).to_sql();
    /// assert!(sql.ends_with(
    ///     r#" from "cities" right join "states" on "cities"."state_id" = "states"."id""#
    /// ));
    /// ```
    pub fn right_join<B: FromItem>(
        self,
        item: B,
        on: Condition<F::Right>,
    ) -> UpdateFrom<T, F::Right, D>
    where
        F: Join<B::Table>,
    {
        const { check_name_is_free::<F::AllTables, B::Table>() };
        self.join("right", item, on.into_sql())
    }

    /// `full join table on condition`: every row of both sides, paired where
    /// they match. The updated table never becomes an `Option`, as for
    /// [`right_join`](Self::right_join). See
    /// [`Select::full_join`](crate::Select::full_join).
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     city_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "cities")]
    /// struct City {
    ///     id: i32,
    ///     state_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "states")]
    /// struct State {
    ///     id: i32,
    /// }
    ///
    /// let query: UpdateFrom<UserTable, (Option<CityTable>, Option<StateTable>)> = update(users)
    ///     .from(cities)
    ///     .full_join(states, eq(cities.state_id, states.id));
    /// let (sql, _) = query.set(users.city_id, cities.id).to_sql();
    /// assert!(sql.ends_with(
    ///     r#" from "cities" full join "states" on "cities"."state_id" = "states"."id""#
    /// ));
    /// ```
    pub fn full_join<B: FromItem>(
        self,
        item: B,
        on: Condition<F::Full>,
    ) -> UpdateFrom<T, F::Full, D>
    where
        F: Join<B::Table>,
    {
        const { check_name_is_free::<F::AllTables, B::Table>() };
        self.join("full", item, on.into_sql())
    }

    /// Adds the join and moves the query to the FROM set `J`, which the
    /// public join methods pick.
    fn join<J>(
        mut self,
        kind: &'static str,
        item: impl FromItem,
        on: Option<Sql>,
    ) -> UpdateFrom<T, J, D> {
        push_join(&mut self.from, kind, item, on);
        UpdateFrom {
            database: self.database,
            with: self.with,
            from: self.from,
            tables: PhantomData,
        }
    }
}
