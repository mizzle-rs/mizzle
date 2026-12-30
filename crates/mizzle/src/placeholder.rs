//! [`Placeholder`]: a place in a query whose value comes later, when the
//! prepared query runs. Drizzle's `sql.placeholder('name')`.
//!
//! A struct with `#[derive(Placeholders)]` declares the values, and
//! [`Placeholders::placeholders`] gives one placeholder for each field. A
//! placeholder goes where a value of its type goes, so its impls are the same as
//! those of a value: here for conditions, writes and [`sql!`](crate::sql!), and
//! in `type_rules/list_operand.rs` for lists. What runs the query is in
//! `prepared.rs`.

use core::any::TypeId;
use core::fmt;
use core::marker::PhantomData;

use crate::type_rules::{ColumnValue, Operand, Param, SqlArg};
use crate::{Cell, QueryError, Sql, Value};

/// The values of a prepared query: a struct with one field for each.
///
/// Derive it (see the [derive](derive@crate::Placeholders)). `()` implements it
/// too, for a query without placeholders.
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
/// #[derive(Placeholders)]
/// struct UsersPage {
///     min_id: i32,
///     limit: i64,
/// }
///
/// let input = UsersPage::placeholders();
/// let page: Prepared<UsersPage, Select<UserTable>> = select(())
///     .from(users)
///     .where_(gt(users.id, input.min_id))
///     .limit(input.limit)
///     .prepare();
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not hold the values of a prepared query",
    label = "expected a struct with `#[derive(Placeholders)]`, or `()` for a query without placeholders"
)]
pub trait Placeholders: Sized + 'static {
    /// The struct that [`placeholders`](Self::placeholders) returns: the same
    /// fields, each a [`Placeholder`] of the field's type.
    type Fields;

    /// One placeholder for each field, to use in a query where a value goes.
    fn placeholders() -> Self::Fields;

    /// The value of each field, in the order of the struct.
    fn into_values(self) -> Vec<Value>;
}

impl Placeholders for () {
    type Fields = ();

    fn placeholders() -> Self::Fields {}

    fn into_values(self) -> Vec<Value> {
        Vec::new()
    }
}

/// The place of a `V` in a query that is [prepared](crate::Prepared) and gets
/// the value each time it runs.
///
/// It comes from [`Placeholders::placeholders`], and goes where a value of type
/// `V` goes: in a condition, in `set` and `values`, in
/// [`limit`](crate::Select::limit) and in [`sql!`](crate::sql!). A
/// `Placeholder<Vec<V>>` is one array parameter, also in
/// [`in_array`](crate::in_array).
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::Placeholder;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     id: i32,
/// }
///
/// #[derive(Placeholders)]
/// struct ById {
///     id: i32,
/// }
///
/// let id: Placeholder<i32> = ById::placeholders().id;
/// let (sql, _) = select(()).from(users).where_(eq(users.id, id)).to_sql();
/// assert_eq!(sql, r#"select "id" from "users" where "users"."id" = $1"#);
/// ```
pub struct Placeholder<V> {
    key: PlaceholderKey,
    value: PhantomData<fn() -> V>,
}

impl<V> Placeholder<V> {
    /// The placeholder of the field called `name` of `P`, which is the value at
    /// `index` of [`Placeholders::into_values`]. The derive calls it.
    #[must_use]
    pub fn new<P: Placeholders>(index: usize, name: &'static str) -> Self {
        Self {
            key: PlaceholderKey {
                owner: TypeId::of::<P>(),
                index,
                name,
                needs_elements: false,
            },
            value: PhantomData,
        }
    }

    /// The parameter that stands for the value until the query runs.
    pub(crate) fn into_param(self) -> Value {
        Value::Placeholder(Box::new(self.key))
    }

    /// As [`into_param`](Self::into_param), for an array that must not be empty
    /// when the query runs.
    pub(crate) fn into_param_with_elements(mut self) -> Value {
        self.key.needs_elements = true;
        self.into_param()
    }
}

// Written out because a derive would require `V: Clone`, which the phantom type
// does not need.
impl<V> Clone for Placeholder<V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for Placeholder<V> {}

impl<V> fmt::Debug for Placeholder<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Placeholder").field(&self.key.name).finish()
    }
}

/// Which field of which [`Placeholders`] struct gives the value, as
/// [`Value::Placeholder`] holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceholderKey {
    /// The struct with the field.
    owner: TypeId,
    /// The place of the value in [`Placeholders::into_values`].
    index: usize,
    name: &'static str,
    /// Whether an empty array is an error, as for a list that an array operator
    /// gets directly.
    needs_elements: bool,
}

impl PlaceholderKey {
    /// The name of the field.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The place of the value in the values of `P`, or `None` when the
    /// placeholder belongs to another struct.
    pub(crate) fn index_in<P: Placeholders>(&self) -> Option<usize> {
        (self.owner == TypeId::of::<P>()).then_some(self.index)
    }

    pub(crate) fn needs_elements(&self) -> bool {
        self.needs_elements
    }

    /// The error of a query that runs without a value for this placeholder.
    pub(crate) fn missing_value(&self) -> QueryError {
        QueryError::MissingPlaceholderValue { name: self.name }
    }
}

// A placeholder has no `IntoValue`: inside another value, such as a `Vec`, the
// prepared query would not find it.

impl<V, S> Operand<V, S, Param> for Placeholder<V> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_param(self.into_param());
    }
}

impl<V, S> SqlArg<S, Param> for Placeholder<V> {
    fn append_to(self, sql: &mut Sql) {
        sql.push_param(self.into_param());
    }
}

impl<V, S> ColumnValue<V, S> for Placeholder<V> {
    fn into_cell(self) -> Cell {
        Cell::Value(self.into_param())
    }
}
