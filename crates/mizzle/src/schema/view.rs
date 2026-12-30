//! [`View`] and [`MaterializedView`]: Drizzle's `pgView('name').as(query)` and
//! `pgMaterializedView(..)` (`drizzle-orm/src/pg-core/view.ts`).
//!
//! The struct with `#[table(view)]` describes the columns, and the schema has the query.
//! The compiler compares the types of both, and `mizzle-kit` the names. A view that no
//! schema lists is Drizzle's `.existing()`: queries read it, and no migration creates it.

use crate::schema::{StorageParameters, ViewOptions};
use crate::type_rules::{FieldTypes, ListInScope, Nested, NoOuterTables, SqlQuery};
use crate::{ColumnInfo, Expr, FromSet, Select, ViewTable};

/// A view that a migration creates, for [`Schema::view`](crate::Schema::view): a query
/// with a name, which Postgres runs each time that somebody reads the view.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{Schema, View};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
///     city: String,
/// }
///
/// #[derive(Table)]
/// #[table(view, name = "new_yorkers")]
/// struct NewYorker {
///     id: i32,
///     name: String,
/// }
///
/// let query = select((users.id, users.name))
///     .from(users)
///     .where_(eq(users.city, "New York"));
/// let schema = Schema::new()
///     .table(users)
///     .view(View::new(new_yorkers, query));
///
/// assert_eq!(
///     schema.views()[0].definition,
///     r#"select "id", "name" from "users" where "users"."city" = 'New York'"#
/// );
/// ```
#[derive(Debug, Clone, PartialEq)]
#[must_use = "a view does nothing until it is passed to `Schema::view`"]
pub struct View(SchemaView);

impl View {
    /// The view that `view` describes, the table value of a struct with `#[table(view)]`.
    ///
    /// `query` lists the columns of the struct, with the same types and in the same order.
    /// `select(())` works too, when the struct has every column of the table. Postgres
    /// names the columns of a view after those of the query:
    ///
    /// - A column keeps its own name. When the field is called something else, name it with
    ///   [`as_`](crate::Column::as_), `users.id.as_("user_id")`. `mizzle-kit` refuses
    ///   another name.
    /// - An expression without a name, such as [`count()`](crate::count), gets the one of
    ///   its field.
    ///
    /// The query can also be a [`sql!`](crate::sql!). Nothing compares its columns with the
    /// struct before a query reads the view.
    ///
    /// Values are written into the text of the query, because a view has no parameters.
    pub fn new<T, Types, I>(view: T, query: impl ViewQuery<Types, I>) -> Self
    where
        T: ViewTable<Row: FieldTypes<Types>>,
    {
        Self(SchemaView::new(view, query, false))
    }

    /// Sets the options of the view, in place of those of an earlier call.
    ///
    /// ```
    /// use mizzle::prelude::*;
    /// use mizzle::{View, ViewOptions};
    ///
    /// # #[derive(Table)]
    /// # #[table(name = "users")]
    /// # struct User {
    /// #     id: i32,
    /// #     hidden: bool,
    /// # }
    /// #
    /// #[derive(Table)]
    /// #[table(view, name = "visible_users")]
    /// struct VisibleUser {
    ///     id: i32,
    /// }
    ///
    /// let query = select((users.id,)).from(users).where_(eq(users.hidden, false));
    /// // create view "visible_users" with (security_barrier = true) as (..)
    /// let _ = View::new(visible_users, query).with(ViewOptions {
    ///     security_barrier: Some(true),
    ///     ..ViewOptions::default()
    /// });
    /// ```
    pub fn with(mut self, options: ViewOptions) -> Self {
        self.0.options = options;
        self
    }
}

/// A view that keeps the rows of its query, for [`Schema::view`](crate::Schema::view).
/// They stay as they are until `refresh materialized view`, see
/// [Views](derive@crate::Table#views).
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{MaterializedView, Schema};
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     customer_id: i32,
/// }
///
/// #[derive(Table)]
/// #[table(view, name = "order_counts")]
/// struct OrderCount {
///     customer_id: i32,
///     orders: i64,
/// }
///
/// let counts = select((orders.customer_id, count()))
///     .from(orders)
///     .group_by(orders.customer_id);
/// let schema = Schema::new()
///     .table(orders)
///     .view(MaterializedView::new(order_counts, counts));
///
/// assert!(schema.views()[0].materialized);
/// ```
#[derive(Debug, Clone, PartialEq)]
#[must_use = "a view does nothing until it is passed to `Schema::view`"]
pub struct MaterializedView(SchemaView);

impl MaterializedView {
    /// The view that `view` describes, with the rows of `query`. Both are the same as for
    /// [`View::new`].
    pub fn new<T, Types, I>(view: T, query: impl ViewQuery<Types, I>) -> Self
    where
        T: ViewTable<Row: FieldTypes<Types>>,
    {
        Self(SchemaView::new(view, query, true))
    }

    /// Sets how Postgres stores and vacuums the view, in place of an earlier call.
    ///
    /// ```
    /// use mizzle::prelude::*;
    /// use mizzle::{MaterializedView, StorageParameters};
    ///
    /// # #[derive(Table)]
    /// # #[table(name = "orders")]
    /// # struct Order {
    /// #     customer_id: i32,
    /// # }
    /// #
    /// #[derive(Table)]
    /// #[table(view, name = "customers")]
    /// struct Customer {
    ///     customer_id: i32,
    /// }
    ///
    /// let query = select_distinct((orders.customer_id,)).from(orders);
    /// // create materialized view "customers" with (fillfactor = 90) tablespace "fast" as (..)
    /// let _ = MaterializedView::new(customers, query)
    ///     .tablespace("fast")
    ///     .with(StorageParameters {
    ///         fillfactor: Some(90),
    ///         ..StorageParameters::default()
    ///     });
    /// ```
    pub fn with(mut self, parameters: StorageParameters) -> Self {
        self.0.storage_parameters = parameters;
        self
    }

    /// Creates the view without running its query. Reading it is an error until the first
    /// `refresh materialized view`.
    ///
    /// This only matters when a migration creates the view, also when it has to create it
    /// again. Adding or removing it later changes nothing in the database.
    pub fn with_no_data(mut self) -> Self {
        self.0.with_no_data = true;
        self
    }

    /// The table access method that stores the view, instead of the default `heap`. A new
    /// one rewrites the view.
    pub fn using(mut self, access_method: &'static str) -> Self {
        self.0.using = Some(access_method);
        self
    }

    /// The tablespace that has the view, instead of the default one of the database. A new
    /// one moves the view, but not its indexes.
    pub fn tablespace(mut self, tablespace: &'static str) -> Self {
        self.0.tablespace = Some(tablespace);
        self
    }
}

/// One view of a [`Schema`](crate::Schema), as `mizzle-kit` reads it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SchemaView {
    /// The Postgres schema, or `None` for `public`.
    pub schema: Option<&'static str>,
    /// The name of the view.
    pub name: &'static str,
    /// The names of the columns that the struct has.
    pub columns: Vec<&'static str>,
    /// The names of the columns that the query returns, or `None` when it is written in
    /// [`sql!`](crate::sql!).
    pub query_columns: Option<Vec<&'static str>>,
    /// The query as SQL. Its values are literals.
    pub definition: String,
    /// Whether the view keeps its rows.
    pub materialized: bool,
    /// From [`View::with`]. A materialized view has none.
    pub options: ViewOptions,
    /// From [`MaterializedView::with`]. Only a materialized view has it, as the next three.
    pub storage_parameters: StorageParameters,
    /// Whether the view is created without its rows.
    pub with_no_data: bool,
    /// The table access method, or `None` for `heap`.
    pub using: Option<&'static str>,
    /// The tablespace, or `None` for the default one.
    pub tablespace: Option<&'static str>,
}

impl SchemaView {
    fn new<T: ViewTable, Types, I>(
        _view: T,
        query: impl ViewQuery<Types, I>,
        materialized: bool,
    ) -> Self {
        let query = query.into_text(T::COLUMNS);
        Self {
            schema: T::SCHEMA,
            name: T::NAME,
            columns: T::COLUMNS.iter().map(|column| column.name).collect(),
            query_columns: query.columns,
            definition: query.sql,
            materialized,
            options: ViewOptions::default(),
            storage_parameters: StorageParameters::default(),
            with_no_data: false,
            using: None,
            tablespace: None,
        }
    }
}

impl From<View> for SchemaView {
    fn from(view: View) -> Self {
        view.0
    }
}

impl From<MaterializedView> for SchemaView {
    fn from(view: MaterializedView) -> Self {
        view.0
    }
}

/// The text of a [`ViewQuery`].
#[derive(Debug)]
pub struct ViewQueryText {
    /// The names of the columns, or `None` when they are not known.
    columns: Option<Vec<&'static str>>,
    sql: String,
}

/// A query that a view can have, as [`View::new`] takes it: a [`Select`] whose rows have
/// the types `Types`, or a whole query in [`sql!`](crate::sql!). `I` is the marker of the
/// query's [column list](crate::type_rules::ListInScope). User code does not need to name
/// it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a query that a view can have",
    label = "expected a select, or a query in `sql!`"
)]
pub trait ViewQuery<Types, I> {
    /// The query for a view with these columns.
    fn into_text(self, columns: &[ColumnInfo]) -> ViewQueryText;
}

impl<S, D, C, Types, I> ViewQuery<Types, I> for Select<S, D, C>
where
    S: FromSet,
    S::Outer: NoOuterTables,
    C: ListInScope<S, I, Row: FieldTypes<Types>>,
{
    fn into_text(self, columns: &[ColumnInfo]) -> ViewQueryText {
        let mut clauses = self.into_clauses();
        clauses.name_unnamed_fields(columns);
        ViewQueryText {
            columns: Some(clauses.column_names()),
            sql: clauses.to_text_without_params(),
        }
    }
}

impl<Types> ViewQuery<Types, Nested> for Expr<(), SqlQuery> {
    fn into_text(self, _columns: &[ColumnInfo]) -> ViewQueryText {
        ViewQueryText {
            columns: None,
            sql: self
                .into_sql()
                .unwrap_or_default()
                .into_text_without_params(),
        }
    }
}
