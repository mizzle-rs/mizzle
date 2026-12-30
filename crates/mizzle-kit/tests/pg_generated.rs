//! Generated columns, ported from Drizzle's
//! `drizzle-kit/tests/postgres/pg-generated.test.ts`. The expected SQL differs from
//! Drizzle's in three ways: a column that is `not null` in the schema gets `NOT NULL`, two
//! columns are both dropped before the first one is added, and a new type creates the
//! column again.

mod migration;

use migration::{create, migrate};
use mizzle::prelude::*;
use mizzle::{
    Index, IntoSchemaTable, References, ReferentialAction, Schema, UniqueConstraint, define,
};

/// The statements between two states of one table, after Postgres ran them.
async fn change(from: impl IntoSchemaTable, to: impl IntoSchemaTable) -> Vec<String> {
    migrate(&Schema::new().table(from), &Schema::new().table(to)).await
}

#[derive(Table)]
#[table(name = "users", ident = users_without_gen_name)]
struct UserWithoutGenName {
    id: Option<i32>,
    id2: Option<i32>,
    name: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_plain_gen_name)]
struct UserWithPlainGenName {
    id: Option<i32>,
    id2: Option<i32>,
    name: Option<String>,
    gen_name: Option<String>,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_name_as_gen_name)]
struct UserWithNameAsGenName {
    id: Option<i32>,
    id2: Option<i32>,
    name: Option<String>,
    #[column(generated = sql!("{}", users_with_name_as_gen_name.name))]
    gen_name: Option<String>,
}

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: Option<i32>,
    id2: Option<i32>,
    name: Option<String>,
    #[column(generated = sql!("{} || 'hello'", users.name))]
    gen_name: Option<String>,
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:25, :167 and :312
// A callback and a text are other forms of the same expression in Drizzle.
#[tokio::test]
async fn add_column_with_generated_constraint() {
    assert_eq!(
        change(users_without_gen_name, users).await,
        [
            r#"ALTER TABLE "users" ADD COLUMN "gen_name" text GENERATED ALWAYS AS ("users"."name" || 'hello') STORED;"#
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:59, :201 and :346
#[tokio::test]
async fn add_generated_constraint_to_an_existing_column() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        id: Option<i32>,
        id2: Option<i32>,
        name: Option<String>,
        gen_name: String,
    }
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        id: Option<i32>,
        id2: Option<i32>,
        name: Option<String>,
        #[column(generated = sql!("{} || 'to add'", users.name))]
        gen_name: String,
    }

    assert_eq!(
        change(old_users, users).await,
        [
            r#"ALTER TABLE "users" DROP COLUMN "gen_name";"#,
            r#"ALTER TABLE "users" ADD COLUMN "gen_name" text GENERATED ALWAYS AS ("users"."name" || 'to add') STORED NOT NULL;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:95, :237 and :382
#[tokio::test]
async fn drop_generated_constraint() {
    assert_eq!(
        change(users, users_with_plain_gen_name).await,
        [r#"ALTER TABLE "users" ALTER COLUMN "gen_name" DROP EXPRESSION;"#]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:130, :272, :417 and :478
#[tokio::test]
async fn change_generated_constraint() {
    assert_eq!(
        change(users_with_name_as_gen_name, users).await,
        [
            r#"ALTER TABLE "users" DROP COLUMN "gen_name";"#,
            r#"ALTER TABLE "users" ADD COLUMN "gen_name" text GENERATED ALWAYS AS ("users"."name" || 'hello') STORED;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:456
#[tokio::test]
async fn enum_column() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "role-enum")]
    enum Role {
        Admin,
        Manager,
    }
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        #[column(generated = sql!("'admin'"))]
        gen_name: Option<Role>,
    }

    assert_eq!(
        create(&Schema::new().table(users)).await,
        [
            r#"CREATE TYPE "role-enum" AS ENUM('admin', 'manager');"#,
            "CREATE TABLE \"users\" (\n\t\"gen_name\" \"role-enum\" GENERATED ALWAYS AS ('admin') STORED\n);\n",
        ]
    );
}

#[derive(Table)]
#[table(name = "owners")]
struct Owner {
    #[column(primary_key)]
    id: i32,
}

#[derive(Table)]
#[table(name = "cats", ident = cats_plus_one)]
struct CatPlusOne {
    id: Option<i32>,
    #[column(name = "ownerId", generated = sql!("\"id\" + 1"))]
    owner_id: Option<i32>,
}

#[derive(Table)]
#[table(name = "cats", ident = cats_plus_two)]
struct CatPlusTwo {
    id: Option<i32>,
    #[column(name = "ownerId", generated = sql!("\"id\" + 2"))]
    owner_id: Option<i32>,
}

/// The statements that give `ownerId` its new expression.
const DROP_OWNER_ID: &str = r#"ALTER TABLE "cats" DROP COLUMN "ownerId";"#;
const ADD_OWNER_ID: &str =
    r#"ALTER TABLE "cats" ADD COLUMN "ownerId" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#;
const DROP_OWNER_KEY: &str = r#"ALTER TABLE "cats" DROP CONSTRAINT "cats_ownerId_owners_id_fkey";"#;
const ADD_OWNER_KEY: &str = r#"ALTER TABLE "cats" ADD CONSTRAINT "cats_ownerId_owners_id_fkey" FOREIGN KEY ("ownerId") REFERENCES "owners"("id");"#;

// drizzle-kit/tests/postgres/pg-generated.test.ts:510
#[tokio::test]
async fn a_new_expression_of_a_generated_column_keeps_the_foreign_key_of_the_column() {
    let from = define(cats_plus_one).foreign_key(cats_plus_one.owner_id, owners.id);
    let to = define(cats_plus_two).foreign_key(cats_plus_two.owner_id, owners.id);

    assert_eq!(
        migrate(
            &Schema::new().table(owners).table(from),
            &Schema::new().table(owners).table(to),
        )
        .await,
        [DROP_OWNER_KEY, DROP_OWNER_ID, ADD_OWNER_ID, ADD_OWNER_KEY]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:544
#[tokio::test]
async fn a_new_expression_with_a_new_foreign_key_creates_the_foreign_key_one_time() {
    let to = define(cats_plus_two).foreign_key(cats_plus_two.owner_id, owners.id);

    assert_eq!(
        migrate(
            &Schema::new().table(owners).table(cats_plus_one),
            &Schema::new().table(owners).table(to),
        )
        .await,
        [DROP_OWNER_ID, ADD_OWNER_ID, ADD_OWNER_KEY]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:565
// Drizzle's test renames the foreign key. Without `--rename` for a constraint it is one that
// is gone and a new one, with the same SQL.
#[tokio::test]
async fn a_column_that_becomes_generated_with_a_renamed_foreign_key_drops_the_foreign_key_with_its_old_name()
 {
    #[derive(Table)]
    #[table(name = "cats", ident = plain_cats)]
    struct PlainCat {
        id: Option<i32>,
        #[column(name = "ownerId")]
        owner_id: Option<i32>,
    }
    let from = define(plain_cats).foreign_key(
        plain_cats.owner_id,
        References::to(owners.id).name("fk_old"),
    );
    let to = define(cats_plus_two).foreign_key(
        cats_plus_two.owner_id,
        References::to(owners.id).name("fk_new"),
    );

    assert_eq!(
        migrate(
            &Schema::new().table(owners).table(from),
            &Schema::new().table(owners).table(to),
        )
        .await,
        [
            r#"ALTER TABLE "cats" DROP CONSTRAINT "fk_old";"#,
            DROP_OWNER_ID,
            ADD_OWNER_ID,
            r#"ALTER TABLE "cats" ADD CONSTRAINT "fk_new" FOREIGN KEY ("ownerId") REFERENCES "owners"("id");"#,
        ]
    );
}

#[derive(Table)]
#[table(name = "owners", ident = owners_plus_one)]
struct OwnerPlusOne {
    id: Option<i32>,
    #[column(generated = sql!("\"id\" + 1"))]
    code: Option<i32>,
}

#[derive(Table)]
#[table(name = "owners", ident = owners_plus_two)]
struct OwnerPlusTwo {
    id: Option<i32>,
    #[column(generated = sql!("\"id\" + 2"))]
    code: Option<i32>,
}

#[derive(Table)]
#[table(name = "cats", ident = cats_with_owner_code)]
struct CatWithOwnerCode {
    #[column(name = "ownerCode")]
    owner_code: Option<i32>,
}

const DROP_CODE: &str = r#"ALTER TABLE "owners" DROP COLUMN "code";"#;
const ADD_CODE: &str =
    r#"ALTER TABLE "owners" ADD COLUMN "code" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#;
const ADD_CODE_KEY: &str =
    r#"ALTER TABLE "owners" ADD CONSTRAINT "owners_code_key" UNIQUE("code");"#;
const ADD_OWNER_CODE_KEY: &str = r#"ALTER TABLE "cats" ADD CONSTRAINT "cats_ownerCode_owners_code_fkey" FOREIGN KEY ("ownerCode") REFERENCES "owners"("code");"#;

// drizzle-kit/tests/postgres/pg-generated.test.ts:595
#[tokio::test]
async fn a_new_expression_with_a_foreign_key_from_a_new_table_creates_the_foreign_key_one_time() {
    let from = define(owners_plus_one).unique(owners_plus_one.code);
    let to = define(owners_plus_two).unique(owners_plus_two.code);
    let new_cats = define(cats_with_owner_code)
        .foreign_key(cats_with_owner_code.owner_code, owners_plus_two.code);

    assert_eq!(
        migrate(
            &Schema::new().table(from),
            &Schema::new().table(to).table(new_cats),
        )
        .await,
        [
            "CREATE TABLE \"cats\" (\n\t\"ownerCode\" integer\n);\n",
            DROP_CODE,
            ADD_CODE,
            ADD_CODE_KEY,
            ADD_OWNER_CODE_KEY,
        ]
    );
}

#[derive(Table)]
#[table(name = "cats", ident = two_plus_one)]
struct TwoPlusOne {
    id: Option<i32>,
    #[column(generated = sql!("\"id\" + 1"))]
    a: Option<i32>,
    #[column(generated = sql!("\"id\" + 1"))]
    b: Option<i32>,
}

#[derive(Table)]
#[table(name = "cats", ident = two_plus_two)]
struct TwoPlusTwo {
    id: Option<i32>,
    #[column(generated = sql!("\"id\" + 2"))]
    a: Option<i32>,
    #[column(generated = sql!("\"id\" + 2"))]
    b: Option<i32>,
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:612
#[tokio::test]
async fn a_new_expression_of_two_columns_of_one_foreign_key_drops_and_creates_the_foreign_key_one_time()
 {
    #[derive(Table)]
    #[table(name = "owners")]
    struct Owner {
        a: Option<i32>,
        b: Option<i32>,
    }
    let owners_with_key = || define(owners).unique((owners.a, owners.b));
    let references = || References::to((owners.a, owners.b)).name("cats_owner_fkey");
    let from = define(two_plus_one).foreign_key((two_plus_one.a, two_plus_one.b), references());
    let to = define(two_plus_two).foreign_key((two_plus_two.a, two_plus_two.b), references());

    assert_eq!(
        migrate(
            &Schema::new().table(owners_with_key()).table(from),
            &Schema::new().table(owners_with_key()).table(to),
        )
        .await,
        [
            r#"ALTER TABLE "cats" DROP CONSTRAINT "cats_owner_fkey";"#,
            r#"ALTER TABLE "cats" DROP COLUMN "a";"#,
            r#"ALTER TABLE "cats" DROP COLUMN "b";"#,
            r#"ALTER TABLE "cats" ADD COLUMN "a" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#,
            r#"ALTER TABLE "cats" ADD COLUMN "b" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#,
            r#"ALTER TABLE "cats" ADD CONSTRAINT "cats_owner_fkey" FOREIGN KEY ("a","b") REFERENCES "owners"("a","b");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:633
#[tokio::test]
async fn a_new_expression_with_a_foreign_key_to_itself_drops_and_creates_the_foreign_key_one_time()
{
    let from = define(owners_plus_one)
        .unique(owners_plus_one.code)
        .foreign_key(
            owners_plus_one.code,
            References::to(owners_plus_one.code).name("owners_code_fkey"),
        );
    let to = define(owners_plus_two)
        .unique(owners_plus_two.code)
        .foreign_key(
            owners_plus_two.code,
            References::to(owners_plus_two.code).name("owners_code_fkey"),
        );

    assert_eq!(
        change(from, to).await,
        [
            r#"ALTER TABLE "owners" DROP CONSTRAINT "owners_code_fkey";"#,
            DROP_CODE,
            ADD_CODE,
            ADD_CODE_KEY,
            r#"ALTER TABLE "owners" ADD CONSTRAINT "owners_code_fkey" FOREIGN KEY ("code") REFERENCES "owners"("code");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:652
#[tokio::test]
async fn a_new_expression_with_a_dropped_foreign_key_drops_the_foreign_key_one_time() {
    let from = define(cats_plus_one).foreign_key(cats_plus_one.owner_id, owners.id);

    assert_eq!(
        migrate(
            &Schema::new().table(owners).table(from),
            &Schema::new().table(owners).table(cats_plus_two),
        )
        .await,
        [DROP_OWNER_KEY, DROP_OWNER_ID, ADD_OWNER_ID]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:672
#[tokio::test]
async fn a_new_expression_with_a_new_action_of_its_foreign_key_writes_sql_that_runs() {
    let from = define(cats_plus_one).foreign_key(cats_plus_one.owner_id, owners.id);
    let to = define(cats_plus_two).foreign_key(
        cats_plus_two.owner_id,
        References::to(owners.id).on_delete(ReferentialAction::Cascade),
    );

    assert_eq!(
        migrate(
            &Schema::new().table(owners).table(from),
            &Schema::new().table(owners).table(to),
        )
        .await,
        [
            DROP_OWNER_KEY,
            DROP_OWNER_ID,
            ADD_OWNER_ID,
            r#"ALTER TABLE "cats" ADD CONSTRAINT "cats_ownerId_owners_id_fkey" FOREIGN KEY ("ownerId") REFERENCES "owners"("id") ON DELETE CASCADE;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:692
#[tokio::test]
async fn a_new_expression_keeps_a_foreign_key_that_references_the_column() {
    let old_owners = define(owners_plus_one).unique(owners_plus_one.code);
    let new_owners = define(owners_plus_two).unique(owners_plus_two.code);
    let old_cats = define(cats_with_owner_code)
        .foreign_key(cats_with_owner_code.owner_code, owners_plus_one.code);
    let new_cats = define(cats_with_owner_code)
        .foreign_key(cats_with_owner_code.owner_code, owners_plus_two.code);

    assert_eq!(
        migrate(
            &Schema::new().table(old_owners).table(old_cats),
            &Schema::new().table(new_owners).table(new_cats),
        )
        .await,
        [
            r#"ALTER TABLE "cats" DROP CONSTRAINT "cats_ownerCode_owners_code_fkey";"#,
            DROP_CODE,
            ADD_CODE,
            ADD_CODE_KEY,
            ADD_OWNER_CODE_KEY,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:711
#[tokio::test]
async fn a_new_expression_of_two_columns_keeps_the_unique_constraint_and_the_foreign_key_that_references_them()
 {
    #[derive(Table)]
    #[table(name = "dogs")]
    struct Dog {
        a: Option<i32>,
        b: Option<i32>,
    }
    let old_cats = define(two_plus_one)
        .unique(UniqueConstraint::on((two_plus_one.a, two_plus_one.b)).name("cats_a_b_key"));
    let new_cats = define(two_plus_two)
        .unique(UniqueConstraint::on((two_plus_two.a, two_plus_two.b)).name("cats_a_b_key"));
    let old_dogs = define(dogs).foreign_key(
        (dogs.a, dogs.b),
        References::to((two_plus_one.a, two_plus_one.b)).name("dogs_cat_fkey"),
    );
    let new_dogs = define(dogs).foreign_key(
        (dogs.a, dogs.b),
        References::to((two_plus_two.a, two_plus_two.b)).name("dogs_cat_fkey"),
    );

    assert_eq!(
        migrate(
            &Schema::new().table(old_cats).table(old_dogs),
            &Schema::new().table(new_cats).table(new_dogs),
        )
        .await,
        [
            r#"ALTER TABLE "dogs" DROP CONSTRAINT "dogs_cat_fkey";"#,
            r#"ALTER TABLE "cats" DROP COLUMN "a";"#,
            r#"ALTER TABLE "cats" DROP COLUMN "b";"#,
            r#"ALTER TABLE "cats" ADD COLUMN "a" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#,
            r#"ALTER TABLE "cats" ADD COLUMN "b" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#,
            r#"ALTER TABLE "cats" ADD CONSTRAINT "cats_a_b_key" UNIQUE("a","b");"#,
            r#"ALTER TABLE "dogs" ADD CONSTRAINT "dogs_cat_fkey" FOREIGN KEY ("a","b") REFERENCES "cats"("a","b");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:738
#[tokio::test]
async fn a_new_expression_with_a_new_unique_constraint_adds_the_constraint_one_time() {
    let to = define(owners_plus_two).unique(owners_plus_two.code);

    assert_eq!(
        change(owners_plus_one, to).await,
        [DROP_CODE, ADD_CODE, ADD_CODE_KEY]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:751
#[tokio::test]
async fn a_new_expression_with_a_new_index_creates_the_index_one_time() {
    let to = define(owners_plus_two).index(Index::on(owners_plus_two.code).name("owners_code_idx"));

    assert_eq!(
        change(owners_plus_one, to).await,
        [
            DROP_CODE,
            ADD_CODE,
            r#"CREATE INDEX "owners_code_idx" ON "owners" ("code");"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:766
#[tokio::test]
async fn a_new_expression_of_two_columns_of_one_index_creates_the_index_one_time() {
    let from = define(two_plus_one)
        .index(Index::on((two_plus_one.a, two_plus_one.b)).name("cats_a_b_idx"));
    let to = define(two_plus_two)
        .index(Index::on((two_plus_two.a, two_plus_two.b)).name("cats_a_b_idx"));

    assert_eq!(
        change(from, to).await,
        [
            r#"ALTER TABLE "cats" DROP COLUMN "a";"#,
            r#"ALTER TABLE "cats" DROP COLUMN "b";"#,
            r#"ALTER TABLE "cats" ADD COLUMN "a" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#,
            r#"ALTER TABLE "cats" ADD COLUMN "b" integer GENERATED ALWAYS AS ("id" + 2) STORED;"#,
            r#"CREATE INDEX "cats_a_b_idx" ON "cats" ("a","b");"#,
        ]
    );
}

#[derive(Table)]
#[table(name = "users", ident = users_with_tags)]
struct UserWithTags {
    name: Option<String>,
    #[column(generated = sql!("ARRAY[\"name\"]"))]
    tags: Option<Vec<String>>,
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:787, the first case
// Drizzle writes `SET DATA TYPE text[][]`. See `a_new_type_computes_the_values_again` in
// `generated_columns.rs`.
#[tokio::test]
async fn a_generated_array_column_that_gets_a_second_dimension() {
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        name: Option<String>,
        #[column(generated = sql!("ARRAY[\"name\"]"))]
        tags: Option<Vec<Vec<String>>>,
    }

    assert_eq!(
        change(users_with_tags, users).await,
        [
            r#"ALTER TABLE "users" DROP COLUMN "tags";"#,
            r#"ALTER TABLE "users" ADD COLUMN "tags" text[][] GENERATED ALWAYS AS (ARRAY["name"]) STORED;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-generated.test.ts:787, the second case
#[tokio::test]
async fn a_generated_column_that_becomes_a_plain_column_of_another_type() {
    #[derive(Table)]
    #[table(name = "users", ident = old_users)]
    struct OldUser {
        name: Option<String>,
        #[column(generated = sql!("\"name\""))]
        tags: Option<String>,
    }
    #[derive(Table)]
    #[table(name = "users")]
    struct User {
        name: Option<String>,
        #[column(sql_type = "varchar")]
        tags: Option<String>,
    }

    assert_eq!(
        change(old_users, users).await,
        [
            r#"ALTER TABLE "users" ALTER COLUMN "tags" DROP EXPRESSION;"#,
            r#"ALTER TABLE "users" ALTER COLUMN "tags" SET DATA TYPE varchar USING "tags"::varchar;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:946
#[tokio::test]
async fn add_generated_column() {
    assert_eq!(
        change(users_without_gen_name, users_with_name_as_gen_name).await,
        [
            r#"ALTER TABLE "users" ADD COLUMN "gen_name" text GENERATED ALWAYS AS ("users"."name") STORED;"#
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:976
#[tokio::test]
async fn add_generated_constraint_to_a_nullable_column() {
    assert_eq!(
        change(users_with_plain_gen_name, users_with_name_as_gen_name).await,
        [
            r#"ALTER TABLE "users" DROP COLUMN "gen_name";"#,
            r#"ALTER TABLE "users" ADD COLUMN "gen_name" text GENERATED ALWAYS AS ("users"."name") STORED;"#,
        ]
    );
}

// drizzle-kit/tests/postgres/pg-columns.test.ts:1008
#[tokio::test]
async fn drop_generated_constraint_from_a_column() {
    assert_eq!(
        change(users_with_name_as_gen_name, users_with_plain_gen_name).await,
        [r#"ALTER TABLE "users" ALTER COLUMN "gen_name" DROP EXPRESSION;"#]
    );
}

// drizzle-kit/tests/postgres/pg-tables.test.ts:1305
#[tokio::test]
async fn create_table_with_generated_column() {
    assert_eq!(
        create(&Schema::new().table(users)).await,
        [
            "CREATE TABLE \"users\" (\n\t\"id\" integer,\n\t\"id2\" integer,\n\t\"name\" text,\n\t\"gen_name\" text GENERATED ALWAYS AS (\"users\".\"name\" || 'hello') STORED\n);\n"
        ]
    );
}
