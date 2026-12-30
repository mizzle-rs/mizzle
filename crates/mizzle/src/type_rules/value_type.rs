//! What Postgres can do with the type of a column: [`Text`] for `like` and the
//! text functions, [`Array`] for the array operators, [`Summable`] for `sum`
//! and `avg`.

use crate::{FromValue, Interval, Numeric};

/// A column value type that Postgres stores as text, so [`like`](crate::like),
/// [`ilike`](crate::ilike) and the text functions such as
/// [`concat`](crate::concat()) apply to its columns.
///
/// Implemented for `String`, and for an `Option` of any such type. Postgres has
/// no `like` for other types (`integer ~~ unknown` does not exist), so these do
/// not compile on an `i32` column. A type of your own stored as text can opt
/// in:
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::type_rules::Text;
///
/// #[derive(Debug, Clone, IntoValue, FromValue)]
/// struct Email(String);
///
/// impl Text for Email {
///     type Output = String;
/// }
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     email: Email,
/// }
///
/// let (sql, _) = select(()).from(users).where_(like(users.email, "%@example.com")).to_sql();
/// assert_eq!(sql, r#"select "email" from "users" where "users"."email" like $1"#);
/// ```
#[diagnostic::on_unimplemented(
    message = "a `{Self}` column is not a text",
    label = "`like`, `ilike`, `concat` and `substring` need a text column",
    note = "for a type of your own stored as text, implement `mizzle::type_rules::Text`"
)]
pub trait Text {
    /// The type of a text that a function such as [`concat`](crate::concat())
    /// computes from the column: `String`, or `Option<String>` for a nullable
    /// column. It is not the column's own type, because a changed text need not
    /// be a valid one, such as an email address.
    type Output: FromValue;
}

impl Text for String {
    type Output = String;
}

impl<V: Text> Text for Option<V> {
    type Output = Option<String>;
}

/// A column value type that is an array in Postgres, so
/// [`array_contains`](crate::array_contains) and the other array operators
/// apply to its columns.
///
/// Implemented for `Vec<E>`, and for an `Option` of any such type. `Vec<u8>` is
/// left out, because it is `bytea`. A type of your own stored as an array can
/// opt in:
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::type_rules::Array;
///
/// #[derive(Debug, Clone, IntoValue, FromValue)]
/// struct Labels(Vec<String>);
///
/// impl Array for Labels {
///     type Element = String;
/// }
///
/// #[derive(Table)]
/// #[table(name = "posts")]
/// struct Post {
///     labels: Labels,
/// }
///
/// let (sql, _) = select(()).from(posts).where_(array_contains(posts.labels, ["rust"])).to_sql();
/// assert_eq!(sql, r#"select "labels" from "posts" where "posts"."labels" @> $1"#);
/// ```
#[diagnostic::on_unimplemented(
    message = "a `{Self}` column is not an array",
    label = "`array_contains`, `array_contained` and `array_overlaps` need an array column",
    note = "for a type of your own stored as an array, implement `mizzle::type_rules::Array`"
)]
pub trait Array {
    /// The type of one element.
    type Element;
}

// The bound leaves out `Vec<u8>`: `u8` has no `FromValue`. Without
// `do_not_recommend`, rustc reports that instead of the message above.
#[diagnostic::do_not_recommend]
impl<E: FromValue> Array for Vec<E> {
    type Element = E;
}

#[diagnostic::do_not_recommend]
impl<V: Array> Array for Option<V> {
    type Element = V::Element;
}

/// A column value type that Postgres can add up, so [`sum`](crate::sum) and
/// [`avg`](crate::avg) apply to it.
///
/// Postgres returns a wider type than the column's, so that a large sum
/// still fits, and this trait names it:
///
/// | Column | `Sum` | `Average` |
/// |---|---|---|
/// | `i16`, `i32` | `i64` | [`Numeric`] |
/// | `i64` | [`Numeric`] | [`Numeric`] |
/// | [`Numeric`] | [`Numeric`] | [`Numeric`] |
/// | `f32` | `f32` | `f64` |
/// | `f64` | `f64` | `f64` |
/// | [`Interval`] | [`Interval`] | [`Interval`] |
///
/// jiff's `Span`, with the `jiff` feature, stays a `Span` in both. A type of
/// your own can opt in with the types of the column it is stored in:
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::Numeric;
/// use mizzle::type_rules::Summable;
///
/// #[derive(Debug, Clone, IntoValue, FromValue)]
/// struct Cents(i64);
///
/// impl Summable for Cents {
///     type Sum = Numeric;
///     type Average = Numeric;
/// }
///
/// #[derive(Table)]
/// #[table(name = "orders")]
/// struct Order {
///     total: Cents,
/// }
///
/// let total: Expr<Option<Numeric>, OrderTable> = sum(orders.total);
/// let query = select((total,)).from(orders);
/// assert_eq!(query.to_sql().0, r#"select sum("total") from "orders""#);
/// ```
#[diagnostic::on_unimplemented(
    message = "cannot add up `{Self}` values",
    label = "`sum` and `avg` need a number or an interval",
    note = "for a type of your own stored as a number, implement `mizzle::type_rules::Summable`"
)]
pub trait Summable {
    /// The type of Postgres's `sum` over the column.
    type Sum: FromValue;

    /// The type of Postgres's `avg` over the column.
    type Average: FromValue;
}

impl Summable for i16 {
    type Sum = i64;
    type Average = Numeric;
}

impl Summable for i32 {
    type Sum = i64;
    type Average = Numeric;
}

impl Summable for i64 {
    type Sum = Numeric;
    type Average = Numeric;
}

impl Summable for f32 {
    type Sum = f32;
    type Average = f64;
}

impl Summable for f64 {
    type Sum = f64;
    type Average = f64;
}

impl Summable for Numeric {
    type Sum = Numeric;
    type Average = Numeric;
}

impl Summable for Interval {
    type Sum = Interval;
    type Average = Interval;
}

impl<V: Summable> Summable for Option<V> {
    type Sum = V::Sum;
    type Average = V::Average;
}
