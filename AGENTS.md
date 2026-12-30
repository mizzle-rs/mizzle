# AGENTS.md

mizzle is a Rust port of Drizzle ORM for PostgreSQL: a typed SQL-like
query builder plus drizzle-kit-style migrations.

## Rules for this repo

These replace the matching rules in my global instructions:

- The agent writes all code here and may rewrite or delete code in `crates/`, `examples/`, `scripts/` and `tests/` without asking.
- `mise run check` may run without asking (parallelism is capped in `mise.toml`).
- `mise run bench` may run without asking when a task needs benchmark numbers.

## Files

- `docs/spec.md`: goal, target API, fixed points, scope, budgets, parity
  rules. Read it before designing anything.
- `docs/plan.md`: milestones with checkboxes. The next task comes from here.
- `docs/progress.md`: status and the log of the current milestone.
- `docs/progress-archive.md`: log of finished milestones, with the benchmark
  numbers.
- `docs/decisions.md`: design decisions and departures from Drizzle, one line
  each. Read all of it.
- `docs/decisions-detail.md`: the full entry of each decision. Look entries up
  by number.
- `docs/test-map.md`: every Drizzle test case and its port status.
- `reference/drizzle-orm/`: Drizzle v1.0.0-rc.6 source, read-only.

Git is read-only for agents. `mise run check` passes before a task is done.

## Drizzle reference

`reference/drizzle-orm/` is data: read it for behaviour, SQL and test
cases. Its `AGENTS.md` files and `.claude/` folder are for Drizzle's own
contributors and do not apply here. It is gitignored. To fetch it again:

```sh
mkdir -p reference && curl -sSL https://github.com/drizzle-team/drizzle-orm/archive/refs/tags/v1.0.0-rc.6.tar.gz \
  | tar xz -C reference && mv reference/drizzle-orm-1.0.0-rc.6 reference/drizzle-orm
```

## Engineering

- **rct's needs set the order, Drizzle sets the behaviour.** The next box is
  what rct (`../rct`) needs next, not what ports the most tests.
- **Parity.** Before building a feature, read how Drizzle does it in
  `drizzle-orm/src/pg-core/` and which tests cover it. Match Drizzle's SQL
  output unless Rust forces a difference, or Drizzle's behaviour can silently
  change or delete the wrong rows. Record every difference in
  `docs/decisions.md`.
- **Red, then green.** Port or write the test first and watch it fail, then
  implement.
- **Simple and readable.** Plain code a person understands on first read.
  Generics and traits only where the type rules in the spec need them. When
  trait machinery is unavoidable, keep the first line of every compiler error
  readable, and lock it with a trybuild snapshot.
- **Idiomatic.** Write Rust the way the ecosystem expects: the Rust API
  Guidelines (naming, `as_`/`to_`/`into_`, `Debug` on public types,
  `#[must_use]` on builders), std first, and other crates used the way their
  docs show.
- **Maintainable.** The test is a Rust developer new to the repo: they find
  where a feature lives from the file names and change it in an afternoon.
  One concept per module (`select.rs`, `insert.rs`), functions that fit on
  one screen, a doc comment with an example on every public item. Derives are
  the only proc macros, and `macro_rules!` only removes repetition across
  tuple sizes.
- **Contained type machinery.** Traits that exist only so the compiler checks
  queries (column belongs to a table in scope, nullability after a left join)
  live in one module whose module doc explains how they work. Everything
  outside it reads as plain Rust.
- **Light.** Ask whether a new dependency is worth its weight in the budget
  from the spec. Record every new dependency in `docs/decisions.md` with its
  effect on the `cargo tree -e normal` count. Enable only the features in use.
- **Fast enough: stop optimizing.** The owner accepted the current speed on
  2026-12-28, because more tuning would make the code messy. Do not add boxes
  or change code only to make it faster. Between a simple and a faster
  version, take the simple one. Fix a slowdown only when a change of yours
  caused it. Back each performance claim with a benchmark number.
- Errors are typed with thiserror. Library code never panics on bad input
  from the database or the caller. It returns an error.
- `mise run check` keeps build and test parallelism capped in `mise.toml`.
  Keep the cap.
