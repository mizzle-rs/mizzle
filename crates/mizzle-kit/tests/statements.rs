//! What the statements of a migration do beyond Drizzle's own tests, which are in
//! the `pg_*.rs` files.

mod migration;

use migration::{create, migrate, migrate_rows};
use mizzle::prelude::*;
use mizzle::{Schema, UniqueConstraint, define};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    email: Option<String>,
}

#[tokio::test]
async fn a_quote_in_a_name_is_doubled() {
    #[derive(Table)]
    #[table(name = "odd\"table", ident = odd)]
    struct Odd {
        #[column(name = "odd\"column")]
        column: i32,
    }

    assert_eq!(
        create(&Schema::new().table(define(odd).index(odd.column))).await,
        [
            "CREATE TABLE \"odd\"\"table\" (\n\t\"odd\"\"column\" integer NOT NULL\n);\n",
            "CREATE INDEX \"odd\"\"table_odd\"\"column_index\" ON \"odd\"\"table\" (\"odd\"\"column\");",
        ]
    );
}

// Postgres shortens a name that it gives in another way than one that it gets, so
// a later migration could not find the constraint.
#[tokio::test]
async fn a_default_name_that_postgres_would_shorten_is_written() {
    #[derive(Table)]
    #[table(
        name = "a_table_whose_name_has_exactly_sixty_characters_in_it_______",
        ident = long
    )]
    struct Long {
        #[column(primary_key)]
        id: i32,
        code: i32,
    }

    assert_eq!(
        create(&Schema::new().table(define(long).unique(long.code))).await,
        [concat!(
            "CREATE TABLE \"a_table_whose_name_has_exactly_sixty_characters_in_it_______\" (\n",
            "\t\"id\" integer,\n",
            "\t\"code\" integer NOT NULL CONSTRAINT \"a_table_whose_name_has_exactly_sixty_characters_in_it________code_key\" UNIQUE,\n",
            "\tCONSTRAINT \"a_table_whose_name_has_exactly_sixty_characters_in_it________pkey\" PRIMARY KEY(\"id\")\n",
            ");\n",
        )]
    );
}

// Drizzle compares the names too (`drizzle-kit/src/dialects/postgres/convertor.ts:139`).
#[tokio::test]
async fn a_primary_key_with_its_default_name_is_written_on_its_column() {
    #[derive(Table)]
    #[table(name = "users", ident = keyed_users)]
    struct KeyedUser {
        #[column(primary_key)]
        id: i32,
    }

    let definition = define(keyed_users).primary_key_name("users_pkey");
    assert_eq!(
        create(&Schema::new().table(definition)).await,
        ["CREATE TABLE \"users\" (\n\t\"id\" integer PRIMARY KEY\n);\n"]
    );
}

// Drizzle writes only the first one. Postgres would leave out the second one without
// `nulls not distinct`, and the kit refuses it (`tests/snapshot_of_constraints.rs`).
#[tokio::test]
async fn a_column_can_have_two_unique_constraints() {
    let one_email = UniqueConstraint::on(users.email)
        .name("one_email")
        .nulls_not_distinct();
    let definition = define(users).unique(users.email).unique(one_email);

    let (statements, names) = migrate_rows(
        &Schema::new(),
        &Schema::new().table(definition),
        "",
        "select conname from pg_constraint where conrelid = 'users'::regclass order by conname",
    )
    .await;

    assert_eq!(
        statements,
        [
            "CREATE TABLE \"users\" (\n\t\"id\" integer NOT NULL,\n\t\"email\" text UNIQUE CONSTRAINT \"one_email\" UNIQUE NULLS NOT DISTINCT\n);\n"
        ]
    );
    assert_eq!(names, ["one_email", "users_email_key"]);
}

// `drizzle-kit` writes the schema in every statement but only tests the first two.
#[tokio::test]
async fn everything_in_another_schema_is_written_with_its_schema() {
    #[derive(Table)]
    #[table(schema = "shop", name = "orders")]
    struct Order {
        #[column(primary_key)]
        id: i64,
        parent_id: Option<i64>,
    }
    #[derive(Table)]
    #[table(schema = "shop", name = "orders", ident = priced_orders)]
    struct PricedOrder {
        #[column(primary_key)]
        id: i64,
        parent_id: Option<i64>,
        cents: Option<i64>,
    }

    let definition = define(priced_orders)
        .check("positive", gt(priced_orders.cents, Some(0)))
        .foreign_key(priced_orders.parent_id, priced_orders.id)
        .index(priced_orders.cents)
        .unique(priced_orders.parent_id);
    assert_eq!(
        migrate(
            &Schema::new().table(orders),
            &Schema::new().table(definition)
        )
        .await,
        [
            "ALTER TABLE \"shop\".\"orders\" ADD COLUMN \"cents\" bigint;",
            "ALTER TABLE \"shop\".\"orders\" ADD CONSTRAINT \"orders_parent_id_key\" UNIQUE(\"parent_id\");",
            "CREATE INDEX \"orders_cents_index\" ON \"shop\".\"orders\" (\"cents\");",
            "ALTER TABLE \"shop\".\"orders\" ADD CONSTRAINT \"orders_parent_id_orders_id_fkey\" FOREIGN KEY (\"parent_id\") REFERENCES \"shop\".\"orders\"(\"id\");",
            "ALTER TABLE \"shop\".\"orders\" ADD CONSTRAINT \"positive\" CHECK (\"cents\" > 0);",
        ]
    );
}

// The name in the database is the same.
#[tokio::test]
async fn writing_out_a_default_name_changes_nothing() {
    let from = Schema::new().table(define(users).unique(users.email).index(users.email));
    let to = Schema::new().table(
        define(users)
            .unique(UniqueConstraint::on(users.email).name("users_email_key"))
            .index(mizzle::Index::on(users.email).name("users_email_index")),
    );
    assert_eq!(migrate(&from, &to).await, Vec::<String>::new());
}

#[derive(Table)]
#[table(name = "members", ident = optional_members)]
struct OptionalMember {
    #[column(primary_key)]
    id: Option<i32>,
}

#[tokio::test]
async fn a_nullable_field_that_stays_in_the_primary_key_is_no_change() {
    let schema = Schema::new().table(optional_members);
    assert_eq!(migrate(&schema, &schema).await, Vec::<String>::new());
}
