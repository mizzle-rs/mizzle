//! [`Select::with_many`]: a list of rows inside each row, such as the posts of
//! each user, Drizzle's `with: { posts: true }` of a relational query.
//!
//! Drizzle reads the list as JSON from a lateral join
//! (`drizzle-orm/src/pg-core/dialect.ts:81`). Here it is a subquery in the select
//! list, `array(select row(..) from ..)`, whose rows arrive in Postgres's binary
//! form and decode as every other row does (see `nested_rows.rs`). Postgres runs it
//! only for the rows that `limit` leaves.
//!
//! In the type of the query, [`WithMany`] goes around the column list. [`Children`]
//! is what the list is read from: anything that `from` takes, or a select with
//! clauses of its own.

use core::iter;
use core::marker::PhantomData;

use crate::select_row::DecodedRow;
use crate::table_info::check_outer_names_are_free;
use crate::type_rules::{ListInScope, NoOuterTables, OneSelect};
use crate::{
    ColumnList, Condition, Correlated, DatabaseRow, DecodeError, FromItem, FromSet, NestedRows,
    Select, SelectRow, Sql, WholeRows, and, select,
};

/// What a [`Select`] has in place of its column list `C` after
/// [`with_many`](Select::with_many). Each row is a pair: what `C` reads as, and a
/// `Vec` of the rows of the list. `Q` is the [`FromSet`] of the list, and `R` the
/// [`SelectRow`] of its rows.
///
/// ```
/// use mizzle::WithMany;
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
///     user_id: i32,
/// }
///
/// let query: Select<UserTable, (), WithMany<(), PostTable>> =
///     select(()).from(users).with_many(posts, eq(posts.user_id, users.id));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct WithMany<C, Q, R = WholeRows> {
    columns: PhantomData<fn() -> C>,
    children: PhantomData<fn() -> (Q, R)>,
}

impl<S, P, Q, R> SelectRow<S> for WithMany<P, Q, R>
where
    P: SelectRow<S>,
    Q: FromSet,
    R: SelectRow<Q>,
{
    type Row = (P::Row, Vec<R::Row>);

    const COLUMN_COUNT: usize = P::COLUMN_COUNT + 1;

    fn decode_row(row: &impl DatabaseRow) -> Result<Self::Row, DecodeError> {
        let parent = P::decode_row(row)?;
        // Postgres calls the column `array`. The table says more in an error.
        let name = Q::TABLES.first().map_or("", |table| table.name);
        let NestedRows(children) =
            row.decode::<NestedRows<DecodedRow<Q, R>>>(P::COLUMN_COUNT, name)?;
        // Unwrapping a one-field struct reuses the vector's allocation.
        Ok((parent, children.into_iter().map(|child| child.0).collect()))
    }
}

/// What the list of [`with_many`](Select::with_many) is read from: a [`FromItem`],
/// such as a table, for its whole rows, or a [`Select`] for a column list, a filter,
/// an order or a limit of its own.
///
/// ```
/// use mizzle::Children;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "posts")]
/// struct Post {
///     id: i32,
///     title: String,
/// }
///
/// fn first_ten<C: Children>(children: C) -> Select<C::From, (), C::Columns> {
///     children.into_select().limit(10)
/// }
///
/// let (sql, _) = first_ten(posts).to_sql();
/// assert_eq!(sql, r#"select "id", "title" from "posts" limit $1"#);
/// let (sql, _) = first_ten(select((posts.id,)).from(posts)).to_sql();
/// assert_eq!(sql, r#"select "id" from "posts" limit $1"#);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the list of `with_many`",
    label = "expected a table, or a select such as `select((posts.id,)).from(posts)`",
    note = "this select cannot call `with_many`, `correlated_with` or a set operator such as `union`"
)]
pub trait Children {
    /// The tables that the list reads.
    type From: FromSet;

    /// The column list, `()` for whole rows.
    type Columns: ColumnList;

    /// The query that returns the list.
    fn into_select(self) -> Select<Self::From, (), Self::Columns>;
}

impl<F: FromItem> Children for F {
    type From = F::Table;
    type Columns = ();

    fn into_select(self) -> Select<F::Table> {
        select(()).from(self)
    }
}

impl<Q, D, C> Children for Select<Q, D, C>
where
    Q: FromSet<Outer: NoOuterTables>,
    C: ColumnList,
{
    type From = Q;
    type Columns = C;

    fn into_select(self) -> Select<Q, (), C> {
        Select::from_clauses((), self.into_clauses())
    }
}

impl<S: FromSet, D, C> Select<S, D, C> {
    /// Adds a list of rows to each row, such as the posts of each user. The rows
    /// become pairs, `(User, Vec<Post>)`, and a user without posts has an empty list.
    ///
    /// `children` is a table, or a [`Select`] that picks columns, filters, sorts or
    /// limits the list. Its `limit` counts for each row, and without an `order_by`
    /// the order of the list is arbitrary. A [subquery](Select::as_) or a
    /// [CTE](crate::cte()) can stand in place of the table, as in `from`.
    ///
    /// `on` says which rows belong together. It can use the tables of both, and these
    /// need different names: give a table that is in both an [alias](crate::Alias).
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
    /// #[table(name = "posts")]
    /// struct Post {
    ///     id: i32,
    ///     user_id: i32,
    /// }
    ///
    /// async fn users_with_posts<D: Session>(db: &D) -> Result<Vec<(User, Vec<Post>)>, D::Error> {
    ///     db.select(())
    ///         .from(users)
    ///         .with_many(posts, eq(posts.user_id, users.id))
    ///         .all()
    ///         .await
    /// }
    ///
    /// let newest_ids = select((posts.id,)).from(posts).order_by(desc(posts.id)).limit(3);
    /// let (sql, _) = select((users.name,))
    ///     .from(users)
    ///     .with_many(newest_ids, eq(posts.user_id, users.id))
    ///     .to_sql();
    /// assert_eq!(
    ///     sql,
    ///     r#"select "name", array(select row("posts"."id") from "posts" where "posts"."user_id" = "users"."id" order by "posts"."id" desc limit $1) from "users""#
    /// );
    /// ```
    ///
    /// Create an index on the column that `on` compares, here `posts.user_id`.
    /// Postgres looks up the list of each row on its own, and without an index it
    /// reads the whole table each time. A foreign key does not create one.
    ///
    /// The other clauses of the query can stand before or after this one, and do not
    /// touch the list. A second call puts a pair around the first:
    /// `((User, Vec<Post>), Vec<Comment>)`.
    ///
    /// The list cannot call `with_many` itself. One row that belongs to each row of
    /// the list, such as the author of a post, is a join in its select. For a list
    /// in the list, such as the comments of each post, list a [`sql!`](crate::sql!)
    /// that reads a [`NestedRows`], such as
    /// `sql!(NestedRows<(i32,)>, "array(select row(id) from comments where post_id = {})", posts.id)`.
    ///
    /// Postgres does not say which type a column of a domain or of an extension has
    /// inside such a list, so it does not decode
    /// ([`FromValueError::UnknownType`](crate::FromValueError::UnknownType)). List it
    /// with a cast: `sql!(String, "{}::text", posts.author_email)`. The same holds for an
    /// enum column of a view, a subquery or a CTE. That of a table gets its cast here.
    ///
    /// A column of the list cannot have a name ([`as_`](crate::Column::as_)): the build
    /// fails (`cargo build`, not `cargo check`), as it does for two tables of one name.
    /// Postgres refuses an `order_by` in a list of
    /// [`select_distinct`](crate::select_distinct). Use
    /// [`distinct_on`](Select::distinct_on) there.
    pub fn with_many<M, R, I>(
        self,
        children: M,
        on: Condition<Correlated<M::From, S>>,
    ) -> Select<S, D, WithMany<C, M::From, R>>
    where
        C: OneSelect,
        M: Children,
        M::Columns: ListInScope<M::From, I, Rows = R>,
        R: SelectRow<M::From>,
    {
        const { check_outer_names_are_free::<M::From, S>() };
        const {
            assert!(
                !<M::Columns as ColumnList>::HAS_NAMES,
                "a column in the list of `with_many` cannot have a name: leave out `as_`, and sort by the column or the expression itself"
            );
        };

        let mut clauses = children.into_select().into_clauses();
        let filter = clauses.where_.take().map(Condition::new);
        clauses.where_ = if on.is_empty() {
            // Left out, it would give each row every row of the table. An empty
            // `where` makes Postgres refuse the query, as a join without `on`.
            Some(Sql::default())
        } else {
            and(iter::once(on).chain(filter)).into_sql()
        };
        clauses.return_records();
        self.with_nested_list(clauses)
    }
}
