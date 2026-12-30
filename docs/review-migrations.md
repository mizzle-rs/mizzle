# Review: migrations

The design of M6, before any code. This file is the input for the owner
review. The loop stops until `Status:` in `docs/progress.md` is set back to
`running`.

Written 2026-12-24. Drizzle paths are in `reference/drizzle-orm/`.

**Nothing here is built.** The builder of `schema()`, the embedded list and the
loop of `migrate` ran in a throwaway prototype. The attributes, `generate` and
`check` were not compiled. Each claim about Postgres was tested on the test
database (postgres:17), unless it says otherwise.

## How a service uses it

There are three parts: a function that lists the tables, a folder of
migrations, and one call at startup.

### 1. The schema

What belongs to one column is an attribute on the struct:

```rust
#[derive(Table)]
#[table(schema = "orders", name = "orders")]
pub struct Order {
    #[column(primary_key)]
    id: OrderId,                                   // bigint, from the type
    #[column(default = OrderStatus::Placed)]
    status: OrderStatus,                           // text
    #[column(sql_type = "varchar(10)")]
    currency: String,                              // text without the attribute
    #[column(default = sql!("now()"))]
    created_at: Timestamp,                         // timestamp with time zone
    #[column(generated = sql!("lower({})", orders.currency))]
    currency_key: String,
}
```

- The SQL type comes from the Rust type, and a derived newtype has the type of
  its field. A type with a hand-written `IntoValue` needs `sql_type`.
- A field that is not an `Option` is `not null`.
- A default of the wrong type does not compile.

What belongs to the table (indexes, foreign keys, checks, unique constraints)
goes into a function in the service crate, so rct's `orders-core` stays free of
it. It is the third argument of Drizzle's `pgTable`:

```rust
// services/orders/service/src/schema.rs
pub fn schema() -> Schema {
    Schema::new()
        .table(define(orders)
            .index((orders.status, orders.created_at))
            .check("orders_version_check", gte(orders.version, 0)))
        .table(define(lines).foreign_key(lines.order_id, orders.id))
        .table(outbox)
}
```

A column of another table, or a foreign key between two types, does not
compile. `create schema` and `create type .. as enum` need no line of their own:
both follow from the listed tables.

### 2. `generate`

It has to run code that knows the structs, so it cannot be an installed command
such as `drizzle-kit`. It is a small example in the service crate, because an
example can use a dev-dependency:

```rust
// services/orders/service/examples/migrations.rs
fn main() -> ExitCode {
    mizzle_kit::run(&schema(), concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"))
}
```

```sh
cargo run --example migrations -- generate --name create_orders
cargo run --example migrations -- generate --custom --name backfill_totals # an empty file for your own SQL
cargo run --example migrations -- check
```

It needs no database. It writes Drizzle's folder layout, and one file more:

```
migrations/
  mod.rs                                 written by generate, embeds the SQL
  20261224120000_create_orders/
    migration.sql
    snapshot.json
```

`mod.rs` is a list of `include_str!`, as Drizzle writes a `migrations.js` for
Expo (`drizzle-kit/src/cli/commands/generate-common.ts:125`). A macro that reads
the folder would be shorter, but cargo does not notice a new file in it, and
`AGENTS.md` allows only derives as proc macros.

### 3. `migrate` and `check`

```rust
// main.rs, before the server starts
migrate(&db, MIGRATIONS).await?;
```

```rust
#[test]
fn migrations_match_the_schema() {
    mizzle_kit::check(&schema(), concat!(env!("CARGO_MANIFEST_DIR"), "/migrations")).unwrap();
}
```

`check` fails, and names the difference, in three cases:

- The schema in code differs from the newest snapshot. Drizzle only warns here.
- Two migrations follow the same one (see the next section).
- `mod.rs` does not list the folders that are there.

## The snapshot format

drizzle-kit rc.6 writes format 10: the first snapshot holds the full state,
every later one only the changes, and each has "footprints" that let it find
conflicts between two git branches.

I recommend **format 8**, the one before that change. Every snapshot holds the
full state:

```json
{
  "version": "8",
  "dialect": "postgres",
  "id": "8f0c…",
  "prevIds": ["00000000-0000-0000-0000-000000000000"],
  "ddl": [
    { "entityType": "schemas", "name": "orders" },
    { "entityType": "tables", "schema": "orders", "name": "orders", "isRlsEnabled": false },
    { "entityType": "columns", "schema": "orders", "table": "orders", "name": "status", "type": "text",
      "typeSchema": null, "notNull": true, "dimensions": 0, "default": "'placed'", "generated": null, "identity": null }
  ],
  "renames": []
}
```

- `generate` and `check` read one file, the newest.
- The entries of `ddl` are the same as in format 10, and `drizzle-kit up`
  converts format 8 to 10 (`up-postgres.ts`, read but not run). Changing later
  stays possible.
- Format 10 needs about 1,800 more lines of TypeScript ported, for the
  footprints, the conflicts and rebuilding a state.

What you give up:

- **Merging branches.** When two branches each add a migration, `check` fails
  after the merge and names both folders. Drizzle accepts both when they do not
  conflict. Here it takes a step by hand, see below.
- **Size.** Each migration repeats the whole schema, 13 lines of JSON per
  column.

### Two branches with a migration each

If one of the two has not run on any shared database, delete it and run
`generate` again.

If both have run, for example one on staging and one in production, neither can
be deleted. Then you run `generate --merge`:

```sh
cargo run --example migrations -- generate --merge --name merge_note_and_priority
```

It writes a migration without SQL. Its snapshot holds the combined state and
names both parents in `prevIds`, which is already a list in format 8. Django and
Alembic solve this the same way.

To combine, it compares the snapshot of each branch with the last one they
share. It refuses, and names the entries, in two cases:

- Both branches changed the same entry of `ddl`, such as one column.
- The combined state is not the schema in code. This also catches a table that
  one branch removed and the other gave a new column.

`drizzle-kit up` has code to convert such a merge (`versions-v9.ts`, read but
not run).

## Renames

From two states alone, a renamed column looks like one deleted and one new.
The spec recommends an attribute, `#[column(renamed_from = "total")]`, because
it is deterministic in CI. I recommend an **argument of `generate`** instead:

- CI never runs `generate`. It runs `check`, where any difference fails, so the
  question does not come up there.
- The answer is needed once. After that it is in `migration.sql` and in
  `renames` of the snapshot. An attribute would stay in rct's domain struct.
- rc.6 does the same outside a terminal, with `--hints` (`drizzle-kit/HINTS.md`).

Without an answer, `generate` writes nothing and prints the commands:

```
column orders.orders.total is gone, and total_cents is new.

  Renamed, keeps the data:     --rename column orders.orders.total total_cents
  Deleted, with all its data:  --confirm-data-loss column orders.orders.total
```

The question is asked for schemas, tables, columns and sequences. A renamed
enum, index, constraint or view loses no data, so without `--rename` it is
created again under the new name.

## Changes that can lose data

Drizzle's `generate` writes `DROP COLUMN` and `DROP TABLE` without a word. Only
`push` asks, because it can look into the tables. Here `generate` refuses each
change below until you pass `--confirm-data-loss` for it. It also writes a
comment above the statement, for the reader of the pull request.

| Change | What happens to the rows |
|---|---|
| A table, column or sequence is removed | Deleted |
| A column becomes `generated` | Drizzle drops the column and adds it again, so the old values are gone |
| A column gets a narrower type | Drizzle's `USING "c"::type` cuts values without an error: `'cancelled'` as `varchar(3)` became `'can'`, `1.2345` as `numeric(10,2)` became `1.23`, a `timestamptz` as `date` lost its time |

A type change needs no confirmation when it is on a short list of safe ones,
such as `integer` to `bigint` or `varchar(10)` to `text`.

These fail in Postgres and change nothing, so they need no question:

- a `not null` column without a default, added to a table with rows
- an enum label that is removed while a row still has it
- dropping a schema, or a table that a view or a foreign key uses

One statement of Drizzle is wrong, and I would not copy it. When a `serial`
column becomes an identity column, it sets the sequence to the highest id
instead of the one after it, so the next insert fails with
`duplicate key value violates unique constraint`. It also always reads a
column named `id`, and does not find the sequence outside `public`.

## How `migrate` runs

- **The journal** is Drizzle's table `drizzle.__drizzle_migrations`, with the
  same columns. `MigrateOptions` changes its schema and name, as in Drizzle.
- **Pending migrations are found by name**, as in Drizzle
  (`drizzle-orm/src/migrator.utils.ts:26`), and run in the order of their
  names. A migration that is older than the newest one in the journal still
  runs. This happens when a hotfix reaches production before staging, or when a
  branch is merged late. So two databases can run the same migrations in a
  different order.
- **Each migration has its own transaction.** Drizzle runs all pending ones in
  one, and then a migration cannot use an enum label that an earlier one added
  (`unsafe use of new value`). When the third of five fails, the first two stay
  applied.
- **Many instances can start at once.** Each transaction takes an advisory
  lock and then reads the journal. In the prototype, eight instances applied
  three migrations once each. Drizzle has no lock, and creating the journal from
  eight connections at once failed with `duplicate key` in most rounds.
- **`statement_timeout` is off inside a migration.** The docs of `Database::new`
  recommend that setting, and it would stop a long migration, and also an
  instance that waits for the lock.
- **The connection is closed afterwards**, because a `set search_path` in a
  migration would otherwise stay on it in the pool.
- **A migration that the binary does not know is ignored**, as in Drizzle, so
  an older version still starts after a rollback.
- **There are no down migrations**, as in Drizzle.

## Behaviour to know about

- **During a rolling deploy, the old version runs on the new schema.** A renamed
  or removed column breaks its queries until it is replaced. The safe way is
  two deploys: first stop using the column, then remove it.
- **`create index` blocks writes to the table** while it builds. `concurrently`
  does not run in a transaction, so it needs a migration of its own (see the
  next section).
- **`check` does not look at a database.** It cannot see that somebody edited
  `migration.sql` by hand, or changed the database directly.

## Later: a migration without a transaction

`create index concurrently` on a large table needs it. The proposal is a
`--custom` migration whose first line is `-- no-transaction`, the marker that
sqlx uses. Nothing here was tested.

**Built on 2026-12-27: decision #185.** The three points below hold. The marker works
in every migration, not only in a `--custom` one, and an instance that waits also
needs a new transaction for each try.

- **One statement per file.** Without a transaction, a failure in the middle
  would leave half of the file applied.
- **A failure needs a person.** Postgres can leave an invalid index behind,
  which has to be dropped before the next try. If the process stops after the
  statement and before the journal row, the statement runs again.
- **The lock works differently.** It has to be held by the session, not by a
  transaction. Instances that wait must ask again with `pg_try_advisory_lock`:
  a blocked query can hold a snapshot that `concurrently` waits for, and then
  both wait for each other.

## Dependencies

- `mizzle-postgres` gets `sha2` for the hash in the journal. It is already
  in the tree through tokio-postgres, so the count stays 68 of 70.
- `mizzle-kit` needs `serde_json` and a source of random ids. It is a
  dev-dependency of a service, so neither reaches the binary.
- The macros need no new feature of syn for `default = ..` and `sql!(..)`.

## Questions for you

**Answered by the owner on 2026-12-24: yes to all ten.**

Each has my recommendation. "Yes to all" is a complete answer.

1. **Snapshot format 8 instead of 10, with `generate --merge`?** Yes. The cost is
   that two branches with a migration each need a manual `generate` after the
   merge, with `--merge` when both have already run.
2. **Renames as an argument of `generate`, not as an attribute?** Yes. It
   changes the spec's recommendation.
3. **Should `generate` refuse to delete data without `--confirm-data-loss`?**
   Yes. It is stricter than Drizzle.
4. **Should `migrate` live in `mizzle-postgres`?** Yes, and the kit then
   needs no driver. Drizzle splits it the same way. It changes decision #1.
5. **Should `migrate` fail when a migration was edited after it ran?** Yes, as
   sqlx does. Drizzle stores the hash and never compares it. The risk: even a
   changed space in an old file then stops the service from starting.
6. **One migrations folder per service, not per module?** Yes. A module that
   becomes its own service later starts with a new folder.
7. **Stored procedures: out of scope?** Yes. Drizzle translates the body of a
   TypeScript function into PL/pgSQL, about 6,900 lines, and rct has no
   procedure. You can create one in a `--custom` migration and run it with
   `db.execute(sql!("call .."))`. Nine rows of the test map become `n/a`.
8. **`withReplicas`: out of scope?** Yes. In rc.6 every query goes to the primary
   unless you write `db.$replica`. Here you pass a second `Database`, which says
   the same. Two rows become `n/a`.
9. **Build in the order rct needs?** Yes: first new tables from `schema()` to
   `migrate` and `check`, then changes to existing tables with renames and
   data loss, then enums, sequences, identity, generated columns and views.
   Today the plan builds the whole diff before `migrate`.
10. **Migrations without a transaction after the first version?** Yes. Only a
    large, busy table needs them, and until then the index can be created by
    hand.

The eight tests of `pg-snapshot-v7.test.ts` upgrade snapshots of old drizzle-kit
versions, which no mizzle project has. With question 1 they also become
`n/a`. The kit has 533 `todo` rows today.
