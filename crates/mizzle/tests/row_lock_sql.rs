//! SQL text of `for_`, rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's renderer
//! (`drizzle-orm/src/pg-core/dialect.ts:544`): the clause comes last, `of`
//! names tables without their schema, and `nowait` or `skip locked` ends it.

use mizzle::prelude::*;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        id: i32,
        city_id: Option<i32>,
    }

    #[derive(Table)]
    #[table(schema = "geo", name = "cities")]
    pub struct City {
        id: i32,
    }
}

use tables::{UserTable, cities, users};

const USERS_SELECT: &str = r#"select "id", "city_id" from "users""#;

fn sql_of(lock: RowLock<UserTable>) -> String {
    select(()).from(users).for_(lock).to_sql().0
}

// The calls of `drizzle-orm/type-tests/pg/select.ts:893` to `:911`.
#[test]
fn each_strength_renders_its_name() {
    assert_eq!(
        sql_of(RowLock::update()),
        format!("{USERS_SELECT} for update")
    );
    assert_eq!(
        sql_of(RowLock::no_key_update().of(users)),
        format!(r#"{USERS_SELECT} for no key update of "users""#)
    );
    assert_eq!(
        sql_of(RowLock::share()),
        format!("{USERS_SELECT} for share")
    );
    assert_eq!(
        sql_of(RowLock::key_share()),
        format!("{USERS_SELECT} for key share")
    );
}

#[test]
fn the_wait_option_comes_after_the_tables_in_either_call_order() {
    let (skip_locked, _) = select(())
        .from(users)
        .for_(RowLock::no_key_update().of(users).skip_locked())
        .to_sql();
    assert_eq!(
        skip_locked,
        format!(r#"{USERS_SELECT} for no key update of "users" skip locked"#)
    );

    let (no_wait, _) = select(())
        .from(users)
        .for_(RowLock::share().no_wait().of(users))
        .to_sql();
    assert_eq!(
        no_wait,
        format!(r#"{USERS_SELECT} for share of "users" nowait"#)
    );
}

#[test]
fn the_lock_is_the_last_clause_whatever_the_call_order() {
    let (sql, params) = select((users.id,))
        .from(users)
        .for_(RowLock::update().skip_locked())
        .offset(5)
        .limit(10)
        .order_by(users.id)
        .where_(gt(users.id, 1))
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id" from "users" where "users"."id" > $1 order by "users"."id" limit $2 offset $3 for update skip locked"#
    );
    assert_eq!(params, [Value::I32(1), Value::I64(10), Value::I64(5)]);
}

#[test]
fn of_names_several_tables_without_their_schema() {
    let (sql, _) = select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .for_(RowLock::update().of(users).of(cities))
        .to_sql();
    assert!(
        sql.ends_with(r#" = "geo"."cities"."id" for update of "users", "cities""#),
        "{sql}"
    );
}

struct Home;

impl Alias for Home {
    const NAME: &'static str = "home";
}

#[test]
fn of_names_an_aliased_table_by_its_alias() {
    let home = cities.alias::<Home>();
    let (sql, _) = select(())
        .from(users)
        .inner_join(home, eq(users.city_id, home.id))
        .for_(RowLock::update().of(home))
        .to_sql();
    assert!(sql.ends_with(r#" for update of "home""#), "{sql}");
}

#[test]
fn a_second_for_adds_a_clause() {
    let (sql, _) = select(())
        .from(users)
        .inner_join(cities, eq(users.city_id, cities.id))
        .for_(RowLock::update().of(users))
        .for_(RowLock::share().of(cities).no_wait())
        .to_sql();
    assert!(
        sql.ends_with(r#" for update of "users" for share of "cities" nowait"#),
        "{sql}"
    );
}
