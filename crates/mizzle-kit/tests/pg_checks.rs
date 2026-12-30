//! Creating, changing and removing checks, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-checks.test.ts`. The case of two checks with one
//! name is in `snapshot_of_constraints.rs`.

mod migration;

use migration::{create, migrate, migrate_with_renames};
use mizzle::prelude::*;
use mizzle::{Schema, define};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(name = "users")]
struct User {
    age: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:23
#[tokio::test]
async fn create_table_with_check_1() {
    let definition = define(users).check("some_check_name", sql!("{} > 21", users.age));

    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            "CREATE TABLE \"users\" (\n\t\"age\" integer,\n\tCONSTRAINT \"some_check_name\" CHECK (\"age\" > 21)\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:41
#[tokio::test]
async fn create_table_with_check_2() {
    let definition = define(users).check("some_check_name", gte(users.age, Some(21)));

    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            "CREATE TABLE \"users\" (\n\t\"age\" integer,\n\tCONSTRAINT \"some_check_name\" CHECK (\"age\" >= 21)\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:58
#[tokio::test]
async fn add_check_constraint_to_existing_table() {
    let definition = define(users).check("some_check_name", sql!("{} > 21", users.age));

    assert_eq!(
        migrate(
            &Schema::new().table(users),
            &Schema::new().table(definition)
        )
        .await,
        ["ALTER TABLE \"users\" ADD CONSTRAINT \"some_check_name\" CHECK (\"age\" > 21);"]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:255
#[tokio::test]
async fn issue_6010() {
    #[derive(Table)]
    #[table(name = "test")]
    struct Pair {
        a: Option<i32>,
        b: Option<i32>,
    }

    let definition = define(test).check(
        "a_and_b_same_nullability",
        eq(is_not_null(test.a), is_not_null(test.b)),
    );

    assert_eq!(
        create(&Schema::new().table(definition)).await,
        [
            "CREATE TABLE \"test\" (\n\t\"a\" integer,\n\t\"b\" integer,\n\tCONSTRAINT \"a_and_b_same_nullability\" CHECK ((\"a\" is not null) = (\"b\" is not null))\n);\n"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:83
#[tokio::test]
async fn drop_check_constraint_in_existing_table() {
    let definition = define(users).check("some_check_name", sql!("{} > 21", users.age));

    assert_eq!(
        migrate(
            &Schema::new().table(definition),
            &Schema::new().table(users)
        )
        .await,
        ["ALTER TABLE \"users\" DROP CONSTRAINT \"some_check_name\";"]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:106
#[tokio::test]
async fn rename_check_constraint() {
    let from = define(users).check("some_check_name", sql!("{} > 21", users.age));
    let to = define(users).check("new_check_name", sql!("{} > 21", users.age));

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"some_check_name\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"new_check_name\" CHECK (\"age\" > 21);",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:132 and :228
#[tokio::test]
async fn alter_check_constraint() {
    let from = define(users).check("some_check_name", sql!("{} > 21", users.age));
    let to = define(users).check("some_check_name", sql!("{} > 10", users.age));

    assert_eq!(
        migrate(&Schema::new().table(from), &Schema::new().table(to)).await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"some_check_name\", ADD CONSTRAINT \"some_check_name\" CHECK (\"age\" > 10);"
        ]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:157
#[tokio::test]
async fn rename_and_alter_multiple_check_constraints() {
    #[derive(Table)]
    #[table(name = "users", ident = named_users)]
    struct NamedUser {
        #[column(primary_key, sql_type = "serial")]
        id: i32,
        age: Option<i32>,
        #[column(sql_type = "varchar")]
        name: Option<String>,
    }
    let with_checks = |of_age: &str, of_name: &str| {
        Schema::new().table(
            define(named_users)
                .check(of_age, sql!("{} > 21", named_users.age))
                .check(of_name, sql!("{} != 'Alex'", named_users.name)),
        )
    };

    assert_eq!(
        migrate(
            &with_checks("some_check_name_1", "some_check_name_2"),
            &with_checks("some_check_name_3", "some_check_name_4")
        )
        .await,
        [
            "ALTER TABLE \"users\" DROP CONSTRAINT \"some_check_name_1\";",
            "ALTER TABLE \"users\" DROP CONSTRAINT \"some_check_name_2\";",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"some_check_name_3\" CHECK (\"age\" > 21);",
            "ALTER TABLE \"users\" ADD CONSTRAINT \"some_check_name_4\" CHECK (\"name\" != 'Alex');",
        ]
    );
}

// drizzle-kit/tests/postgres/pg-checks.test.ts:278
#[tokio::test]
async fn a_check_rename_on_one_table_keeps_the_change_of_a_check_with_the_same_name_on_another_table()
 {
    #[derive(Table)]
    #[table(name = "pets")]
    struct Pet {
        age: Option<i32>,
    }
    let schema = |of_users: &str, of_pets: Expr<bool, PetTable>| {
        Schema::new()
            .table(define(users).check(of_users, sql!("{} > 0", users.age)))
            .table(define(pets).check("age_check", of_pets))
    };

    assert_eq!(
        migrate_with_renames(
            &schema("age_check", sql!("{} > 0", pets.age)),
            &schema("adult_check", sql!("{} > 5", pets.age)),
            &[Rename::constraint("public.users.age_check", "adult_check")],
        )
        .await,
        [
            "ALTER TABLE \"users\" RENAME CONSTRAINT \"age_check\" TO \"adult_check\";",
            "ALTER TABLE \"pets\" DROP CONSTRAINT \"age_check\", ADD CONSTRAINT \"age_check\" CHECK (\"age\" > 5);",
        ]
    );
}
