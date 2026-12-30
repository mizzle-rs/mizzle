<!-- Written by a review agent on 2026-12-27. The boxes are at the top of M8 in docs/plan.md. -->

# Review of `crates/mizzle` at 940bb22

Two High, five Medium and five Low findings. All were run, none is by reading only.
The code behind H1, H2, M1, M2, M3 and M4 is the same in the working tree at 98e855c
(checked read-only).

## 1. Findings

### High

#### H1. A column inside a `sql!` subquery in a one-table list names the wrong table
`crates/mizzle/src/sql/writer.rs:213` (`push_sql_unqualified`), `confirmed`

```rust
let orders_of_user =
    sql!(i64, "(select count(*) from orders where orders.user_id = {})", users.id);
db.insert(totals).columns((totals.user_id, totals.orders))
    .select(select((users.id, orders_of_user)).from(users)).await?;
```

- Happens: the SQL ends in `where orders.user_id = "id"`. Postgres reads `"id"` as
  `orders.id`. The users have 1 and 2 orders, and `totals` got 0 and 0, without an error.
  The same goes wrong in a plain select and in `returning_columns` of an update.
- Should: `where orders.user_id = "users"."id"`, as the same `sql!` renders in `where_` and
  `order_by`. A typed subquery with `.correlated_with(users).as_value()` is right.
- Drizzle's `buildSelection` drops the table name too (read, not run). But decision #49 says
  that Postgres "reads the same" without the name, which is wrong when the text has a
  subquery. #84 (3) already fixed this for typed subqueries. The docs of `sql!`
  (`sql_macro.rs:19`) promise a qualified column.
- Fix: in a list, keep the table name in a field whose text has the word `select`.
  `Sql::has_write_word` already finds words this way. Ported tests such as `upper("name")`
  keep their SQL. Correct #49 and the docs. Not tried.

#### H2. `not_exists` on the left side of an operator gives the opposite rows
`crates/mizzle/src/exists.rs:92` with `crates/mizzle/src/conditions.rs:634`, `confirmed`

```rust
db.delete(users).where_(is_null(not_exists(
    select(()).from(orders).correlated_with(users).where_(eq(orders.user_id, users.id)),
))).await?; // deleted all 3 users, should delete none
```

- Happens: `(not exists (..) is null)`, which Postgres reads as `not ((exists (..)) is null)`.
  Also wrong: `is_not_null`, `gte`, `in_array` and `between`.
- Should: get parentheses, as `not(exists(..))` does since #114. `left_side` looks for the
  text `"not "`, and `not_exists` starts with `"not exists "`.
- The query is unlikely in practice. It is High because it is the silent wrong delete that
  #114 was written to stop.
- Fix: in `not_exists`, push the constant `NOT` and then `"exists "`. Tried in the snapshot:
  all six wrong combinations became right, and `conditions_sql` and
  `subquery_in_condition_sql` still pass.

### Medium

#### M1. A pooled connection keeps failing after a migration changes a parameter's type
`crates/mizzle-postgres/src/connection.rs:139`, `confirmed`

- Input: `eq(orders.status, Status::Paid)` or an insert runs once. Then a migration creates
  the enum again (what the kit writes for a removed label, #141), or turns the `text` column
  into an enum.
- Happens: every later run on that connection fails, with `cache lookup failed for type ..`
  (`XX000`), `operator does not exist: zz_status = text` (`42883`) or
  `column "status" is of type ..` (`42804`). A new connection works. A service with open
  connections fails until it restarts.
- Should: fail once per connection and then work, as #115 says. #115 only covers changed
  result columns (`0A000`).
- Fix: clear the statement cache for these three codes too. Tried in the snapshot: one
  failure, then every query works.
- Not covered by that fix: a value that tokio-postgres refuses before sending, such as an
  `i64` for a parameter prepared as `integer`. It has no code, and it still failed after the
  column became `bigint`.

#### M2. More than 65535 parameters give an error that says nothing useful
`crates/mizzle/src/sql/writer.rs:273` (`into_query`), `confirmed`

- Input: `db.insert(cities).values(&rows)` with 40000 rows of 2 columns, or `in_array` with
  65536 values. 65535 values work.
- Happens: `error parsing response from server: invalid message length: parameters is not
  drained`, followed by the whole SQL text. There is no panic, and the connection still works.
- Should: a typed error with the number, before anything is sent.
- Fix: `QueryError::TooManyParameters { count }` in `into_query`, which direct and prepared
  queries both use. `QueryError` is `non_exhaustive`. Say in the docs of `values` and
  `in_array` to split the list, or to use `= any({})` with one array.

#### M3. A lateral subquery reads a column of a left-joined outer table as not nullable
`crates/mizzle/src/type_rules/scope.rs:211`, `confirmed`

- Input: `users left join cities`, then `inner_join_lateral` of a subquery on `orders` that is
  `.correlated_with(cities)` and lists `cities.name`.
- Happens: the types demand `String`. A user without a city fails the whole query with
  `cannot decode column city: unexpected NULL`.
- Should: be an `Option<String>`, as the same column is in the outer list.
- Fix: the smallest is a note in the docs of the lateral joins, to list it as
  `sql!(Option<String>, "{}", cities.name)` (run, works). The strict fix is
  `type Joined = Option<O>` for `Outer`, which forces an `Option` where none is needed too
  (not tried).

#### M4. A comparison as an operand is a silent wrong parse in cases the docs call an error
`crates/mizzle/src/conditions.rs:706`, `:722`, docs in `type_rules/operand.rs:112`, `confirmed`

- Method: 22 conditions, alone and inside 20 wrappers, compared on 96 rows with a
  three-valued model in Rust. Of 462 conditions, 317 were right, 109 a Postgres error, and
  36 silently wrong: 6 are H2, 18 are the gap that #114 records (`in` and `between` after a
  comparison), and 12 are recorded nowhere.
- The 12: `is_null(eq(t.x, not(t.a)))`, also with `is_not_null`, `gte` and `not_exists`, which
  renders `("x" = not "a" is null)`. And a comparison as the upper bound,
  `between(t.b, false, eq(t.x, t.a))`, which Postgres reads as `(b between .. and x) = a`.
- Should: be right or an error. The docs say that Postgres rejects a bare comparison there.
- Fix: put a condition that is an operand into parentheses, unless it is one column or has
  its own. This also closes the gap of #114 and turns the 109 errors into working queries.
  It departs from Drizzle's text for nested comparisons (#46). Not tried.

#### M5. `Some(name)` with a `&str` does not compile for an `Option<String>` column
`crates/mizzle/src/type_rules/operand.rs:144`, `type_rules/write.rs:129`, `confirmed`

- Input: `eq(users.nick, Some("x"))` and `update(users).set(users.nick, Some("x"))`.
- Happens: ``cannot compare `Option<String>` with `Option<&str>` ``. The caller must write
  `Some("x".to_owned())`, although `eq(users.name, "x")` takes a `&str`.
- `&String` is refused as well, in `eq`, `set` and `like`, so `eq(users.name, &user.name)`
  needs `.as_str()`.
- Fix: add impls of `Operand<Option<String>>` and `ColumnValue<Option<String>>` for
  `Option<&str>`, and of the `String` ones for `&String`. Check that type inference still
  works (not tried). That a bare `18` needs `Some(18)` is decided, so it is not part of this.

### Low

#### L1. A malformed array makes the decoder allocate without limit
`crates/mizzle/src/array.rs:72` (`from_binary`), `confirmed`

- Input: 28 bytes that claim the dimensions `[1000000, 0]`. They decode into a million empty
  `Vec`s (25 MB). By the same arithmetic, `[2147483647, 0]` asks for about 50 GB.
- Postgres does not send this: `array_fill(1, array[3,0])` arrives without dimensions. Only a
  broken server or proxy can, but AGENTS.md asks for an error on bad input.
- Fix: refuse a dimension length of 0 as well as a negative one. Every element then uses at
  least 4 bytes of input. Check that the new `nested_rows.rs` has no such case (not reviewed).

#### L2. `execute(..).rows::<Struct>()` searches all column names for every value
`crates/mizzle/src/execute.rs:285`, `confirmed`

- Measured in a release build without a database, 10000 rows of 20 columns: 15 ms by name,
  0.1 to 0.4 ms by index.
- Fix: compare the row's column names with the struct's once per row, and read by index when
  they are equal and in order.

#### L3. A deeply nested query overflows the stack and aborts the process
`crates/mizzle/src/select_clauses.rs:182`, `confirmed` (debug build, 2 MB stack)

- `q = q.union(..)` in a loop: 8000 are fine, 20000 abort when `q` is dropped. Subqueries
  nested in `in_array`: 2000 are fine, 4000 abort while rendering.
- Postgres itself refuses 8000 unions, so a depth that Postgres accepts was never a problem.
- Fix: one sentence in the docs of `union`: for a long list, use one query with `in_array`.

#### L4. A condition in a column list cannot be `NULL`
`crates/mizzle/src/selection.rs:54`, `confirmed`

- `select((users.id, gt(users.age, Some(18))))` is a decode error for a user without an age,
  and the same for a column of a left-joined table.
- The docs say to give an expression an `Option`, but a condition is always a `bool`.
- Fix: show `sql!(Option<bool>, "{}", gt(..))` in the docs (run, works).

#### L5. Reading too few columns gives an error with an empty column name
`crates/mizzle-postgres/src/row.rs:57`, `confirmed`

- `rows::<(i32, i32)>()` of `select 1` says ``cannot decode column ``: the row has no column 1``.
- Fix: say how many columns the query returned and how many the type reads.

## 2. Suggested plan boxes

1. **Conditions and columns that Postgres reads differently:** H1, H2 and M4. Port the
   comparison of M4 as a test, since it finds this whole class. It is in
   the last section of this file.
2. **A query after a migration changed its parameters:** M1. Tests: an enum created again, a
   `text` column that becomes an enum, and an `integer` column that becomes `bigint`.
3. **Limits as typed errors:** M2, L1, L3 and L5.
4. **`NULL` in lateral subqueries and listed conditions:** M3 and L4.
5. **Borrowed texts for nullable columns:** M5.
6. **Faster rows by name:** L2, with a benchmark.

## 3. Coverage

**Read:** every file of `crates/mizzle/src` and `crates/mizzle-macros/src`, and
`mizzle-postgres/src` except `lib.rs` and `migrate.rs`.

**Run and found right:**
- upserts, updates, deletes and counts with an alias, a schema and a quote in the alias
- `update .. from` with a left join, row locks, precedence of set operators
- partial rows, hostile comments, zero bytes, empty and nested empty arrays
- 300000 random arrays and numerics without a panic (arrays longer than 1000 skipped, see L1)

**Not covered:**
- Most `///` docs were searched, not read, so wrong docs are not covered as a group.
- Drizzle's `pg-core/` was compared for its list of functions, conditions and `buildSelection`
  only. I found no undocumented missing feature, but this was not a full parity check.
- I did not run the existing tests except the two files named below, nor the doctests.
- The uncommitted work of the loop (`nested_rows.rs`, `binary_form.rs`) was not reviewed.

**Dropped, because they are documented:** `concat` of a left-joined column (#103), a subquery
with an empty condition in `DoUpdate::set` (#98), a CTE that hides a table, `DoUpdate` without
`set`, `Numeric` equality by text.

**Commands**, all in the snapshot with 2 build jobs and 2 test threads:

| Command | Result |
|---|---|
| `cargo clippy -p mizzle --no-default-features --features <none, jiff, serde_json, uuid> --all-targets -- -D warnings` | clean, each alone |
| `cargo doc -p mizzle --no-deps`, without and with `--all-features`, warnings as errors | clean |
| `cargo rustc -p mizzle --lib --all-features -- -W missing_docs` | nothing missing |
| `cargo test -p mizzle-postgres --test zz_review`, and `zz_review2` to `zz_review7` | ran, output above |
| `cargo test -p mizzle --test zz_fuzz` | first run killed for memory, passes with a cap |
| `cargo test -p mizzle --test conditions_sql --test subquery_in_condition_sql`, with the fix of H2 | 40 passed |
| `cargo run --release -p mizzle --example zz_byname` | numbers in L2 |


## 4. The comparison of M4

A scratch test of the reviewer, `zz_review5.rs`. It prints and asserts nothing yet.
Turn it into a readable test, do not copy it as it is.

```rust
#![allow(warnings, clippy::all)]
mod common;
use common::connect;
use mizzle::prelude::*;
use mizzle::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "t")]
struct T { id: i32, a: bool, b: bool, x: Option<bool>, n: i32, s: String }
type C = Condition<TTable>;
type B3 = Option<bool>;

fn t3_not(v: B3) -> B3 { v.map(|v| !v) }
fn t3_and(a: B3, b: B3) -> B3 { match (a, b) { (Some(false), _) | (_, Some(false)) => Some(false), (Some(true), Some(true)) => Some(true), _ => None } }
fn t3_or(a: B3, b: B3) -> B3 { t3_not(t3_and(t3_not(a), t3_not(b))) }
fn t3_cmp(a: B3, b: B3, f: impl Fn(bool, bool) -> bool) -> B3 { Some(f(a?, b?)) }

type Eval = std::rc::Rc<dyn Fn(&T) -> B3>;
struct Node { name: String, make: std::rc::Rc<dyn Fn() -> C>, eval: Eval }
fn node(name: &str, make: impl Fn() -> C + 'static, eval: impl Fn(&T) -> B3 + 'static) -> Node { Node { name: name.into(), make: std::rc::Rc::new(make), eval: std::rc::Rc::new(eval) } }

fn leaves() -> Vec<Node> { vec![
    node("eq(a,b)", || eq(t.a, t.b), |r| Some(r.a == r.b)),
    node("eq(x,a)", || eq(t.x, t.a), |r| r.x.map(|x| x == r.a)),
    node("gt(n,1)", || gt(t.n, 1), |r| Some(r.n > 1)),
    node("is_null(x)", || is_null(t.x), |r| Some(r.x.is_none())),
    node("in(n,[1,2])", || in_array(t.n, [1, 2]), |r| Some(r.n == 1 || r.n == 2)),
    node("in(n,[])", || in_array(t.n, Vec::<i32>::new()), |r| Some(false)),
    node("not_in(n,[])", || not_in_array(t.n, Vec::<i32>::new()), |r| Some(true)),
    node("not_in(n,[1])", || not_in_array(t.n, [1]), |r| Some(r.n != 1)),
    node("between(n,1,2)", || between(t.n, 1, 2), |r| Some((1..=2).contains(&r.n))),
    node("not_between(n,1,2)", || not_between(t.n, 1, 2), |r| Some(!(1..=2).contains(&r.n))),
    node("like(s,'a%')", || like(t.s, "a%"), |r| Some(r.s.starts_with('a'))),
    node("not_like(s,'a%')", || not_like(t.s, "a%"), |r| Some(!r.s.starts_with('a'))),
    node("and(eq,gt)", || and([eq(t.x, t.a), gt(t.n, 1)]), |r| t3_and(r.x.map(|x| x == r.a), Some(r.n > 1))),
    node("or(eq,gt)", || or([eq(t.x, t.a), gt(t.n, 1)]), |r| t3_or(r.x.map(|x| x == r.a), Some(r.n > 1))),
    node("not(a)", || not(t.a), |r| Some(!r.a)),
    node("not(eq(x,a))", || not(eq(t.x, t.a)), |r| t3_not(r.x.map(|x| x == r.a))),
    node("exists(..)", || exists(select((t2.id,)).from(t2).correlated_with(t).where_(eq(t2.id, t.n))), |r| Some(r.n == 1)),
    node("not_exists(..)", || not_exists(select((t2.id,)).from(t2).correlated_with(t).where_(eq(t2.id, t.n))), |r| Some(r.n != 1)),
    node("eq(a, is_null(x))", || eq(t.a, is_null(t.x)), |r| Some(r.a == r.x.is_none())),
    node("eq(a, in(n,[1,2]))", || eq(t.a, in_array(t.n, [1, 2])), |r| Some(r.a == (r.n == 1 || r.n == 2))),
    node("eq(x, not(a))", || eq(t.x, not(t.a)), |r| r.x.map(|x| x == !r.a)),
    node("eq(x, not_exists)", || eq(t.x, not_exists(select((t2.id,)).from(t2).correlated_with(t).where_(eq(t2.id, t.n)))), |r| r.x.map(|x| x == (r.n != 1))),
] }
#[derive(Debug, Clone, PartialEq, Table)]
#[table(name = "t2")]
struct T2 { id: i32 }

fn wrap(inner: &Node) -> Vec<Node> {
    let mut out = Vec::new();
    macro_rules! w { ($name:expr, |$c:ident| $make:expr, |$v:ident, $r:ident| $eval:expr) => {{
        let make = inner.make.clone(); let eval = inner.eval.clone();
        out.push(node(&format!($name, inner.name), move || { let $c = make(); $make }, move |$r| { let $v = eval($r); $eval }));
    }} }
    w!("not({})", |c| not(c), |v, r| t3_not(v));
    w!("is_null({})", |c| is_null(c), |v, r| Some(v.is_none()));
    w!("is_not_null({})", |c| is_not_null(c), |v, r| Some(v.is_some()));
    w!("eq({}, b)", |c| eq(c, t.b), |v, r| t3_cmp(v, Some(r.b), |a, b| a == b));
    w!("eq({}, false)", |c| eq(c, false), |v, r| t3_not(v));
    w!("ne({}, true)", |c| ne(c, true), |v, r| t3_not(v));
    w!("lt({}, true)", |c| lt(c, true), |v, r| t3_not(v));
    w!("gte({}, b)", |c| gte(c, t.b), |v, r| t3_cmp(v, Some(r.b), |a, b| a >= b));
    w!("eq(b, {})", |c| eq(t.b, c), |v, r| t3_cmp(v, Some(r.b), |a, b| a == b));
    w!("lt(b, {})", |c| lt(t.b, c), |v, r| t3_cmp(Some(r.b), v, |a, b| !a & b));
    w!("in({}, [true,false])", |c| in_array(c, [true, false]), |v, r| v.map(|_| true));
    w!("in({}, [false])", |c| in_array(c, [false]), |v, r| t3_not(v));
    w!("not_in({}, [true])", |c| not_in_array(c, [true]), |v, r| t3_not(v));
    w!("in(b, [{}])", |c| in_array(t.b, [c]), |v, r| t3_cmp(v, Some(r.b), |a, b| a == b));
    w!("between({}, false, b)", |c| between(c, false, t.b), |v, r| t3_cmp(v, Some(r.b), |a, b| a <= b));
    w!("between({}, false, true)", |c| between(c, false, true), |v, r| v.map(|_| true));
    w!("between(b, {}, true)", |c| between(t.b, c, true), |v, r| t3_cmp(v, Some(r.b), |a, b| a <= b));
    w!("between(b, false, {})", |c| between(t.b, false, c), |v, r| t3_or(None.or(t3_cmp(v, Some(r.b), |a, b| b <= a)), Some(false)));
    w!("and(a, {})", |c| and([eq(t.a, true), c]), |v, r| t3_and(Some(r.a), v));
    w!("or(a, {})", |c| or([eq(t.a, true), c]), |v, r| t3_or(Some(r.a), v));
    out
}

#[tokio::test]
async fn nested() {
    let db = connect("create temporary table t (id integer not null, a boolean not null, b boolean not null, x boolean, n integer not null, s text not null);
        create temporary table t2 (id integer not null); insert into t2 values (1);
        insert into t select row_number() over (), a, b, x, n, s from (values (true),(false)) a(a), (values (true),(false)) b(b), (values (true),(false),(null)) x(x), generate_series(0,3) n, (values ('abc'),('xyz')) s(s);").await;
    let rows = db.select(()).from(t).order_by(t.id).all().await.unwrap();
    let (mut ok, mut wrong, mut errors) = (0, vec![], BTreeMap::<String, Vec<String>>::new());
    let mut check = async |n: &Node| {
        let result = db.select((sql!(Option<bool>, "{}", (n.make)()),)).from(t).order_by(t.id).all().await;
        let filtered = db.select((t.id,)).from(t).where_((n.make)()).order_by(t.id).all().await;
        match result {
            Ok(values) => {
                let bad: Vec<_> = rows.iter().zip(&values).filter(|(r, (v,))| (n.eval)(r) != *v).collect();
                if bad.is_empty() { ok += 1 } else { wrong.push(format!("{}: {} of {} rows   {}", n.name, bad.len(), rows.len(), select(()).from(t).where_((n.make)()).to_sql().0.split(" where ").skip(1).collect::<Vec<_>>().join(" where "))) }
            }
            Err(e) => errors.entry(e.to_string().split(" (failed").next().unwrap().to_owned()).or_default().push(n.name.clone()),
        }
    };
    for leaf in leaves() {
        check(&leaf).await;
        for node in wrap(&leaf) { check(&node).await; }
    }
    println!("ok {ok}, wrong {}, errors {}", wrong.len(), errors.values().map(Vec::len).sum::<usize>());
    for w in &wrong { println!("WRONG {w}"); }
    for (e, names) in &errors { println!("ERROR {e}: {} such as {:?}", names.len(), &names[..names.len().min(8)]); }
}
```
