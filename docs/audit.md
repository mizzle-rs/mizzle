# Audit before 0.1.0

Three independent audits of the whole codebase at `5d7b5e8`, on 2026-12-29, merged into one list.
Each was done by an agent on `claude-opus-5-6` that did not see the other reports.

**Status on 2026-12-29: 1 to 21 are fixed** (#196 in `decisions.md`). The entries below describe the code
before the fixes, and these were fixed in another way than their entry says:

- 7: the rows after the one that does not decode are read and dropped, so the connection stays open.
- 14: only the serial. An insert that leaves out an `Option` primary key without a default still compiles,
  and Postgres refuses it.
- 17 and the values in 18 are documented, not changed.

22 is for later, and 23 stays as it is.

**Verdict before the fixes: do not publish yet, but it is close.** No finding is critical. Two bugs give a wrong result
without an error (1 and 2). Five points cannot be repaired, or only with a breaking release, once
0.1.0 is out (3 to 6, and 11).

How to read an entry:

- **Found by** counts the auditors. The numbers in brackets are the entries in their reports, which are
  in `target/audit-1/report.md` to `target/audit-3/report.md` (not in git).
- **Checked** says how the finding was confirmed when the reports were merged: *run again* means that
  the auditor's test was repeated, *read* means that the code was read and explains the result.
- The severity is the one after merging. It differs from the reports where that is said.

## Overview

| # | Severity | Kind | Finding | Found by | Fix |
|---|---|---|---|---|---|
| 1 | high | bug | A `--` comment in `sql!` removes the rest of the statement | 1 | small |
| 2 | high | bug | A recreated column loses checks and indexes without an error | 2 | small |
| 3 | medium | api | Enums that will grow lack `#[non_exhaustive]` | 3 | small |
| 4 | medium | api | `mizzle` accepts every later `mizzle-macros` 0.1.x | 3 | one line |
| 5 | medium | api | `Migration` literals in the repos of users | 2 | small |
| 6 | medium | api | docs.rs leaves out the optional features | 3 | small |
| 7 | medium | bug | A row that does not decode returns a busy connection to the pool | 1 | small |
| 8 | medium | bug | An upsert accepts a subquery that lost its filter | 3 | small |
| 9 | medium | bug | Windows line ends stop `migrate` | 2 | small |
| 10 | medium | bug | A table and an enum that swap a name give a migration that fails | 2 | small |
| 11 | medium | api | `type_rules` has public names without a word on stability | 2 | small |
| 12 | low | bug | Names over 63 bytes pass `generate` and fail in Postgres | 3 | small |
| 13 | low | bug | A higher minimum of an identity column always fails | 1 | small |
| 14 | low | bug | An `Option` on a serial or a primary key counts as nullable | 1 | small |
| 15 | low | bug | The two markers in `migration.sql` are matched too literally | 1 | small |
| 16 | low | bug | A migration with a bad name can run and not be recorded | 1 | small |
| 17 | low | bug | A `citext` column can be written but not read | 1 | small |
| 18 | low | security | `Debug` of a query prints its values and the pool settings | 1 | small |
| 19 | low | security | The test databases listen on every network interface | 3 | one line each |
| 20 | low | security | CI has default token rights and movable action tags | 3 | small |
| 21 | low | api | The doctests of the packaged `mizzle-postgres` do not compile | 1 | small |
| 22 | low | simplify | The list of tuple sizes is written out 17 times | 2 | medium |
| 23 | low | simplify | Three `..Returning` types repeat the same code | 1 | medium |

## High

### 1. A `--` comment in `sql!` removes the rest of the statement

**Where** `crates/mizzle/src/sql_macro.rs:174`, `Template::finish`. Found by 1 (1-1). Checked: run again.

The text goes into the statement on one line, so a line comment swallows what the builder writes after it.
`db.update(t).set(t.n, sql!("0 -- reset")).where_(is_null(t.b))` renders
`update "t" set "n" = 0 -- reset where ("t"."b" is null)`: one row matched, three were updated, no error.
With a parameter in the condition, the driver reports a wrong parameter count instead. `limit`,
`for update` and later `set`s are lost in the same way. In a column default the comment swallows
`NOT NULL`, so the column is nullable while the snapshot says that it is not.

**Fix** `finish` adds a line break when the template contains `--`. Comments then keep working. Refusing
`--` at compile time would also refuse it inside a quoted text. Not breaking.

### 2. A recreated column loses checks and indexes without an error

**Where** `crates/mizzle-kit/src/names_in_sql.rs:10` (`mentions`) and `:63` (`without_texts`). Found by 2
(2-1, and 1-9 with the same cause). Checked: run again, on the original code.

When a generated column gets another expression, or a plain column becomes generated, the kit drops the
column and must create its checks and indexes again. It finds them by their text and misses a name:

- in unquoted SQL in another case: `CHECK (TOTAL > 0)` for the column `total`
- after an escaped quote: `note <> E'\'' and total > 0`
- after an apostrophe in a quoted name: `"it's"` (here a view is missed, and Postgres refuses the migration)

The migration succeeds, the check or the unique index is gone, and the snapshot still has it, so neither
`generate` nor `check` ever reports it. The report says medium. It is high here, because a lost unique
index lets wrong data in.

**Fix** Compare unquoted words in lower case, and replace the split at `'` by one small scanner that knows
quoted names, `E'..'` texts and `--` comments (an apostrophe in a comment has the same effect, read only).
The lower case part was tried and brings the constraints back. Not breaking.

## Medium

### 3. Enums that will grow lack `#[non_exhaustive]`

**Where** `Value` (`crates/mizzle/src/value.rs:23`), `ValueRef` and `FromValueError` (`value_ref.rs:22`,
`:122`), `ParamRef` (`param_ref.rs:19`), `ParseNumericError` (`numeric.rs:48`), `Error`
(`crates/mizzle-postgres/src/error.rs:42`). Found by 3 (1-3, 2-3, 3-1). Checked: read.

Support for `inet`, or a new kind of error, adds a variant, and every full `match` of a user then breaks.
That needs 0.2.0. `QueryError` and `MigrateError` have the attribute already.

**Fix** Add it to the six enums, and to `TableInfo` and the `Schema*` structs, which only the core builds.
Leave it off `ColumnInfo`, `Identity`, `SequenceOptions` and `PgEnum`, because derived code writes them as
literals, and say in their docs that only the derive should build them. **Breaking after 0.1.0.**

### 4. `mizzle` accepts every later `mizzle-macros` 0.1.x

**Where** `Cargo.toml:20`. Found by 3 (1-2, 2-4, 3-2). Checked: read.

The derives write code against internals of `mizzle`. `version = "0.1.0"` means `^0.1.0`, so a project that
stays on `mizzle` 0.1.0 can get `mizzle-macros` 0.1.1, whose output does not compile there.

**Fix** `version = "=0.1.0"`, as thiserror does. **A published 0.1.0 can never be corrected.**

### 5. `Migration` literals in the repos of users

**Where** `crates/mizzle/src/migration.rs:19`, written by `crates/mizzle-kit/src/migrations_folder.rs:223`.
Found by 2 (2-3, 3-7). Checked: read.

`generate` writes `Migration { name: .., sql: .. }` into `migrations/mod.rs` of each service. A new field
later breaks the build of all of them.

**Fix** `pub const fn Migration::new(name, sql)`, `#[non_exhaustive]`, and `generate` writes
`Migration::new(..)`. **Breaking after 0.1.0.** rct has to run `generate` or edit its `mod.rs` once.

### 6. docs.rs leaves out the optional features

**Where** `crates/mizzle/Cargo.toml`, `crates/mizzle-postgres/Cargo.toml`. Found by 3 (1-6, 2-10, 3-8).
Checked: read.

docs.rs builds with the default features, and there are none. The support for `jiff`, `uuid`, `serde_json`
and `tracing` is then missing from the docs.

**Fix** `[package.metadata.docs.rs]` with `all-features = true` in both. **The docs of a published version
cannot be changed.**

### 7. A row that does not decode returns a busy connection to the pool

**Where** `crates/mizzle-postgres/src/connection.rs:88`. Found by 1 (3-4). Checked: run again.

The decode error ends the loop while Postgres still sends rows. `count_until_finished` counts the query as
finished, so the connection goes back to the pool, and the next caller waits for the rest of the old
result: 3.0 s in the test. One struct that lacks an `Option` slows down unrelated requests. #119 promises
the opposite for a dropped query.

**Fix** Leave the query counted as unfinished when decoding fails, so that the connection is closed. Not
breaking.

### 8. An upsert accepts a subquery that lost its filter

**Where** `crates/mizzle/src/write_clauses.rs:68` and `:109`. Found by 3 (1-7, 2-6, 3-3). Checked: run again.

`set` with a subquery whose condition is empty is `QueryError::EmptyCondition` on an update. In
`DoUpdate::set` it runs without the filter and overwrites the row with a wrong value. #98 (5) records this
as "not refused", without a reason, and its reason for the update fits here too.

**Fix** Refuse it in `DoUpdate::set`. **To decide:** the values of a plain insert do the same. No existing
row is lost there, but the new one has a wrong value. Refusing both is the simpler rule. Not breaking for
the compiler, but a query that ran before is refused.

### 9. Windows line ends stop `migrate`

**Where** `crates/mizzle-postgres/src/migrate.rs:201` and `:368`. Found by 2 (1-5, 2-2). Checked: run again
with `\r\n` text, not with a real Windows checkout.

The hash covers the raw text. Git on Windows can write `\r\n`, and the same commit is then
`MigrateError::Edited`. `check` ignores line ends for this reason.

**Fix** Hash the text with `\r\n` turned into `\n`. Files with `\n` keep the hash of Drizzle. Do it before
the release, because a journal that was written with the other hash would not match later.

### 10. A table and an enum that swap a name give a migration that fails

**Where** `crates/mizzle-kit/src/taken_names.rs:46`. Found by 2 (1-4, 2-8). Checked: run again for an enum
that becomes a table.

Postgres gives each table a type of its name. When the enum `status` becomes a lookup table `status`, or
the reverse, the new one is created before the old one is dropped: `type "status" already exists`. An index
with the name of a table fails too. Nothing is lost, but the migration has to be repaired by hand.

**Fix** Check tables, enums and indexes in `taken_names` too, and say to use another name or two migrations.
Not breaking.

### 11. `type_rules` has public names without a word on stability

**Where** `crates/mizzle/src/type_rules.rs`, and `First` to `Sixteenth` in `type_rules/scope.rs:42-105`.
Found by 2 (1-12, part of 2-12). Checked: read.

About 80 items are public, no trait is sealed, and the docs do not say that they can change. By semver, a
better compiler error could then need 0.2.0.

**Fix** One sentence in the module docs, as `__private` has. Replace the sixteen markers by one
`At<const N: usize>` in the same step (tried: 4 of 36 snapshots change, only in a note where compared).
**Breaking after 0.1.0**, unless the sentence is there. The reports say low.

## Low

### 12. Names over 63 bytes pass `generate` and fail in Postgres

**Where** `crates/mizzle-kit/src/default_name.rs`, `taken_names.rs`, `alter_column.rs:113`. Found by 3 (1-8,
2-7, 3-6). Checked: run again.

Postgres cuts names at 63 bytes. Two default index names that agree so far collide. The sequence of a serial
with a long name has another name than the kit thinks, so the serial cannot become an integer or an
identity. All of it fails with an error and saves nothing.

**Fix** Compare the first 63 bytes and ask for a name. Shorten the name of the sequence as Postgres does.

### 13. A higher minimum of an identity column always fails

**Where** `crates/mizzle-kit/src/identity.rs:120`. Found by 1 (3-5). Checked: run again.

Each option is a statement of its own, and `SET MINVALUE 40` runs before `SET START WITH 40`:
`START value (1) cannot be less than MINVALUE (40)`.

**Fix** One `ALTER COLUMN` with all actions. The text then differs from Drizzle's, so it needs a decision.

### 14. An `Option` on a serial or a primary key counts as nullable

**Where** `crates/mizzle-macros/src/table.rs:245` and `:254`. Found by 1 (2-5). Checked: run again.

Postgres makes a serial `NOT NULL`, but the snapshot says nullable. After a change to a plain integer the
column refuses `NULL`, and nothing says why. An insert that leaves out an `Option` primary key compiles and
fails in Postgres.

**Fix** `not_null` is true for a serial, and `needs_value` for a primary key without a default. A schema with
such a serial gets one `SET NOT NULL` in its next migration, so do it early.

### 15. The two markers in `migration.sql` are matched too literally

**Where** `crates/mizzle-postgres/src/migrate.rs:220` and `:228`. Found by 1 (2-9). Checked: read.

`-- no-transaction` with a space after it is ignored without a hint. `--> statement-breakpoint` inside a text
splits the statement there. Both fail with an error and save nothing.

**Fix** Trim the end of the first line, and split only where the marker ends a line.

### 16. A migration with a bad name can run and not be recorded

**Where** `crates/mizzle-postgres/src/migrate.rs:361`. Found by 1 (3-10). Checked: run again.

The time in the name is read after the SQL ran. With `-- no-transaction` the SQL is saved and the journal has
no row, so the next start runs it again. It needs a name that was written by hand.

**Fix** Check that the name starts with 14 digits before anything runs.

### 17. A `citext` column can be written but not read

**Where** `crates/mizzle-postgres/src/row.rs:64`. Found by 1 (3-9). Checked: run again.

An insert of a `String` works, and each select is a decode error. No page lists the supported types.

**Fix** List them in the README, with `sql!(String, "{}::text", users.email)` as the way out.

### 18. `Debug` of a query prints its values and the pool settings

**Where** the derived `Debug` of `Insert`, `Update`, `Delete`, `Select` and `Value`. Found by 1 (1-10).
Checked: run again.

`tracing::debug!(?query)` logs parameters, and the host and the user of the database. The password of the
database is hidden. Also seen while merging: the message for an unknown enum label contains the value from
the database.

**Fix** Print `Database` without its pool, and say in the docs that `Debug` of a query shows its values.

### 19. The test databases listen on every network interface

**Where** `compose.yaml`, both `ports`. Found by 3 (1-11, 2-11, 3-11). Checked: read.

Both have a superuser `drizzle` with the password `drizzle`. Anybody in the same network can log in while
`mise run db:up` is active, and can run programs in the container.

**Fix** `"127.0.0.1:54329:5432"` and `"127.0.0.1:54330:5432"`.

### 20. CI has default token rights and movable action tags

**Where** `.github/workflows/ci.yml`. Found by 3 (1-11, 2-11, 3-12). Checked: read.

**Fix** `permissions: contents: read`, and actions pinned to a commit. A step with `cargo package --workspace`
would catch a package that does not build.

### 21. The doctests of the packaged `mizzle-postgres` do not compile

**Where** `crates/mizzle-postgres/src/lib.rs:112`. Found by 1 (1-13). Checked: read.

`include_str!("../../../README.md")` points outside the package. Only `cargo test --doc` in the published
crate fails. Builds and docs.rs are fine.

**Fix** Move this doctest to a crate that is not published.

## Simplifications

Neither changes the speed.

### 22. The list of tuple sizes is written out 17 times

**Where** `selection.rs`, `row_field.rs`, `decode_row.rs`, `from_set.rs` and others in `crates/mizzle/src`,
334 lines in all. Found by 2 (1-14, 2-12). Checked: read.

**Fix** One macro that holds the list and calls the given macro for each size. Replacing six of the lists and
the markers of finding 11 saved 122 lines in a trial. All of them would save about 250 (an estimate). It is
internal, so it can follow after the release.

### 23. Three `..Returning` types repeat the same code

**Where** `insert.rs:559`, `delete.rs:245` and `update.rs:376` in `crates/mizzle/src`. Found by 1 (3-13).
Checked: read.

One type for insert and delete would save about 150 lines. **Recommendation: leave it.** Each file can be read
alone now, auditor 1 looked at the same code and proposed nothing, and a shared type is harder to read.

## Checked and fine

At least two of the auditors looked at each of these and found nothing beyond the list above.

- **SQL injection:** names, literals, enum labels, comments and generated Rust are escaped, and a runtime
  string cannot become SQL text.
- **Empty conditions** in update, delete, `insert .. select`, CTEs and `execute`.
- **Malformed bytes from the server:** errors, no panic. One auditor ran 400,000 random and half-valid values.
- **Pool and transactions:** dropped queries, rollback on drop, savepoints, streams.
- **`migrate`:** the lock, the journal and waiting instances.
- **TLS:** the docs and `examples/tls` explain how to refuse an unencrypted connection.
- **Dependencies:** OSV lists no advisory for the 259 registry crates in `Cargo.lock`.
- **Packages:** all four build from their package. `unsafe` is forbidden in the workspace.

## Not covered

- Postgres versions other than 17, PgBouncer, and a real Windows checkout.
- A lost network connection during a query.
- Attacks on `generate --merge` beyond its own random tests.
- The 74,000 lines of tests, which were used as a reference and not reviewed.

## Second pass: security and hardening

On the same day, three agents audited `f58c4c9` for security only: the query builder and the derives, the
driver and the migration runner, the generator and the supply chain. They found nothing critical or high.
All of it is fixed (#197 in `decisions.md`) except for one case that stays: `--rename enum` to the name of
a table that the same migration drops fails in Postgres and saves nothing. Two migrations solve it.

Checked and fine: random texts in names, literals and comments; 13.6 million reads of random and changed
bytes by every decoder; 600 transactions cancelled at different moments; the known advisories and the
licenses of every crate in `Cargo.lock`; the packages; and the git history, which has no secrets.
