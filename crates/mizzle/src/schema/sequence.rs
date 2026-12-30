//! [`Sequence`]: Drizzle's `pgSequence(..)` (`drizzle-orm/src/pg-core/sequence.ts`).

use crate::SequenceOptions;

/// A sequence that belongs to no column, for [`Schema::sequence`](crate::Schema::sequence).
/// Postgres gives each number of it once, also to two transactions at the same time. A
/// number that was taken in a transaction that rolled back is lost.
///
/// For the key of a table use an [identity column](derive@crate::Table#identity-columns),
/// which has a sequence of its own.
///
/// ```
/// use mizzle::prelude::*;
/// use mizzle::{Schema, Sequence};
///
/// #[derive(Table)]
/// #[table(schema = "billing", name = "invoices")]
/// struct Invoice {
///     #[column(primary_key)]
///     id: i64,
///     #[column(default = sql!("nextval('billing.invoice_numbers')"))]
///     number: i64,
/// }
///
/// let invoice_numbers = Sequence::new("invoice_numbers")
///     .schema("billing")
///     .start_with(1000);
/// let schema = Schema::new().sequence(invoice_numbers).table(invoices);
///
/// assert_eq!(schema.sequences()[0].options.start_with, Some(1000));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "a sequence does nothing until it is passed to `Schema::sequence`"]
pub struct Sequence {
    /// The Postgres schema, or `None` for `public`.
    pub schema: Option<&'static str>,
    /// The name of the sequence.
    pub name: &'static str,
    /// How it counts.
    pub options: SequenceOptions,
}

impl Sequence {
    /// A sequence in `public` that counts 1, 2, 3 and so on, up to the largest `bigint`.
    pub fn new(name: &'static str) -> Self {
        Self {
            schema: None,
            name,
            options: SequenceOptions::default(),
        }
    }

    /// Puts the sequence into another Postgres schema than `public`.
    pub fn schema(mut self, schema: &'static str) -> Self {
        self.schema = Some(schema);
        self
    }

    /// Sets the step from one number to the next. A negative one counts down.
    pub fn increment(mut self, step: i64) -> Self {
        self.options.increment = Some(step);
        self
    }

    /// Sets the smallest number.
    pub fn min_value(mut self, number: i64) -> Self {
        self.options.min_value = Some(number);
        self
    }

    /// Sets the largest number.
    pub fn max_value(mut self, number: i64) -> Self {
        self.options.max_value = Some(number);
        self
    }

    /// Sets the first number. For a sequence that exists already this changes only where
    /// `alter sequence .. restart` starts, not its next number.
    pub fn start_with(mut self, number: i64) -> Self {
        self.options.start_with = Some(number);
        self
    }

    /// Lets each connection take `count` numbers at once. It is faster, but the numbers of
    /// two connections are not in the order in which they were given.
    pub fn cache(mut self, count: i64) -> Self {
        self.options.cache = Some(count);
        self
    }

    /// Starts again after the last number, so numbers repeat. Without this, asking for
    /// another number is an error then.
    pub fn cycle(mut self) -> Self {
        self.options.cycle = true;
        self
    }
}
