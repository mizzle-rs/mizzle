# mizzle

A port of [Drizzle ORM](https://orm.drizzle.team) for PostgreSQL to Rust: a typed query builder
that looks like SQL, and migrations in the style of drizzle-kit.

> I missed having something like Drizzle in Rust, so I ported it with the help of AI agents.
> The [Drizzle team](https://orm.drizzle.team) did an amazing job, and mizzle is not meant
> to compete with their work. The name is just a joke: a mizzle is a very fine drizzle.

- **Your structs are the tables.** A derive adds a table next to a struct and changes nothing in it.
- **Mistakes do not compile.** The compiler refuses a value of the wrong type, and a column of a
  table that the query does not read.
- **A thin layer.** It builds SQL and reads rows. There is no ORM runtime.
- **A core without a driver.** The crate `mizzle` has no tokio and no network code, so a domain
  crate can depend on it.

Its API can still change. It needs Rust 1.97 or later.

## Install

```toml
[dependencies]
mizzle = { version = "0.1", features = ["jiff", "uuid"] }
mizzle-postgres = "0.1"
tokio = { version = "1", features = ["macros", "rt"] }

# Only for migrations.
[dev-dependencies]
mizzle-kit = "0.1"
```

The features `jiff`, `uuid` and `serde_json` of `mizzle` are optional. Each one makes the types of
that crate usable as columns. The example below also needs the crates `jiff` and `uuid`.

## Connect

`Database` wraps a pool of deadpool-postgres. A clone of it is cheap and shares the pool.

```rust,no_run
use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::NoTls;

#[derive(Debug, Table)]
#[table(name = "users")]
struct User {
    id: i64,
    name: String,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manager = Manager::new("postgres://localhost/app".parse()?, NoTls);
    let db = Database::new(Pool::builder(manager).max_size(16).build()?);

    let johns: Vec<User> = db.select(()).from(users).where_(eq(users.name, "John")).all().await?;
    println!("{johns:?}");
    Ok(())
}
```

`NoTls` sends everything unencrypted. [`examples/tls`](examples/tls/src/main.rs) connects with TLS,
and [`examples/basic`](examples/basic/src/main.rs) sets the timeouts that a service needs.

## Tables and queries

The derive for `Order` creates the table value `orders`, named like the SQL table.

```rust,no_run
use jiff::Timestamp;
use mizzle::prelude::*;
use mizzle_postgres::{Database, Error};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
pub struct OrderId(i64);

/// Stored as the text `placed` or `shipped`.
#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
pub enum OrderStatus {
    Placed,
    Shipped,
}

#[derive(Debug, Table)]
#[table(schema = "orders", name = "orders")]
pub struct Order {
    #[column(primary_key)]
    id: OrderId,
    customer_id: Uuid,
    status: OrderStatus,
    total_cents: i64,
    #[column(default = sql!("now()"))]
    created_at: Timestamp,
}

impl Order {
    // A getter can have the name of its field.
    pub fn id(&self) -> OrderId {
        self.id
    }
}

#[derive(Debug, Table)]
#[table(schema = "orders", name = "lines")]
pub struct Line {
    #[column(primary_key)]
    id: i64,
    order_id: OrderId,
    product: String,
}

async fn read(db: &Database, customer: Uuid) -> Result<(), Error> {
    // `select(())` reads whole rows.
    let placed: Vec<Order> = db
        .select(())
        .from(orders)
        .where_(and([eq(orders.status, OrderStatus::Placed), gt(orders.total_cents, 1000)]))
        .order_by(desc(orders.created_at))
        .limit(10)
        .all()
        .await?;

    // A list of columns gives tuples.
    let totals: Vec<(OrderId, i64)> =
        db.select((orders.id, orders.total_cents)).from(orders).limit(10).all().await?;

    // An order without a line has `None`.
    let rows: Vec<(Order, Option<Line>)> = db
        .select(())
        .from(orders)
        .left_join(lines, eq(lines.order_id, orders.id))
        .where_(eq(orders.customer_id, customer))
        .all()
        .await?;

    // Each order once, with all its lines.
    let with_lines: Vec<(Order, Vec<Line>)> =
        db.select(()).from(orders).with_many(lines, eq(lines.order_id, orders.id)).all().await?;

    println!("{placed:?} {totals:?} {rows:?} {with_lines:?}");
    Ok(())
}

async fn write(db: &Database, order: &Order, line: &Line) -> Result<(), Error> {
    // Saves both rows, or none of them when a query fails.
    let saved: Vec<Order> = db
        .transaction(async |tx| {
            let saved = tx.insert(orders).values(order).returning().await?;
            tx.insert(lines).values(line).await?;
            Ok::<_, Error>(saved)
        })
        .await?;
    println!("{saved:?}");

    let shipped: Option<Order> = db
        .update(orders)
        .set(orders.status, OrderStatus::Shipped)
        .where_(eq(orders.id, order.id()))
        .returning()
        .optional()
        .await?;
    println!("{shipped:?}");

    // The same with a value. Dropping `tx` without a commit rolls back.
    let tx = db.begin().await?;
    tx.delete(lines).where_(eq(lines.order_id, order.id())).await?;
    tx.delete(orders).where_(eq(orders.id, order.id())).await?;
    tx.commit().await
}
```

[`examples/with-many`](examples/with-many/src/main.rs) is a program that reads rows with their lists,
and [`examples/axum-service`](examples/axum-service/src/main.rs) is a JSON API with axum.

The names are Drizzle's, in snake case. The table "Coming from Drizzle" in the docs of the crate
`mizzle` lists the forms that differ. In a clone of this repository, `cargo doc --open -p mizzle`
opens them.

The docs of `IntoValue` list the Postgres types and their Rust types. A column of a type that is
not in that list, such as `inet` or `citext`, cannot be read. Read it as a text instead:
`sql!(String, "{}::text", users.email)`.

## SQL without a database

`to_sql` returns the SQL and its parameters. A query needs no `db` for that.

```rust
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
    name: String,
}

let (sql, params) = select(()).from(users).where_(eq(users.name, "John")).to_sql();

assert_eq!(sql, r#"select "id", "name" from "users" where "users"."name" = $1"#);
assert_eq!(params, [Value::Text("John".to_owned())]);
```

## Mistakes that do not compile

```rust,compile_fail
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

let query = select(()).from(users).where_(eq(users.id, "seven"));
```

```rust,compile_fail
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i64,
}

#[derive(Table)]
#[table(name = "orders")]
struct Order {
    id: i64,
}

let query = select(()).from(orders).where_(eq(users.id, 7));
```

The errors start with these lines:

```text
error[E0277]: cannot compare `i64` with `&str`
error[E0277]: table `UserTable` is not in this query's FROM clause
```

## Migrations

A service lists its tables in a `Schema`, and gets the commands from a small program of its own,
`examples/migrations.rs`:

```rust,no_run
use std::process::ExitCode;

use mizzle::{Schema, Table};

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i64,
    name: String,
}

fn schema() -> Schema {
    Schema::new().table(users)
}

fn main() -> ExitCode {
    mizzle_kit::run(&schema(), concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"))
}
```

```sh
# Writes the SQL for what changed since the last migration. It needs no database.
cargo run --example migrations -- generate --name create_users
# Fails when a change has no migration, for CI.
cargo run --example migrations -- check
```

`generate` also writes `migrations/mod.rs`, with the list `MIGRATIONS`, which puts the SQL into the
binary. Include the file in `src/main.rs`:

```text
#[path = "../migrations/mod.rs"]
mod migrations;
```

It does not belong in the library of the service. The example is built with the library, so a
missing or broken `mod.rs` would stop the command that repairs it.

The service passes `migrations::MIGRATIONS` to `migrate` when it starts:

```rust,no_run
use mizzle::Migration;
use mizzle_postgres::{Database, MigrateError, migrate};

async fn update_database(db: &Database, migrations: &[Migration]) -> Result<(), MigrateError> {
    migrate(db, migrations).await
}
```

Several instances can start at once: they wait for each other.

When a change would remove a table or a column, or can change stored values, `generate` writes
nothing and prints the arguments that allow it. The docs of `mizzle_kit::run` explain this, renames
and migrations from two git branches.

[`examples/service-with-migrations`](examples/service-with-migrations) is a small service with two
migrations: one creates its table, and one adds a column.

## Crates

| Crate             | What it does                                                                   |
| ----------------- | ------------------------------------------------------------------------------ |
| `mizzle`          | Tables, the query builder and SQL. No driver.                                  |
| `mizzle-postgres` | Runs the queries through tokio-postgres: the pool, transactions and `migrate`. |
| `mizzle-kit`      | Writes and checks migrations. A dev-dependency.                                |
| `mizzle-macros`   | The derives. `mizzle` exports them.                                            |

Other databases and Drizzle's `db.query`, `push` and `pull` are not part of mizzle.
[`docs/spec.md`](docs/spec.md) has the whole scope, and [`docs/decisions.md`](docs/decisions.md)
each difference from Drizzle.

## Work on mizzle

It needs [mise](https://mise.jdx.dev), Docker and OpenSSL 3.
[`docs/maintaining.md`](docs/maintaining.md) says what a change needs beside the obvious place.

```sh
mise run db:up   # starts the two test databases
mise run check   # format, lint, dependency budgets and tests
mise run bench   # compares the speed with tokio-postgres, sqlx and diesel, needs libpq
```

## License

[Apache-2.0](LICENSE), the license of [Drizzle ORM](https://github.com/drizzle-team/drizzle-orm),
from which mizzle is ported.
