//! Generated columns, where Drizzle's migration fails in Postgres or leaves wrong values, and
//! what `generate` asks about them. Every migration here runs on Postgres. The cases ported
//! from Drizzle are in `pg_generated.rs`.

mod migration;
mod migrations_folder;

use migration::{migrate, migrate_rows, migrate_rows_with_renames, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Index, IntoSchemaTable, Schema, define};
use mizzle_kit::Rename;

/// The statements between two states of one table, after Postgres ran them.
async fn change(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    migrate(&Schema::new().table(from), &Schema::new().table(to)).await
}

#[derive(Table)]
#[table(name = "users", ident = plain_users)]
struct PlainUser {
    name: String,
    label: String,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    name: String,
    #[column(generated = sql!("lower({})", users.name))]
    label: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_in_upper_case)]
struct UserInUpperCase {
    name: String,
    #[column(generated = sql!("upper({})", users_in_upper_case.name))]
    label: String,
}

const DROP_LABEL: &str = r#"ALTER TABLE "users" DROP COLUMN "label";"#;
const ADD_LABEL: &str = r#"ALTER TABLE "users" ADD COLUMN "label" text GENERATED ALWAYS AS (lower("users"."name")) STORED NOT NULL;"#;
const ADD_UPPER_LABEL: &str = r#"ALTER TABLE "users" ADD COLUMN "label" text GENERATED ALWAYS AS (upper("users"."name")) STORED NOT NULL;"#;

// With Drizzle's `SET DATA TYPE` the row keeps `0.3300`, which is not the third of 1.
#[tokio::test]
async fn a_new_type_computes_the_values_again() {
    #[derive(Table)]
    #[table(name = "shares", ident = old_shares)]
    struct OldShare {
        total: i32,
        #[column(sql_type = "numeric(10,2)", generated = sql!("{} / 3.0", old_shares.total))]
        third: mizzle::Numeric,
    }
    #[derive(Table)]
    #[table(name = "shares")]
    struct Share {
        total: i32,
        #[column(sql_type = "numeric(10,4)", generated = sql!("{} / 3.0", shares.total))]
        third: mizzle::Numeric,
    }

    let (_, rows) = migrate_rows(
        &Schema::new().table(old_shares),
        &Schema::new().table(shares),
        "insert into shares values (1)",
        "select third from shares",
    )
    .await;
    assert_eq!(rows, ["0.3333"]);
}

// Postgres refuses to convert `name` while `label` uses it.
#[tokio::test]
async fn a_column_that_a_generated_column_uses_can_get_another_type() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_short_name)]
    struct UserWithShortName {
        #[column(sql_type = "varchar(20)")]
        name: String,
        #[column(generated = sql!("lower({})", users_with_short_name.name))]
        label: String,
    }

    assert_eq!(
        change(users_with_short_name, users).await,
        [
            DROP_LABEL,
            r#"ALTER TABLE "users" ALTER COLUMN "name" SET DATA TYPE text USING "name"::text;"#,
            ADD_LABEL,
        ]
    );
}

#[tokio::test]
async fn a_generated_column_can_be_removed_together_with_the_column_that_it_uses() {
    #[derive(Table)]
    #[table(name = "users", ident = empty_users)]
    struct EmptyUser {
        id: Option<i32>,
    }

    assert_eq!(
        change(users, empty_users).await,
        [
            DROP_LABEL,
            r#"ALTER TABLE "users" ADD COLUMN "id" integer;"#,
            r#"ALTER TABLE "users" DROP COLUMN "name";"#,
        ]
    );
}

#[tokio::test]
async fn a_generated_column_can_use_a_new_column_instead_of_a_removed_one() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_title)]
    struct UserWithTitle {
        // It is listed before the column that it uses.
        #[column(generated = sql!("lower({})", users_with_title.title))]
        label: Option<String>,
        title: Option<String>,
    }

    assert_eq!(
        change(users, users_with_title).await,
        [
            DROP_LABEL,
            r#"ALTER TABLE "users" ADD COLUMN "title" text;"#,
            r#"ALTER TABLE "users" DROP COLUMN "name";"#,
            r#"ALTER TABLE "users" ADD COLUMN "label" text GENERATED ALWAYS AS (lower("users"."title")) STORED;"#,
        ]
    );
}

#[tokio::test]
async fn a_generated_column_can_replace_the_column_that_it_uses() {
    #[derive(Table)]
    #[table(name = "users", ident = users_without_name)]
    struct UserWithoutName {
        label: String,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(users),
        &Schema::new().table(users_without_name),
        "insert into users values ('ALICE')",
        "select label from users",
    )
    .await;
    assert_eq!(
        statements,
        [
            r#"ALTER TABLE "users" ALTER COLUMN "label" DROP EXPRESSION;"#,
            r#"ALTER TABLE "users" DROP COLUMN "name";"#,
        ]
    );
    assert_eq!(rows, ["alice"]);
}

#[tokio::test]
async fn two_columns_can_swap_which_one_is_generated() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_generated_name)]
    struct UserWithGeneratedName {
        #[column(generated = sql!("upper({})", users_with_generated_name.label))]
        name: String,
        label: String,
    }

    assert_eq!(
        change(users, users_with_generated_name).await,
        [
            r#"ALTER TABLE "users" ALTER COLUMN "label" DROP EXPRESSION;"#,
            r#"ALTER TABLE "users" DROP COLUMN "name";"#,
            r#"ALTER TABLE "users" ADD COLUMN "name" text GENERATED ALWAYS AS (upper("users"."label")) STORED NOT NULL;"#,
        ]
    );
}

#[tokio::test]
async fn a_new_generated_column_can_use_a_column_that_gets_another_type() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        #[column(sql_type = "varchar(20)")]
        name: String,
    }

    assert_eq!(
        change(old_users, users).await,
        [
            r#"ALTER TABLE "users" ALTER COLUMN "name" SET DATA TYPE text USING "name"::text;"#,
            ADD_LABEL,
        ]
    );
}

#[tokio::test]
async fn other_changes_leave_a_generated_column_alone() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_nullable_label)]
    struct UserWithNullableLabel {
        #[column(default = "nobody")]
        name: String,
        #[column(generated = sql!("lower({})", users_with_nullable_label.name))]
        label: Option<String>,
    }

    assert_eq!(
        change(users, users_with_nullable_label).await,
        [
            r#"ALTER TABLE "users" ALTER COLUMN "name" SET DEFAULT 'nobody';"#,
            r#"ALTER TABLE "users" ALTER COLUMN "label" DROP NOT NULL;"#,
        ]
    );
}

mod enums {
    use mizzle::prelude::*;

    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "role")]
    pub enum OldRole {
        Admin,
        Guest,
    }

    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "role")]
    pub enum Role {
        Admin,
    }
}

// The enum is dropped and created again, which neither a column of it nor an expression with
// it may keep from happening.
#[tokio::test]
async fn an_enum_of_generated_columns_can_lose_a_label() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        role: enums::OldRole,
        #[column(generated = enums::OldRole::Admin)]
        highest: enums::OldRole,
        #[column(generated = eq(old_users.role, enums::OldRole::Admin))]
        is_admin: bool,
    }
    #[derive(Table)]
    #[table(name = "users", ident = new_users)]
    struct NewUser {
        role: enums::Role,
        #[column(generated = enums::Role::Admin)]
        highest: enums::Role,
        #[column(generated = eq(new_users.role, enums::Role::Admin))]
        is_admin: bool,
    }

    assert_eq!(
        change(old_users, new_users).await,
        [
            r#"ALTER TABLE "users" DROP COLUMN "highest";"#,
            r#"ALTER TABLE "users" DROP COLUMN "is_admin";"#,
            r#"ALTER TABLE "users" ALTER COLUMN "role" SET DATA TYPE text;"#,
            r#"DROP TYPE "role";"#,
            r#"CREATE TYPE "role" AS ENUM('admin');"#,
            r#"ALTER TABLE "users" ALTER COLUMN "role" SET DATA TYPE "role" USING "role"::"role";"#,
            r#"ALTER TABLE "users" ADD COLUMN "highest" "role" GENERATED ALWAYS AS ('admin') STORED NOT NULL;"#,
            r#"ALTER TABLE "users" ADD COLUMN "is_admin" boolean GENERATED ALWAYS AS ("users"."role" = 'admin') STORED NOT NULL;"#,
        ]
    );
}

/// A plain `label` becomes a generated column, and the enum of `role` loses a label.
mod plain_label {
    use super::enums::{OldRole, Role};
    use mizzle::prelude::*;

    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    pub struct OldUser {
        name: String,
        label: String,
        role: OldRole,
    }

    #[derive(Table)]
    #[table(name = "users", ident = new_users)]
    pub struct NewUser {
        name: String,
        #[column(generated = sql!("lower({})", new_users.name))]
        label: String,
        role: Role,
    }
}

/// `label` is dropped first, and `role` is a text for a moment.
const REPLACE_LABEL_AND_ROLE: [&str; 6] = [
    DROP_LABEL,
    r#"ALTER TABLE "users" ALTER COLUMN "role" SET DATA TYPE text;"#,
    r#"DROP TYPE "role";"#,
    r#"CREATE TYPE "role" AS ENUM('admin');"#,
    r#"ALTER TABLE "users" ALTER COLUMN "role" SET DATA TYPE "role" USING "role"::"role";"#,
    ADD_LABEL,
];

// Postgres drops the check together with `label`. As long as it exists, `role` cannot be a
// text: `operator does not exist: text = role`.
#[tokio::test]
async fn a_check_can_name_a_column_that_becomes_generated_and_a_replaced_enum() {
    use plain_label::{new_users, old_users};

    let is_admin = eq(old_users.role, enums::OldRole::Admin);
    let from = define(old_users).check("named", or([ne(old_users.label, ""), is_admin]));
    let is_admin = eq(new_users.role, enums::Role::Admin);
    let to = define(new_users).check("named", or([ne(new_users.label, ""), is_admin]));

    let add_check = r#"ALTER TABLE "users" ADD CONSTRAINT "named" CHECK ((("label" <> '') or ("role" = 'admin')));"#;
    assert_eq!(
        change(from, to).await,
        [&REPLACE_LABEL_AND_ROLE[..], &[add_check]].concat()
    );
}

// The same for the condition of an index.
#[tokio::test]
async fn an_index_can_have_a_column_that_becomes_generated_and_name_a_replaced_enum() {
    use plain_label::{new_users, old_users};

    let is_admin = eq(old_users.role, enums::OldRole::Admin);
    let index = Index::on(old_users.label).name("admins").where_(is_admin);
    let from = define(old_users).index(index);
    let is_admin = eq(new_users.role, enums::Role::Admin);
    let index = Index::on(new_users.label).name("admins").where_(is_admin);
    let to = define(new_users).index(index);

    let create_index = r#"CREATE INDEX "admins" ON "users" ("label") WHERE "role" = 'admin';"#;
    assert_eq!(
        change(from, to).await,
        [&REPLACE_LABEL_AND_ROLE[..], &[create_index]].concat()
    );
}

// Postgres refuses to drop `label` while `short_label` uses it.
#[tokio::test]
async fn a_column_that_a_generated_column_uses_can_become_generated() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        name: String,
        label: String,
        #[column(generated = sql!("left({}, 3)", old_users.label))]
        short_label: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = new_users)]
    struct NewUser {
        name: String,
        #[column(generated = sql!("lower({})", new_users.name))]
        label: String,
        #[column(generated = sql!("left({}, 3)", new_users.name))]
        short_label: String,
    }

    assert_eq!(
        change(old_users, new_users).await,
        [
            r#"ALTER TABLE "users" DROP COLUMN "short_label";"#,
            DROP_LABEL,
            ADD_LABEL,
            r#"ALTER TABLE "users" ADD COLUMN "short_label" text GENERATED ALWAYS AS (left("users"."name", 3)) STORED NOT NULL;"#,
        ]
    );
}

// Postgres drops them with the column.
#[tokio::test]
async fn checks_and_indexes_that_name_a_recreated_column_come_back() {
    let from = define(users)
        .check("short", sql!("length({}) < 9", users.label))
        .check("named", ne(users.name, ""))
        .index(Index::on(sql!(i32, "length({})", users.label)).name("by_length"));
    let to = define(users_in_upper_case)
        .check("short", sql!("length({}) < 9", users_in_upper_case.label))
        .check("named", ne(users_in_upper_case.name, ""))
        .index(Index::on(sql!(i32, "length({})", users_in_upper_case.label)).name("by_length"));

    assert_eq!(
        change(from, to).await,
        [
            DROP_LABEL,
            ADD_UPPER_LABEL,
            r#"CREATE INDEX "by_length" ON "users" (length("label"));"#,
            r#"ALTER TABLE "users" ADD CONSTRAINT "short" CHECK (length("label") < 9);"#,
        ]
    );
}

// The index of the last migration has the old name of the column.
#[tokio::test]
async fn a_renamed_column_can_get_another_expression() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_tag)]
    struct UserWithTag {
        name: String,
        #[column(generated = sql!("upper({})", users_with_tag.name))]
        tag: String,
    }
    let from =
        define(users).index(Index::on(sql!(i32, "length({})", users.label)).name("by_length"));
    let to = define(users_with_tag)
        .index(Index::on(sql!(i32, "length({})", users_with_tag.tag)).name("by_length"));

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(from),
            &Schema::new().table(to),
            &[Rename::column("public.users.label", "tag")],
        )
        .await,
        [
            r#"ALTER TABLE "users" RENAME COLUMN "label" TO "tag";"#,
            r#"ALTER TABLE "users" DROP COLUMN "tag";"#,
            r#"ALTER TABLE "users" ADD COLUMN "tag" text GENERATED ALWAYS AS (upper("users"."name")) STORED NOT NULL;"#,
            r#"CREATE INDEX "by_length" ON "users" (length("tag"));"#,
        ]
    );
}

// The expression names the table, so it is another one after the rename, as in Drizzle.
#[tokio::test]
async fn a_renamed_table_creates_its_generated_columns_again() {
    #[derive(Table)]
    #[table(name = "accounts")]
    struct Account {
        name: String,
        #[column(generated = sql!("lower({})", accounts.name))]
        label: String,
    }

    assert_eq!(
        migrate_with_renames(
            &Schema::new().table(users),
            &Schema::new().table(accounts),
            &[Rename::table("public.users", "accounts")],
        )
        .await,
        [
            r#"ALTER TABLE "users" RENAME TO "accounts";"#,
            r#"ALTER TABLE "accounts" DROP COLUMN "label";"#,
            r#"ALTER TABLE "accounts" ADD COLUMN "label" text GENERATED ALWAYS AS (lower("accounts"."name")) STORED NOT NULL;"#,
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = users_with_key)]
struct UserWithKey {
    #[column(primary_key)]
    name: String,
    #[column(primary_key, generated = sql!("lower({})", users_with_key.name))]
    label: String,
}

const ADD_KEY: &str = r#"ALTER TABLE "users" ADD PRIMARY KEY ("name","label");"#;
const ADD_KEY_COLUMN: &str = r#"ALTER TABLE "users" ADD COLUMN "label" text GENERATED ALWAYS AS (lower("users"."name")) STORED;"#;

// Without its name in the statement, Postgres would call the new key `accounts_pkey`. The snapshot
// has the old name, so the next migration that drops the key would fail.
#[tokio::test]
async fn a_recreated_primary_key_of_a_renamed_table_keeps_its_name() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_key)]
    struct UserWithKey {
        name: String,
        #[column(primary_key, generated = sql!("lower({})", users_with_key.name))]
        label: String,
    }
    #[derive(Table)]
    #[table(name = "accounts", ident = accounts_with_key)]
    struct AccountWithKey {
        name: String,
        #[column(primary_key, generated = sql!("lower({})", accounts_with_key.name))]
        label: String,
    }

    let (statements, names) = migrate_rows_with_renames(
        &Schema::new().table(users_with_key),
        &Schema::new().table(accounts_with_key),
        &[Rename::table("public.users", "accounts")],
        "",
        "select conname from pg_constraint where conrelid = 'accounts'::regclass",
    )
    .await;

    assert_eq!(names, ["users_pkey"]);
    assert_eq!(
        statements,
        [
            r#"ALTER TABLE "users" RENAME TO "accounts";"#,
            r#"ALTER TABLE "accounts" DROP COLUMN "label";"#,
            r#"ALTER TABLE "accounts" ADD COLUMN "label" text GENERATED ALWAYS AS (lower("accounts"."name")) STORED;"#,
            r#"ALTER TABLE "accounts" ADD CONSTRAINT "users_pkey" PRIMARY KEY("label");"#,
        ]
    );
}

#[tokio::test]
async fn a_primary_key_of_several_columns_can_have_a_recreated_one() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        #[column(primary_key)]
        name: String,
        #[column(primary_key, generated = sql!("upper({})", old_users.name))]
        label: String,
    }

    assert_eq!(
        change(old_users, users_with_key).await,
        [DROP_LABEL, ADD_KEY_COLUMN, ADD_KEY,]
    );
}

#[tokio::test]
async fn a_primary_key_can_get_a_new_generated_column() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        #[column(primary_key)]
        name: String,
    }

    assert_eq!(
        change(old_users, users_with_key).await,
        [
            r#"ALTER TABLE "users" DROP CONSTRAINT "users_pkey";"#,
            ADD_KEY_COLUMN,
            ADD_KEY,
        ]
    );
}

// Only the column of the key gets `PRIMARY KEY`, not every generated column that is new with it.
#[tokio::test]
async fn a_primary_key_of_a_generated_column_can_come_with_another_generated_column() {
    #[derive(Table)]
    #[table(name = "users", ident = users_without_labels)]
    struct UserWithoutLabels {
        name: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = users_with_key)]
    struct UserWithKey {
        name: String,
        #[column(primary_key, generated = sql!("lower({})", users_with_key.name))]
        label: String,
        #[column(generated = sql!("upper({})", users_with_key.name))]
        title: String,
    }

    assert_eq!(
        change(users_without_labels, users_with_key).await,
        [
            r#"ALTER TABLE "users" ADD COLUMN "label" text PRIMARY KEY GENERATED ALWAYS AS (lower("users"."name")) STORED;"#,
            r#"ALTER TABLE "users" ADD COLUMN "title" text GENERATED ALWAYS AS (upper("users"."name")) STORED NOT NULL;"#,
        ]
    );
}

// The key makes its columns `not null`, but it is added after the generated column, and Postgres
// refuses an identity on a nullable column.
#[tokio::test]
async fn a_column_can_become_an_identity_and_join_a_key_with_a_new_generated_column() {
    #[derive(Table)]
    #[table(name = "users", ident = users_without_key)]
    struct UserWithoutKey {
        name: String,
        number: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "users", ident = users_with_key)]
    struct UserWithKey {
        name: String,
        #[column(primary_key, generated_always_as_identity)]
        number: i32,
        #[column(primary_key, generated = sql!("lower({})", users_with_key.name))]
        label: String,
    }

    assert_eq!(
        change(users_without_key, users_with_key).await,
        [
            r#"ALTER TABLE "users" ALTER COLUMN "number" SET NOT NULL;"#,
            r#"ALTER TABLE "users" ALTER COLUMN "number" ADD GENERATED ALWAYS AS IDENTITY (sequence name "users_number_seq" INCREMENT BY 1 MINVALUE 1 MAXVALUE 2147483647 START WITH 1 CACHE 1);"#,
            r#"SELECT setval('"users_number_seq"', (SELECT GREATEST(MAX("number") + 1, 1) FROM "users"), false);"#,
            ADD_KEY_COLUMN,
            r#"ALTER TABLE "users" ADD PRIMARY KEY ("number","label");"#,
        ]
    );
}

#[tokio::test]
async fn a_primary_key_can_move_to_a_new_generated_column() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        #[column(primary_key)]
        name: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = new_users)]
    struct NewUser {
        name: String,
        #[column(primary_key, generated = sql!("lower({})", new_users.name))]
        label: String,
    }

    assert_eq!(
        change(old_users, new_users).await,
        [
            r#"ALTER TABLE "users" DROP CONSTRAINT "users_pkey";"#,
            ADD_KEY_COLUMN,
            r#"ALTER TABLE "users" ADD PRIMARY KEY ("label");"#,
        ]
    );
}

// Postgres drops the old key together with `label`, and refuses a second one before that.
#[tokio::test]
async fn a_primary_key_can_move_away_from_a_column_that_becomes_generated() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        name: String,
        #[column(primary_key)]
        label: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = new_users)]
    struct NewUser {
        #[column(primary_key)]
        name: String,
        #[column(generated = sql!("lower({})", new_users.name))]
        label: String,
    }

    assert_eq!(
        change(old_users, new_users).await,
        [
            DROP_LABEL,
            r#"ALTER TABLE "users" ADD PRIMARY KEY ("name");"#,
            ADD_LABEL,
        ]
    );
}

// Postgres refuses a default and an identity beside an expression.
#[tokio::test]
async fn a_generated_column_can_become_one_with_a_default_or_an_identity() {
    #[derive(Table)]
    #[table(name = "lines", ident = old_lines)]
    struct OldLine {
        price: i32,
        #[column(generated = sql!("{} * 2", old_lines.price))]
        double: i32,
        #[column(generated = sql!("{} * 3", old_lines.price))]
        number: Option<i32>,
    }
    #[derive(Table)]
    #[table(name = "lines")]
    struct Line {
        price: i32,
        #[column(default = 7)]
        double: i32,
        #[column(generated_always_as_identity)]
        number: i32,
    }

    let (statements, rows) = migrate_rows(
        &Schema::new().table(old_lines),
        &Schema::new().table(lines),
        "insert into lines values (5)",
        "with new as (insert into lines values (6) returning *) \
         select double || ' ' || number from lines union all \
         select double || ' ' || number from new",
    )
    .await;
    assert_eq!(rows, ["10 15", "7 16"]);
    assert_eq!(
        statements.first().map(String::as_str),
        Some(r#"ALTER TABLE "lines" ALTER COLUMN "double" DROP EXPRESSION;"#)
    );
}

/// `generate --name next` with more arguments, after a migration that creates `from`.
fn generate(test: &str, from: &Schema, to: &Schema, args: &[&str]) -> Result<String, String> {
    let folder = Folder::new(test);
    folder.generate(from, "create_users");
    folder.generate_next(to, args)?;
    Ok(folder.sql(&folder.newest()))
}

const CONFIRM_LABEL: [&str; 3] = ["--confirm-data-loss", "column", "public.users.label"];

#[test]
fn a_column_that_becomes_generated_needs_a_confirmation() {
    let test = "a_column_that_becomes_generated";
    let (from, to) = (Schema::new().table(plain_users), Schema::new().table(users));

    assert_eq!(
        generate(test, &from, &to, &[]).unwrap_err(),
        "this migration can lose data, so nothing was written. Add one line for each change \
         to the command:\n\n\
         column `public.users.label` becomes a generated column, which replaces its values:\n  \
         if intended: --confirm-data-loss column public.users.label"
    );
    assert_eq!(
        generate(test, &from, &to, &CONFIRM_LABEL).unwrap(),
        format!(
            "-- Data loss: deletes the values of the column, which Postgres computes now.\n\
             {DROP_LABEL}--> statement-breakpoint\n{ADD_LABEL}"
        )
    );
}

// The type and the expression change, which is one loss and not two.
#[test]
fn a_column_that_becomes_generated_with_another_type_is_asked_once() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_length)]
    struct UserWithLength {
        name: String,
        #[column(generated = sql!("length({})", users_with_length.name))]
        label: i32,
    }

    let sql = generate(
        "a_column_that_becomes_generated_with_another_type",
        &Schema::new().table(plain_users),
        &Schema::new().table(users_with_length),
        &CONFIRM_LABEL,
    )
    .unwrap();
    assert_eq!(sql.matches("-- Data loss").count(), 1);
}

// Postgres computes the values from the other columns, which stay.
#[test]
fn another_expression_or_type_of_a_generated_column_needs_no_confirmation() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_short_label)]
    struct UserWithShortLabel {
        name: String,
        #[column(sql_type = "varchar(3)", generated = sql!("left({}, 3)", users_with_short_label.name))]
        label: String,
    }

    let sql = generate(
        "another_expression_of_a_generated_column",
        &Schema::new().table(users),
        &Schema::new().table(users_with_short_label),
        &[],
    )
    .unwrap();
    assert!(!sql.contains("-- Data loss"), "{sql}");
}

#[test]
fn a_shorter_type_of_a_column_that_stops_being_generated_needs_a_confirmation() {
    #[derive(Table)]
    #[table(name = "users", ident = users_with_short_label)]
    struct UserWithShortLabel {
        name: String,
        #[column(sql_type = "varchar(3)")]
        label: String,
    }

    let error = generate(
        "a_shorter_type_of_a_column_that_was_generated",
        &Schema::new().table(users),
        &Schema::new().table(users_with_short_label),
        &[],
    )
    .unwrap_err();
    assert!(
        error.contains("changes from `text` to `varchar(3)`"),
        "{error}"
    );
}

// Postgres drops the check and the index with the column. The kit finds them in their SQL.
#[tokio::test]
async fn a_new_expression_keeps_what_names_the_column_in_another_way() {
    let from = define(users)
        .check("upper_case", sql!("LABEL <> ''"))
        .check(
            "after_an_escaped_quote",
            sql!("name <> E'\\'' and label <> 'a'"),
        )
        .check(
            "after_a_comment",
            sql!("name <> 'b' -- isn't\nand label <> 'b'"),
        )
        .check("after_a_block_comment", sql!("/* isn't */ label <> 'd'"))
        .check(
            "after_a_dollar_quote",
            sql!("name <> $$it's$$ and label <> 'e'"),
        )
        .index(
            Index::on(users.name)
                .name("partial")
                .where_(sql!("Label <> 'c'")),
        );
    let to = define(users_in_upper_case)
        .check("upper_case", sql!("LABEL <> ''"))
        .check(
            "after_an_escaped_quote",
            sql!("name <> E'\\'' and label <> 'a'"),
        )
        .check(
            "after_a_comment",
            sql!("name <> 'b' -- isn't\nand label <> 'b'"),
        )
        .check("after_a_block_comment", sql!("/* isn't */ label <> 'd'"))
        .check(
            "after_a_dollar_quote",
            sql!("name <> $$it's$$ and label <> 'e'"),
        )
        .index(
            Index::on(users_in_upper_case.name)
                .name("partial")
                .where_(sql!("Label <> 'c'")),
        );

    let statements = change(from, to).await.join("\n");
    for name in [
        "upper_case",
        "after_an_escaped_quote",
        "after_a_comment",
        "after_a_block_comment",
        "after_a_dollar_quote",
        "partial",
    ] {
        assert!(
            statements.contains(&format!("\"{name}\"")),
            "{name} is lost:\n{statements}"
        );
    }
}

// Postgres makes only the ASCII letters of an unquoted name lower case.
#[tokio::test]
async fn a_check_that_names_a_recreated_column_with_an_umlaut_comes_back() {
    #[derive(Table)]
    #[table(name = "items", ident = old_items)]
    struct OldItem {
        price: i32,
        #[column(name = "Übersicht", generated = sql!("{} * 2", old_items.price))]
        overview: i32,
    }
    #[derive(Table)]
    #[table(name = "items", ident = new_items)]
    struct NewItem {
        price: i32,
        #[column(name = "Übersicht", generated = sql!("{} * 3", new_items.price))]
        overview: i32,
    }

    let statements = change(
        define(old_items).check("positive", sql!("Übersicht > 0")),
        define(new_items).check("positive", sql!("Übersicht > 0")),
    )
    .await
    .join("\n");
    assert!(
        statements.contains("ADD CONSTRAINT \"positive\""),
        "{statements}"
    );
}
