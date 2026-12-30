//! The [`Table`] trait: what a table value knows about its SQL table.
//! [`ReadableTable`] marks the tables and views that are in the database, and
//! [`StoredTable`] the tables that queries can also write. [`ViewTable`] marks the
//! views. [`FromItem`] is what `from` and the joins take: a readable table, a
//! [`Subquery`](crate::Subquery) or a [`cte`](crate::cte()).

use crate::{Cell, FromRow, Identity, Sql, SqlType, TableInfo, ToRows};

/// A SQL table, or a view or a [`Subquery`](crate::Subquery) that stands in FROM
/// like one. Implemented by the table type that `#[derive(Table)]` generates.
///
/// The derive turns a struct `Order` into a table type `OrderTable` that
/// implements this trait, and a table value of that type whose fields are the
/// typed columns.
///
/// ```
/// use mizzle::Table;
///
/// #[derive(Table)]
/// #[table(schema = "shop", name = "orders")]
/// struct Order {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// fn row_of<T: Table<Row = Order>>(_table: T) {}
/// row_of(orders);
/// assert_eq!(<OrderTable>::NAME, "orders");
/// assert_eq!(<OrderTable>::SCHEMA, Some("shop"));
/// assert!(<OrderTable>::COLUMNS[0].primary_key);
/// ```
pub trait Table: Sized {
    /// The struct the table was derived from. Selecting every column of the
    /// table decodes each row into it.
    type Row: FromRow;
    /// SQL name of the table, from `#[table(name = "...")]`.
    const NAME: &'static str;
    /// Postgres schema, from `#[table(schema = "...")]`. `None` leaves the
    /// table unqualified, so Postgres looks it up on the search path.
    const SCHEMA: Option<&'static str>;
    /// The columns, in struct field order.
    const COLUMNS: &'static [ColumnInfo];
    /// The [alias](crate::Alias) the table goes by in a query, or `None`
    /// for the table under its own name. When set, the table renders as
    /// `"schema"."name" "alias"` and its columns as `"alias"."column"`.
    const ALIAS: Option<&'static str> = None;
}

/// A [`Table`] that is in the database, a table or a view: a query can read it
/// by its name.
///
/// `#[derive(Table)]` implements it, except for a struct with
/// `#[table(subquery)]`, whose rows come from a query (see
/// [`Subquery`](crate::Subquery)).
///
/// ```
/// use mizzle::ReadableTable;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(view, name = "active_users")]
/// struct ActiveUser {
///     id: i32,
/// }
///
/// async fn is_empty<T: ReadableTable, D: Session>(db: &D, table: T) -> Result<bool, D::Error> {
///     Ok(db.count(table).await? == 0)
/// }
///
/// async fn nobody_is_active<D: Session>(db: &D) -> Result<bool, D::Error> {
///     is_empty(db, active_users).await
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table of the database",
    label = "expected a table",
    note = "a struct with `#[table(subquery)]` describes the rows of a subquery: pass `query.as_(table)` to `from` or a join, or `cte(table)` for a CTE",
    note = "a `sql!` in `from` or a join needs a table value that names its columns: `sql!(..).as_table(table)`"
)]
pub trait ReadableTable: Table {}

/// A [`ReadableTable`] whose rows a query can insert, update and delete.
///
/// `#[derive(Table)]` implements it, except for a struct with `#[table(view)]`
/// or `#[table(subquery)]`.
///
/// ```
/// use mizzle::StoredTable;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// fn delete_every_row<T: StoredTable>(table: T) -> String {
///     delete(table).to_sql().0
/// }
///
/// assert_eq!(delete_every_row(users), r#"delete from "users""#);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table that a query can write",
    label = "expected a table",
    note = "a struct with `#[table(view)]` or `#[table(subquery)]` can only be read"
)]
pub trait StoredTable: ReadableTable<Row: ToRows<Self>> {}

/// A [`ReadableTable`] that is a view, for [`View::new`](crate::View::new).
/// `#[derive(Table)]` implements it for a struct with `#[table(view)]`.
///
/// ```
/// use mizzle::{Table, ViewTable};
///
/// #[derive(Table)]
/// #[table(view, name = "order_counts")]
/// struct OrderCount {
///     orders: i64,
/// }
///
/// fn name_of<V: ViewTable>(_view: V) -> &'static str {
///     V::NAME
/// }
///
/// assert_eq!(name_of(order_counts), "order_counts");
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a view",
    label = "expected the table value of a struct with `#[table(view)]`"
)]
pub trait ViewTable: ReadableTable {}

/// What `from` and the joins of a select or an update read: a [`ReadableTable`],
/// a [`Subquery`](crate::Subquery) or a [`cte`](crate::cte()). User code does not
/// need to name it, except in a function that takes any of them.
///
/// ```
/// use mizzle::FromItem;
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// fn first_ten<F: FromItem>(item: F) -> Select<F::Table> {
///     select(()).from(item).limit(10)
/// }
///
/// let (sql, _) = first_ten(users).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" limit $1"#);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be in `from` or a join",
    label = "expected a table, a subquery or a CTE",
    note = "a subquery that calls `.correlated_with(table)` needs a lateral join, such as `left_join_lateral`"
)]
pub trait FromItem {
    /// The table whose columns the query can use. For a subquery or a CTE, the
    /// one that describes its rows.
    type Table: Table;

    /// Appends the item as FROM names it: `"schema"."name" "alias"`,
    /// `(select ..) "name"`, or the name of a CTE.
    fn append_to(self, sql: &mut Sql);
}

impl<T: ReadableTable> FromItem for T {
    type Table = T;

    fn append_to(self, sql: &mut Sql) {
        sql.push_table_ref(TableInfo::of::<T>());
    }
}

/// What a table knows about one of its columns. Read it, but let the derive build
/// it: a new version can add a field.
///
/// ```
/// use mizzle::{ColumnInfo, SqlType, Table};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     #[column(primary_key)]
///     id: i64,
///     #[column(name = "full_name")]
///     name: String,
/// }
///
/// let [id, name] = <UserTable>::COLUMNS else {
///     unreachable!("the struct has two fields")
/// };
/// assert!(id.primary_key);
/// assert_eq!(id.sql_type, Some(SqlType::new("bigint")));
/// assert_eq!(name.name, "full_name");
/// assert!(name.not_null);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ColumnInfo {
    /// SQL name of the column: the field name, or `#[column(name = "...")]`.
    pub name: &'static str,
    /// The Postgres type, for migrations: `#[column(sql_type = "..")]`, or
    /// without it the [`SQL_TYPE`](crate::IntoValue::SQL_TYPE) of the field's
    /// type. `None` when neither names one, and for a view or a subquery.
    pub sql_type: Option<SqlType>,
    /// Whether a migration makes the column `not null`: a primary key, an identity
    /// column, a serial, and every field that is not an `Option`. False for a view or a
    /// subquery.
    pub not_null: bool,
    /// Whether an insert that lists its columns must list this one: the field is not
    /// an `Option`, and Postgres has no default for it. False for a view or a
    /// subquery.
    pub needs_value: bool,
    /// Set by `#[column(primary_key)]`.
    pub primary_key: bool,
    /// Set for an identity column. An insert leaves out one of the kind
    /// [`Always`](crate::IdentityKind::Always).
    pub identity: Option<Identity>,
    /// Gives the default that the column has in the database, from
    /// `#[column(default = ..)]`. A migration writes it, see
    /// [`default_sql`](Self::default_sql). An insert only names it: `default`.
    pub default_value: Option<fn() -> Cell>,
    /// Gives the expression that Postgres computes the column from, from
    /// `#[column(generated = ..)]`. Only a migration writes it, see
    /// [`generated_sql`](Self::generated_sql), and an insert leaves the column out.
    pub generated_value: Option<fn() -> Cell>,
    /// Gives the value that an insert writes when a
    /// [`PartialRow`](crate::PartialRow) does not set the column. `None` writes
    /// `default`. From `#[column(default_fn = ..)]`, or without it from
    /// `on_update_fn`, unless the column has a `default` in the database.
    pub insert_fn: Option<fn() -> Cell>,
    /// Gives the value that an update writes when it does not set the column.
    /// From `#[column(on_update_fn = ..)]`.
    pub update_fn: Option<fn() -> Cell>,
}

/// Compares everything but the functions, because Rust gives a function no
/// reliable address to compare.
impl PartialEq for ColumnInfo {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.sql_type == other.sql_type
            && self.not_null == other.not_null
            && self.needs_value == other.needs_value
            && self.primary_key == other.primary_key
            && self.identity == other.identity
    }
}

impl Eq for ColumnInfo {}
