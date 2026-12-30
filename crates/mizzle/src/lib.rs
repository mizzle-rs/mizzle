//! Typed SQL-like query builder for PostgreSQL, ported from Drizzle ORM.
//!
//! This crate builds SQL and describes tables. It has no runtime dependency on
//! tokio, a driver, networking or crypto crates, so a domain crate can depend
//! on it. To run queries, add the crate `mizzle-postgres`: its `Database` and
//! `Transaction` have the methods of [`Session`], where every query starts.
//!
//! A query that compares a column with a value of another type, or uses a
//! column of a table not in its FROM clause, does not compile. The
//! [`type_rules`] module explains how.
//!
//! ```
//! use mizzle::prelude::*;
//!
//! #[derive(Table)]
//! #[table(name = "users")]
//! struct User {
//!     id: i32,
//!     name: String,
//! }
//!
//! let (sql, params) = select(())
//!     .from(users)
//!     .where_(eq(users.name, "John"))
//!     .order_by(desc(users.id))
//!     .limit(10)
//!     .to_sql();
//! assert_eq!(
//!     sql,
//!     r#"select "id", "name" from "users" where "users"."name" = $1 order by "users"."id" desc limit $2"#
//! );
//! assert_eq!(params, [Value::Text("John".to_owned()), Value::I64(10)]);
//! ```
//!
//! # Coming from Drizzle
//!
//! The names are Drizzle's, in snake case. Most queries look the same, and these
//! forms differ:
//!
//! | Drizzle | Here |
//! |---|---|
//! | `pgTable('users', { .. })` | a struct with [`#[derive(Table)]`](derive@Table) |
//! | `pgView('totals').as(query)` | a struct with [`#[table(view)]`](derive@Table#views), and [`View::new(totals, query)`](View) in the [`Schema`] |
//! | `.default('placed')`, `.defaultNow()` | [`#[column(default = OrderStatus::Placed)]`, `#[column(default = sql!("now()"))]`](derive@Table#defaults) |
//! | `primaryKey({ columns: [t.a, t.b] })` | [`#[column(primary_key)]`](derive@Table) on both fields |
//! | `pgEnum`, `customType` | your own Rust type, see [Custom types](#custom-types) |
//! | `await db.select().from(users)` | [`db.select(())`](Session::select)`.from(users)`, run with [`.all()`](Select::all), [`.one()`](Select::one), [`.optional()`](Select::optional) or [`.stream()`](Select::stream) |
//! | `db.select({ id: users.id })` | [`db.select((users.id,))`](ColumnList), a row is a tuple |
//! | `.where(and(a, b))` | [`.where_(and([a, b]))`](Select::where_) |
//! | `or(...filters)` | [`.where_(or(filters))`](or), where an empty list matches nothing |
//! | `alias(users, 'parent')` | [`users.alias::<Parent>()`](Alias) |
//! | `query.as('totals')` | [`query.as_(totals)`](Select::as_) |
//! | `db.$with('totals').as(query)` | [`query.as_cte(totals)`](Select::as_cte), passed to [`db.with([..])`](Session::with) |
//! | `union(a, b)` | [`a.union(b)`](Select::union) |
//! | `db.query.users.findMany({ with: { posts: true } })` | [`db.select(()).from(users).with_many(posts, eq(posts.user_id, users.id))`](Select::with_many), a row is a pair `(User, Vec<Post>)` |
//! | `db.$count(users)` | [`db.count(users)`](Session::count) |
//! | `db.insert(users).values({ .. })` | [`db.insert(users).values(&user)`](InsertBuilder::values), or a [`PartialRow`] to leave columns out |
//! | `.onConflictDoUpdate({ .. })` | [`.on_conflict_do_update(..)`](Insert::on_conflict_do_update) with a [`DoUpdate`] |
//! | `db.update(users).set({ name: 'Jane' })` | [`db.update(users).set(users.name, "Jane")`](UpdateBuilder::set) |
//! | `` sql`lower(${users.name})` `` | [`sql!("lower({})", users.name)`](sql!) |
//! | `` db.execute(sql`..`) `` | [`db.execute(sql!(..))`](Session::execute) |
//! | `sql.placeholder('id')` | a field of a struct with [`#[derive(Placeholders)]`](derive@Placeholders) |
//! | `.prepare('by_id')`, `query.execute({ id: 1 })` | [`.prepare()`](Select::prepare), [`query.execute(&db, ById { id: 1 })`](Prepared::execute) |
//! | `db.transaction(async (tx) => { .. })` | `db.transaction(async \|tx\| { .. })` on the `Database` of `mizzle-postgres` |
//! | `db.transaction(.., { isolationLevel: 'serializable' })` | `db.transaction_with(TransactionOptions::serializable(), ..)`, also there |
//!
//! # Features
//!
//! - `jiff`: jiff's `Timestamp`, `civil::DateTime`, `civil::Date`,
//!   `civil::Time` and `Span` as the values of `timestamptz`, `timestamp`,
//!   `date`, `time` and `interval` columns, and the conversions of [`TimeTz`].
//! - `serde_json`: `serde_json::Value` as the value of `json` and `jsonb`
//!   columns.
//! - `uuid`: `uuid::Uuid` as the value of `uuid` columns.
//!
//! # Custom types
//!
//! Any type can be a column, a parameter and a selected value once it
//! implements [`IntoValue`] and [`FromValue`]: this is Drizzle's
//! `customType`. `Option<T>`, `Vec<T>` and `Vec<Vec<T>>` of the type then
//! work too, for nullable and array columns.
//!
//! Derive both for the common cases: a struct with one field is stored as
//! that field, and an enum without fields as a text label, in a `text`
//! column or a Postgres enum column.
//!
//! ```
//! use mizzle::prelude::*;
//!
//! #[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
//! pub struct OrderId(i64);
//!
//! #[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
//! pub enum OrderStatus {
//!     Placed,
//!     InTransit,
//!     #[mizzle(label = "canceled")]
//!     Cancelled,
//! }
//!
//! assert_eq!(OrderId(7).into_value(), Value::I64(7));
//! assert_eq!(OrderStatus::InTransit.into_value(), Value::Text("in_transit".to_owned()));
//! assert_eq!(OrderStatus::from_value(ValueRef::Text("canceled")), Ok(OrderStatus::Cancelled));
//! ```
//!
//! A label is the variant's name in snake case, unless the variant has a
//! `label`. Renaming a variant therefore changes its label, and rows stored
//! with the old one no longer read: add `label` with the old text to keep
//! them. [`LABELS`](IntoValue::LABELS) lists all of them.
//!
//! The column of such an enum is `text`. For a Postgres enum, name its type, and a
//! migration creates it:
//!
//! ```
//! use mizzle::prelude::*;
//!
//! #[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
//! #[pg_enum(schema = "orders", name = "order_status")]
//! pub enum OrderStatus {
//!     Placed,
//!     Shipped,
//! }
//!
//! assert_eq!(OrderStatus::LABELS, ["placed", "shipped"]);
//! assert_eq!(
//!     OrderStatus::SQL_TYPE.unwrap().to_string(),
//!     r#""orders"."order_status""#
//! );
//! ```
//!
//! `schema` is `public` when it is left out, whatever the schema of the table is.
//!
//! Write the impls yourself for any other type, such as one that checks the
//! stored value. `into_value` picks the [`Value`] variant of the column's
//! Postgres type, as `toDriver` does, and `from_value` reads the matching
//! [`ValueRef`], usually through the inner type's own `FromValue`, as
//! `fromDriver` does. Each derive also works alone, beside a hand-written
//! impl of the other trait. [`SQL_TYPE`](IntoValue::SQL_TYPE) is Drizzle's
//! `dataType`, which only a migration needs.
//!
//! The impls live next to the type. This crate has no driver dependency, so
//! a domain crate can have them and derive [`Table`]. A type from another
//! crate needs a newtype in your crate (Rust's orphan rule).
//!
//! ```
//! use mizzle::SqlType;
//! use mizzle::prelude::*;
//!
//! /// A tag stored as `text`.
//! #[derive(Debug, Clone, PartialEq)]
//! pub struct Tag {
//!     pub label: String,
//! }
//!
//! impl IntoValue for Tag {
//!     const SQL_TYPE: Option<SqlType> = Some(SqlType::new("text"));
//!
//!     fn into_value(self) -> Value {
//!         Value::Text(self.label)
//!     }
//! }
//!
//! impl FromValue for Tag {
//!     type Nullable = Option<Self>;
//!
//!     fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
//!         let label = String::from_value(value)?;
//!         if label.is_empty() {
//!             return Err(FromValueError::Invalid("a tag cannot be empty".to_owned()));
//!         }
//!         Ok(Tag { label })
//!     }
//! }
//!
//! #[derive(Table)]
//! #[table(name = "posts")]
//! struct Post {
//!     id: i32,
//!     main_tag: Tag,
//!     // A `text[]` column with nullable elements.
//!     tags: Vec<Option<Tag>>,
//! }
//!
//! let rust = Tag { label: "rust".to_owned() };
//! let (sql, params) = select(()).from(posts).where_(eq(posts.main_tag, rust)).to_sql();
//! assert_eq!(
//!     sql,
//!     r#"select "id", "main_tag", "tags" from "posts" where "posts"."main_tag" = $1"#
//! );
//! assert_eq!(params, [Value::Text("rust".to_owned())]);
//!
//! assert_eq!(
//!     Tag::from_value(ValueRef::Text("")),
//!     Err(FromValueError::Invalid("a tag cannot be empty".to_owned()))
//! );
//! ```
//!
//! A struct parsed from JSON works the same way: it writes `Value::Json`
//! with its JSON text and reads `ValueRef::Json`, with `serde_json` in your
//! crate and no feature of this one. A value that needs SQL around it (a
//! cast, a function call), which Drizzle's `toDriver` returns as `sql`, is
//! written with [`sql!`] in [`PartialRow::set`].

mod aggregates;
mod alias;
mod array;
mod array_conditions;
mod binary_form;
mod cell;
mod column;
mod column_alias;
mod column_definition;
mod comment;
mod conditions;
mod correlated_subquery;
mod cte;
mod decode_row;
mod delete;
mod distinct;
mod execute;
mod exists;
mod expr;
mod from_set;
mod geometry;
mod group_by;
mod identifier;
mod identity;
mod insert;
mod insert_cells;
mod insert_columns;
mod insert_select;
mod interval;
#[cfg(feature = "jiff")]
mod jiff_values;
mod join;
mod lateral_join;
mod literal;
mod migration;
mod nested_rows;
mod numeric;
mod on_conflict;
mod order_by;
mod param_ref;
mod partial_row;
mod placeholder;
mod prepared;
mod query_error;
mod row_count;
mod row_field;
mod row_lock;
mod row_stream;
mod schema;
mod select;
mod select_clauses;
mod select_row;
mod selection;
#[cfg(feature = "serde_json")]
mod serde_json_values;
mod session;
mod set_operators;
mod sql;
mod sql_cte;
mod sql_in_from;
mod sql_macro;
mod sql_type;
mod subquery_in_from;
mod subquery_value;
mod table;
mod table_count;
mod table_info;
mod text_functions;
mod time_tz;
pub mod type_rules;
mod update;
mod update_from;
#[cfg(feature = "uuid")]
mod uuid_values;
mod value;
mod value_ref;
mod with_many;
mod write_clauses;
mod write_condition;
mod write_cte;

pub use aggregates::{
    avg, avg_distinct, count, count_distinct, count_non_null, max, min, sum, sum_distinct,
};
pub use alias::{Alias, CteAlias, TableAlias};
pub use array::{ArrayElements, ArrayRef, ReadElement};
pub use array_conditions::{array_contained, array_contains, array_overlaps};
pub use cell::Cell;
pub use column::Column;
pub use column_alias::Aliased;
pub use comment::QueryComment;
pub use conditions::{
    Condition, and, between, eq, gt, gte, ilike, in_array, is_not_null, is_null, like, lt, lte, ne,
    not, not_between, not_ilike, not_in_array, not_like, or,
};
pub use correlated_subquery::Correlated;
pub use cte::{Cte, CteName, With, cte, with};
pub use decode_row::{DatabaseRow, DecodeError, FromRow};
pub use delete::{Delete, DeleteReturning, delete};
pub use distinct::select_distinct;
pub use execute::{Execute, ExecuteRows};
pub use exists::{exists, not_exists};
pub use expr::Expr;
pub use from_set::{FromSet, Join, JoinedTable, UpdateSource};
pub use geometry::{Line, Point};
pub use group_by::GroupKeys;
pub use identifier::{Identifier, identifier};
pub use identity::{Identity, IdentityKind, SequenceOptions};
pub use insert::{Insert, InsertBuilder, InsertReturning, ToRows, insert};
pub use insert_cells::InsertCells;
pub use insert_columns::{InsertColumns, ListedRows};
pub use insert_select::InsertQuery;
pub use interval::Interval;
pub use migration::Migration;
pub use nested_rows::{NestedRows, ReadField, RecordRef};
pub use numeric::{Numeric, ParseNumericError};
pub use on_conflict::{ConflictTarget, DoNothing, DoUpdate, excluded};
pub use order_by::{OrderBy, SortKeys, SortOperand, asc, desc};
pub use param_ref::ParamRef;
pub use partial_row::PartialRow;
pub use placeholder::{Placeholder, PlaceholderKey, Placeholders};
pub use prepared::{Prepared, PreparedQuery};
pub use query_error::QueryError;
pub use row_field::{Group, GroupRow, RowField, WholeTable};
pub use row_lock::RowLock;
pub use row_stream::RowStream;
pub use schema::{
    CheckOption, ForeignKeyTarget, Index, IndexKeys, IndexedValue, IntoIndex, IntoSchemaTable,
    IntoUniqueConstraint, KeyColumns, MaterializedView, References, ReferentialAction, Schema,
    SchemaCheck, SchemaForeignKey, SchemaIndex, SchemaIndexKey, SchemaTable,
    SchemaUniqueConstraint, SchemaView, Sequence, StorageParameters, TableDefinition,
    UniqueConstraint, VacuumIndexCleanup, View, ViewOptions, ViewQuery, ViewQueryText, define,
};
pub use select::{Select, SelectBuilder, select};
pub use select_row::{SelectRow, WholeRows};
pub use selection::{ColumnList, ListedField, SelectedField, Selection};
pub use session::Session;
pub use set_operators::Combined;
pub use sql::Sql;
pub use sql_type::{PgEnum, SqlType};
pub use subquery_in_from::Subquery;
pub use table::{ColumnInfo, FromItem, ReadableTable, StoredTable, Table, ViewTable};
pub use table_count::TableCount;
pub use table_info::TableInfo;
pub use text_functions::{
    concat, substring_for, substring_from, substring_from_for, substring_from_pattern,
    substring_similar,
};
pub use time_tz::TimeTz;
pub use update::{Update, UpdateBuilder, UpdateReturning, update};
pub use update_from::UpdateFrom;
pub use value::{IntoValue, Value};
pub use value_ref::{FromValue, FromValueError, ValueRef};
pub use with_many::{Children, WithMany};

/// Everything a query needs, for `use mizzle::prelude::*`.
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
/// let (sql, _) = select(()).from(users).where_(gt(users.id, 1)).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where "users"."id" > $1"#);
/// ```
pub mod prelude {
    pub use crate::{
        Alias, Column, Condition, Delete, DeleteReturning, DoNothing, DoUpdate, Expr, FromValue,
        FromValueError, Insert, InsertBuilder, InsertReturning, IntoValue, OrderBy, PartialRow,
        Placeholders, Prepared, RowLock, Select, SelectBuilder, Session, Subquery, Table, Update,
        UpdateBuilder, UpdateFrom, UpdateReturning, Value, ValueRef, and, array_contained,
        array_contains, array_overlaps, asc, avg, avg_distinct, between, concat, count,
        count_distinct, count_non_null, cte, delete, desc, eq, excluded, exists, gt, gte,
        identifier, ilike, in_array, insert, is_not_null, is_null, like, lt, lte, max, min, ne,
        not, not_between, not_exists, not_ilike, not_in_array, not_like, or, select,
        select_distinct, sql, substring_for, substring_from, substring_from_for,
        substring_from_pattern, substring_similar, sum, sum_distinct, update, with,
    };
}

/// Items that [`sql!`] and the derives expand to. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::selection::every_column;
    pub use crate::sql_macro::{Template, check_template};
}

/// Derives a table for an existing struct with named fields.
///
/// For a struct `Order` with `#[table(name = "orders")]` it generates, next
/// to the struct and with the struct's visibility:
///
/// - a table type `OrderTable` that implements the [`Table`] trait, with one
///   field per struct field, typed `Column<OrderTable, FieldType, K>`. `K` says
///   who fills the column, see [`Column`].
/// - a table value `orders` of that type, so queries write `orders.id`.
/// - a method `alias::<A>()` on the table value, which gives the same table
///   under the [`Alias`] `A`, typed `OrderTable<A>`. The table type's
///   parameter is the alias, and its default `()` is the table itself, so
///   `OrderTable` is `OrderTable<()>`. Rust does not fill in that default
///   in an expression, so read the [`Table`] constants as
///   `<OrderTable>::NAME`.
/// - an impl of [`FromRow`] for `Order`, which reads field `i` from column
///   `i`, so selected rows decode into the struct. Every field type must
///   implement [`FromValue`].
/// - an impl of [`ToRows<OrderTable<A>>`](ToRows) for `Order`, which writes
///   field `i` as the parameter of column `i`, so the struct can be
///   inserted. Every field type must implement [`IntoValue`] and [`Clone`].
/// - impls of [`ListedField`] and [`SelectedField`] for the table type, so the
///   table value can stand in a [column list](ColumnList) for all its columns.
/// - impls of [`ReadableTable`] and [`StoredTable`] for the table type, so
///   queries can read and write the table by its name, and of
///   [`DescribesRows`](type_rules::DescribesRows), so an alias of the table can
///   name the rows of a [subquery](Select::as_). A struct with `#[table(view)]`
///   gets [`ViewTable`] in place of [`StoredTable`] and [`ToRows`].
/// - an impl of [`FieldTypes`](type_rules::FieldTypes) for `Order`, which lets
///   the query of a [`View`] return whole rows.
/// - a method `cte_alias::<A>()` on the table value, which gives the name and
///   the columns of a [CTE](Select::as_cte) that holds whole rows of the table.
///
/// Nothing is added to the struct itself, so getters named like its fields
/// keep working, and private fields stay private.
///
/// The table value is a `const`. While it is in scope, a local variable with
/// the same name (`let orders = ..`) is read as that constant and fails to
/// compile. Name the local differently, or rename the value with `ident`.
///
/// # Attributes
///
/// On the struct, `#[table(..)]`:
///
/// - `name = "orders"` (required): the SQL table name. It also names the
///   table value, so it must be a Rust identifier unless `ident` is given.
/// - `schema = "shop"`: the Postgres schema. Without it the table name is not
///   schema-qualified.
/// - `ident = all_orders`: the name of the table value, instead of `name`.
/// - `view`: the struct describes a view of the database, materialized or not.
///   Queries read it like a table, and cannot insert, update or delete its
///   rows. On a field only `name` is allowed, and the fields need only
///   [`FromValue`]. See [Views](#views).
/// - `subquery`: the struct describes the rows of a [subquery](Select::as_) or a
///   [CTE](Select::as_cte), not a table of the database. `name` is then the
///   name of the subquery or the CTE, and `schema` is not allowed. On a field
///   only `name` is allowed, and the fields need only [`FromValue`], because
///   nothing inserts them.
///
/// On a field, `#[column(..)]`:
///
/// - `name = "full_name"`: the SQL column name. Defaults to the field name.
/// - `sql_type = "varchar(10)"`: the Postgres type, for a migration. Defaults to
///   the type that belongs to the field's Rust type (see [`IntoValue`]). The
///   compiler does not compare it with the field: a type that does not fit, such
///   as `integer` for an `i64`, fails when a query runs. Queries ignore it, except
///   that an insert that [lists its columns](InsertBuilder::columns) can leave out
///   a `serial`, `smallserial` or `bigserial`.
/// - `primary_key`: marks the column as the primary key. On several fields it
///   makes one key of them, in field order, Drizzle's
///   `primaryKey({ columns: [..] })`.
/// - `generated_always_as_identity`: Postgres numbers the rows itself. An
///   insert leaves the column out, unless it calls
///   [`overriding_system_value`](InsertBuilder::overriding_system_value), and
///   an update cannot set it. See [Identity columns](#identity-columns).
/// - `generated_by_default_as_identity`: Postgres numbers the rows, but a query
///   can write the column. An insert of the struct writes its value, and a
///   [`PartialRow`] can leave it out.
/// - `generated = sql!("{} * 2", orders.total)`: Postgres computes the column from
///   other columns. An insert leaves it out, and no query can set it. See
///   [Generated columns](#generated-columns).
/// - `default = OrderStatus::Placed`: the default of the column in the database,
///   for a migration. An insert that [lists its columns](InsertBuilder::columns)
///   can leave the column out. See [Defaults](#defaults).
/// - `default_fn = new_id` and `on_update_fn = now`: a Rust function that fills
///   the column when a query leaves it out. See
///   [Values from a function](#values-from-a-function).
///
/// # Example
///
/// ```
/// use mizzle::{Column, FromValue, IntoValue, Table};
///
/// #[derive(Clone, Copy, IntoValue, FromValue)]
/// pub struct OrderId(i64);
///
/// #[derive(Table)]
/// #[table(schema = "shop", name = "orders")]
/// pub struct Order {
///     #[column(primary_key)]
///     id: OrderId,
///     #[column(name = "total")]
///     total_cents: i64,
/// }
///
/// impl Order {
///     pub fn id(&self) -> OrderId {
///         self.id
///     }
/// }
///
/// let id: Column<OrderTable, OrderId> = orders.id;
/// assert_eq!(id.name(), "id");
/// assert_eq!(orders.total_cents.name(), "total");
/// assert_eq!(<OrderTable>::SCHEMA, Some("shop"));
/// ```
///
/// # Defaults
///
/// `default` is Drizzle's `.default(..)`. It takes what [`PartialRow::set`] takes
/// for the column: a value of the field's type, or a [`sql!`] for an expression
/// that Postgres evaluates for each row, Drizzle's `.defaultNow()` and
/// `.defaultRandom()`. A default for an `Option` field is an `Option` too:
/// `default = Some(1)`.
///
/// A migration writes the default into the table. An insert of a [`PartialRow`]
/// that leaves the column out writes the word `default`, so Postgres fills it.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Clone, IntoValue, FromValue)]
/// enum OrderStatus {
///     Placed,
///     Shipped,
/// }
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     #[column(default = OrderStatus::Placed)]
///     status: OrderStatus,
///     #[column(sql_type = "uuid", default = sql!("gen_random_uuid()"))]
///     public_id: String,
///     #[column(default = vec!["new".to_owned()])]
///     tags: Vec<String>,
/// }
///
/// let defaults: Vec<_> = <OrderTable>::COLUMNS
///     .iter()
///     .filter_map(|column| column.default_sql())
///     .collect();
/// assert_eq!(defaults, ["'placed'", "gen_random_uuid()", "'{new}'"]);
/// ```
///
/// The value is computed when a migration is generated, not for each row:
/// `default = Timestamp::now()` compiles, and gives every row the same time.
/// Write `default = sql!("now()")`.
///
/// Postgres takes no other column, no subquery and no bare `at time zone` in a
/// default. A column does not compile. Put parentheses around an expression with
/// a word as its operator: `sql!("(now() at time zone 'utc')")`.
///
/// # Identity columns
///
/// `generated_always_as_identity` and `generated_by_default_as_identity` are
/// Drizzle's `.generatedAlwaysAsIdentity()` and `.generatedByDefaultAsIdentity()`,
/// for a column of the type `smallint`, `integer` or `bigint`. A migration creates
/// the column with a sequence, which counts from 1 without any options. All of them
/// are optional (see [`SequenceOptions`]):
///
/// ```
/// use mizzle::Table;
///
/// #[derive(Table)]
/// #[table(name = "invoices")]
/// struct Invoice {
///     #[column(primary_key, generated_always_as_identity)]
///     id: i64,
///     #[column(generated_by_default_as_identity(
///         name = "invoice_numbers", // the name of the sequence
///         start_with = 1000,
///         increment = 10,
///         min_value = 1000,
///         max_value = 9990,
///         cache = 20,
///         cycle, // starts again at `min_value` after the last number
///     ))]
///     number: i32,
/// }
/// ```
///
/// Another `start_with` for a column that exists does not change its next number,
/// because Postgres uses it only when the sequence is restarted.
///
/// # Generated columns
///
/// `generated` is Drizzle's `.generatedAlwaysAs(..)`. It takes an expression of the
/// field's type, or a [`sql!`], over the columns of the same table. Postgres computes
/// the value when a row is written, and stores it:
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "lines")]
/// struct Line {
///     price: i32,
///     quantity: i32,
///     #[column(generated = sql!("{} * {}", lines.price, lines.quantity))]
///     total: i32,
/// }
///
/// let line = Line { price: 5, quantity: 2, total: 0 };
/// let (sql, _) = insert(lines).values(&line).to_sql();
/// assert_eq!(sql, r#"insert into "lines" ("price", "quantity") values ($1, $2)"#);
/// ```
///
/// Make the field an `Option` when the expression can give `NULL`. Postgres takes no
/// other generated column, no subquery and no function such as `now()`, which gives
/// another value each time.
///
/// # Values from a function
///
/// A function in Rust can fill a column that a query leaves out. It takes no
/// arguments and returns what [`PartialRow::set`] takes for the column: a value
/// of the field's type, or an [`Expr`] of it for SQL.
///
/// - `default_fn`, Drizzle's `$defaultFn`, fills the column in an insert of a
///   [`PartialRow`].
/// - `on_update_fn`, Drizzle's `$onUpdateFn`, fills it in every update and
///   [`DoUpdate`]. It also fills an insert of a [`PartialRow`], if the column
///   has neither a `default_fn` nor a [`default`](#defaults).
///
/// A value that the query sets always wins. The struct has a value for every
/// field, so an insert of the struct calls no function. An insert that
/// [lists its columns](InsertBuilder::columns) or takes them from a query
/// writes only those.
///
/// In SQL, name a column through the table value, as `next_version` does. A bare
/// `version + 1` is ambiguous in a [`DoUpdate`], and Postgres rejects it.
///
/// ```
/// use mizzle::prelude::*;
///
/// fn new_slug() -> String {
///     "post-1".to_owned()
/// }
///
/// fn next_version() -> Expr<i32, PostTable> {
///     sql!("{} + 1", posts.version)
/// }
///
/// #[derive(Table)]
/// #[table(name = "posts")]
/// struct Post {
///     #[column(default_fn = new_slug)]
///     slug: String,
///     #[column(default = 1, on_update_fn = next_version)]
///     version: i32,
///     title: String,
/// }
///
/// let post = PartialRow::new(posts).set(posts.title, "Hello");
/// let (sql, params) = insert(posts).values(&post).to_sql();
/// assert_eq!(
///     sql,
///     r#"insert into "posts" ("slug", "version", "title") values ($1, default, $2)"#
/// );
/// assert_eq!(params[0], Value::Text("post-1".to_owned()));
///
/// let (sql, _) = update(posts).set(posts.title, "Bye").to_sql();
/// assert_eq!(sql, r#"update "posts" set "version" = "posts"."version" + 1, "title" = $1"#);
/// ```
///
/// # Views
///
/// Drizzle's `pgView` and `pgMaterializedView` are a struct with
/// `#[table(view)]`. It names the columns of the view. Make a field an `Option`
/// when the query can give `NULL`, for example for a column of a left-joined
/// table.
///
/// A migration creates the view when the [`Schema`] has its query, as a [`View`]
/// or a [`MaterializedView`]. They also take the options of the view, such as
/// `security_invoker`. A view that no schema lists is Drizzle's `.existing()`:
/// queries read it, and migrations leave it alone.
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(view, name = "customer_totals")]
/// struct CustomerTotal {
///     customer_id: i32,
///     total_cents: Option<i64>,
/// }
///
/// async fn big_customers<D: Session>(db: &D) -> Result<Vec<CustomerTotal>, D::Error> {
///     db.select(())
///         .from(customer_totals)
///         .where_(gt(customer_totals.total_cents, Some(100_000)))
///         .all()
///         .await
/// }
///
/// // Drizzle's `db.refreshMaterializedView(customerTotals)`.
/// async fn refresh_totals<D: Session>(db: &D) -> Result<u64, D::Error> {
///     db.execute(sql!("refresh materialized view {}", customer_totals)).await
/// }
/// ```
pub use mizzle_macros::Table;

/// Derives the trait [`Placeholders`] for a struct that holds the values of a
/// [prepared](Prepared) query.
///
/// For a struct `UsersPage` it generates a struct `UsersPagePlaceholders` with the
/// same fields, each a [`Placeholder`] of the field's type.
/// `UsersPage::placeholders()` returns it.
///
/// Every field type must implement [`IntoValue`], and be the type of the column
/// that it is compared with or written to: an `Option` for a nullable column, and
/// for [`in_array`] a `Vec` of the column's type. The struct cannot have a
/// lifetime, so a text is a `String`.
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
/// #[derive(Placeholders)]
/// struct UsersPage {
///     name: String,
///     limit: i64,
/// }
///
/// let input = UsersPage::placeholders();
/// let query = select(())
///     .from(users)
///     .where_(eq(users.name, input.name))
///     .limit(input.limit);
/// assert_eq!(
///     query.to_sql().0,
///     r#"select "id", "name" from "users" where "users"."name" = $1 limit $2"#
/// );
///
/// // Runs with `page.execute(&db, UsersPage { name, limit: 10 })`.
/// let page: Prepared<UsersPage, Select<UserTable>> = query.prepare();
/// ```
///
/// A query without placeholders is run with `()`: `page.execute(&db, ())`.
pub use mizzle_macros::Placeholders;

/// Derives the trait [`IntoValue`] for a type of your own, to use it as a
/// query parameter.
///
/// - A struct with one field becomes the value of that field.
/// - An enum whose variants have no fields becomes a text label: the
///   variant's name in snake case, or the text of `#[mizzle(label = "..")]`
///   on the variant. Discriminants (`Placed = 1`) are not used.
/// - Its column is `text`, or the Postgres enum that
///   `#[pg_enum(schema = "..", name = "..")]` on the enum names. `schema` is optional.
///
/// Usually derived together with [`FromValue`](derive@FromValue). See
/// [Custom types](crate#custom-types).
///
/// ```
/// use mizzle::{IntoValue, Value};
///
/// #[derive(IntoValue)]
/// struct OrderId(i64);
///
/// #[derive(IntoValue)]
/// enum OrderStatus {
///     Placed,
///     #[mizzle(label = "sent")]
///     Shipped,
/// }
///
/// assert_eq!(OrderId(7).into_value(), Value::I64(7));
/// assert_eq!(OrderStatus::Placed.into_value(), Value::Text("placed".to_owned()));
/// assert_eq!(OrderStatus::Shipped.into_value(), Value::Text("sent".to_owned()));
/// ```
pub use mizzle_macros::IntoValue;

/// Derives the trait [`FromValue`] for a type of your own, to read it from a
/// database column.
///
/// Reads what [`IntoValue`](derive@IntoValue) writes, with the same labels
/// and the same `#[mizzle(label = "..")]`. A label that no variant has is
/// [`FromValueError::Invalid`].
///
/// ```
/// use mizzle::{FromValue, ValueRef};
///
/// #[derive(Debug, PartialEq, FromValue)]
/// struct OrderId(i64);
///
/// #[derive(Debug, PartialEq, FromValue)]
/// enum OrderStatus {
///     Placed,
///     Shipped,
/// }
///
/// assert_eq!(OrderId::from_value(ValueRef::I64(7)), Ok(OrderId(7)));
/// assert_eq!(OrderStatus::from_value(ValueRef::Text("placed")), Ok(OrderStatus::Placed));
///
/// let error = OrderStatus::from_value(ValueRef::Text("lost")).unwrap_err();
/// assert_eq!(error.to_string(), "`OrderStatus` has no label `lost`");
/// ```
pub use mizzle_macros::FromValue;
