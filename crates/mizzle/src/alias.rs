//! Table aliases, Drizzle's `alias(table, 'name')`
//! (`drizzle-orm/src/alias.ts`): the same SQL table under another name, so
//! a query can read one table twice, as in a self-join.
//!
//! The table type that `#[derive(Table)]` generates takes the alias as a
//! type parameter: `UserTable` is the table itself (`UserTable<()>`), and
//! `UserTable<Customer>` is the table under the alias `Customer` names. The
//! two are different types, so the scope rules in
//! [`type_rules`](crate::type_rules) tell their columns apart.

use core::marker::PhantomData;

/// A table alias: a type of your own that names it. Pass it to the
/// generated `alias` method of a table value to get the aliased table.
///
/// The aliased table renders as `"users" "customer"` in FROM and joins,
/// and its columns as `"customer"."id"`. Its rows decode into the table's
/// own struct.
///
/// A join, or the `from` of an update, needs an alias when the query already
/// has a table of the same name. The build fails without one (`cargo build`,
/// not `cargo check`). Two tables in different schemas, both named with
/// `#[table(schema = "..")]`, do not need one.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     manager_id: Option<i32>,
/// }
///
/// struct Manager;
///
/// impl Alias for Manager {
///     const NAME: &'static str = "manager";
/// }
///
/// let manager = users.alias::<Manager>();
/// let query: Select<(UserTable, Option<UserTable<Manager>>)> = select(())
///     .from(users)
///     .left_join(manager, eq(manager.id, users.manager_id));
/// let (sql, _) = query.to_sql();
/// assert!(sql.ends_with(
///     r#" from "users" left join "users" "manager" on "manager"."id" = "users"."manager_id""#
/// ));
/// ```
///
/// An alias also names a CTE. One that holds whole rows of a table gets its
/// columns from [`cte_alias`](CteAlias), and one
/// [without rows](crate::Delete::as_cte) takes the alias itself.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an alias: the table needs one here, from `table.alias::<Name>()`",
    note = "`Name` is a type of your own that implements `mizzle::Alias`",
    note = "a write without `returning` has no rows, so `as_cte` takes `Name` itself: call `returning` first to read them"
)]
pub trait Alias {
    /// The alias in SQL.
    const NAME: &'static str;
}

/// The alias parameter of a generated table type: `()` for the table itself, an
/// [`Alias`], or a [`CteAlias`]. The derive uses it as the bound of that
/// parameter. User code does not need to name it.
///
/// ```
/// use mizzle::{Alias, TableAlias};
///
/// struct Customer;
///
/// impl Alias for Customer {
///     const NAME: &'static str = "customer";
/// }
///
/// assert_eq!(<() as TableAlias>::ALIAS, None);
/// assert_eq!(<Customer as TableAlias>::ALIAS, Some("customer"));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table alias",
    note = "implement `mizzle::Alias` for it"
)]
pub trait TableAlias {
    /// The alias in SQL, or `None` for the table itself.
    const ALIAS: Option<&'static str>;
}

impl TableAlias for () {
    const ALIAS: Option<&'static str> = None;
}

impl<A: Alias> TableAlias for A {
    const ALIAS: Option<&'static str> = Some(A::NAME);
}

/// The alias parameter of a table type whose rows a CTE holds, under the name
/// `A`. The generated `cte_alias` method of a table value gives such a type.
///
/// It is not the plain alias `A`, because that names the table itself: `from`
/// would then read every row of the table instead of the CTE.
///
/// ```
/// use mizzle::CteAlias;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     id: i32,
/// }
///
/// struct Newest;
///
/// impl Alias for Newest {
///     const NAME: &'static str = "newest";
/// }
///
/// let newest: OrderTable<CteAlias<Newest>> = orders.cte_alias::<Newest>();
/// let ten_newest = select(()).from(orders).order_by(desc(orders.id)).limit(10);
/// let (sql, _) = with([ten_newest.as_cte(newest)])
///     .select(())
///     .from(cte(newest))
///     .order_by(newest.id)
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"with "newest" as (select "id" from "orders" order by "orders"."id" desc limit $1) select "newest"."id" from "newest" order by "newest"."id""#
/// );
/// ```
#[derive(Debug, Clone, Copy)]
pub struct CteAlias<A>(PhantomData<fn() -> A>);

impl<A: Alias> TableAlias for CteAlias<A> {
    const ALIAS: Option<&'static str> = Some(A::NAME);
}
