//! A check of what the rows of a select decode into, for the tests that need
//! no database.

use mizzle::Select;
use mizzle::type_rules::ListInScope;

/// Compiles only when each row of the query decodes into `Row`, Drizzle's
/// `Expect<Equal<..>>`. The other type parameters are inferred.
pub fn assert_row<Row, S, C: ListInScope<S, I, Row = Row>, I>(_query: &Select<S, (), C>) {}
