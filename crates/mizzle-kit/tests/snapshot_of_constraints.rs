//! The indexes, foreign keys, unique constraints and checks of `define(..)` in
//! the snapshot.

mod common;

use common::{entries, error_of, field_of_entries};
use mizzle::prelude::*;
use mizzle::{Index, References, ReferentialAction, Schema, UniqueConstraint, define};
use mizzle_kit::Snapshot;
use serde_json::{Value as Json, json};

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    name: Option<String>,
    email: Option<String>,
    age: i64,
    active: bool,
}

#[derive(Table)]
#[table(name = "posts")]
struct Post {
    #[column(primary_key)]
    id: i32,
    #[column(name = "authorId")]
    author_id: Option<i32>,
}

/// An entry of `columns` in an index: a column in Postgres's default order.
fn index_column(name: &str) -> Json {
    json!({
        "value": name,
        "isExpression": false,
        "asc": true,
        "nullsFirst": false,
        "opclass": null,
    })
}

// The entries that drizzle-kit wrote for the same tables:
// drizzle-kit/tests/postgres/old-snapshots/format-8-linear/20260928145209_posts/snapshot.json
#[test]
fn an_index_and_a_foreign_key_are_the_entries_that_drizzle_kit_writes() {
    let schema = Schema::new()
        .table(define(posts).foreign_key(posts.author_id, users.id))
        .table(define(users).index(Index::on(users.email).name("users_email_idx")));

    assert_eq!(
        entries(&schema, "indexes"),
        [json!({
            "nameExplicit": true,
            "columns": [index_column("email")],
            "isUnique": false,
            "where": null,
            "with": "",
            "method": "btree",
            "concurrently": false,
            "name": "users_email_idx",
            "entityType": "indexes",
            "schema": "public",
            "table": "users"
        })]
    );
    assert_eq!(
        entries(&schema, "fks"),
        [json!({
            "nameExplicit": false,
            "columns": ["authorId"],
            "schemaTo": "public",
            "tableTo": "users",
            "columnsTo": ["id"],
            "onUpdate": "NO ACTION",
            "onDelete": "NO ACTION",
            "name": "posts_authorId_users_id_fkey",
            "entityType": "fks",
            "schema": "public",
            "table": "posts"
        })]
    );
}

#[test]
fn the_entries_are_ordered_by_their_kind() {
    let schema = Schema::new().table(
        define(users)
            .check("users_age_check", gte(users.age, 0))
            .unique(users.email)
            .foreign_key(users.id, posts.id)
            .index(users.name),
    );
    let file = common::snapshot_file(&schema);
    let mut kinds: Vec<_> = file["ddl"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| entry["entityType"].clone())
        .collect();
    kinds.dedup();
    assert_eq!(
        kinds,
        [
            "tables", "columns", "indexes", "fks", "pks", "uniques", "checks"
        ]
    );
}

#[test]
fn every_kind_of_entry_is_read_back() {
    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    struct Order {
        #[column(primary_key)]
        id: i64,
        #[column(default = vec!["new".to_owned()])]
        tags: Vec<String>,
    }

    let schema = Schema::new().table(orders).table(
        define(users)
            .check("users_age_check", gte(users.age, 0))
            .unique(users.email)
            .foreign_key(users.id, posts.id)
            .index(Index::on(sql!(String, "lower({})", users.name)).name("users_lower_name")),
    );
    let snapshot = Snapshot::new(&schema, "an-id", ["the-id-before"]).unwrap();

    assert_eq!(
        Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
        snapshot
    );
}

#[test]
fn an_index_is_named_after_its_table_and_columns() {
    let schema = Schema::new().table(
        define(users)
            .index(users.email)
            .index((desc(users.name), users.id)),
    );

    assert_eq!(
        field_of_entries(&schema, "indexes", "name"),
        ["users_email_index", "users_name_id_index"]
    );
    assert_eq!(
        field_of_entries(&schema, "indexes", "nameExplicit"),
        [false, false]
    );
}

// The four orders of Postgres. `desc` alone puts nulls first, as in `order by`,
// so a query with the same order can use the index.
#[test]
fn an_index_key_has_a_direction_and_a_place_for_nulls() {
    let schema = Schema::new().table(define(users).index((
        asc(users.id),
        desc(users.name),
        asc(users.email).nulls_first(),
        desc(users.age).nulls_last(),
    )));

    let entries = entries(&schema, "indexes");
    let orders: Vec<_> = (0..4)
        .map(|key| {
            let column = &entries[0]["columns"][key];
            (
                column["value"].clone(),
                column["asc"].clone(),
                column["nullsFirst"].clone(),
            )
        })
        .collect();
    assert_eq!(
        orders,
        [
            (json!("id"), json!(true), json!(false)),
            (json!("name"), json!(false), json!(true)),
            (json!("email"), json!(true), json!(true)),
            (json!("age"), json!(false), json!(false)),
        ]
    );
}

#[test]
fn an_index_has_a_method_storage_parameters_and_a_condition() {
    let schema = Schema::new().table(
        define(users).index(
            Index::on(users.email)
                .unique()
                .using("hash")
                .with("fillfactor", 70)
                .with("deduplicate_items", false)
                .where_(eq(users.active, true))
                .where_(like(users.name, "it's%")),
        ),
    );

    let index = &entries(&schema, "indexes")[0];
    assert_eq!(index["isUnique"], true);
    assert_eq!(index["method"], "hash");
    assert_eq!(index["with"], "fillfactor=70, deduplicate_items=false");
    // Drizzle writes the columns of an index without their table, and values as
    // literals (drizzle-kit/tests/postgres/pg-indexes.test.ts:584).
    assert_eq!(
        index["where"],
        r#"(("active" = true) and ("name" like 'it''s%'))"#
    );
}

// Drizzle leaves out `where true` too (drizzle-kit/src/dialects/postgres/drizzle.ts:576).
#[test]
fn an_index_condition_that_is_always_true_is_left_out() {
    let schema = Schema::new().table(
        define(users)
            .index(Index::on(users.name).where_(sql!("true")))
            .index(Index::on(users.email).where_(and([]))),
    );
    assert_eq!(
        field_of_entries(&schema, "indexes", "where"),
        [json!(null), json!(null)]
    );
}

// drizzle-kit/tests/postgres/pg-indexes.test.ts:680 has the same expression.
#[test]
fn an_index_key_can_be_an_expression() {
    let schema = Schema::new().table(
        define(users).index(
            Index::on((
                sql!(String, "lower({})", users.email),
                desc(sql!(i32, "length({})", users.name)),
                // Text after the column is Drizzle's `.op('text_pattern_ops')`.
                sql!(String, "{} text_pattern_ops", users.name),
            ))
            .name("users_search_idx"),
        ),
    );

    let columns = &entries(&schema, "indexes")[0]["columns"];
    let expression = |value: &str, ascending: bool| {
        json!({
            "value": value,
            "isExpression": true,
            "asc": ascending,
            "nullsFirst": !ascending,
            "opclass": null,
        })
    };
    assert_eq!(
        *columns,
        json!([
            expression(r#"lower("email")"#, true),
            expression(r#"length("name")"#, false),
            expression(r#""name" text_pattern_ops"#, true),
        ])
    );
}

#[derive(Table)]
#[table(schema = "shop", name = "products")]
struct Product {
    #[column(primary_key)]
    shop_id: i64,
    #[column(primary_key)]
    code: String,
}

#[derive(Table)]
#[table(schema = "billing", name = "lines")]
struct Line {
    shop_id: i64,
    product_code: Option<String>,
}

#[test]
fn a_foreign_key_has_several_columns_a_name_and_actions() {
    let schema = Schema::new().table(products).table(
        define(lines).foreign_key(
            (lines.shop_id, lines.product_code),
            References::to((products.shop_id, products.code))
                .name("lines_product_fk")
                .on_delete(ReferentialAction::Cascade)
                .on_update(ReferentialAction::SetNull),
        ),
    );

    assert_eq!(
        entries(&schema, "fks"),
        [json!({
            "entityType": "fks",
            "schema": "billing",
            "table": "lines",
            "name": "lines_product_fk",
            "nameExplicit": true,
            "columns": ["shop_id", "product_code"],
            "schemaTo": "shop",
            "tableTo": "products",
            "columnsTo": ["shop_id", "code"],
            "onUpdate": "SET NULL",
            "onDelete": "CASCADE",
        })]
    );
}

// The names of drizzle-kit/tests/postgres/pg-constraints.test.ts:1840, :1860,
// :1880 and :2518. Postgres cuts off a name after 63 bytes.
#[test]
fn a_long_foreign_key_name_is_shortened_with_a_hash() {
    #[derive(Table)]
    #[table(name = "123456789_123456789_users", ident = exactly_63)]
    struct Exactly63 {
        id: i32,
        id2: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "1234567890_1234567890_users", ident = over_63)]
    struct Over63 {
        id: i32,
        id2: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "1234567890_1234567890_1234567890_123456_users", ident = long_table)]
    struct LongTable {
        id: i32,
        id2: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "table1_loooooong", ident = table1)]
    struct Table1 {
        column1_looooong: i32,
    }
    #[derive(Table)]
    #[table(name = "table2_loooooong", ident = table2)]
    struct Table2 {
        column1_looooong: i32,
    }

    let schema = Schema::new()
        .table(define(exactly_63).foreign_key(exactly_63.id2, exactly_63.id))
        .table(define(over_63).foreign_key(over_63.id2, over_63.id))
        .table(define(long_table).foreign_key(long_table.id2, long_table.id))
        .table(define(table2).foreign_key(table2.column1_looooong, table1.column1_looooong));
    assert_eq!(
        field_of_entries(&schema, "fks", "name"),
        [
            "123456789_123456789_users_id2_123456789_123456789_users_id_fkey",
            "1234567890_1234567890_users_2Ge3281eRCJ5_fkey",
            "ydU6odH887YL_fkey",
            "table2_loooooong_KObGFnvgHDVg_fkey",
        ]
    );
}

// One column has the default name of Drizzle's `text().unique()`, which Postgres
// also gives, and several that of `unique().on(a, b)`
// (drizzle-kit/tests/postgres/pg-constraints.test.ts:42 and :705).
#[test]
fn a_unique_constraint_has_the_default_name_of_drizzle() {
    let schema = Schema::new().table(
        define(users)
            .unique(users.email)
            .unique((users.name, users.age))
            .unique(
                UniqueConstraint::on(users.name)
                    .name("unique_name")
                    .nulls_not_distinct(),
            ),
    );

    let unique = |name: &str, columns: Json, explicit: bool| {
        json!({
            "entityType": "uniques",
            "schema": "public",
            "table": "users",
            "name": name,
            "nameExplicit": explicit,
            "columns": columns,
            // Only the last one has both a name and `nulls_not_distinct`.
            "nullsNotDistinct": explicit,
        })
    };
    assert_eq!(
        entries(&schema, "uniques"),
        [
            unique("users_email_key", json!(["email"]), false),
            unique("users_name_age_unique", json!(["name", "age"]), false),
            unique("unique_name", json!(["name"]), true),
        ]
    );
}

// The conditions of drizzle-kit/tests/postgres/pg-checks.test.ts:23, :41 and :255,
// and of pg-constraints.test.ts:2553.
#[test]
fn a_check_names_its_columns_without_the_table_and_holds_its_values() {
    let schema = Schema::new().table(
        define(users)
            .check("over_21", sql!("{} > 21", users.age))
            .check("at_least_21", gte(users.age, 21))
            .check(
                "same_nullability",
                eq(is_not_null(users.name), is_not_null(users.email)),
            )
            .check(
                "known_name",
                sql!("{} in ({}, {})", users.name, "kg", "it's"),
            ),
    );

    assert_eq!(
        field_of_entries(&schema, "checks", "value"),
        [
            r#""age" > 21"#,
            r#""age" >= 21"#,
            r#"("name" is not null) = ("email" is not null)"#,
            r#""name" in ('kg', 'it''s')"#,
        ]
    );
    assert_eq!(
        entries(&schema, "checks")[0],
        json!({
            "entityType": "checks",
            "schema": "public",
            "table": "users",
            "name": "over_21",
            "value": r#""age" > 21"#,
        })
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:207
#[test]
fn create_checks_with_same_names() {
    let schema = Schema::new().table(
        define(users)
            .check("some_check_name", sql!("{} > 21", users.age))
            .check("some_check_name", sql!("{} <> 'Alex'", users.name)),
    );

    assert_eq!(
        error_of(&schema),
        "the schema cannot be migrated:\n\
         - table `public.users` has two constraints named `some_check_name`"
    );
}

// Postgres keeps the constraints of a table under one set of names, of whatever
// kind they are.
#[test]
fn constraints_of_two_kinds_cannot_share_a_name() {
    let schema = Schema::new().table(
        define(users)
            .check("users_pkey", gte(users.age, 0))
            .unique(UniqueConstraint::on(users.email).name("users_key"))
            .foreign_key(users.id, References::to(posts.id).name("users_key")),
    );

    assert_eq!(
        error_of(&schema),
        "the schema cannot be migrated:\n\
         - table `public.users` has two constraints named `users_key`\n\
         - table `public.users` has two constraints named `users_pkey`"
    );
}

// `create table` keeps one of the two without an error. A primary key then has the name of the
// unique constraint, so a migration that drops the constraint would drop the key.
#[test]
fn a_unique_constraint_needs_columns_of_its_own() {
    let schema = Schema::new()
        .table(
            define(users)
                .unique(UniqueConstraint::on(users.id).name("users_id"))
                .unique(users.email)
                .unique(UniqueConstraint::on(users.email).name("one_email")),
        )
        .table(define(products).unique((products.shop_id, products.code)));

    let mistake = |table, name, same_as| {
        format!(
            "\n- table `{table}` has the unique constraint `{name}` on the columns of `{same_as}`: \
             remove it, because Postgres creates only one of them. If a migration has both \
             already, the next one drops `{name}`, which can be the only one in the database: \
             look there before you run it"
        )
    };
    let mistakes = [
        mistake("public.users", "users_id", "users_pkey"),
        mistake("public.users", "one_email", "users_email_key"),
        mistake(
            "shop.products",
            "products_shop_id_code_unique",
            "products_pkey",
        ),
    ];
    assert_eq!(
        error_of(&schema),
        format!("the schema cannot be migrated:{}", mistakes.concat())
    );
}

// Postgres creates all of these. A constraint that is listed twice has one mistake, its name.
#[test]
fn a_unique_constraint_can_differ_only_in_the_order_or_the_nulls() {
    let schema = Schema::new()
        .table(define(products).unique((products.code, products.shop_id)))
        .table(
            define(users)
                .unique(UniqueConstraint::on(users.id).nulls_not_distinct())
                .unique(users.email)
                .unique(
                    UniqueConstraint::on(users.email)
                        .name("one_email")
                        .nulls_not_distinct(),
                ),
        );
    assert_eq!(entries(&schema, "uniques").len(), 4);

    let twice = Schema::new().table(define(users).unique(users.email).unique(users.email));
    assert_eq!(
        error_of(&twice),
        "the schema cannot be migrated:\n\
         - table `public.users` has two constraints named `users_email_key`"
    );
}

#[test]
fn an_index_name_is_used_once_in_a_schema() {
    let by_id = |schema: Schema| {
        schema
            .table(define(users).index(Index::on(users.age).name("by_id")))
            .table(define(posts).index(Index::on(posts.author_id).name("by_id")))
    };
    assert_eq!(
        error_of(&by_id(Schema::new())),
        "the schema cannot be migrated:\n\
         - schema `public` has two indexes named `by_id`: \
         give one of them another name with `Index::on(..).name(..)`"
    );

    let other_schema = Schema::new()
        .table(define(users).index(Index::on(users.age).name("by_id")))
        .table(define(products).index(Index::on(products.code).name("by_id")));
    assert_eq!(entries(&other_schema, "indexes").len(), 2);
}

// Drizzle's error `index_no_name` (drizzle-kit/src/dialects/postgres/drizzle.ts:501).
#[test]
fn an_index_on_an_expression_needs_a_name() {
    let schema = Schema::new()
        .table(define(users).index((users.id, sql!(String, "lower({})", users.email))));

    assert_eq!(
        error_of(&schema),
        "the schema cannot be migrated:\n\
         - table `public.users` has an index on `lower(\"email\")` without a name: \
         give it one with `Index::on(..).name(..)`"
    );
}
