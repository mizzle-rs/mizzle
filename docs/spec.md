# mizzle spec

## Goal

A Rust port of Drizzle ORM for PostgreSQL. It ports Drizzle's SQL-like query
builder with compile-time types. Rows map into the caller's own structs. It
also ports drizzle-kit-style migrations. It stays as light and fast as Drizzle:
a thin layer that builds SQL and decodes rows, with no ORM runtime.

The first consumer is rct (sibling repo `../rct`). Each rct service is a
modular monolith on one Postgres, with one schema per module. Its domain types
live in a `core` crate that must not depend on tokio or a driver.

## Target API

The snippet below shows the intended shape. The exact Rust form of the lines
marked `illustrative` is decided during the milestones and recorded in
`docs/decisions.md`.

```rust
use mizzle::prelude::*;

#[derive(Table)]
#[table(schema = "orders", name = "orders")] // generates the table value `orders`
pub struct Order {
    #[column(primary_key)]
    id: OrderId,           // newtype with a value-trait impl
    customer_id: Uuid,
    status: OrderStatus,   // Rust enum stored as text or a pg enum
    total_cents: i64,
    #[column(default = sql!("now()"))]
    created_at: Timestamp,
}

impl Order {
    pub fn id(&self) -> OrderId { self.id } // getters named like fields keep working
}

let placed: Vec<Order> = db
    .select(()) // `()` selects whole rows
    .from(orders)
    .where_(and([eq(orders.status, OrderStatus::Placed), gt(orders.total_cents, 1000)]))
    .order_by(desc(orders.created_at))
    .limit(10)
    .all()
    .await?;

let rows: Vec<(Order, Option<Line>)> = db
    .select(())
    .from(orders)
    .left_join(lines, eq(lines.order_id, orders.id))
    .where_(eq(orders.customer_id, customer))
    .all()
    .await?;

let totals: Vec<(OrderId, i64)> = db.select((orders.id, orders.total_cents)).from(orders).limit(10).all().await?;

let (sql, params) = db.select(()).from(orders).where_(eq(orders.id, id)).to_sql();

db.insert(orders).values(&order).returning().await?;           // illustrative
db.update(orders).set(/* ... */).where_(eq(orders.id, id)).await?; // illustrative
db.delete(orders).where_(eq(orders.id, id)).await?;

db.transaction(async |tx| { tx.insert(orders).values(&order).await?; Ok(()) }).await?; // illustrative
let tx = db.begin().await?; /* ... */ tx.commit().await?;     // drop without commit = rollback
```

### Fixed points

Change one only after recording in `docs/decisions.md` why the fixed form is
impossible, with the compiler output that proves it.

1. **Tables on existing structs.** `#[derive(Table)]` works on an existing
   struct, including one with private fields and getter methods named like its
   fields. Columns live on a generated table value (`orders.id`), never as
   associated items of the struct: rct's `Order` has `fn id(&self)`, and an
   associated `const id` beside it fails with E0592 (duplicate definitions).
2. **Drizzle's shape and names.** Builders:
   `db.select((cols)).from(t).where_(c)`, with `db.select(())` for whole rows
   (owner's decision #104),
   `db.insert(t).values(..)`,
   `db.update(t).set(..)` (`from` and its joins go before `set`, decision
   #80), `db.delete(t)`. Conditions are free functions named
   as in Drizzle, in snake_case (`eq`, `and`, `in_array`, `is_null`). `where`
   is a Rust keyword, so the method is `where_`.
3. **Type errors at compile time.** Two mistakes must fail to compile:
   comparing a column to a value of another type, and using a column of a
   table that is not in the query's FROM/JOIN set. The first error line names
   the mismatch. trybuild snapshots check this.
4. **Joins.** A join query is one SQL statement. Results come back as tuples,
   and a left-joined table comes back as `Option<T>`.
5. **Explicit database value.** A select runs with `.all()`, `.one()`,
   `.optional()` or `.stream()` (#104, #183), a write when awaited (`IntoFuture`), against a `db`
   value passed in explicitly: a pool, a connection or a transaction. No
   global or task-local connection. Every future is `Send`: a query compiles
   inside an axum handler and inside `tokio::spawn` (with a cloned `db`),
   checked by a test that does both.
6. **SQL without a database.** `.to_sql()` returns the SQL text and the
   parameters without touching a database.
7. **Driver-free core.** The `mizzle` crate (tables, columns, expressions,
   builders, SQL rendering) has no runtime dependency on tokio, a driver,
   networking or crypto crates. A dependency-free domain crate can then
   derive `Table`.

### Open design questions

Answer each one in the milestone that first needs it, and record the answer
in `docs/decisions.md`.

- How values cross from the driver-free core to the driver (an own value trait
  or `postgres-types`), given fixed point 7.
- The default identifier of the generated table value, and the attribute that
  overrides it.
- The Rust form of `update().set(..)`, of named partial selects (a derive on a
  struct), and of `on_conflict_do_update`.
- Pool: deadpool-postgres, bb8, or a minimal own pool.
- Renames in migrations. Answered (#124): `generate` takes them as an argument,
  `--rename column orders.orders.total total_cents`. Without an answer it
  writes nothing and prints the possible commands.

## Scope

In scope:

- **Select:** columns, partial select, distinct, distinct on, where, order
  by, limit, offset, group by, having, aggregates, count.
- **Joins:** inner, left, right, full, cross, with aliases and self-joins.
  Lateral left, inner and cross joins on subqueries.
- **Composition:** subqueries in FROM and WHERE, `exists`, CTEs (`$with` in
  Drizzle), union/intersect/except, `for update`.
- **Writes:** insert one and many with defaults, `returning` and on conflict.
  Update and delete with `returning`.
- **Column types:** int2/4/8, serial, numeric, real, double, bool, text,
  varchar, char, uuid, timestamp(tz), date, time, interval, json/jsonb, bytea,
  arrays, pg enums, custom types.
- **Transactions:** savepoints, prepared statements with placeholders, and a
  `sql!` escape hatch typed like Drizzle's `` sql<T>`...` ``.
- **Migrations:**
  - schema snapshot from an explicit list of tables, in drizzle-kit's format 8
  - diff against the previous snapshot
  - `generate`: SQL in drizzle-kit v1's folder format
    (`<folder>/migration.sql` + `snapshot.json`), with `--rename`,
    `--confirm-data-loss`, `--custom` and `--merge`
  - `migrate` at runtime with a lock and a journal table
  - migrations embedded in the binary
  - `check` for CI
  - migrations without a transaction, for `create index concurrently` (M8)

  The design is in `docs/review-migrations.md`, accepted by the owner (#124).
- **Nested one-to-many rows:** `.with_many(..)` returns `Vec<(User, Vec<Post>)>`.
  Milestone M7, required.

Out of scope (the only valid reasons for `n/a` in the test map):

- Dialects other than PostgreSQL, and every driver except tokio-postgres
  (neon, pglite, aws-data-api, postgres-js and so on).
- drizzle-studio, drizzle-seed, effect integration, validators, RLS policies
  and roles, `push`, `pull` (introspection), PostGIS and vector extensions.
- Stored procedures: `procedure(..)` and `db.call(..)` (owner's decision #124).
  A `--custom` migration creates one and `db.execute(sql!("call .."))` runs it.
- Relational query API: `defineRelations` and the config objects of `db.query`,
  which do not fit the budgets (#171). Its tests are ported with `select`, joins
  and `with_many`. Only what tests the API itself is `n/a`.
- Read replicas: `withReplicas` (owner's decision #124). A replica is a second
  `Database`.
- Snapshots of old drizzle-kit versions, which no mizzle project has (owner's
  decision #124).
- Network types: `inet`, `cidr`, `macaddr` and `macaddr8`. rct has no such
  column (owner's decision, 2026-12-23). `all types` (`common-pt2.ts:4000`) is
  ported without these columns.
- Behaviour that exists only because of JavaScript (runtime casing config,
  JS `Date` quirks, mapping to plain objects).

## Budgets

Weight (unique crates in `cargo tree -e normal`, checked by a mise task):

- `mizzle`: no runtime dependency except its macros crate and derive-only
  crates such as thiserror. Optional features: `uuid`, `jiff`, `serde_json`.
- `mizzle-macros`: syn, quote, proc-macro2.
- `mizzle-postgres`: at most 70. tokio-postgres plus deadpool-postgres
  measured 64 in December 2026.

Speed:

- Prepared statements are cached per connection. Values use the binary
  protocol. Rows are decoded by column index straight into the target type,
  with no intermediate maps.
- SQL text is built in one pass into one `String`.
- criterion benchmarks compare against raw tokio-postgres with
  `prepare_cached` on the same queries: select by primary key, select 1000
  rows, a 100 orders × 10 lines join, insert 1, insert 1000. Target: within
  10% of raw. The owner accepted the numbers of 2026-12-28 as meeting it,
  with insert 1000 at 9.7% to 12.7% (#192). No more optimization for now.

## Parity and tests

Drizzle sources, all in `reference/drizzle-orm`:

| What | Path |
|---|---|
| Query behaviour | `integration-tests/tests/pg/common-pt1.ts` (100 tests), `common-pt2.ts` (130), `common-rqb.ts` (32) |
| Migrations | `drizzle-kit/tests/postgres/pg-*.test.ts` |
| Compile-time rules | `drizzle-orm/type-tests/pg/*.ts` |
| SQL rendering | `drizzle-orm/tests/sql-builder.test.ts` |
| Implementation | `drizzle-orm/src/pg-core/`, `drizzle-kit/src/dialects/postgres/`, `drizzle-orm/src/migrator.ts` |

Rules:

- `docs/test-map.md` lists every test case from those files with one status:
  `ported`, `todo`, or `n/a: <reason from Out of scope>`.
- A ported test keeps Drizzle's name in snake_case. A one-line comment above
  it gives the source `path:line`. The expected SQL and rows come from the
  Drizzle test.
- Integration tests run against the Postgres in `compose.yaml` (postgres:17,
  host port 54329). Each test gets its own schema or transaction, so tests
  run in parallel.
- Type-level rules become trybuild compile-fail tests.
- Use loom only for code with hand-written synchronization (an own pool or
  statement cache).

Project done:

- At least 90% of the applicable cases in `common-pt1.ts`, `common-pt2.ts`
  and the kit `pg-*` tests are ported and green.
- Every join case is ported and green.
- Budgets are met.
- The rct-shaped example compiles and passes.
