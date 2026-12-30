//! [`ColumnList`] and [`Selection`]: a list of columns and expressions a query
//! returns, written as a tuple, such as `(users.id, sql!(String, "upper({})",
//! users.name))` in [`select`](crate::select()) and
//! [`Insert::returning_columns`](crate::Insert::returning_columns).
//!
//! There are two traits, because `select(..)` takes the list before it knows
//! the tables. `ColumnList` and its [`ListedField`]s render without them.
//! `Selection` and its [`SelectedField`]s say, for the FROM set of a query,
//! that the list fits and what its rows decode into.
//!
//! In a select a field can also be a group, which is a nested tuple, or a whole
//! table. How each field decodes is in `row_field.rs`, and which groups read as
//! an `Option` is decided in [`type_rules`](crate::type_rules).

use crate::type_rules::{GroupField, GroupTables, GroupValue, InScope, Nested, OneSelect};
use crate::{Column, Expr, FromValue, JoinedTable, RowField, SelectRow, Sql, Table, TableInfo};

/// The columns that a select returns, as [`select`](crate::select()) takes
/// them:
///
/// - `()` for whole rows: every column of every table, decoded into the tables'
///   structs.
/// - a tuple of 1 to 16 fields for a list, Drizzle's `db.select({ .. })`:
///   columns, [`sql!`](crate::sql!) expressions, groups of these, and whole
///   tables. Each row decodes into the tuple of their values.
///
/// The list comes before the tables, so it is checked when the query is
/// finished: when it runs, is rendered, or becomes a part of another query. A
/// column of a table that is not in the query then does not compile, and the
/// error points at the query, not at the column.
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     id: i64,
///     status: String,
///     total_cents: i64,
/// }
///
/// let (sql, _) = select((orders.id, orders.total_cents))
///     .from(orders)
///     .where_(eq(orders.status, "placed"))
///     .to_sql();
/// assert_eq!(
///     sql,
///     r#"select "id", "total_cents" from "orders" where "orders"."status" = $1"#
/// );
/// ```
///
/// A column of a table that an outer join can leave without a row reads
/// as an `Option`, and so does a column of an outer table in a
/// [correlated subquery](crate::Select::correlated_with). An expression keeps the
/// type it names, so give it an `Option` when it can be `NULL`:
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     name: String,
///     city_id: Option<i32>,
/// }
///
/// #[derive(Table)]
/// #[table(name = "cities")]
/// struct City {
///     id: i32,
///     name: String,
/// }
///
/// async fn city_names<D: Session>(
///     db: &D,
/// ) -> Result<Vec<(String, Option<String>, Option<i32>)>, D::Error> {
///     let length = sql!(Option<i32>, "length({})", cities.name);
///     db.select((users.name, cities.name, length))
///         .from(users)
///         .left_join(cities, eq(users.city_id, cities.id))
///         .all()
///         .await
/// }
/// ```
///
/// A condition reads as a `bool`, and a comparison with `NULL` is `NULL`, which is
/// then a decode error. List a condition on a nullable column, or on one of an
/// outer-joined table, in a `sql!` that names an `Option`:
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     age: Option<i32>,
/// }
///
/// async fn adults<D: Session>(db: &D) -> Result<Vec<(i32, Option<bool>)>, D::Error> {
///     let is_adult = sql!(Option<bool>, "{}", gte(users.age, Some(18)));
///     db.select((users.id, is_adult)).from(users).all().await
/// }
/// ```
///
/// A nested tuple is a group, and a table value stands for all its
/// columns and reads as the table's struct. When every column of a group
/// is of the same outer-joined table, the group is one `Option`, and its
/// columns keep their own types:
///
/// ```
/// use mizzle::prelude::*;
///
/// #[derive(Debug, PartialEq, Table)]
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
///     name: String,
/// }
///
/// async fn users_with_cities<D: Session>(
///     db: &D,
/// ) -> Result<Vec<(User, Option<(i32, String)>)>, D::Error> {
///     db.select((users, (cities.id, cities.name)))
///         .from(users)
///         .left_join(cities, eq(users.city_id, cities.id))
///         .all()
///         .await
/// }
/// ```
///
/// Such a group is `None` when all its values are `NULL`, as in Drizzle.
/// So a city that exists also reads as `None` if the group holds only
/// nullable columns and all are `NULL`: add the primary key to the group
/// to tell the two apart. A constant such as `sql!(i32, "1")` in the group
/// is never `NULL`, so a missing city is then a decode error. Keep it
/// outside the group. A group with columns of several tables is never an
/// `Option` itself, its columns are.
///
/// A subquery is a field after [`as_value`](crate::Select::as_value).
///
/// [`as_`](crate::Column::as_) names a column or an expression in the
/// result, to [sort](crate::Select::order_by) by it: see
/// [`Aliased`](crate::Aliased).
///
/// [`one`](crate::Select::one) and [`optional`](crate::Select::optional) return
/// the tuple too:
///
/// ```no_run
/// use mizzle::prelude::*;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// async fn name_of<D: Session>(db: &D, id: i32) -> Result<String, D::Error> {
///     let query = db.select((users.name,)).from(users).where_(eq(users.id, id));
///     let (name,) = query.one().await?;
///     Ok(name)
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column list",
    label = "expected `()` for whole rows, or a tuple of 1 to 16 columns, `sql!` expressions, tables or groups",
    note = "a list of one field is a tuple too: `(users.id,)`"
)]
pub trait ColumnList: OneSelect {
    /// Whether a field of the list has a name from [`as_`](crate::Column::as_). A
    /// list of rows inside a row cannot have one, see
    /// [`with_many`](crate::Select::with_many).
    const HAS_NAMES: bool;

    /// The fields as one piece of SQL, separated by `, `, in list order. It is
    /// empty for `()`. Columns are qualified in it: the query decides how to
    /// render them.
    fn into_sql(self) -> Sql;
}

impl ColumnList for () {
    const HAS_NAMES: bool = false;

    fn into_sql(self) -> Sql {
        Sql::default()
    }
}

/// One field of a [`ColumnList`], without a check of its table: a column, an
/// [`Expr`] such as a typed [`sql!`](crate::sql!), either of these with a name
/// ([`Aliased`](crate::Aliased)), a table, or a tuple of these as a group.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{ListedField, Sql};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
///     name: String,
/// }
///
/// fn render(field: impl ListedField) -> Sql {
///     let mut sql = Sql::default();
///     field.append_to(&mut sql);
///     sql
/// }
///
/// assert_ne!(render(users.id), render(users));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be in a column list",
    label = "expected a column, a `sql!` expression, a table or a group"
)]
pub trait ListedField {
    /// Whether the field, or a field of a group, has a name from
    /// [`as_`](crate::Column::as_).
    const HAS_NAME: bool = false;

    /// Appends the field to `sql`.
    fn append_to(self, sql: &mut Sql);
}

/// A tuple of 1 to 16 fields that a query returns, Drizzle's partial
/// selection object (`{ id: users.id, name: sql`upper(..)` }`) without the
/// keys. Each field is a [`SelectedField`], and [`Selection::Row`] says how a
/// row decodes, field by field, in list order.
///
/// `S` is the query's FROM set: every column's table must be in it, by the
/// same rule as conditions (see [`type_rules`](crate::type_rules)). `I` is
/// the tuple of the fields' markers. It is inferred, user code never names
/// it.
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
/// let query: InsertReturning<UserTable, (i32, String)> = insert(users)
///     .values(&PartialRow::new(users).set(users.name, "John"))
///     .returning_columns((users.id, sql!(String, "upper({})", users.name)));
/// let (sql, _) = query.to_sql();
/// assert_eq!(
///     sql,
///     r#"insert into "users" ("id", "name") values (default, $1) returning "id", upper("name")"#
/// );
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a tuple of columns or expressions of `{S}`",
    label = "expected a tuple of 1 to 16 columns, `sql!` expressions, tables or groups"
)]
pub trait Selection<S, I>: ColumnList {
    /// The tuple of the fields' [`SelectedField::Value`]s, which says how a
    /// result row decodes.
    type Row: SelectRow<S>;
}

/// One field of a [`Selection`], in a query whose FROM set is `S`. Its value
/// decodes into [`SelectedField::Value`]:
///
/// - A column of a table in `S`: the column's type, as an `Option` when an
///   outer join can leave the column's table without a row, or when the table
///   is one of the query around a [correlated](crate::Correlated) one.
/// - An [`Expr`] such as a typed [`sql!`](crate::sql!): the type it names. An
///   empty expression renders as `null`.
/// - Either of these with a name, [`Aliased`](crate::Aliased): the same type.
/// - A group, a tuple of 1 to 16 columns and expressions: a
///   [`Group`](crate::Group) or an `Option` of one.
/// - A table in `S`, for all its columns: a
///   [`WholeTable`](crate::WholeTable). `#[derive(Table)]` writes this impl.
///
/// The `returning_columns` of an insert and a delete takes only columns and
/// expressions, like Drizzle's `returning`. An update's takes every kind.
///
/// `I` is the [`InScope`] position of the column or the table, [`Nested`] for
/// an expression, or the tuple of the fields' markers for a group. It is
/// inferred, user code never names it.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::SelectedField;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     name: String,
/// }
///
/// fn decodes_into<V, I>(_field: impl SelectedField<UserTable, I, Value = V>) {}
///
/// decodes_into::<String, _>(users.name);
/// decodes_into::<i32, _>(sql!("length({})", users.name));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be returned by a query from `{S}`",
    label = "expected a column of a table in this query, a `sql!` expression, a table or a group"
)]
pub trait SelectedField<S, I>: ListedField {
    /// What the field decodes into.
    type Value: RowField;
}

impl<T: Table + InScope<S, I>, V: FromValue, K, S, I> SelectedField<S, I> for Column<T, V, K> {
    type Value = <T::Joined as JoinedTable>::Value<V>;
}

impl<V: FromValue, S> SelectedField<S, Nested> for Expr<V, S> {
    type Value = V;
}

impl<T: Table, V, K> ListedField for Column<T, V, K> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_column(self);
    }
}

impl<V, S> ListedField for Expr<V, S> {
    fn append_to(self, sql: &mut Sql) {
        match self.into_sql() {
            Some(inner) => sql.append(inner),
            None => sql.push_text("null"),
        }
    }
}

/// Every column of table `T`, in field order, as the list of a
/// [`Selection`]: what `returning()` returns.
pub fn every_column<T: Table>() -> Sql {
    Sql::every_column_of(&[TableInfo::of::<T>()])
}

/// Nested pairs, `(A, (B, ()))`, as [`GroupTables`] takes them.
macro_rules! nested_pairs {
    () => { () };
    ($first:ty $(, $rest:ty)*) => { ($first, nested_pairs!($($rest),*)) };
}

// For tuples of 1 to 16 fields: `ColumnList` and `Selection` for the whole
// list, and `ListedField` and `SelectedField` for a group inside it. Each
// element is `index Field Marker`.
macro_rules! tuple_selection {
    ($($index:tt $field:ident $marker:ident),+) => {
        impl<S, $($field, $marker),+> SelectedField<S, ($($marker,)+)> for ($($field,)+)
        where
            $($field: GroupField<S, $marker>,)+
            nested_pairs!($($field::Table),+): GroupTables,
            <nested_pairs!($($field::Table),+) as GroupTables>::Sum:
                GroupValue<($($field::Own,)+), ($($field::Value,)+)>,
        {
            type Value = <<nested_pairs!($($field::Table),+) as GroupTables>::Sum as GroupValue<
                ($($field::Own,)+),
                ($($field::Value,)+),
            >>::Value;
        }

        impl<$($field: ListedField),+> ListedField for ($($field,)+) {
            const HAS_NAME: bool = <Self as ColumnList>::HAS_NAMES;

            fn append_to(self, sql: &mut Sql) {
                sql.append(self.into_sql());
            }
        }

        impl<S, $($field, $marker),+> Selection<S, ($($marker,)+)> for ($($field,)+)
        where
            $($field: SelectedField<S, $marker>,)+
        {
            type Row = ($($field::Value,)+);
        }

        impl<$($field: ListedField),+> ColumnList for ($($field,)+) {
            const HAS_NAMES: bool = $($field::HAS_NAME)||+;

            fn into_sql(self) -> Sql {
                let mut sql = Sql::default();
                $(
                    if !sql.is_empty() {
                        sql.push_field_separator();
                    }
                    self.$index.append_to(&mut sql);
                )+
                sql
            }
        }
    };
}

tuple_selection!(0 F0 I0);
tuple_selection!(0 F0 I0, 1 F1 I1);
tuple_selection!(0 F0 I0, 1 F1 I1, 2 F2 I2);
tuple_selection!(0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3);
tuple_selection!(0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4);
tuple_selection!(0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5);
tuple_selection!(0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6);
tuple_selection!(0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9, 10 F10 I10
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9, 10 F10 I10, 11 F11 I11
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9, 10 F10 I10, 11 F11 I11, 12 F12 I12
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9, 10 F10 I10, 11 F11 I11, 12 F12 I12, 13 F13 I13
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9, 10 F10 I10, 11 F11 I11, 12 F12 I12, 13 F13 I13, 14 F14 I14
);
tuple_selection!(
    0 F0 I0, 1 F1 I1, 2 F2 I2, 3 F3 I3, 4 F4 I4, 5 F5 I5, 6 F6 I6, 7 F7 I7, 8 F8 I8,
    9 F9 I9, 10 F10 I10, 11 F11 I11, 12 F12 I12, 13 F13 I13, 14 F14 I14, 15 F15 I15
);
