# M1 review: the tracer bullet

M1 took one select path through every layer: a derive on an existing struct,
a typed builder, SQL rendering, a tokio-postgres driver, row decoding, compile
errors, an rct-shaped crate and a benchmark. This file is the input for the
owner review. The loop stops until `Status:` in `docs/progress.md` is set back
to `running`.

State at the time of writing (2026-12-20): `mise run check` green, 61 nextest
tests, 51 doctests (44 core, 4 driver, 3 example), 6 trybuild cases, 5
ported Drizzle cases. About 2600 lines of Rust in `src/`
across the crates (core 1800, derive 340, driver 290, example 190).

## The API as it stands

```rust
use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::tokio_postgres::{self, NoTls};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderId(i64);

impl IntoValue for OrderId {
    fn into_value(self) -> Value { Value::I64(self.0) }
}
impl FromValue for OrderId {
    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        i64::from_value(value).map(OrderId)
    }
}

#[derive(Table)]
#[table(schema = "orders", name = "orders")] // generates the table value `orders`
pub struct Order {
    #[column(primary_key)]
    id: OrderId,
    status: OrderStatus, // text, with hand-written IntoValue and FromValue
    total_cents: i64,
}

impl Order {
    pub fn id(&self) -> OrderId { self.id } // getters named like fields keep working
}

let (client, connection) = tokio_postgres::connect(&url, NoTls).await?;
tokio::spawn(connection);
let db = Database::new(client);

let placed: Vec<Order> = db
    .select()
    .from(orders)
    .where_(and(eq(orders.status, OrderStatus::Placed), gt(orders.total_cents, 1000)))
    .order_by(desc(orders.total_cents))
    .limit(10)
    .offset(20)
    .await?;

let (sql, params) = select().from(orders).where_(eq(orders.id, id)).to_sql();
```

The full working version is `examples/rct-orders` (`src/domain.rs` and
`tests/orders.rs`).

Public items:

| Crate | Items |
|---|---|
| `mizzle` | `#[derive(Table)]` with `#[table(name, schema, ident)]` and `#[column(name, primary_key)]`. `Table`, `ColumnInfo`, `Column<T, V>`. `select()`, `SelectBuilder`, `Select` with `from`, `where_`, `order_by`, `limit`, `offset`, `to_sql`, and `IntoFuture` when started from a database. `eq`, `gt`, `and`, `Condition<S>`. `asc`, `desc`, `OrderBy<S>`. `Value`, `IntoValue` (parameters). `ValueRef`, `FromValue`, `FromValueError`, `FromRow`, `DatabaseRow`, `DecodeError` (rows). `Session` (implemented by drivers). `Sql` (no public constructor yet). `type_rules::{InScope, Operand, Here, There, Param}`. `prelude`. |
| `mizzle-postgres` | `Database::new(client)`, which implements `Session`. `Error` (`Postgres` or `Decode`). A re-export of `tokio_postgres`. |
| `mizzle-kit` | Empty until M6. |

Gaps against the spec's target API, each planned in a later milestone:
partial select `db.select((a, b))` and joins (M4), insert, update and delete
(M2), the condition set beyond `eq`, `gt`, `and` (M3), timestamps, uuid,
pg enums and the `default_now` attribute (M3), transactions (M5), a pool
(open question 4).

## Compiler errors for the two trybuild cases

Fixed point 3 asks that the first error line names the mismatch. Both do.
Full snapshots, taken with rustc 1.97.1, are in
`crates/mizzle/tests/compile_fail/`.

Comparing an `i64` column with a `&str` (`wrong_value_type.stderr`):

```text
error[E0277]: cannot compare a `i64` column with `&str`
  --> tests/compile_fail/wrong_value_type.rs:12:65
   |
12 |     let _ = select().from(orders).where_(eq(orders.total_cents, "a lot"));
   |                                          --                     ^^^^^^^ expected a `i64` value, or a `i64` column of a table in FROM
   |                                          |
   |                                          required by a bound introduced by this call
   |
help: the trait `Operand<i64, _, _>` is not implemented for `&str`
      but trait `Operand<String, _, Param>` is implemented for it
```

A column of a table that is not in FROM (`column_not_in_from.stderr`):

```text
error[E0277]: table `UserTable` is not in this query's FROM clause
  --> tests/compile_fail/column_not_in_from.rs:17:45
   |
17 |     let _ = select().from(orders).where_(eq(users.id, 1));
   |                                          -- ^^^^^^^^ this column's table is not in FROM
   |                                          |
   |                                          required by a bound introduced by this call
   |
help: the trait `InScope<OrderTable, _>` is not implemented for `UserTable`
  --> tests/compile_fail/column_not_in_from.rs:10:10
   |
10 | #[derive(Table)]
   |          ^^^^^
   = note: the query selects from `OrderTable`
```

The same message covers a foreign column as the right operand, in
`order_by` and in `desc` (three more snapshots). A struct field whose type
lacks `FromValue` gives `` error[E0277]: `OrderId` cannot be read from a
database column ``, pointing at the field.

## Benchmark

Select by primary key, one row of 1000, local Postgres 17, criterion
(`crates/mizzle-postgres/benches/select.rs`, decision #22). Time estimate
with its 95% interval, then the median:

| Run | tokio-postgres | mizzle | Difference |
|---|---|---|---|
| 2026-12-19 | 21.21 µs [20.91, 21.56], median 20.93 µs | 21.09 µs [20.84, 21.38], median 20.94 µs | −0.6%, median +0.05% |
| 2026-12-20, on battery, `power-saver` | 44.13 µs [43.49, 44.99], median 43.44 µs | 45.19 µs [44.38, 46.13], median 43.81 µs | +2.4%, median +0.9% |

mizzle stays within 3% of raw tokio-postgres with `prepare_cached`, inside
the spec's 10% target. The other four benchmarks in the spec (1000 rows,
join, insert 1, insert 1000) come with the features they need.

## Dependency counts

Unique crates in `cargo tree -e normal`, the package itself included,
measured 2026-12-20 and enforced by `mise run check:deps`:

| Crate | Count | Budget | Crates |
|---|---|---|---|
| `mizzle` | 8 | allowlist | itself, mizzle-macros, syn, quote, proc-macro2, unicode-ident, thiserror, thiserror-impl |
| `mizzle-macros` | 5 | syn, quote, proc-macro2 | itself, syn, quote, proc-macro2, unicode-ident |
| `mizzle-postgres` | 62 | 70 | adds tokio-postgres (`runtime`), futures-util, bytes, thiserror |
| `rct-orders` | 9 | same allowlist as `mizzle` | `mizzle` only |

No tokio, driver, networking or crypto crate reaches `mizzle` or the
example's domain crate (fixed point 7). Dev-dependencies: tokio, trybuild,
criterion (default features off).

## Design decisions taken

All in `docs/decisions.md`. The ones that shape the API:

- **#8 Table value.** The derive leaves the struct alone and writes
  `OrderTable` plus a `const orders`, named after the SQL table. Cost:
  `let orders = ..` fails while the const is in scope (E0308, documented).
- **#10, #13 Value bridging (open question 1).** The core owns `Value` and
  `ValueRef` enums, one variant per Postgres type, with `IntoValue` and
  `FromValue`. `postgres-types` was ruled out: it pulls crypto crates.
  Decoding is strict (`i64` reads only `bigint`).
- **#11, #18 Type rules.** Every query type carries its FROM set `S`.
  `InScope<S, I>` and `Operand<V, S, I>`, with `#[diagnostic::on_unimplemented]`,
  give the custom first lines above. The join impls for pairs exist already,
  because a second impl is what turns E0308 into the custom E0277.
- **#12 Select semantics.** `where_` and `order_by` replace an earlier call,
  as in Drizzle. `and(a, b)` is binary, so three conditions nest. `limit` and
  `offset` are `i64` parameters.
- **#14 Running queries.** `Session` is the driver trait, `db.select()` is a
  provided method, and `Select<S, &D>` implements `IntoFuture` with a boxed
  `Send` future (one allocation per query, inside the 3% above).
- **#15, #21 Driver.** One `tokio_postgres::Client`, binary parameters, rows
  decoded as they stream in, and a per-connection statement cache keyed by
  SQL text.
- **#17 Send check.** `tokio::spawn` with an `Arc<Database>` and a `Send`
  assertion on an `async fn handler(db: &Database)` future, without axum.
- **#19 Example.** `examples/rct-orders` is a real crate with only
  `mizzle` as a dependency, held to the core's allowlist.
- **#20 First ported cases.** pt1's first five need insert, jsonb,
  timestamps or `sql` selections, so the nearest five from pt2 (limit and
  pagination) were ported instead.
- **#23 Names.** `type_rules` is a public module, the markers left the crate
  root, the driver's wrapper is `PgParam`.

## What I would change, and what needs your call

In order of how much they affect later milestones:

1. **Variadic `and`.** Decide before M3 adds `or`. Drizzle's
   `and(...conditions)` renders flat and skips `undefined`, which is how
   dynamic filters are written. Here `and(a, b)` nests, and a list of
   optional filters has no form. I would make `and` and `or` take
   `impl IntoIterator<Item = Condition<S>>` (`and([a, b, c])`, and
   `and(filters)` for a `Vec`), rendering flat like Drizzle. It departs from
   the spec's `and(a, b)` by two brackets.
2. **Pool (open question 4).** `Database` is one connection and not `Clone`,
   so the spawn test wraps it in an `Arc`. I would pick deadpool-postgres
   (the spec measured it inside the 70-crate budget) at the start of M2 or
   M5, and then decide whether its `prepare_cached` replaces the own
   statement cache (#21).
3. **Table value name.** `orders` (spec look, `let orders` trap) or
   `ORDERS` (idiomatic, no trap). I would keep `orders`: it matches Drizzle
   and the spec, the trap fails at compile time with a rename hint, and
   `#[table(ident = ..)]` covers the rest.
4. **`Sql` and `Operand` are closed to users.** `Operand::append_to` takes
   `&mut Sql`, which has no public methods, so no user type can be an
   operand, and `Sql`'s doc example can only look at `Debug` output. I would
   open both together with `sql!` in M3, not earlier.
5. **A condition built away from its query needs its type.** Since #18,
   `let c = eq(users.id, 1);` fails with E0283 until it is written
   `let c: Condition<UserTable> = ..`. Conditions passed straight to
   `where_` are unaffected. I would accept this: it is the price of the
   custom FROM error and of join scopes.
6. **Text parameters allocate.** `Value::Text(String)` means every text
   parameter, including a `'static` enum label such as `"placed"`, is a new
   `String`. `Cow<'static, str>` would avoid it. Not measured, so I would
   change it only if the 1000-row or insert benchmarks in M8 show it.
7. **trybuild snapshots and CI's stable toolchain.** CI installs the latest
   stable, which can reword the snapshots and fail CI with no code change.
   Pinning the toolchain (`rust-toolchain.toml` at 1.97.1) would stop that at
   the cost of manual upgrades. CI has also never run on GitHub (M0 log).
8. **axum in the `Send` test.** The check uses the bound an axum handler
   needs, not axum itself. Adding axum as a dev-dependency makes the check
   literal and costs build time. I would leave it out.

Smaller points, no decision needed: the driver's `tests/select.rs` keeps its
own `OrderId` and `OrderStatus` (its `tests/common` is shared with files that
do not use them). `From<Column> for OrderBy<S>` only works for the first
table of a join, so M4 needs `asc(..)` or another trait for the second.
The statement cache will hold one entry per `in_array` list length (M3) and
must be cleared after `migrate` changes a selected column's type (M6).
