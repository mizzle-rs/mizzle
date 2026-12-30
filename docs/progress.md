# Progress

Status: M8 is done, and every box of `docs/plan.md` is checked.
The audit before 0.1.0 is fixed (`docs/audit.md`), so
0.1.0 can be published. Next: nothing planned. `docs/maintaining.md` says what a change needs beside the obvious place.

## Log

Newest entry first. One entry per task. Entries of finished milestones
are in `docs/progress-archive.md`:

```
### <date> <milestone> <box>
Done: what changed, in one or two lines.
Tests: ported N (total M), check green/red.
Decisions: links to new entries in decisions.md, or none.
Commit: <type>: <description>
```

### 2026-12-30 An example with axum

Done: `examples/axum-service` is a JSON API that lists, creates, reads and deletes users.
Tests: ported 0 (total 1213). 1 new test, which sends requests to the routes.
Decisions: #199.
Commit: docs: add an example with axum

### 2026-12-30 New examples in place of the rct ones

Done: `examples/rct-orders` and `examples/rct-orders-service` are deleted, and `examples/with-many` and `examples/service-with-migrations` are new. `examples/basic` reads `DATABASE_URL`. The doctests of the README are in `crates/readme-doctests`.
Tests: ported 0 (total 1213). The tests of the two deleted crates are gone.
Decisions: #198. The lines of #17, #19, #68, #133 and #193 are updated.
Commit: docs: replace the rct examples with with-many and service-with-migrations

### 2026-12-29 Security and hardening before 0.1.0

Done: the findings of three security audits (`docs/audit.md`, second pass), and `SECURITY.md`. About 60 expected SQL texts name the tables in subqueries now.
Tried and undone: long statements without a cache, which made an insert of 2000 rows 2.7 times slower.
Benchmarks: `select` and `insert` differ from the code before only by noise.
Tests: ported 0 (total 1213). Each bug has a test that was red first, except the order of the two files of a migration, the wait of `create_timeout` and the CI step.
Decisions: #197. The lines of #21, #24 and #89 are updated.
Commit: fix: harden queries, migrations and logs before 0.1.0

### 2026-12-29 Fixes of the audit before 0.1.0

Done: findings 1 to 21 of `docs/audit.md`. The position markers `First` to `Sixteenth` are `At<N>`. The README doctest moved to `examples/rct-orders-service`.
Tried and undone: closing the connection after a row that does not decode. A wrong struct then cost a connection for each query, also of one row.
Tests: ported 0 (total 1213). Each bug has a test that was red first. `mise run check` is green, with 2310 nextest tests. The benchmarks `select` and `insert`, three runs in turn with the code before, differ only by noise.
Decisions: #196. The lines of #98 and #193 are updated.
Commit: fix: resolve the audit findings before 0.1.0

### 2026-12-28 M8 maintainer pass

Done: this was the last box of the plan, so the status is `awaiting-review`: with `running`, the loop would start again without a task. For the owner: (1) One doc example was wrong. `TransactionOptions` told the caller of `begin_with` how to find a conflict, and the example missed the deadlock. `Error::is_conflict()` is public now and replaces it. rct needs it for a transaction from `begin()`, which `transaction_with_retries` cannot run again. (2) The notes for later boxes, about 90 sentences in one line of this file, are now `docs/maintaining.md`, a guide by topic. The README links to it. A line in the file list of `AGENTS.md` would help agents to find it. I did not edit that file.
Simpler: `query_span.rs` has one function for an error in place of two, and names the field of the returned rows once. The lookup of a prepared query stood three times in `prepared.rs` and is one method. The module doc of `connection.rs` says what a connection remembers. Doc comments fixed in `insert_cells.rs`, `select_row.rs` and `update.rs`. No SQL changed.
Tried and undone: the numbers of parameters written one digit at a time, without the table of `push_number`. It is 14 lines shorter, but building an insert of 1000 rows took 75 to 77 µs in place of 62 to 65 (five runs in turn, without a database). That is about 2% of the whole insert, which would leave the 9.7% to 12.7% that the owner accepted.
Read and left as it is: the rest of the code of M8 in the core, the macros, the driver, the benchmarks and `examples/tls`.
To decide: (1) The repo still has no license. (2) What comes after M8. 19 rows of the test map stay `todo`, all compile-time rules that are listed at the end of `docs/plan.md`.
Tests: ported 0 (total 1213). 1 new nextest test, `an_error_says_whether_it_is_a_conflict`, red first because the method was private. One doctest is new and one is gone. All parts of `mise run check` are green, run as separate commands and partly side by side: fmt, lint, the crate budget, 2293 nextest tests and 394 doctests. `cargo doc -D warnings` is clean for the four crates. No new crate (68 of 70). Not run: the benchmarks, because no query is built or read in another way.
Decisions: #194 `Error::is_conflict`. The line of #184 is updated.
Commit: feat: let the caller of begin find a conflict, and add a guide for maintainers
