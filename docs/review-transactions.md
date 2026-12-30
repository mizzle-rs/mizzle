# Review: pool and transactions

M4 boxes 5 to 7 put queries on a connection pool, added transactions, and
rebuilt `examples/rct-orders` around rct's `UnitOfWork` port. This file is the
input for the owner review.

Written 2026-12-21. The decisions behind it are #62, #66, #67 and #68.

**Reviewed 2026-12-21.** The owner accepted every recommendation (decision
#69) and ran the benchmarks. The answer to question 6 is yes, always.

## The API as it stands

The caller builds the pool. `Database` wraps it, and clones share it:

```rust
let manager = Manager::new("postgres://localhost/app".parse()?, NoTls);
let pool = Pool::builder(manager)
    .max_size(16)
    .wait_timeout(Some(Duration::from_secs(5))) // without it, a query waits forever
    .runtime(Runtime::Tokio1)
    .build()?;
let db = Database::new(pool.clone()); // keep `pool` to close it on shutdown
```

A transaction as a value, which is what rct needs:

```rust
let tx = db.begin().await?;
tx.insert(orders).values(&order).await?;
tx.commit().await?; // `tx.rollback().await?` undoes it, and so does a drop
```

A transaction as a closure, Drizzle's form. `Ok` commits, `Err` rolls back:

```rust
db.transaction(async |tx| {
    tx.insert(orders).values(&order).await?;
    tx.transaction(async |nested| nested.delete(lines).await).await?; // a savepoint
    Ok::<_, Error>(())
})
.await?;
```

A repository method that takes `D: Session` runs on both:

```rust
async fn add<D: Session>(db: &D, order: &Order) -> Result<u64, D::Error> {
    db.insert(orders).values(order).await
}
```

What holds, each with a test in `crates/mizzle-postgres/tests/transaction.rs`:

- `Transaction` is owned and `Send`. It can be boxed and moved into
  `tokio::spawn`.
- Dropping it rolls back before the connection serves its next query. That
  includes a cancelled `begin()`.
- A commit after an ignored failed statement is an error. Drizzle reports
  success there, with nothing saved.
- A nested rollback undoes only the nested writes.

Not built: isolation level, access mode and deferrable (a box in M5).

## The rct example's adapter

`examples/rct-orders/tests/postgres_adapter/mod.rs` plays rct's service crate.
One type owns the transaction and implements all four ports, so the order, the
outbox row and the inbox row are written in the same transaction:

```rust
struct PgTransaction {
    tx: mizzle_postgres::Transaction,
}

#[async_trait]
impl UnitOfWork for PgUnitOfWork {
    async fn begin(&self) -> Result<Box<dyn Transaction>, StorageError> {
        let tx = self.db.begin().await.map_err(unavailable)?;
        Ok(Box::new(PgTransaction { tx }))
    }
}
```

The version check is the `where_` of the update. No row changed means that
another transaction was faster:

```rust
self.tx
    .update(orders)
    .set(orders.status, order.status())
    .set(orders.updated_at, order.updated_at())
    .set(orders.version, order.version())
    .where_(and([eq(orders.id, order.id()), eq(orders.version, loaded_version)]))
    .await
```

Two parts are clumsy today, and boxes later in M4 fix both: `get` pops the
last row of a `Vec` (`.optional()`), and `OrderId` and `OrderStatus` need
`IntoValue` and `FromValue` written by hand (the value derive).

What rct has to change before it can derive `Table` on its own `Order`:

- **`u64` becomes `i64`** in `OrderId` and `version`
  (`services/orders/core/src/domain.rs`). The HTTP path parameters and the
  response's `id` (`services/orders/service/src/http.rs`) are `u64` too, so
  they either follow or convert. As `i64`, a negative id parses and ends as
  "not found".
- **jiff goes from 0.2 to 1.** rct's build order already plans this.

I have not built rct against mizzle.

## Errors

Printed by a throwaway test against the test database, `{error}` first, then
its `source()` chain:

| Case | Variant | `{error}` | `source()` |
|---|---|---|---|
| Duplicate key | `Postgres` | `db error` | `ERROR: duplicate key value violates unique constraint "users_pkey"`, then `DETAIL: Key (id)=(1) already exists.` |
| Query or commit after a failed statement | `Postgres` | `db error` | `ERROR: current transaction is aborted, commands ignored until end of transaction block` |
| No free connection in time | `Pool` | `Timeout occurred while waiting for a slot to become available` | none |
| Database unreachable | `Pool` | `Error occurred while creating a new object: error connecting to server` | `Connection refused (os error 111)` |
| Pool closed | `Pool` | `Pool has been closed` | none |
| `delete` with an empty condition | `Query` | ``the condition passed to `where_` is empty: leave `where_` out to change every row`` | none |

The weak spot is `db error`: it names neither the problem nor the query
(question 1).

## Behaviour to know about

The first two were measured with the same throwaway test. There is no permanent test
for them.

- **A cancelled query keeps its connection busy.** Dropping the future, for
  example on an HTTP timeout, does not stop the statement in Postgres. The
  connection goes back to the pool, and its next user waits for the old
  statement. With `pg_sleep(2)` cancelled after 0.1 s on a pool of one, the
  next `select 1` took 1.9 s. The pool's `wait_timeout` does not help, because
  the connection was already handed out. With Postgres's `statement_timeout`
  at 500 ms, the wait was 0.4 s (question 2).
- **`db` inside `db.transaction(async |tx| ..)` is outside the transaction.**
  A row inserted through `db` survived the rollback of `tx`. On a pool of one
  connection, the same mistake waits for the pool's timeout. Drizzle has the
  same trap. rct's adapter avoids it, because it holds only the transaction.
- **A connection lost during `commit` leaves the outcome unknown.** The error
  does not say whether Postgres saved the writes. This is true of every
  Postgres client. rct's inbox makes a retry of a message safe. A retried HTTP
  command has no such protection until rct has idempotency keys. This one
  follows from the protocol and was not tested.

## Benchmarks

With the pool, run by the owner on 2026-12-21 (criterion's estimate with its
95% interval, power profile not recorded):

| Benchmark | tokio-postgres | mizzle, pool of one | Difference |
|---|---|---|---|
| select by primary key | 44.28 µs [43.57, 45.18] | 47.12 µs [46.35, 47.99] | +6.4% |
| select 1000 rows | 605.33 µs [600.31, 611.03] | 647.35 µs [639.87, 656.42] | +6.9% |

Both are within the spec's 10%. The pool costs the same for every query, so
the 2.8 µs of the first row cannot explain the 42 µs of the second. The cause
is unknown: a change to decoding since 2026-12-20, or noise between runs.

Before the pool, on 2026-12-20, on battery with the `power-saver` profile
(`docs/progress-archive.md`):

| Benchmark | tokio-postgres | mizzle, one connection, no pool | Difference |
|---|---|---|---|
| select by primary key | 46.03 µs | 44.59 µs | −3.1% |
| select 1000 rows | 608.20 µs | 552.14 µs | −9.2% |

Between the two runs came the pool (#66), and also arrays, enums, joins and the
second `where_` (#55, #56, #59, #60, #65).

To run them again, with Postgres up:

```sh
mise run db:up
mise run bench
```

`benches/select.rs` measures no transaction. I would not add one now: rct's
use case costs round trips (`begin`, each query, `commit`), and those are the
same in raw tokio-postgres.

## Dependencies

`mizzle-postgres` pulls 68 crates of the 70 allowed (62 before the pool).
The core and the example's domain crate still pull no tokio and no driver.
Two crates of room is little: M5 and M6 have to do without new dependencies in
the driver, or the budget has to grow.

## Questions for you

Each has my recommendation. "Yes to all" is a complete answer.

1. **Should `Error::Postgres` say what went wrong?** Yes, as the next box. I
   would print Postgres's message and the failed SQL, as Drizzle's error does.
   Unlike Drizzle, I would leave out the parameters and Postgres's `DETAIL`
   line, because both contain row values such as an email address. `DETAIL`
   stays reachable through `source()`. It changes the variant's shape, so it
   is cheaper before rct matches on it.
2. **Should the docs tell users to set `statement_timeout`?** Yes: add it to
   the example of `Database::new`. The alternative is to send Postgres a
   cancel request on drop, which opens another connection for each cancelled
   query.
3. **Should `DoUpdate::set_where` follow `where_`?** Yes, in both rules. Today
   an empty condition drops the clause, so the upsert overwrites rows it was
   meant to guard, and a second call replaces the first. I would leave
   `target_where` alone: it only picks an index.
4. **Should `update ... from` get a box?** Yes, in M4 after the partial select
   across joined tables. Three Drizzle cases need it
   (`common-pt2.ts:2115`, `:2160`, `:2205`). rct does not, so it can wait.
5. **Is `i64` for ids and versions acceptable in rct?** I would accept it.
   Postgres has no unsigned `bigint`, and a `u64` above `i64::MAX` could only
   fail or wrap to a negative number.
6. **May the loop run `mise run bench`?** If yes, say whether always or only
   once.
