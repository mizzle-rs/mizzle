# mizzle plan

Milestones run in order. A milestone is done when every box is checked and
`mise run check` is green. Split a box that does not fit one session into
smaller boxes, here, before starting it.
Boxes are ordered by what rct needs next (`AGENTS.md`, Engineering).

The last box of every milestone is a maintainer pass: re-read the
milestone's code as the newcomer from `AGENTS.md`, simplify, remove dead
code, and fix doc comments. Add that box when a milestone starts.

## M0 Scaffold

- [x] Cargo workspace, edition 2024, `rust-version = "1.97"`, crates
      `crates/mizzle`, `crates/mizzle-macros`,
      `crates/mizzle-postgres`, `crates/mizzle-kit`. Workspace
      dependencies with full `x.y.z` versions, workspace lints, every crate
      with `[lints] workspace = true`.
- [x] `compose.yaml` with postgres:17 on host port 54329. `DATABASE_URL` set in
      `mise.toml` `[env]`.
- [x] `mise.toml` with pinned cargo-nextest. Tasks:
  - `fmt`, `lint` (clippy `-D warnings`)
  - `db:up` (`docker compose up -d --wait`)
  - `test` (nextest + doctests, with build and test parallelism capped at 4)
  - `check:deps`: fails if `mizzle` pulls tokio, a driver, networking or
    crypto crates, or if a crate exceeds its budget in `docs/spec.md`
  - `bench`
  - `check` (fmt check, lint, check:deps, test)
- [x] `scripts/list-drizzle-tests.sh` writes `docs/test-map.md` from the
      Drizzle sources in `docs/spec.md`. One row per test: source `path:line`,
      Drizzle name, status. Mark `n/a` rows by hand, each with its reason.
- [x] `.github/workflows/ci.yml` runs `mise run check` with a postgres:17
      service.

## M1 Tracer bullet (prototype), then owner review

Take one thin path end to end, through every layer.

- [x] `#[derive(Table)]` on a struct with private fields and same-named
      getters, generating the table value and typed columns.
- [x] `select().from().where_().order_by().limit()` with `eq`, `and`, `gt`,
      `to_sql()`, executed on Postgres and decoded into the struct. Split in
      two, and the value bridging question (spec) folded in, because
      `to_sql()` already needs a parameter type:
  - [x] SQL rendering in `mizzle`: the builder chain with `eq`, `and`,
        `gt`, `asc`, `desc` and `to_sql()` returning the SQL text and the
        parameters. Answer the parameter side of value bridging (how a Rust
        value becomes a query parameter) and record it.
  - [x] Running it in `mizzle-postgres`: the query runs when awaited and
        the rows decode into the struct by column index. Answer the row side
        of value bridging (how a database value becomes a Rust value) and
        record it.
- [x] trybuild tests: wrong value type, and a column from a table not in FROM.
- [x] `examples/rct-orders`: an rct-shaped `core` module (domain `Order` with
      private fields, getters, an `OrderId` newtype and an `OrderStatus` enum)
      deriving `Table`, without depending on tokio or a driver.
- [x] Port the first five matching cases from `common-pt1.ts`
      (`select all fields`, `select sql`, `select typed sql`, `build query`,
      `2 consecutive use of .toSQL`, or the nearest equivalents).
- [x] Benchmark select by primary key against raw tokio-postgres.
- [x] Maintainer pass over the M1 code (see the top of this file). It runs
      before the review box so the owner reviews the cleaned-up code.
- [x] Write `docs/review-m1.md`: the API as it stands, compiler errors for the
      two trybuild cases, benchmark numbers, dependency counts, design
      decisions taken, and what you would change. Set `Status: awaiting-review`
      in `docs/progress.md`.

## M2 Writes

- [x] Pin the toolchain: `rust-toolchain.toml` at 1.97.1, and CI reads it
      (decision #30).
- [x] Benchmark select 1000 rows against raw tokio-postgres, seeded with
      setup SQL (decision #33).
- [x] insert one, insert many, defaults, `returning` all and partial. Split
      in three, because each part needs its own Rust form:
  - [x] Insert whole rows of the table's struct: `values(&row)` and
        `values(&rows)`, rows affected when awaited, `returning()` with every
        column into the struct.
  - [x] Defaults: insert rows that leave columns to the database (Drizzle's
        omitted keys rendered as `default`), for serial ids and
        `Insert all defaults`. Decide the Rust form of a partial row.
  - [x] Partial `returning` into tuples, sharing the column-list machinery
        that M4's partial select needs. Decide the method name, since Rust
        has no overloading for `returning()` and `returning(cols)`.
- [x] on conflict do nothing / do update.
- [x] update and delete with `returning`.
- [x] Port the matching `common-pt1.ts` and `common-pt2.ts` cases.
- [x] Maintainer pass over the M2 code (see the top of this file).

## M3 Expressions and types

- [x] The full condition set: eq, ne, gt, gte, lt, lte, and, or, not,
      in_array, not_in_array, is_null, is_not_null, like, ilike, between,
      exists. `and` and `or` are variadic, as in decision #24. Split in
      four (the fourth moved to M4):
  - [x] Comparisons `ne`, `gte`, `lt`, `lte`, variadic `and`/`or` with
        empty conditions (#24), and `not`.
  - [x] `in_array`, `not_in_array`, `is_null`, `is_not_null`.
  - [x] `like`, `not_like`, `ilike`, `not_ilike`, `between`,
        `not_between`.
  - `exists`, `not_exists`: they take a subquery, so they moved to M4's
    subquery box.
- [x] `sql!` escape hatch, typed, and `Sql`/`Operand` open to users
      (decision #27), with a ported injection case. Split in three:
  - [x] `sql!("..{}..", args)` and `sql!(T, ..)` as a condition and as
        the right side of a comparison, with values, columns and nested
        expressions as arguments; `Sql` and `Operand` open to users; the
        injection test. Ports the `sql-builder.test.ts` `and`/`or`/`not`
        cases.
  - [x] Typed `sql!` in `returning_columns`: the `insert`, `update`,
        `delete` `returning sql` cases of pt1 and pt2 (`select sql` and
        `select typed sql` need M4's partial select).
  - [x] `sql!` as a written value (`PartialRow::set`, `update().set`,
        `do update set`) and `excluded`: `insert sql`, `insert with
        spaces`, `onConflict do update + excluded`, and their pt2 twins.
- [x] Every column type in the spec's scope, including pg enums, arrays,
      json/jsonb behind features, and custom types. Time types as in
      decision #32. Split in seven, time first because its design is
      decided and the Drizzle `users` table needs it:
  - [x] `timestamptz`, `timestamp`, `date`, `time` as plain `Value`
        variants (#32), with `jiff` impls behind the `jiff` feature.
  - [x] `json`/`jsonb` behind `serde_json`, and `uuid` behind `uuid`.
  - [x] `numeric` and `bytea`.
  - [x] `interval`.
  - [x] Arrays.
  - [x] Postgres enums (decision #13 notes neither side handles them).
  - [x] Custom types: a user type with its own `IntoValue`/`FromValue`
        over any variant, documented and tested.
- [x] Port the matching cases. Split in five:
  - [x] pt1's `users` cases with `jsonb` and `created_at`: `select all
        fields`, `update/delete with returning all fields`, `insert +
        select`, `insert with overridden default values`, `insert many`,
        `insert many with returning`.
  - [x] pt2's `mySchema ::` twins (`select all fields`, `delete with
        returning all fields`, `insert + select`, `insert with overridden
        default values`, `insert many`) and both `build query insert with
        onConflict` (`:1373`, `:1413`).
  - [x] The `Mappers:` cases whose only needs are M3's features.
  - [x] A sweep of every other `todo` row of pt1 for cases whose only
        needs are M3's features.
  - [x] The same sweep over pt2.
- [x] Maintainer pass over the M3 code (see the top of this file).

## M4 Joins and composition

- [x] inner, left, right and full joins with `Option` typing, aliases, self-join.
      Split in three:
  - [x] Two tables: `inner_join`, `left_join`, `right_join`, `full_join` on
        a one-table select, whole rows as a pair with `Option` on the outer
        side(s), the FROM set carrying the nullability. Ports `left join
        (all fields)` (`common-pt1.ts:1797`).
  - [x] Three or more tables (a join on a joined select).
  - [x] Table aliases and self-joins.
- [x] An empty condition never updates or deletes every row (decision #63).
      `delete(users).where_(and([]))` and the same `update` return an error
      when awaited, without contacting the database. Leaving `where_` out
      still means every row, as in Drizzle, and `select` keeps rendering no
      WHERE. Decide how the core reports the error through `Session::Error`
      (see the end of decision #34). Replaces the test
      `empty_conditions_render_no_where_in_update_and_delete`.
- [x] A second `where_` on select, update and delete joins the first with
      `and` instead of replacing it (decision #63). Test that a tenant filter
      survives a later `where_`.
- [x] Shorter required reading. `docs/decisions.md` keeps one line per
      decision (number, title, one sentence), and the full entries move
      unchanged to `docs/decisions-detail.md`. In `docs/progress.md`, log
      entries of finished milestones move to `docs/progress-archive.md`.
      Update the file list in `AGENTS.md`, and step 2 of `PROMPT.md` to read
      the whole short list, then the details of the entries that matter.
- [x] Pool: deadpool-postgres, and drop the own statement cache if
      `prepare_cached` replaces it (decision #25). Moved here from M5, with
      the next box, because rct waits for both (decision #62).
- [x] Transaction closure and begin/commit value (drop = rollback), nested
      transactions as savepoints. A transaction implements `Session`
      (decision #34). The value from `begin()` meets decision #62: owned
      (`'static`), `Send`, and safe to drop when its connection is pooled.
- [x] `examples/rct-orders` matches rct's real `orders-core`: timestamps and a
      version column on `Order`, and in its tests the `UnitOfWork` port from
      rct's `docs/architecture-exploration.md` ("Transactions" in section 6)
      implemented on the pool: a version conflict, an inbox and an outbox row
      in one transaction, a rollback on drop.
- [x] Owner review of pool and transactions. Write `docs/review-transactions.md`:
      the API as it stands, the rct example's adapter, errors, and what you
      would change. Set `Status: awaiting-review`. The benchmark numbers are
      the next box, because running them needs the owner's OK.
- [x] Benchmark numbers with the pool, run by the owner on 2026-12-21. They are
      in `docs/review-transactions.md`.
- [x] A readable `Error::Postgres` (decision #69): its message is Postgres's
      message and the failed SQL. It leaves out the parameters and Postgres's
      `DETAIL`, because both contain row values. `DETAIL` stays reachable
      through `source()`.
- [x] `DoUpdate::set_where` follows `where_` (decision #69): an empty condition
      is an error when awaited, and a second call joins the first with `and`.
      `target_where` stays as it is.
- [x] The doc example of `Database::new` sets Postgres's `statement_timeout`,
      and says why: a cancelled query keeps its connection busy (decision #69).
- [x] A derive for a column's value type: a newtype (`struct OrderId(i64)`)
      delegates to its inner type, and a unit-only enum is stored as its text
      label, with an attribute to rename a label. It writes `IntoValue` and
      `FromValue`, so nobody writes them by hand for the common cases. Decide
      its name (the enum `Value` is already in the prelude).
- [x] `.one()` and `.optional()` on select and on `returning`: exactly one row,
      or at most one as `Option`. More rows than allowed is an error.
- [x] `order_by` with several keys (decision #12 left them for later).
- [x] Partial select across joined tables. Split in two:
  - [x] A flat list of columns and `sql!` expressions, on one table and after
        joins, where a column of an outer-joined table reads as `Option`. Ports
        `select sql`, `select typed sql`, `left join (flat object fields)`,
        both `Mappers: select - nothing to decode` cases, and the flat type
        tests of `type-tests/pg/select.ts`.
  - [x] Groups and whole tables as fields of the list (Drizzle's
        `{ user: { id, name }, city }`), where a group of one outer-joined
        table reads as `None` when all its values are `NULL`. Ports `partial
        join with alias` (`common-pt1.ts:991`, `common-pt2.ts:1286`), `left
        join (grouped fields)`, the nullification cases
        (`common-pt1.ts:1849` to `:1983`), `common-pt2.ts:4546`, `:4778`
        without its subquery, and the type tests at
        `type-tests/pg/select.ts:219`, `:247`, `:276`, `:304`, `:352` and
        `:382`.
- [x] Join two tables of the same name in different schemas, one of them
      without a schema. Drizzle's SQL fails in Postgres ("table reference is
      ambiguous"), so it skips the test, `common-pt2.ts:7074`. An alias works
      around it. The join is refused at build time (decision #78).
- [x] A `sql!` expression as a sort key, alone and in `asc` and `desc` (decision
      #74, built: #79). `common-pt1.ts:359` moved to the subqueries box, because it
      also needs `select distinct`.
- [x] `update ... from` (decision #69, built: #80). Ports `common-pt2.ts:2115`,
      `:2160` and `:2205`, and the type tests of `type-tests/pg/update.ts` from
      `:136` on.
- [x] The rest of the select clauses, subqueries, CTEs and set operators.
      Split in eleven, ordered by what rct needs next:
  - [x] Row locks, `for update` (built: #81). First, because rct plans
        an outbox relay, and two of them can share a table only with `for
        update skip locked`. Ports
        `common-pt2.ts:4159` and `type-tests/pg/select.ts:916`.
  - [x] Aggregates (`count`, `sum`, `avg`, `min`, `max` and their distinct
        forms), `group by`, `having`, and the row count of a table (Drizzle's
        `$count`, only `$count separate`: embedded in a list it is a
        subquery). Built: #82.
  - [x] `select distinct`, `distinct on`. Built: #83.
  - [x] Subqueries in conditions: `exists`, `not_exists`, and `in_array` and
        `not_in_array` of a subquery, also correlated ones. Built: #84.
  - [x] Naming a selected column or expression (Drizzle's `.as('name')`) and
        sorting by the name. Ports `common-pt1.ts:359`. Built: #85.
  - [x] Subqueries in `from` and in joins, also of a join. Ports
        `common-pt1.ts:2204`, `:2512`, `common-pt2.ts:1826`, `:4778`, `:6317`
        and the matching type tests of `type-tests/pg/subquery.ts`. Built: #86.
  - [x] Subqueries in an update's `from` and its joins. Ports
        `type-tests/pg/subquery.ts:200`, `:203` and `:228` to `:236`. Built: #87.
  - [x] A select as a CTE (Drizzle's `$with`) of a select, insert, update or
        delete. Ports `common-pt1.ts:2263`, `:2389`, `:2434`, `:2465` and
        `type-tests/pg/with.ts:58` and `:70`. Built: #88.
  - [x] An insert, update or delete as a CTE, with or without `returning`,
        and whole rows of a table as a CTE without a struct of their own.
        Ports `common-pt2.ts:2701`, `:2732`, `:2778`, and
        `type-tests/pg/with.ts:105` to `:319` without the cross and lateral
        joins (`:117` to `:121`). Built: #89.
  - [x] Set operators: `union`, `intersect`, `except`, and their `all` forms.
        Ports `common-pt2.ts:93`, `:164`, `:251`, `type-tests/pg/subquery.ts:100`
        and the type tests of `type-tests/pg/set-operators.ts`. Built: #90.
  - [x] A `sql!` query as a CTE. Ports `common-pt2.ts:2862` and
        `type-tests/pg/with.ts:337` to `:349`. After the set operators,
        because rct has no need for it yet. Built: #94.
- [x] `cross join`, and lateral left, inner and cross joins on subqueries
      (Drizzle accepts only a subquery or `sql` after `lateral`). Ports
      `common-pt2.ts:2945`, `:2980`, `:3028`, `:3075`, `:2895`, and
      `type-tests/pg/with.ts:117` to `:121`. Built: #95.
- [x] Join benchmark (100 orders × 10 lines) against raw tokio-postgres. The
      slower select of 1000 rows is fixed (decision #93). Built: #96.
- [x] Rewrite the select to Drizzle's order, `db.select((cols)).from(t)`, run
      with `.all()`, `.one()` or `.optional()` (owner's decision #104, read its
      full entry first). It ports no new test. The SQL stays the same: a
      changed expected SQL string in a test is a bug. Split in four:
  - [x] Prove the untested part in a scratch crate on top of `mizzle`,
        without changing `crates/`: a list that is checked late, inside a
        subquery in FROM and in a condition, `as_value`, a CTE, a lateral join,
        `union` and `insert ... select`, plus `select(())` for whole rows. Each
        one with a correct query and with a column of a missing table. Record
        the first error lines in #104. If one does not compile, or its first
        line does not name the missing table, set `Status: awaiting-review`.
        Done: all do, two of them with a special form (#104, point 6).
  - [x] Add `.all()` to the select beside the bare `.await`, and move every
        select in tests, docs, examples and benchmarks to it. Built: #104,
        point (8).
  - [x] Move the column list into `select(..)` and `select_distinct(..)`, write
        whole rows as `select(())`, and remove `Select::columns` and the
        `IntoFuture` of the select. Point (6) of #104 has the trait shapes that
        keep the errors readable. Add a trybuild case with a missing table for
        each place that takes a query. Decide whether `distinct_on` moves too: its
        reason in #83 is the one that #104 drops. Update the lines of #75, #77,
        #83 and #104 in `docs/decisions.md`. Built: #104, point (9).
        `distinct_on` stays after `from`.
  - [x] Check the result: re-read the changed trybuild snapshots (the first
        line names the missing table, and a column in `where_`, a join or a
        `sql!` is still underlined itself), add one for a forgotten `.all()`,
        and rerun the select benchmarks against #93 and #96. Done: #104,
        point (10).
- [x] Port every join case and the rest of the matching cases. Split in
      thirteen, ordered by what rct needs next (paths are in `docs/test-map.md`):
  - [x] The cases that need no new feature: whole rows of joins, groups,
        functions that add a clause to a query (Drizzle's `$dynamic`), and what
        an awaited write returns.
  - [x] A subquery as one value: in a column list, on the right side of a
        comparison, and a table count in a list (`$count` embedded). Ports
        `common-pt2.ts:2473`, `:2534`, `:2607`, `:3506`, `:3561`,
        `type-tests/pg/count.ts:39`, `:51` and `subquery.ts:112` to `:126`,
        `:154`, `:160`. Built: #98.
  - [x] `insert ... select`. Ports `common-pt1.ts:712`, `common-pt2.ts:2291`,
        `:2354`, `:4217`, `type-tests/pg/result-parity.ts:284` and
        `type-tests/pg/insert.ts:277`, `:279`, `:392` to `:406` and `:483`.
        Built: #99.
  - [x] Running a `sql!` query (`db.execute`). Ports `common-pt2.ts:7030`,
        `type-tests/pg/execute.ts` and `other.ts`. Built: #100.
  - [x] The small `sql` features: a condition that applies only if a flag is
        set (`.if`), `sql.identifier` and `.comment()`. Ports
        `common-pt2.ts:617`, `:4403` and most of `:4435` (its prepared
        statement is in M5, its relational query in M7). Built: #101.
  - [x] Inline parameters (`.inlineParams()`): the values of an expression
        written into the SQL text as literals. Needs a safe literal for every
        `Value` variant. Ports `common-pt2.ts:4257` and `:4274`. Built: #102.
  - [x] Array operators (`arrayContains`, `arrayContained`, `arrayOverlaps`),
        `concat` and `substring`. Ports `common-pt2.ts:4293`,
        `type-tests/pg/select.ts:476` and `common-pt1.ts:3037` without its
        prepared statement (M5). Built: #103.
  - [x] Identity and generated columns in an insert, and an explicit column
        list for `values` (the list itself is `InsertBuilder::columns`, #99).
        Ports `common-pt1.ts:687`, `:738`, `common-pt2.ts:2386`, `:2428`,
        `:2636`, `type-tests/pg/insert.ts:288` to `:331`, `:429` to `:470`
        without the prepared statement (`:454`, M5), `:504`, `:510`, and
        `generated-columns.ts:100` and `:109`. Built: #106. A list with a
        missing or a repeated column stays an error of Postgres.
  - [x] Reading views. Ports `common-pt1.ts:2192`, `:2694`, `:2900`,
        `common-pt2.ts:1507`, `:1589`, `:3164`, `:3351`, `:3383`, `:3486` and
        the view cases of `type-tests/pg/alias.ts` and `select.ts`. Built: #107.
        The assertions of `existing` and of the kind of view moved to M6.
  - [x] A select of more than eight tables. Ports
        `type-tests/pg/select.ts:554` and `:673`. Built: #108, up to sixteen.
  - [x] A `sql!` in FROM or in a join. Ports `type-tests/pg/select.ts:1327`,
        `:1388`, `:1449` and `update.ts:97` to `:121`. Built: #109.
  - [x] Values that Rust fills in on insert and update (`$default`,
        `$onUpdate`). Ports `common-pt1.ts:236`, `common-pt2.ts:490`, `:546`,
        `:3648`, `:6989`, `:7303` and `type-tests/pg/tables.ts:699`, `:701`.
        Built: #110.
  - [x] A last sweep over the `todo` rows of pt1 and pt2 that do not wait for
        M5 (prepared statements, transaction options) or M7 (relational
        queries). Split in four:
    - [x] `all types`, `common-pt2.ts:3803`: every column type of the spec in
          one table. Needs the types `point` and `line`. Built: #111.
    - [x] `timetz`, a time of day with its offset. Ports `common-pt2.ts:3815`
          and `:3866` without their relational query (M7). Built: #112.
    - [x] The other type tables of `integration-tests/tests/pg/all-types.ts`:
          unions, bounds, time bounds, empty arrays and `NULL` elements. Ports
          `common-pt2.ts:4000`, `:4073`, `:4079` and `:4084` without their
          relational queries (M7). Built: `tests/all_types.rs`, no new feature.
    - [x] The odd ones: `common-pt2.ts:4327` (Drizzle skips it, its commented
          code needs an expression as a conflict target, built: #113) and
          `:6517` without its relational queries (M7). `:7243` has only
          relational queries, so it waits for M7.
- [x] Maintainer pass over the M4 code (see the top of this file). About
      16,000 lines of library code, so split in six by file, the foundation
      first. Each box takes the tests of its files too:
  - [x] Type rules and FROM sets: `type_rules.rs`, `from_set.rs`, `join.rs`,
        `lateral_join.rs`, `alias.rs`, `selection.rs`, `row_field.rs`.
  - [x] The select: `select.rs`, `select_clauses.rs`, `select_columns.rs`
        (now `select_row.rs`), `distinct.rs`, `group_by.rs`, `order_by.rs`,
        `row_lock.rs`, `set_operators.rs`, `aggregates.rs`,
        `column_alias.rs`, `table_count.rs`.
  - [x] Subqueries and CTEs: `subquery.rs` (now `exists.rs` and
        `correlated_subquery.rs`), `subquery_in_from.rs`, `subquery_value.rs`,
        `sql_in_from.rs`, `cte.rs`, `sql_cte.rs`, `write_cte.rs`.
  - [x] Writes and tables: `insert.rs`, `insert_columns.rs`,
        `insert_select.rs`, `on_conflict.rs`, `partial_row.rs` (its cells are
        now in `cell.rs`), `update.rs`, `update_from.rs`, `delete.rs`,
        `write_clauses.rs` (its condition is now in `write_condition.rs`),
        `table.rs`, `column.rs` and the derives in `mizzle-macros`
        (`table.rs` there is now also `table_definition.rs`).
  - [x] Expressions and values: `sql.rs` (its `SqlWriter` is now in
        `sql/writer.rs`), `sql_macro.rs`, `expr.rs`, `conditions.rs`,
        `array_conditions.rs`, `text_functions.rs`, `identifier.rs`,
        `comment.rs`, `literal.rs`, `value.rs`, `decode.rs` (now
        `value_ref.rs` and `decode_row.rs`), `geometry.rs`, `time_tz.rs`,
        `jiff_values.rs`.
  - [x] Running queries: `session.rs`, `execute.rs`, `query_error.rs`,
        `row_count.rs`, the driver `mizzle-postgres` with its test
        helpers, the examples, and `lib.rs` as the way into the docs.

## M5 Transactions and prepared statements

The pool and transaction boxes moved to M4 (decision #62).

- [x] Transaction options, Drizzle's second argument: isolation level, access
      mode, deferrable, and a snapshot that needs `repeatable read` or
      `serializable` (`type-tests/pg/transaction.ts`, a compile error there).
      The shape is decision #91, built in #116.
      Ports `common-pt2.ts:7139`, `:7171`, `:7199` and `:7228`.
- [x] Prepared statements with named placeholders (Drizzle's `.prepare()`).
      The shape is decision #92, built in #117.
      Ports the last part of `common-pt2.ts:1794`, whose other parts are the
      test `pagination_set_operations`, the prepared statement of `:4435`,
      whose other parts are the test `comments`, and the one of
      `common-pt1.ts:3037`, whose other parts are the test
      `concat_substring_expressions`.

The next three boxes are the owner's request for production use (2026-12-23).
Drizzle has no tests for them. Code in them is a sketch, not a fixed name.

- [x] Tracing (built: #118). Each query on a pool or a transaction is a `tracing` span with
      its SQL, duration, row count and error, never its parameter values.
      Names follow the OpenTelemetry conventions for database spans, as rct's
      do. An optional feature of `mizzle-postgres`, off by default, so the
      core stays free of it. Benchmark with the feature on and off.
- [x] Stop a query in Postgres when its future is dropped, for example on an
      HTTP timeout (built: #119). Before, the statement ran on and blocked the
      next user of the connection (`docs/review-transactions.md`, "Behaviour
      to know about"). Now the connection is closed instead of reused, and
      Postgres stops the statement through `client_connection_check_interval`.
      There is no cancel request, so none needs the pool's TLS settings or can
      hit the next query.
- [x] Constraint errors without matching codes by hand (built: #120):
      `error.is_unique_violation("users_email_key")`, and the same for foreign
      keys and checks. Works on `Error` and inside a transaction.
- [x] Port the matching cases: every open row of `docs/test-map.md` outside
      `drizzle-kit/` that needs nothing from M6 or M7 (#121, #122). The rows
      that stay `todo` are listed at the end of this file.
- [x] Maintainer pass over the M5 code (see the top of this file).

## M6 Migrations

- [x] Before the migrations: the spec's two missing benchmarks, insert 1 row
      and insert 1000 rows, against raw tokio-postgres. Record the numbers in
      `docs/progress.md`. If one is more than 10% slower, profile it and add a
      box for the fix to M8. Owner's request, 2026-12-24. Built: #123.
- [x] Design, then owner review, before any code. Write
      `docs/review-migrations.md`: the snapshot format, how `generate`,
      `migrate` and `check` are called from a service, renames, and which
      changes can lose data and how the user is warned. Set
      `Status: awaiting-review`. The owner's answers to its questions change the
      boxes below: their order (question 9), and what they build.
The boxes below follow the accepted design in `docs/review-migrations.md`
(#124): first new tables from the schema to `migrate` and `check`, then changes
to existing tables, then the other entities.

New tables, end to end:

- [x] The SQL type of each column and whether it is `not null`, from the Rust
      type or `#[column(sql_type = "varchar(10)")]`. Built: #125. The kit no
      longer depends on the driver.
- [x] Defaults: `#[column(default = OrderStatus::Placed)]` and
      `#[column(default = sql!("now()"))]`. A default of the wrong type does
      not compile (`type-tests/pg/array-defaults.ts:16`, `:18`, `:20`). The bare
      `#[column(default)]` of #110 no longer exists. Built: #126.
- [x] `Schema`, `define(table)` and the snapshot of schemas, tables, columns
      and primary keys, in format 8. `Schema` and `define` belong to the core,
      not to the kit: the service's `src/schema.rs` uses them, and the kit is
      only its dev-dependency. The kit writes the snapshot. Drizzle writes a table
      without a schema as `public`, and `numeric(6, 2)` as `numeric(6,2)`
      (`drizzle-kit/src/dialects/postgres/drizzle.ts:127`). A column without a
      SQL type is refused, and the error names it (`type-tests/pg/tables.ts:448`,
      `:450`, #125). Built: #127. `Snapshot` is only written so far: `generate`
      adds reading it.
- [x] Indexes, foreign keys, unique constraints and checks in `define(..)`, and
      in the snapshot. A column of another table, or a foreign key between two
      types, does not compile. Built: #128.
- [x] SQL for what is new: the diff of an added schema, table, column,
      constraint and index. Ports the kit cases that only create, and
      `pg-defaults.test.ts` without its enums. Built: #129.
- [x] `generate`: the folder, `mod.rs`, `--name` and `--custom`, called through
      `mizzle_kit::run`. Built: #130.
- [x] `migrate` in `mizzle-postgres`: journal, advisory lock, a transaction
      for each migration, `statement_timeout` off, `standard_conforming_strings`
      on (a default with a backslash needs it, #126), the connection closed
      afterwards, and an error for a migration that was edited after it ran.
      Adds `sha2`. It takes the `&[Migration]` of `mod.rs` (#130). Built: #131.
- [x] `check`: fails when the schema in code differs from the newest snapshot,
      when two migrations follow the same one, and when `mod.rs` does not list
      the folders that are there. Built: #132.
- [x] `examples/rct-orders` creates its tables with a schema, `generate`,
      `migrate` and `check`, in place of the SQL in its tests. Its library must not
      include `mod.rs` (#130). Built in a new crate, `examples/rct-orders-service`:
      #133.

Changes to existing tables:

- [x] Diff and SQL for removed schemas, tables, columns, constraints and indexes,
      and for changed constraints and indexes. Until the box of
      `--confirm-data-loss`, `generate` refuses to remove a table or a column.
      Built: #134.
- [x] Changed columns: type, default and `not null`. Until the box of
      `--confirm-data-loss`, `generate` refuses a new type. Built: #135.
- [x] `--rename` for schemas, tables and columns, and the question that
      `generate` prints without it. Built: #136.
- [x] `--confirm-data-loss`: `generate` refuses a change that can lose data, with
      the list of safe type changes. It replaces the error
      `CommandError::LosesData`, which already refuses removed tables and columns
      (#134) and every new type (#135). `timestamp` to `timestamp with time zone` is
      not safe: the cast reads the values in the time zone of the session. It also
      answers the question of `--rename` with "removed", and replaces the last
      sentence of `CommandError::RenamedOrRemoved` (#136). Built: #137.
- [x] A new table or constraint whose default name is still held by a renamed table.
      After `users` became `accounts`, a new `users` with a primary key gets
      `users_pkey1` in Postgres, but the snapshot says `users_pkey`, and
      `is_unique_violation("users_email_key")` is then false for it (#136). Refuse it
      and ask for a name, or write the name out so that the migration fails. Built:
      `generate` refuses it, #138.
- [x] `generate --merge` for two branches with a migration each. The message of
      `FolderError::SeveralEnds` has to name it then (#130). Built: #139.

Other entities:

- [x] New enums: a Rust enum with `#[pg_enum(name = "mood")]`, its labels as a list,
      Drizzle's `enumValues` (`type-tests/pg/tables.ts:629` to `:680`), `CREATE TYPE`
      and `DROP TYPE`, a default with its cast (`pg-defaults.test.ts:1148`, `:1680`,
      `pg-array.test.ts:281`, `:310`), and a column that changes from or to an enum.
      Until the next box, `generate` refuses an enum whose labels changed. Built: #140.
- [x] Changed labels of an enum: `ALTER TYPE .. ADD VALUE`, and a new type when a label
      is removed or moved (`pg-enums.test.ts:165` to `:236`, `:747` to `:1470` without
      `:848` and `:1094`, `:2334`, `:2405`). Built: #141. `generate` writes a new label
      into a migration of its own when something else changed too.
- [x] `--rename enum`, also to another schema (`pg-enums.test.ts:131`, `:261` to `:443`,
      `:528`). Without it a renamed enum is created again under its new name, which
      loses no data but rewrites the table. Built: #142.
- [x] `--rename label`: `ALTER TYPE .. RENAME VALUE` (`pg-enums.test.ts:2541`, which
      Drizzle skips). Decided in #142. Without it a renamed label is one that is gone and
      a new one, and the migration fails when a row has the old one (#141). Drizzle's test
      guesses the rename from the place of the label. Here the user has to say it. A label
      is not an `Entity`, and it can hold a dot or `->`, which `renames` in the snapshot
      and `RenamedEntities::from_file` split at. A label can be renamed in the transaction
      that uses it, but check this on Postgres first. Built: #144.
- [x] A check or an index with an expression, on a column that gets another type. Postgres
      refuses `ALTER COLUMN .. SET DATA TYPE` when it cannot compare the new type with the
      old constant: `operator does not exist: types.order_status <> types.status`. Seen
      for an enum that has a new name without `--rename enum`, with a check and with a
      partial index. Other types are not tried. Drop them first and create them after, as
      `ReplacedEnums::are_compared_in` does for changed labels (#141). Built: #145.
- [x] Parse the arguments of the kit with clap (owner, 2026-12-25). This replaces the
      part of #130 that rejected clap for "many crates for two options": `generate` has
      five now. Replace the `parse*` functions in `command.rs`, and keep `run`,
      `run_with_args` and every command line that works today. `run_with_args` still
      returns the help as its message and wrong arguments as an error: it never exits
      the process. Help for each command, and clap's own rules for options that exclude
      each other. Enable only the clap features in use, and record the crate count of
      `mizzle-kit` before and after (22 before). Ports nothing from Drizzle. Built: #146.
- [x] Identity columns: `#[column(generated_always_as_identity)]` and
      `#[column(generated_by_default_as_identity)]` with Drizzle's options, new,
      changed and removed (`pg-identity.test.ts`, `pg-columns.test.ts:1887`,
      `pg-tables.test.ts:1555`). `serial` to identity must not copy Drizzle's wrong
      next value. Built: #147.
- [x] The outbox in `examples/rct-orders-service`: its `bigserial` becomes an identity
      column, with a second migration (#133). It also showed that a serial that becomes
      an identity repeated the numbers of deleted rows, which is fixed: #148.
- [x] Sequences: `pg-sequences.test.ts`, also in `--rename`, and a removed one in
      `--confirm-data-loss`. The kit shares the options with an identity column
      (`SequenceOptions`, #147). A sequence, also that of an identity column, has its
      name in the set of `Entity::shares_name_with`: check there whether a renamed table
      still has it (#147 (9)). Built: #149.
- [x] Generated columns: `#[column(generated = sql!(..))]` (#106). A column that
      becomes generated needs `--confirm-data-loss`. Postgres refuses another type for a
      column that a generated column uses (`cannot alter type of a column used by a
      generated column`, #145). Built: #150.
- [x] Fix two migrations that Postgres refuses when a plain column becomes generated.
      Both were run on Postgres at 46cd052. `RecreatedColumns::remove_from` assumes that
      the constraints and indexes of the column are gone with it, but a plain column is
      dropped in `Step::DropColumn`, which is too late. A step of its own, right after
      `DropGeneratedColumn`, may fix both (not tried). Write a test for each case first.
      Ports nothing from Drizzle.
      (1) The primary key moves from `slug` to `id`, and `slug` becomes generated:
      `ADD PRIMARY KEY ("id")` fails with `multiple primary keys for table "users" are
      not allowed`.
      (2) A check, or an index with a `where_`, names a column that becomes generated
      and an enum column whose enum loses a label: `SET DATA TYPE text` fails with
      `operator does not exist: text = role`.
      Built: #152.
- [x] Views, in five boxes:
  - [x] The query of a `#[table(view)]`, whether it is materialized, and Drizzle's
        `existing` (#107): new, changed and removed views, their order, and what
        happens to a view when a column under it changes. Ports the cases of
        `pg-views.test.ts` without an option and without a rename, all of
        `pg-view-dependencies.test.ts`, `pg-tables.test.ts:1948`, `:2041`, and the
        assertions of `existing` in `type-tests/pg/alias.ts`. Built: #151.
  - [x] The options of a view: `with`, `with no data`, `tablespace` and `using`.
        Ports `pg-views.test.ts:111`, `:145`, `:198`, `:249`, `:328`, `:386`, `:917`
        to `:1694`, `:1760` and `:1823` to `:1893`, and `type-tests/pg/alias.ts:219`,
        `:221`. Their fields are in the snapshot already, always `null`
        (`ViewEntity`). An option that changes alone is `alter view`, not a new view.
        Built: #153.
  - [x] `generate --merge` with a view that one branch changes (its query or an option) and
        the other one creates again, because something under the view changes. Seen with
        `security_invoker` in one branch and a new type of a column in the other (#153
        (10)): the merge and `check` accept both, and the second branch writes
        `CREATE VIEW` without the option. When it runs last, the database silently has the
        old view. Refuse it as a conflict, as `replaced_enum_conflicts` in `merge.rs` does
        for an enum. Also try a view that reads the changed view, and a view that is new in
        one branch. Ports nothing from Drizzle. Built: #154.
  - [x] The same for a check, an index with an expression or a condition, and a generated
        column. One branch changes it, and the other one gives a column that it names
        another type, so it drops it and creates it again as it was (#145, #150). Run on
        Postgres for all three: when the second branch runs last, the old check, index or
        expression stays, and the merge and `check` accept both. Not tried: a foreign key
        (`on delete`), and the case where the check, index or generated column is new in one
        branch, which Postgres probably refuses (#145 (8), #150 (11)). `drops_view` in
        `merge.rs` does it for a view: it looks for the `DROP` in the statements of the other
        branch. Also for every kind of entity: one branch changes something and changes it
        back, and the other one changes it too. Run for a column: `integer` to `bigint` and
        back in one branch, `text` in the other. The merge and `check` accept both, and the
        column ends as `integer` when `text` runs between the two (#154 (8)). Ports nothing
        from Drizzle. Built: #155.
  - [x] `--rename view`, also into another schema. Ports `pg-views.test.ts:707` to
        `:888`, `:1725`, `:1792` and `:1924` to `:2066`. Without it a view with
        another name is dropped and created, which loses its grants and the indexes
        of a materialized one. Built: #156.
- [x] `generate --merge` with a Postgres schema that one branch removes and adds back, while
      the other one adds a table to it. The merge accepts it (tried), but `DROP SCHEMA` fails
      where the new table exists. `removed_conflicts` in `merge.rs` does it for a table and
      an enum. Ports nothing from Drizzle. Built: #157.
- [x] `generate --merge` with a column that one branch puts into a new primary key and the
      other one makes nullable. The merge accepts it (tried). Where the key comes first,
      Postgres refuses `DROP NOT NULL` (`column "note" is in a primary key`). `differs` in
      `differences.rs` leaves out `not_null` for such a column. Ports nothing from Drizzle.
      Built: #158.
- [x] `generate --merge` with a table that one branch renames, while the other one adds a view
      that reads it. When the query of the view is typed, the merge fails with
      `CommandError::MoreThanAMerge`, whose advice does not help: the code cannot have the old
      name of the table. When it is a `sql!` with the old name, the merge accepts it. In both
      cases `CREATE VIEW` fails where the rename ran first (run: `relation "users" does not
      exist`). `removed_conflicts` in `merge.rs` does it for a renamed view (#156). Ports
      nothing from Drizzle. Built: #159.
- [x] `generate --merge` with a column or an enum that one branch renames, while the other one
      adds SQL that names it. Three cases were run on Postgres, each with the old name in a
      `sql!`: a view and a check that name a renamed column (`column "age" does not exist`),
      and a view that casts to a renamed enum (`type "role" does not exist`). The merge accepts
      all three, and the new thing fails where the rename ran first. Not tried: an index with an
      expression or a condition, a generated column, a default, and a renamed sequence in any
      of them. A removed column is refused already when a view names it (#154). `uses_in_expression`
      in `dependencies.rs` finds what names a column. Ports nothing from Drizzle.
      Built: #160.
- [x] `generate --merge` with an enum whose labels one branch changes, while the other one adds
      SQL that names the enum or the label. Three cases were run on Postgres, and the merge
      accepts all three. A new view and a new check with the label `'admin'`, which the other
      branch renames, fail where the rename ran first (`invalid input value for enum role:
      "admin"`). A new view that casts to an enum which the other branch creates again, because
      it loses a label, stops that migration where the view ran first (`cannot drop type role
      because other objects depend on it`). Not tried: an index, a generated column and a
      default. `replaced_enum_conflicts` in `merge.rs` looks only at the columns of the enum, and
      `uses_enum_or_sequence` in `dependencies.rs` finds what names an enum. Check first whether
      `generate` alone has the last mistake too, when the view exists already. Ports nothing from
      Drizzle. It has: #161. Built: #161, #162.

- [x] Decide again whether an insert that lists its columns without a required
      one can fail to compile, now that the derive knows which columns have a
      default (`type-tests/pg/insert.ts:270`, `:328`, `:418`). The insert models
      whose required column must be set belong to it (`type-tests/pg/tables.ts:134`,
      `:148`, `:934`, `type-tests/pg/generated-columns.ts:37`, `:68`).
      It can: #163. A column listed twice (`type-tests/pg/insert.ts:334`, `:337`,
      `:345`, `:412`) still compiles, and Postgres refuses it.
- [x] Port the kit `pg-*` cases that the boxes above left. Nine need `--rename` for a
      constraint or an index, which #136 left out: decide whether to build it
      (`pg-constraints.test.ts:259`, `:291`, `:328`, `:641`, `:907`, `:1229`, `:1945`,
      `:2802`, and `pg-checks.test.ts:278`). Built: #164.
- [x] Maintainer pass over the M6 code (see the top of this file). About 9,000
      lines of library code, so split in four by file, the foundation first. Each
      box takes the tests of its files too:
  - [x] The derives and the schema in the core: `mizzle-macros`, `schema.rs` with
        `schema/`, `column_default.rs` and `generated_expression.rs` (now
        `column_definition.rs`), `identity.rs`, `sql_type.rs`, `migration.rs`. A
        struct called `A` and a table called `row`, `f` or `sql` did not compile
        beside the derive. Built: #165, #166, #167.
  - [x] From the schema to a folder and a database: `schema_entities.rs`,
        `constraint_entities.rs`, `entity.rs`, `snapshot.rs`, `schema_error.rs`,
        `default_name.rs`, `built_in_types.rs`, `identity.rs`, `view_options.rs`,
        `taken_names.rs`, `arguments.rs`, `command.rs`, `generate.rs`, `check.rs`,
        `differences.rs` and `migrations_folder.rs` of the kit, `migrate.rs` of the
        driver, and `examples/rct-orders-service`. Built: #168.
  - [x] The SQL of a migration: `statements.rs`, `create_sql.rs`, `change_sql.rs`,
        `alter_column.rs`, `sequence.rs`, `replaced_enums.rs`,
        `converted_columns.rs`, `recreated_columns.rs`, `views.rs`,
        `dependencies.rs` and `type_change.rs` of the kit. Decide whether a test with
        random schemas belongs in `tests/`: it found two bugs in the box above that no
        written test had (see its log entry for how it worked). Also run the case that
        #138 (7) only read in the code: a new primary key takes the name of one that the
        same migration drops together with its column. Built: #169, the random schemas
        are a test now. The case of #138 (7) works.
  - [x] Renames, data loss and `--merge`: `rename.rs`, `renamed_label.rs`,
        `data_loss.rs`, `data_loss_questions.rs` and `merge.rs` of the kit, and the
        test helpers in `tests/`. Two mistakes of `--merge`, found with random git
        branches, which are a test now. Built: #170.

## M7 Relational queries

- [x] Assess Drizzle's relational query builder (`common-rqb.ts`) against the
      budgets. Record the assessment in decisions. Build it only if it fits.
      It does not fit, and `db.query` is not built: #171. Its tests are in the
      boxes below, with `select`, joins and `with_many`.
- [x] Required (owner, 2026-12-24): load one-to-many rows nested, in two boxes.
      `db.select(()).from(users).with_many(posts, eq(posts.user_id, users.id))`
      returns `Vec<(User, Vec<Post>)>`. One level deep first. #171 (6) has what
      was measured and run for it.
  - [x] Read a list of rows from one column: `record[]` in binary form, as
        `coalesce(array_agg(row(..)), '{}')` returns it. A parser beside
        `ArrayRef` in the core, and the reader of each field by its type id in
        `mizzle-postgres/src/row.rs`. The id of a field is in every row, so check
        that choosing its reader each time is fast enough (#93).
    - Was open: a field of an enum, of a domain or of an array of one has a type id
      that the driver does not know. The core knows an enum from
      `IntoValue::LABELS` and can write `::text` or `::text[]`. It does not know
      a domain, which only stands in `sql_type`. A type that cannot be read must
      be an error that names it, never a wrong value.
      Built: #172. The error has the column and the id of the type, because
      Postgres does not send its name. The query casts the field.
    - Test every column type in a record, as Drizzle reads each one through
      JSON: the relational parts of `common-pt2.ts:3815`, `:3866`, `:4000`,
      `:4073`, `:4079`, `:4084` and `:6517`.
  - [x] `with_many` on a select, with its row type and its SQL. Built: #173, with
        `array(select row(..) ..)` instead of the SQL below.
    - `NestedRows` reads the list (#172). Write `::text` or `::text[]` after a
      column of an enum, and keep the columns of the parent qualified, also in a
      select of one table (#172 (5), (6)).
    - The SQL: a subquery in the select list,
      `(select coalesce(array_agg(row(..)), '{}') from "posts" where ..)`. The
      design before was Drizzle's `left join lateral` (`pg-core/dialect.ts:81`),
      which collects the children of every parent before `order by .. limit`
      when no index gives the order (42 ms against 0.9 ms), unless the parents
      get a subquery of their own. It differs from Drizzle's SQL, so record it
      in `docs/decisions.md`.
    - The docs say that the column of the children needs an index: without one,
      1000 orders with 10 lines took 475 ms, and 11 ms with a left join.
    - Rejected: a second query for the children (`= any($1)`). `to_sql()` cannot
      show it, because its parameters come from the first query's rows, and both
      queries see the same data only in a `repeatable read` transaction.
      `json_agg` as in Drizzle (#171).
    - Ports `common-rqb.ts:1235` (a table with itself, so an alias), `:1293`,
      `common-pt1.ts:2831`, `type-tests/pg/result-parity.ts:338`, both with some
      columns of the children, and the error of `common-rqb.ts:1126` as a trybuild
      case (a column of a table that is not in the query).
    - Benchmark it on the 100 orders with 10 lines of `benches/select.rs`,
      with an index on `order_id`, against the same SQL with raw tokio-postgres.
- [x] Order and limit the children of `with_many`, and filter them. `with_many`
      takes a select, so this worked already (#173), and only tests are new. Ports
      `common-rqb.ts:84` and `:579`, which order them, and `:1595`.
- [x] Port the relational cases that need no list of rows, with `select`, joins,
      `exists` and `count(..).as_value()` (#171 (5)): `common-rqb.ts:28`, `:46`,
      `:175`, `:223`, `:275`, `:326`, `:344`, `:386`, `:472`, `:519`, `:539`, `:666`,
      `:715`, `:735`, `:779`, `:867`, `:917`, `:987`, `:1050`, `:1088`, `:1211` (two
      subqueries of one name do not build: #78), `:1352`, `:1429`, `:1468`, `:1527`,
      `:1553` and `:1695`, `common-pt2.ts:4435` (only its query with a comment is
      missing) and `:7243`, and `type-tests/pg/rqb-known-keys.ts:41` and
      `result-parity.ts:347` and `:366`. It needed no new library code. The SQL
      differs from Drizzle's, which names every table `d0`.
- [x] Decide whether to nest deeper than one level, whether nested rows get named
      structs, and whether two lists give a flat tuple (today `((User, Vec<Post>),
      Vec<Comment>)`, #173). Not now, to all three: #174. `common-pt2.ts:5072` and
      `type-tests/pg/rqb-known-keys.ts:34` are ported, because their second level
      is one row and so a join, not a list in a list.
- [x] Maintainer pass over the M7 code (see the top of this file).

## M8 Hardening

The first six boxes come from a review of the core at 940bb22 (owner's request,
2026-12-27). `docs/review-core.md` has each finding (H1 to L5) with its input
and a suggested fix. Check a finding against the code first: line numbers may
have moved, and fixes marked "not tried" are only ideas.

- [x] Conditions and columns that Postgres reads differently, which can return
      or delete the wrong rows without an error:
  - H1: in the list of a query with one table, a column inside a `sql!` with a
    subquery loses its table name, so `users.id` becomes the `id` of the
    subquery's table (`push_sql_unqualified` in `sql/writer.rs`). Correct #49
    and the docs of `sql!`. Then `{}` also works for a list in a list: change
    the docs of `with_many`, #174 (2) and `a_list_in_a_list_is_written_in_sql`.
  - H2: `is_null(not_exists(..))` gives the opposite rows, and so do the other
    operators with `not_exists` on their left side. `left_side` in
    `conditions.rs` looks for `"not "`, and `exists.rs` writes `"not exists "`.
  - M4: a comparison as an operand is sometimes read wrong without an error,
    such as `is_null(eq(t.x, not(t.a)))`. Decide about parentheses around it,
    which changes #46 and closes the gap of #114. Port the reviewer's
    comparison of nested conditions as a test.
- [x] M1: a query works again after a migration changed the type of its
      parameter. Today a pooled connection fails on every later run, because
      `postgres_error` in `mizzle-postgres/src/connection.rs` forgets its
      statements only for `0A000` (#115). Test an enum created again, `text` to
      an enum, and `integer` to `bigint`, where tokio-postgres refuses the value
      itself and the error has no code.
- [x] Limits as typed errors: more than 65535 parameters (M2), an array from the
      database with a dimension of length 0, which can take all memory (L1, also
      look for it in the code for nested rows), and a row with too few columns
      (L5). The docs of `union` warn about thousands of nested queries (L3).
      Run tests of L1 with a memory limit: one took down this laptop.
- [x] `NULL` where the types promise a value: a column of a left-joined table in
      a lateral subquery (M3), and a condition in a column list (L4). Fix the
      types or document the `sql!(Option<..>, ..)` form.
- [x] M5: `Some("x")` for an `Option<String>` column, and `&String` for a
      `String` one, in conditions and in `set`. Leave it out, with a decision,
      if it makes type inference or the compiler errors worse.
- [x] L2: `execute(..).rows::<Struct>()` searches all column names for every
      value. Find the positions once per row or query, with a benchmark. Built:
      #182.
- [x] Stream rows: `.stream()` beside `.one()` and `.optional()`, for results
      too large for a `Vec`. It holds its connection until it is dropped, so
      decide what a half-read stream does to the connection. Test with more
      rows than one network read. Owner's request, 2026-12-23. Built: #183.
- [x] Rerun a transaction that Postgres aborted because of a conflict
      (`serialization_failure`, `deadlock_detected`): an opt-in form of the
      closure with a limit on attempts (decision #184). `transaction(..)` and
      `transaction_with(..)` never retry (decision #91). The docs say that the
      closure can run more than once. Owner's request, 2026-12-23.
- [x] Migrations without a transaction, for `create index concurrently`: a
      `--custom` migration whose first line is `-- no-transaction`, with one
      statement. The design and its open points are in the section "Later" of
      `docs/review-migrations.md` (#124). Built: #185.
- [x] TLS: one example that connects with rustls and checks the certificate,
      tested against a Postgres with TLS on. Built: `examples/tls`, a crate of
      its own, so `mizzle-postgres` gets no TLS crate, not even as a
      dev-dependency (#186).
- [x] Load test: many tasks on a full pool. Record queries per second, p50 and
      p99, and memory, against raw tokio-postgres on the same pool. Built:
      `benches/load.rs` (#187), now in `crates/mizzle-benchmarks`.
- [x] All benchmarks in the spec, numbers recorded. Add sqlx and diesel on the
      same queries: the owner finds raw tokio-postgres alone not a meaningful
      comparison (decision #69). Built: `crates/mizzle-benchmarks` (#188).
- [x] Make the numbers of the parameters in an insert of 1000 rows faster:
      `push_param` in `crates/mizzle/src/sql/writer.rs` wrote each `$n` with
      `write!`. Reserving space for the SQL text and the parameter list gained
      nothing. Built: #189.
- [x] Copy no value in an insert of rows: `values(&rows)` clones every field into
      a `Cell`, which with freeing them is about 50 of the 76 µs that building
      1000 rows still takes (#189). Borrowing the rows needs a lifetime in
      `Insert` and in the public `ToRows` and `Cell`, and a CTE and `prepare`
      need owned values. Try it in a scratch copy first, and leave it out, with a
      decision, when the gain does not pay for the harder types. Tried, and left
      out: #190.
- [x] Find what the driver adds to an insert of 1000 rows. Built: #192, which
      looks up the kind of a parameter's type only when it has to.
- [x] Parity bar from the spec reached. Test map has no `todo` rows left in
      the required files. Every applicable case of them is ported. The 19 `todo`
      rows are type tests, listed at the end of this file.
- [x] README with the target API snippets, each one compiled as a doctest.
      Built: #193.
- [x] Bring the insert of 1000 rows within 10% of raw tokio-postgres. Closed by
      the owner on 2026-12-28: 9.7% to 12.7% slower is accepted (#192), and no
      more optimization follows, because it would make the code messy.
- [x] Maintainer pass over the M8 code (see the top of this file). It is the last
      box of the plan.

## Rows of the test map without a box

These rows outside `drizzle-kit/` stay `todo`, and no box above covers them.

- Accepted on purpose, where Drizzle's types refuse the call. A second `where_`
  or `having` joins the first (#65, #82), a second `for_` adds a clause (#81),
  and a second `order_by`, `group_by`, `limit` or `offset` replaces the first:
  `type-tests/pg/select.ts:1035` to `:1192`, `set-operators.ts:181` to
  `:191`, `update.ts:87`, `delete.ts:70` and `dynamic-constraints.ts:80`.
- A column listed twice in an insert is an error of Postgres (#106):
  `type-tests/pg/insert.ts:334`, `:337`, `:345` and `:412`.
