//! Which tables a query can use: [`InScope`], and [`OuterTables`] for a
//! subquery that uses tables of the query around it.

use core::marker::PhantomData;

use crate::{Correlated, JoinedTable, Table};

/// Table `Self` is part of the FROM set `S` at position `I`, so its columns
/// may appear in the query.
///
/// A query from one table `T` has the FROM set `T`, and only `T` is in scope.
/// After joins the FROM set is a tuple such as `(A, Option<B>, C)`, and every
/// table in it is in scope. `I` is inferred, user code never names it.
///
/// ```
/// use mizzle::Table;
/// use mizzle::type_rules::InScope;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// fn assert_in_scope<T: InScope<S, I>, S, I>() {}
/// assert_in_scope::<UserTable, UserTable, _>();
/// ```
#[diagnostic::on_unimplemented(
    message = "table `{Self}` is not in this query's FROM clause",
    label = "this column's table is not in FROM",
    note = "the query selects from `{S}`",
    note = "a subquery names a table of the outer query with `.correlated_with(table)`"
)]
pub trait InScope<S, I> {
    /// The table as it stands in the FROM set: `Self`, or `Option<Self>` when
    /// an outer join can leave it without a row, or when it is a table of the
    /// query around a correlated subquery. It decides what the table, one of
    /// its columns or a group of them reads as in the query's rows.
    type Joined: JoinedTable;
}

/// Position marker of [`InScope`]: the table is number `N` of a join's FROM set,
/// counted from 0. A FROM set of one table has it at 0.
#[derive(Debug, Clone, Copy)]
pub struct At<const N: usize>;

/// Position marker of [`InScope`] in a [`Correlated`] subquery: the table is
/// one of the subquery's own, at position `I`.
#[derive(Debug, Clone, Copy)]
pub struct Own<I>(PhantomData<fn() -> I>);

/// Position marker of [`InScope`] in a [`Correlated`] subquery: the table is
/// of the query around it, at position `I`.
#[derive(Debug, Clone, Copy)]
pub struct Outer<I>(PhantomData<fn() -> I>);

/// The FROM set of a whole query written in [`sql!`](crate::sql!), for
/// [`Session::execute`](crate::Session::execute),
/// [`Expr::as_cte`](crate::Expr::as_cte) and
/// [`InsertBuilder::select`](crate::InsertBuilder::select), or of one in FROM,
/// for [`Expr::as_table`](crate::Expr::as_table). The compiler cannot read
/// which tables the text names, so every table is in scope.
#[derive(Debug, Clone, Copy)]
pub struct SqlQuery;

/// Position marker of [`InScope`] in a [`SqlQuery`], where any table is in
/// scope.
#[derive(Debug, Clone, Copy)]
pub struct AnyTable;

impl<T: Table> InScope<T, At<0>> for T {
    type Joined = T;
}

/// `InScope` for a table at each position of a join's FROM set tuple, which
/// holds `T` or `Option<T>` in each place (see `JoinedTable`). The tuple is
/// passed as one token tree so it can repeat inside the positions.
macro_rules! in_scope_for_tuple {
    ($tuple:tt: $($n:literal $at:ident),+) => {
        $(in_scope_at!($tuple, $n, $at);)+
    };
}

macro_rules! in_scope_at {
    (($($table:ident),+), $n:literal, $at:ident) => {
        impl<T: Table, $($table: JoinedTable),+> InScope<($($table,)+), At<$n>> for T
        where
            $at: JoinedTable<Table = T>,
        {
            type Joined = $at;
        }
    };
}

in_scope_for_tuple!((A, B): 0 A, 1 B);
in_scope_for_tuple!((A, B, C): 0 A, 1 B, 2 C);
in_scope_for_tuple!((A, B, C, D): 0 A, 1 B, 2 C, 3 D);
in_scope_for_tuple!((A, B, C, D, E): 0 A, 1 B, 2 C, 3 D, 4 E);
in_scope_for_tuple!((A, B, C, D, E, F): 0 A, 1 B, 2 C, 3 D, 4 E, 5 F);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G): 0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J, K):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J, 10 K
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J, K, L):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J, 10 K, 11 L
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J, K, L, M):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J, 10 K, 11 L, 12 M
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J, K, L, M, N):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J, 10 K, 11 L, 12 M, 13 N
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J, K, L, M, N, O):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J, 10 K, 11 L, 12 M, 13 N, 14 O
);
in_scope_for_tuple!(
    (A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P):
        0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H,
        8 I, 9 J, 10 K, 11 L, 12 M, 13 N, 14 O, 15 P
);

impl<T: Table + InScope<S, I>, S, O, I> InScope<Correlated<S, O>, Own<I>> for T {
    type Joined = T::Joined;
}

impl<T: Table + InScope<O, I>, S, O, I> InScope<Correlated<S, O>, Outer<I>> for T {
    // `correlated_with(table)` does not say whether an outer join of the outer
    // query can leave `table` without a row.
    type Joined = <T::Joined as JoinedTable>::Optional;
}

impl<T: Table> InScope<SqlQuery, AnyTable> for T {
    type Joined = T;
}

/// The outer tables that a subquery names,
/// [`FromSet::Outer`](crate::FromSet::Outer), are all in the FROM set `S` of
/// the query that contains it. `I` lists their [`InScope`] positions as nested
/// pairs. It is inferred, user code never names it.
pub trait OuterTables<S, I> {}

impl<S> OuterTables<S, ()> for () {}

impl<O: Table + InScope<S, I>, Rest: OuterTables<S, J>, S, I, J> OuterTables<S, (I, J)>
    for (O, Rest)
{
}

/// The [`FromSet::Outer`](crate::FromSet::Outer) of a subquery that names no
/// outer table. Only such a subquery can stand in FROM without `lateral` or be
/// a CTE, because Postgres evaluates it without the rows of the tables beside
/// it. The query of an [insert](crate::InsertBuilder::select) has no tables
/// beside it.
#[diagnostic::on_unimplemented(
    message = "a query in FROM, in a CTE, in an insert or in `prepare` cannot use the columns of an outer table",
    label = "this query calls `.correlated_with(table)`"
)]
pub trait NoOuterTables {}

impl NoOuterTables for () {}
