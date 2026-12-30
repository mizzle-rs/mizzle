# Where to change what

What a change needs beside the obvious place, by topic. Each point was learned
while building mizzle. The number is the decision in `docs/decisions.md` that
says why.

## Queries (`crates/mizzle`)

- A condition that is an operator between its operands is built with
  `Condition::operation`, not `Condition::new`. It gets a case in
  `crates/mizzle-postgres/tests/nested_conditions.rs` (#177).
- A new `IntoValue` impl names its `SQL_TYPE`, and gets a field in
  `crates/mizzle-postgres/tests/column_sql_type.rs`. When the type is stored as a
  text, it also gets an `as_text` (#191).
- A new impl of `Operand` or `ColumnValue` for a value must keep
  `tests/inferred_value_types.rs` compiling (#181).
- A new kind of row or of field in a column list says how many columns it reads, in
  `COLUMN_COUNT` of `SelectRow` or `RowField`, because the lists of `with_many` come
  after them (#173).
- What changes the fields of a column list one by one is in `sql/column_list.rs`.
- A listed column of an outer table is an `Option` through `InScope::Joined` at
  `Outer<I>` in `type_rules/scope.rs` (#180).
- A new way to run a query goes through `to_query` of its clauses, which refuses an
  empty condition, and then `Query::ready_to_send`, which refuses a placeholder without
  a value. It also needs a `prepare` in `prepared.rs` (#117).
- A new limit on what a query can send belongs in `SqlWriter::into_query` (#179).
- A new clause method of `Select` that Postgres does not allow after `union` needs the
  bound `R: OneSelect` (#90).
- A new way to use an `Update` must call `UpdateClauses::fill_unset_columns` (#110).

## Derives (`crates/mizzle-macros`)

- A local name in the code of a derive or of `sql!` starts with `__`, and gets a table
  in `tests/names_in_generated_code.rs` (#167).
- Whether Postgres generates a column is one value in the derive, `Generated` in
  `table_definition.rs`, and `identity` or `generated_value` in `ColumnInfo` (#165).
- `has_database_default` in `table_definition.rs` says which columns an insert with
  `columns(..)` can leave out (#163). A struct in a test needs `default`, an identity or
  `sql_type = "serial"` on such a column too, unless it is an `Option`.

## The driver (`crates/mizzle-postgres`)

- A new way to send SQL is a method of `Connection` that counts unfinished queries
  (#119). It goes through `prepare` or `prepare_rows`, which refuse it beside an open
  stream (#183), and through `in_query_span` (#118).
- A new way to read rows calls `find_columns` of `connection.rs` before the query runs,
  and reads each row with `from_row_at` (#179, #182).
- An error of Postgres is made with `Connection::postgres_error`, which remembers a
  conflict (#184).
- A new error code of a statement that is older than a migration belongs in
  `can_mean_old_statement` in `connection.rs`, with a test that uses `RunningService` in
  `tests/statement_cache.rs` (#178).
- A method that runs an async closure more than once takes `AsyncFnOnce + Clone`,
  because `AsyncFnMut` does not compile inside `tokio::spawn` (#184).
- An instance that waits for the lock of `migrate` needs a new transaction for each try,
  because `create index concurrently` waits for the end of every open one (#185).

## Migrations (`crates/mizzle-kit`)

`docs/review-migrations.md` is the design.

A new command or option:

- It is a field or a variant in `arguments.rs`, with its help as the doc comment (#146).
  A new kind after `--rename` is also a line of that help. `tests/arguments.rs` has the
  whole help.

A new thing that a migration creates:

- It is a method of `TableDefinition` and a field of `SchemaTable` in the core
  (`schema.rs`, with its types in `schema/`), an `Entity` in the kit (`entity.rs`) and a
  step of `EntitiesByKind` in `schema_entities.rs` (#127).
- The order of `ddl` is Drizzle's: schemas, enums, tables, columns, indexes, foreign
  keys, primary keys.
- Its names go into `schema_and_name_mut` of `entity.rs`, and into `tables_in` and
  `columns_in` of `renamed_entities.rs`.
- When it shares its names with tables and indexes in Postgres, it belongs in
  `Entity::relation_name` and `Entity::type_name`. `taken_names.rs` has what `generate`
  checks for a taken name (#138, #149).
- When its SQL can name something, it belongs in `expressions` of `dependencies.rs`
  (#160).
- When a migration can drop it and create it again, it needs an arm in `drop_statement`
  of `merge/conflicts.rs` (#155).

A new statement:

- It is a `Step` in `statements/step.rs` and a function in `create_sql.rs` or, when it
  drops or replaces something, in `change_sql.rs`.
- The functions of `statements.rs` take a `Migration`, which knows what is new, changed
  and created again.
- One that drops a constraint or an index needs a `Step` after its `Rename..` step,
  because the drop has the new name (#164).

Where the rest is:

| What | File |
|---|---|
| What makes a schema impossible to migrate: a variant of `SchemaMistake` (#168) | `schema_entities.rs` finds it |
| Indexes and constraints as entities (#128) | `constraint_entities.rs` |
| Differences between two snapshots, for `generate` and `check` (#132) | `differences.rs` |
| Changes of a column (#135) | `alter_column.rs` |
| What cannot stay while a column gets another type (#145) | `converted_columns.rs` |
| A generated column that is dropped and added again (#150) | `recreated_columns.rs` |
| What Postgres drops with a column, and what a foreign key needs (#134) | `dependencies.rs` |
| Identity columns (#147) | `identity.rs` of the core, the macros and the kit |
| Sequences, which share `SequenceOptions` and `Counting` (#149) | `schema/sequence.rs` of the core, `sequence.rs` of the kit |
| The query of a view (#151) | `schema/view.rs` of the core |
| Which views are dropped and created, and in which order (#151, #156) | `views.rs` |
| Options of a view (#153) | `schema/view_options.rs` of the core, `view_options.rs` of the kit |
| Renames, applied to the older entities before the comparison (#136) | `renamed_entities.rs`, `statements/renames.rs` |
| A rename of something that is no `Entity`, such as a label (#144) | `renamed_label.rs` |
| Questions about renames and lost data (#137) | `data_loss_questions.rs` |
| A kind of data loss, a `Cause` with the SQL that loses the data (#137) | `data_loss.rs` |
| Types that can change without a loss (#137) | `type_change.rs` |
| SQL that casts to an enum (#161) | `casts_to` in `names_in_sql.rs` |
| What two git branches cannot both do, each a function with its reason (#170) | `merge/conflicts.rs` |

In `generate --merge` a rename counts as removed and new, for every kind (#139).

## Tests

Run one part:

```sh
cargo test -p mizzle --all-features
# One trybuild case. A case of a `const` check also needs `trybuild=join_same_name`,
# because only a case that must pass makes trybuild build.
cargo test -p mizzle --all-features --test compile_fail -- query_type_errors trybuild=<case>
# The code of the README (#193).
cargo test -p readme-doctests --doc
```

- A test names several Drizzle cases only when they make the same change. Otherwise a
  case would look ported without a test.
- A test of the core takes `assert_row` from `tests/row_type/` and `UnreachableDatabase`
  from `tests/unreachable_database/`.
- A test on Postgres takes `connect` from `tests/common/`, or `test_config` and
  `pool_builder` when it needs other settings. For an error it expects, it takes
  `postgres_error`, `assert_postgres_error` or `decode_error`.
- A test that a type also reads inside a list of rows takes `read_as_one_list` from
  `tests/one_list_of_rows/` (#172).
- A value for `query_raw` or `execute_raw` is `&[(&value).into()]`, or
  `&["Jane".into()]` for a text (#191).
- A mistake with a type of the driver that must not compile is a case in
  `crates/mizzle-postgres/tests/compile_fail/`.
- A test that has to commit, such as one of `migrate`, gets its own database from
  `create_database` in `tests/migrate.rs` (#131).

Tests of the kit:

- After a change of `statements.rs` or of what it uses, run `tests/random_schemas.rs`
  with more seeds (`RANDOM_SCHEMAS=0..2000`, its module doc has the command). After a
  change of `merge.rs` or `merge/conflicts.rs`, also run `tests/random_merges.rs`
  (#169, #170).
- One that compares a snapshot takes its helpers from `tests/common/`.
- One that compares SQL takes `create`, `migrate`, `migrate_with_renames` or `History`
  from `tests/migration/`, which also run it on Postgres. With rows in the tables it
  takes `migrate_rows` or `migrate_rows_with_renames`. For SQL that Postgres would
  refuse it takes `statements`.
- One of `generate` goes through `Folder` in `tests/migrations_folder/`, with
  `Folder::generate_next` for more arguments.
- One with two git branches takes `two_branches`, `assert_refused` or `assert_merged`
  from `tests/git_branches/`. One with more branches takes `move_to_other_branch` and
  `bring_other_branches_back` from `tests/migrations_folder/` (#139).
- One that a constraint is there reads `pg_constraint`, because Postgres can leave a
  constraint out without an error. `a_column_can_have_two_unique_constraints` is an
  example.

## Examples

- `basic` and `with-many` have no tests. After a change, run them:
  `mise exec -- cargo run -p with-many`. They write only to temporary tables.
- When the table of `service-with-migrations` changes, write its migration:
  `cargo run -p service-with-migrations --example migrations -- generate --name <name>`.
  Started by hand, it writes to the schemas `notes_service` and `notes_service_migrations` of the
  test database, which no test uses.
- `axum-service` and its test share the table `axum_service.users` of the test database. Keep one
  test there, or give each its own rows.

## Benchmarks (`crates/mizzle-benchmarks`)

- One runs alone with
  `cargo bench -p mizzle-benchmarks --bench insert -- "insert 1000 rows"` (#188).
- A benchmark of many tasks at once is a load in `benches/load.rs`, which has its own
  `main` and starts itself once for each measurement (#187).
- To compare two variants on Postgres, put both and raw tokio-postgres into one process,
  on one connection, with one shared prepared statement, and change their order in each
  round. Raw itself differs by up to 30% between runs (#190, #192).
- To judge a change of how a query is built, time it against a `Session` that answers at
  once (#189).
- The time until a query first waits for Postgres is far less noisy than the whole query
  (#192).

## A release

- Raise the version in `Cargo.toml` at `[workspace.package]` and at the `mizzle` crates below it.
  `mizzle-macros` keeps its `=`.
- Before the version is on crates.io, repeat `cargo publish --workspace --dry-run` with a new
  `CARGO_TARGET_DIR`. Cargo keeps the unpacked packages of the first run in `~/.cargo/registry/src`,
  and with the same version it builds against that old code.
