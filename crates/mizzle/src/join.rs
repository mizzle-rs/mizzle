//! Joins of one more table onto a select: [`Select::inner_join`],
//! [`Select::left_join`], [`Select::right_join`], [`Select::full_join`] and
//! [`Select::cross_join`], ported from Drizzle's `PgSelectQueryBuilderBase`
//! join methods (`drizzle-orm/src/pg-core/query-builders/select.ts:300`).
//! For the lateral joins, see `lateral_join.rs`.
//!
//! Each takes a table or a [`Subquery`](crate::Subquery), and adds it to the
//! end of the FROM set tuple, which [`Join`] computes. `Option` marks a table
//! the joins can leave without a row, as Drizzle's `joinsNotNullableMap` does:
//! the new table after `left`, every earlier table after `right`, all of them
//! after `full`.
//!
//! Each also refuses to build when the query already has a table of that
//! name (`check_name_is_free`), where Drizzle throws `Alias ".." is already
//! used in this query` (`select.ts:315`).

use crate::table_info::check_name_is_free;
use crate::type_rules::OneSelect;
use crate::{Condition, FromItem, FromSet, Join, Select, Sql};

/// Appends ` <kind> join <item> on <condition>` to `sql`. Without a condition
/// there is no `on`: a cross join has none, and Drizzle drops an empty one
/// (`dialect.ts:404`).
pub(crate) fn push_join(sql: &mut Sql, kind: &'static str, item: impl FromItem, on: Option<Sql>) {
    sql.push_text(" ");
    sql.push_text(kind);
    sql.push_text(" join ");
    item.append_to(sql);
    if let Some(on) = on {
        sql.push_text(" on ");
        sql.append(on);
    }
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// `inner join table on condition`: only rows that match. Rows decode
    /// into the earlier tables' rows followed by `B`: `(A, B)` after a
    /// one-table select.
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
    /// }
    ///
    /// let query: Select<(UserTable, CityTable)> = select(())
    ///     .from(users)
    ///     .inner_join(cities, eq(users.city_id, cities.id));
    /// let (sql, _) = query.to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "users"."id", "users"."city_id", "cities"."id" from "users" inner join "cities" on "users"."city_id" = "cities"."id""#
    /// );
    /// ```
    pub fn inner_join<B: FromItem>(self, item: B, on: Condition<S::Inner>) -> Select<S::Inner, D, C>
    where
        C: OneSelect,
        S: Join<B::Table>,
    {
        const { check_name_is_free::<S, B::Table>() };
        self.join("inner", item, on.into_sql())
    }

    /// `left join table on condition`: every row of the earlier tables,
    /// with the matching row of `B` or `None`. Rows decode into
    /// `(A, Option<B>)` after a one-table select, and a further join adds
    /// its table to the tuple:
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
    /// #[derive(Table)]
    /// #[table(name = "pets")]
    /// struct Pet {
    ///     id: i32,
    ///     owner_id: Option<i32>,
    /// }
    ///
    /// let query: Select<(UserTable, Option<CityTable>)> = select(())
    ///     .from(users)
    ///     .left_join(cities, eq(users.city_id, cities.id));
    /// let (sql, _) = query.to_sql();
    /// assert!(sql.ends_with(r#" from "users" left join "cities" on "users"."city_id" = "cities"."id""#));
    ///
    /// let query: Select<(UserTable, Option<CityTable>, Option<PetTable>)> = select(())
    ///     .from(users)
    ///     .left_join(cities, eq(users.city_id, cities.id))
    ///     .left_join(pets, eq(pets.owner_id, users.id));
    /// let (sql, _) = query.to_sql();
    /// assert!(sql.ends_with(r#" left join "pets" on "pets"."owner_id" = "users"."id""#));
    /// ```
    pub fn left_join<B: FromItem>(self, item: B, on: Condition<S::Left>) -> Select<S::Left, D, C>
    where
        C: OneSelect,
        S: Join<B::Table>,
    {
        const { check_name_is_free::<S, B::Table>() };
        self.join("left", item, on.into_sql())
    }

    /// `right join table on condition`: every row of `B`, with the matching
    /// rows of the earlier tables or `None`, so every earlier table becomes
    /// an `Option`. Rows decode into `(Option<A>, B)` after a one-table
    /// select.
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
    /// let query: Select<(Option<UserTable>, CityTable)> = select(())
    ///     .from(users)
    ///     .right_join(cities, eq(users.city_id, cities.id));
    /// let (sql, _) = query.to_sql();
    /// assert!(sql.ends_with(r#" from "users" right join "cities" on "users"."city_id" = "cities"."id""#));
    /// ```
    pub fn right_join<B: FromItem>(self, item: B, on: Condition<S::Right>) -> Select<S::Right, D, C>
    where
        C: OneSelect,
        S: Join<B::Table>,
    {
        const { check_name_is_free::<S, B::Table>() };
        self.join("right", item, on.into_sql())
    }

    /// `full join table on condition`: every row of both sides, paired
    /// where they match, so every table becomes an `Option`. Rows decode
    /// into `(Option<A>, Option<B>)` after a one-table select.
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
    /// let query: Select<(Option<UserTable>, Option<CityTable>)> = select(())
    ///     .from(users)
    ///     .full_join(cities, eq(users.city_id, cities.id));
    /// let (sql, _) = query.to_sql();
    /// assert!(sql.ends_with(r#" from "users" full join "cities" on "users"."city_id" = "cities"."id""#));
    /// ```
    pub fn full_join<B: FromItem>(self, item: B, on: Condition<S::Full>) -> Select<S::Full, D, C>
    where
        C: OneSelect,
        S: Join<B::Table>,
    {
        const { check_name_is_free::<S, B::Table>() };
        self.join("full", item, on.into_sql())
    }

    /// `cross join table`: every row of the earlier tables with every row of
    /// `B`, so there is no condition. Rows decode into `(A, B)` after a
    /// one-table select.
    ///
    /// ```
    /// use mizzle::prelude::*;
    ///
    /// #[derive(Table)]
    /// #[table(name = "sizes")]
    /// struct Size {
    ///     id: i32,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "colors")]
    /// struct Color {
    ///     id: i32,
    /// }
    ///
    /// let query: Select<(SizeTable, ColorTable)> = select(()).from(sizes).cross_join(colors);
    /// let (sql, _) = query.to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "sizes"."id", "colors"."id" from "sizes" cross join "colors""#
    /// );
    /// ```
    pub fn cross_join<B: FromItem>(self, item: B) -> Select<S::Inner, D, C>
    where
        C: OneSelect,
        S: Join<B::Table>,
    {
        const { check_name_is_free::<S, B::Table>() };
        self.join("cross", item, None)
    }
}
