//! Table aliases and self-joins, rendered with `to_sql()` and no database.
//!
//! Expected SQL follows Drizzle's `alias(table, name)`
//! (`drizzle-orm/src/alias.ts:336`, `aliasedTableSQL`): the table renders
//! as `"schema"."table" "alias"` in FROM and joins, and its columns as
//! `"alias"."column"`, without the schema (`dialect.ts:258`).

mod row_type;

use mizzle::prelude::*;
use row_type::assert_row;

#[expect(
    dead_code,
    reason = "only the derive output is used, rows are never built"
)]
mod tables {
    use mizzle::Table;

    #[derive(Table)]
    #[table(name = "users")]
    pub struct User {
        pub id: i32,
        pub name: String,
    }

    #[derive(Table)]
    #[table(schema = "my_schema", name = "table", ident = schema_table)]
    pub struct SchemaRow {
        pub id: i32,
        pub name: Option<String>,
    }
}

use tables::{SchemaRow, SchemaRowTable, User, UserTable, schema_table, users};

/// The alias `customer`, as Drizzle's `alias(users, 'customer')`.
struct Customer;

impl Alias for Customer {
    const NAME: &'static str = "customer";
}

/// The alias `aliased_schema_table`, as in `type-tests/pg/alias.ts:69`.
struct AliasedSchemaTable;

impl Alias for AliasedSchemaTable {
    const NAME: &'static str = "aliased_schema_table";
}

#[allow(non_upper_case_globals)]
const customer: UserTable<Customer> = users.alias();

// drizzle-orm/type-tests/pg/alias.ts:44 and :45: a table is not an alias.
#[test]
fn a_table_has_no_alias() {
    assert_eq!(<UserTable as Table>::ALIAS, None);
    assert_eq!(<SchemaRowTable as Table>::ALIAS, None);
}

// drizzle-orm/type-tests/pg/alias.ts:58 to :65: the alias keeps the
// table's columns and rows, under its own name.
#[test]
fn an_alias_keeps_the_table_and_renames_it() {
    assert_eq!(<UserTable<Customer> as Table>::ALIAS, Some("customer"));
    assert_eq!(<UserTable<Customer> as Table>::NAME, "users");
    assert_eq!(<UserTable<Customer> as Table>::SCHEMA, None);
    assert_eq!(customer.id.name(), "id");
    assert_row::<User, _, _, _>(&select(()).from(customer));
}

// drizzle-orm/type-tests/pg/alias.ts:71 to :77: an alias of a table in a
// schema keeps the schema in FROM, and qualifies its columns by the alias
// alone.
#[test]
fn an_alias_of_a_schema_table_keeps_the_schema_in_from() {
    let aliased = schema_table.alias::<AliasedSchemaTable>();
    assert_eq!(
        <SchemaRowTable<AliasedSchemaTable> as Table>::ALIAS,
        Some("aliased_schema_table")
    );
    assert_eq!(
        <SchemaRowTable<AliasedSchemaTable> as Table>::SCHEMA,
        Some("my_schema")
    );
    assert_row::<SchemaRow, _, _, _>(&select(()).from(aliased));

    let (sql, params) = select(()).from(aliased).where_(eq(aliased.id, 1)).to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "my_schema"."table" "aliased_schema_table" where "aliased_schema_table"."id" = $1"#
    );
    assert_eq!(params, [Value::I32(1)]);
}

#[test]
fn select_from_an_alias_names_it_after_the_table() {
    let (sql, params) = select(())
        .from(customer)
        .where_(eq(customer.id, 10))
        .order_by(customer.name)
        .to_sql();
    assert_eq!(
        sql,
        r#"select "id", "name" from "users" "customer" where "customer"."id" = $1 order by "customer"."name""#
    );
    assert_eq!(params, [Value::I32(10)]);
}

#[test]
fn self_join_tells_the_table_and_its_alias_apart() {
    let query: Select<(UserTable, Option<UserTable<Customer>>)> = select(())
        .from(users)
        .left_join(customer, eq(customer.id, 11))
        .where_(eq(users.id, 10));
    let (sql, params) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "users"."id", "users"."name", "customer"."id", "customer"."name" from "users" left join "users" "customer" on "customer"."id" = $1 where "users"."id" = $2"#
    );
    assert_eq!(params, [Value::I32(11), Value::I32(10)]);
}

/// The alias `user`, a second alias of `users`.
struct UserAlias;

impl Alias for UserAlias {
    const NAME: &'static str = "user";
}

// drizzle-orm/type-tests/pg/alias.ts:172
#[test]
fn two_aliases_of_one_table_join() {
    let user = users.alias::<UserAlias>();
    let query = select(())
        .from(user)
        .inner_join(customer, eq(customer.id, user.id));
    assert_row::<(User, User), _, _, _>(&query);
    let (sql, _) = query.to_sql();
    assert_eq!(
        sql,
        r#"select "user"."id", "user"."name", "customer"."id", "customer"."name" from "users" "user" inner join "users" "customer" on "customer"."id" = "user"."id""#
    );
}

// drizzle-orm/type-tests/pg/alias.ts:179
#[test]
fn a_table_inner_joins_its_own_alias() {
    let query = select(()).from(users).inner_join(customer, sql!("true"));
    assert_row::<(User, User), _, _, _>(&query);
    assert_eq!(
        query.to_sql().0,
        r#"select "users"."id", "users"."name", "customer"."id", "customer"."name" from "users" inner join "users" "customer" on true"#
    );
}

#[test]
fn an_alias_of_an_alias_takes_the_new_name() {
    let user = customer.alias::<UserAlias>();
    let (sql, _) = select(()).from(user).to_sql();
    assert_eq!(sql, r#"select "id", "name" from "users" "user""#);
}

// Drizzle renders `update "users" "u"` for an alias (`dialect.ts:211`).
#[test]
fn update_of_an_alias_declares_it() {
    let (sql, params) = update(customer)
        .set(customer.name, "Hans")
        .where_(eq(customer.id, 11))
        .to_sql();
    assert_eq!(
        sql,
        r#"update "users" "customer" set "name" = $1 where "customer"."id" = $2"#
    );
    assert_eq!(params, [Value::Text("Hans".to_owned()), Value::I32(11)]);
}

#[test]
fn delete_from_an_alias_declares_it() {
    let (sql, _) = delete(customer).where_(eq(customer.id, 11)).to_sql();
    assert_eq!(
        sql,
        r#"delete from "users" "customer" where "customer"."id" = $1"#
    );
}

// Postgres needs `as` before an insert's alias.
#[test]
fn insert_into_an_alias_declares_it_with_as() {
    let row = User {
        id: 11,
        name: "Hans".to_owned(),
    };
    let (sql, _) = insert(customer).values(&row).to_sql();
    assert_eq!(
        sql,
        r#"insert into "users" as "customer" ("id", "name") values ($1, $2)"#
    );
}
