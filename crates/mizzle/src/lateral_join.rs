//! Lateral joins: [`Select::left_join_lateral`], [`Select::inner_join_lateral`]
//! and [`Select::cross_join_lateral`], Drizzle's `leftJoinLateral` and its
//! siblings (`drizzle-orm/src/pg-core/query-builders/select.ts:440`).
//!
//! Postgres runs a subquery after `lateral` once for each row of the tables
//! before it, so the subquery can use their columns. It names those tables with
//! [`correlated_with`](Select::correlated_with), as a subquery in a condition
//! does, and [`OuterTables`] checks that the query has them.
//!
//! These methods take a [`Subquery`] and no other [`FromItem`]: Postgres
//! rejects `lateral` before the name of a table or a CTE. A `sql!` becomes one
//! with [`as_table`](crate::Expr::as_table), and nothing checks which tables
//! its text uses.

use crate::table_info::check_name_is_free;
use crate::type_rules::{OneSelect, OuterTables};
use crate::{Condition, FromItem, FromSet, Join, Select, Sql, Subquery, Table};

/// A subquery after `lateral`.
struct Lateral<T, O>(Subquery<T, O>);

impl<T: Table, O> FromItem for Lateral<T, O> {
    type Table = T;

    fn append_to(self, sql: &mut Sql) {
        sql.push_text("lateral ");
        self.0.push_to(sql);
    }
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// `left join lateral (subquery) on condition`: every row of the earlier
    /// tables, with each row that the subquery returns for it, or `None` when
    /// it returns none. Rows decode as after [`left_join`](Self::left_join).
    ///
    /// The subquery names the tables whose columns it uses with
    /// [`correlated_with`](Self::correlated_with). They must be in the query
    /// already. Its own `limit` counts for each row of the earlier tables, so
    /// this finds the newest order of each customer:
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "customers")]
    /// struct Customer {
    ///     id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "orders")]
    /// struct Order {
    ///     id: i32,
    ///     customer_id: i32,
    /// }
    ///
    /// struct Newest;
    ///
    /// impl Alias for Newest {
    ///     const NAME: &'static str = "newest";
    /// }
    ///
    /// let newest_order = select(())
    ///     .from(orders)
    ///     .correlated_with(customers)
    ///     .where_(eq(orders.customer_id, customers.id))
    ///     .order_by(desc(orders.id))
    ///     .limit(1)
    ///     .as_(orders.alias::<Newest>());
    /// // Each row is `(Customer, Option<Order>)`.
    /// let (sql, _) = select(())
    ///     .from(customers)
    ///     .left_join_lateral(newest_order, sql!("true"))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "customers"."id", "newest"."id", "newest"."customer_id" from "customers" left join lateral (select "orders"."id", "orders"."customer_id" from "orders" where "orders"."customer_id" = "customers"."id" order by "orders"."id" desc limit $1) "newest" on true"#
    /// );
    /// ```
    ///
    /// Pass `sql!("true")` as the condition when the subquery's own `where_`
    /// already picks the rows. Postgres rejects this join without an `on`.
    pub fn left_join_lateral<B: Table, O, I>(
        self,
        subquery: Subquery<B, O>,
        on: Condition<S::Left>,
    ) -> Select<S::Left, D, C>
    where
        C: OneSelect,
        S: Join<B>,
        O: OuterTables<S, I>,
    {
        const { check_name_is_free::<S, B>() };
        self.join("left", Lateral(subquery), on.into_sql())
    }

    /// `inner join lateral (subquery) on condition`: as
    /// [`left_join_lateral`](Self::left_join_lateral), but without the rows
    /// for which the subquery returns nothing.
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
    /// #[derive(Table)]
    /// #[table(name = "posts")]
    /// struct Post {
    ///     id: i32,
    ///     author_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "newest")]
    /// struct NewestPost {
    ///     id: i32,
    /// }
    ///
    /// let newest_post = select((posts.id,))
    ///     .from(posts)
    ///     .correlated_with(users)
    ///     .where_(eq(posts.author_id, users.id))
    ///     .order_by(desc(posts.id))
    ///     .limit(1);
    /// // Each row is `(User, NewestPost)`.
    /// let (sql, _) = select(())
    ///     .from(users)
    ///     .inner_join_lateral(newest_post.as_(newest), sql!("true"))
    ///     .to_sql();
    /// assert!(sql.contains(r#" from "users" inner join lateral (select "posts"."id" from "posts" where "#));
    /// ```
    pub fn inner_join_lateral<B: Table, O, I>(
        self,
        subquery: Subquery<B, O>,
        on: Condition<S::Inner>,
    ) -> Select<S::Inner, D, C>
    where
        C: OneSelect,
        S: Join<B>,
        O: OuterTables<S, I>,
    {
        const { check_name_is_free::<S, B>() };
        self.join("inner", Lateral(subquery), on.into_sql())
    }

    /// `cross join lateral (subquery)`: as
    /// [`inner_join_lateral`](Self::inner_join_lateral) without a condition.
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
    /// #[derive(Table)]
    /// #[table(name = "posts")]
    /// struct Post {
    ///     author_id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(subquery, name = "post_counts")]
    /// struct PostCount {
    ///     posts: i64,
    /// }
    ///
    /// let posts_of_user = select((count(),))
    ///     .from(posts)
    ///     .correlated_with(users)
    ///     .where_(eq(posts.author_id, users.id));
    /// // Each row is `(User, PostCount)`.
    /// let (sql, _) = select(())
    ///     .from(users)
    ///     .cross_join_lateral(posts_of_user.as_(post_counts))
    ///     .to_sql();
    /// assert!(sql.ends_with(
    ///     r#" cross join lateral (select count(*) as "posts" from "posts" where "posts"."author_id" = "users"."id") "post_counts""#
    /// ));
    /// ```
    pub fn cross_join_lateral<B: Table, O, I>(
        self,
        subquery: Subquery<B, O>,
    ) -> Select<S::Inner, D, C>
    where
        C: OneSelect,
        S: Join<B>,
        O: OuterTables<S, I>,
    {
        const { check_name_is_free::<S, B>() };
        self.join("cross", Lateral(subquery), None)
    }
}
