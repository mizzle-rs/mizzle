//! Views where Drizzle has no test or does something else: their place in the snapshot,
//! mistakes, and what a view needs when the tables under it change.

#![expect(
    dead_code,
    reason = "nothing reads the rows of a view here, only its columns are used"
)]

mod common;
mod migration;
mod migrations_folder;

use common::{entries, error_of, field_of_entries};
use migration::{create, migrate, migrate_rows, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{MaterializedView, Schema, Sequence, View};
use mizzle_kit::Rename;
use serde_json::{Value as Json, json};

const NOTHING: [&str; 0] = [];

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    name: String,
    age: i32,
}

/// `users` after the migration: `age` has another type.
#[derive(Table)]
#[table(name = "users", ident = users_with_long_age)]
struct UserWithLongAge {
    id: i32,
    name: String,
    age: i64,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_email)]
struct UserWithEmail {
    id: i32,
    name: String,
    age: i32,
    email: Option<String>,
}

#[derive(Table)]
#[table(view, name = "names")]
struct Name {
    id: i32,
    name: String,
}

#[derive(Table)]
#[table(view, name = "adults")]
struct Adult {
    id: i32,
}

#[derive(Table)]
#[table(view, name = "adult_names")]
struct AdultName {
    name: String,
}

fn names_of_users() -> View {
    View::new(names, select((users.id, users.name)).from(users))
}

fn adults_of_users() -> Select<UserTable, (), (mizzle::Column<UserTable, i32>,)> {
    select((users.id,)).from(users).where_(gte(users.age, 18))
}

fn with_users() -> Schema {
    Schema::new().table(users)
}

// The fields are those of drizzle-kit/src/dialects/postgres/ddl.ts.
#[test]
fn the_snapshot_has_the_query() {
    #[derive(Table)]
    #[table(view, schema = "reports", name = "adults", ident = reported_adults)]
    struct ReportedAdult {
        id: i32,
    }

    let schema = with_users()
        .view(names_of_users())
        .view(MaterializedView::new(reported_adults, adults_of_users()));
    let view = |schema: &str, name: &str, definition: &str, materialized: bool| {
        json!({
            "entityType": "views",
            "schema": schema,
            "name": name,
            "definition": definition,
            "with": null,
            "withNoData": null,
            "using": null,
            "tablespace": null,
            "materialized": materialized,
        })
    };
    assert_eq!(
        entries(&schema, "views"),
        [
            view(
                "public",
                "names",
                r#"select "id", "name" from "users""#,
                false
            ),
            view(
                "reports",
                "adults",
                r#"select "id" from "users" where "users"."age" >= 18"#,
                true
            ),
        ]
    );
    assert_eq!(field_of_entries(&schema, "schemas", "name"), ["reports"]);
}

#[test]
fn a_view_with_the_name_of_a_table_is_refused() {
    #[derive(Table)]
    #[table(view, name = "users", ident = users_view)]
    struct UserView {
        id: i32,
    }

    // The order of the calls makes no difference.
    let schema = Schema::new()
        .view(View::new(users_view, sql!("select 1 as id")))
        .table(users);
    assert_eq!(
        error_of(&schema),
        "the schema cannot be migrated:\n\
         - view `public.users` has the name of another view or table of the schema"
    );
}

#[test]
fn a_view_whose_query_names_other_columns_is_refused() {
    #[derive(Table)]
    #[table(view, name = "people")]
    struct Person {
        user_id: i32,
        name: String,
    }

    let query = select((users.id, users.name)).from(users);
    let error = error_of(&with_users().view(View::new(people, query)));
    assert!(error.contains("view `public.people`"), "{error}");
    assert!(error.contains("`user_id`, `name`"), "{error}");
    assert!(error.contains("`id`, `name`"), "{error}");

    let named = select((users.id.as_("user_id"), users.name)).from(users);
    let schema = with_users().view(View::new(people, named));
    assert_eq!(entries(&schema, "views").len(), 1);
}

// Postgres refuses the new type of a column that a view uses.
#[tokio::test]
async fn a_view_is_created_again_when_its_column_gets_another_type() {
    let with_quotes = || {
        let query = sql!("select \"id\" from \"users\" where \"age\" > 17");
        View::new(adults, query)
    };
    let without_quotes = || View::new(adults, sql!("select id from users where age > 17"));
    let views: [fn() -> View; 2] = [with_quotes, without_quotes];
    for view in views {
        let from = with_users().view(view());
        let to = Schema::new().table(users_with_long_age).view(view());
        let statements = migrate(&from, &to).await;
        assert_eq!(statements.len(), 3, "{statements:?}");
        assert_eq!(statements[0], "DROP VIEW \"adults\";");
        assert_eq!(
            statements[1],
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint;"
        );
        assert!(statements[2].starts_with("CREATE VIEW \"adults\" AS (select "));
    }
}

#[tokio::test]
async fn a_view_stays_when_another_column_of_its_table_changes() {
    let from = with_users().view(names_of_users());
    let to = Schema::new()
        .table(users_with_long_age)
        .view(names_of_users());
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER TABLE \"users\" ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint;"]
    );
    let to = Schema::new().table(users_with_email).view(names_of_users());
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER TABLE \"users\" ADD COLUMN \"email\" text;"]
    );
}

// A text in the query is not the name of a column.
#[tokio::test]
async fn a_view_stays_when_only_a_text_of_it_names_the_column() {
    let from = with_users().view(View::new(
        names,
        sql!("select id, name from users where name <> 'age'"),
    ));
    let to = Schema::new().table(users_with_long_age).view(View::new(
        names,
        sql!("select id, name from users where name <> 'age'"),
    ));
    assert_eq!(migrate(&from, &to).await.len(), 1);
}

#[tokio::test]
async fn a_view_is_created_again_when_its_enum_is_replaced() {
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum OldStatus {
        Placed,
        Paid,
        Sent,
    }
    #[derive(Clone, IntoValue, FromValue)]
    #[pg_enum(name = "status")]
    enum Status {
        Placed,
        Paid,
    }
    #[derive(Table)]
    #[table(name = "orders", ident = old_orders)]
    struct OldOrder {
        id: i32,
        status: OldStatus,
    }
    #[derive(Table)]
    #[table(name = "orders")]
    struct Order {
        id: i32,
        status: Status,
    }
    #[derive(Table)]
    #[table(view, name = "paid_orders")]
    struct PaidOrder {
        id: i32,
    }

    let old_query = select((old_orders.id,))
        .from(old_orders)
        .where_(eq(old_orders.status, OldStatus::Paid));
    let query = select((orders.id,))
        .from(orders)
        .where_(eq(orders.status, Status::Paid));
    let from = Schema::new()
        .table(old_orders)
        .view(View::new(paid_orders, old_query));
    let to = Schema::new()
        .table(orders)
        .view(View::new(paid_orders, query));
    let statements = migrate(&from, &to).await;
    assert_eq!(statements[0], "DROP VIEW \"paid_orders\";");
    assert_eq!(
        statements[statements.len() - 1],
        "CREATE VIEW \"paid_orders\" AS (select \"id\" from \"orders\" where \"orders\".\"status\" = 'paid');"
    );
}

#[tokio::test]
async fn a_view_is_created_again_when_its_generated_column_is() {
    #[derive(Table)]
    #[table(name = "lines", ident = old_lines)]
    struct OldLine {
        price: i32,
        #[column(generated = sql!("{} * 2", old_lines.price))]
        total: i32,
    }
    #[derive(Table)]
    #[table(name = "lines")]
    struct Line {
        price: i32,
        #[column(generated = sql!("{} * 3", lines.price))]
        total: i32,
    }
    #[derive(Table)]
    #[table(view, name = "totals")]
    struct Total {
        total: i32,
    }

    let query = || sql!("select total from lines");
    let from = Schema::new()
        .table(old_lines)
        .view(View::new(totals, query()));
    let to = Schema::new().table(lines).view(View::new(totals, query()));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"totals\";",
            "ALTER TABLE \"lines\" DROP COLUMN \"total\";",
            "ALTER TABLE \"lines\" ADD COLUMN \"total\" integer GENERATED ALWAYS AS (\"lines\".\"price\" * 3) STORED NOT NULL;",
            "CREATE VIEW \"totals\" AS (select total from lines);",
        ]
    );
}

#[derive(Table)]
#[table(view, name = "everyone")]
struct Everyone {
    id: i32,
    name: String,
    age: i32,
}

#[derive(Table)]
#[table(view, name = "everyone", ident = everyone_with_email)]
struct EveryoneWithEmail {
    id: i32,
    name: String,
    age: i32,
    email: Option<String>,
}

// Postgres writes out the `*` when it creates the view.
#[tokio::test]
async fn a_view_with_a_star_gets_a_new_column() {
    let every_user = || sql!("select * from {}", users);
    let from = with_users().view(View::new(everyone, every_user()));
    let to = Schema::new()
        .table(users_with_email)
        .view(View::new(everyone_with_email, every_user()));
    let insert = "insert into users values (1, 'Ada', 36)";
    let find = "select email is null from everyone";
    let (statements, rows) = migrate_rows(&from, &to, insert, find).await;
    assert_eq!(
        statements,
        [
            "DROP VIEW \"everyone\";",
            "ALTER TABLE \"users\" ADD COLUMN \"email\" text;",
            "CREATE VIEW \"everyone\" AS (select * from \"users\");",
        ]
    );
    assert_eq!(rows, ["t"]);
}

// The query does not name the column, but Postgres refuses both migrations while it exists.
#[tokio::test]
async fn a_view_with_a_star_does_not_block_a_change_of_a_column() {
    #[derive(Table)]
    #[table(view, name = "everyone", ident = everyone_with_long_age)]
    struct EveryoneWithLongAge {
        id: i32,
        name: String,
        age: i64,
    }
    #[derive(Table)]
    #[table(name = "users", ident = users_without_age)]
    struct UserWithoutAge {
        id: i32,
        name: String,
    }
    #[derive(Table)]
    #[table(view, name = "everyone", ident = everyone_without_age)]
    struct EveryoneWithoutAge {
        id: i32,
        name: String,
    }

    let every_user = || sql!("select * from {}", users);
    let from = with_users().view(View::new(everyone, every_user()));
    let new_type = Schema::new()
        .table(users_with_long_age)
        .view(View::new(everyone_with_long_age, every_user()));
    let removed = Schema::new()
        .table(users_without_age)
        .view(View::new(everyone_without_age, every_user()));
    for (to, change) in [
        (
            new_type,
            "ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint",
        ),
        (removed, "DROP COLUMN \"age\""),
    ] {
        assert_eq!(
            migrate(&from, &to).await,
            [
                "DROP VIEW \"everyone\";".to_owned(),
                format!("ALTER TABLE \"users\" {change};"),
                "CREATE VIEW \"everyone\" AS (select * from \"users\");".to_owned(),
            ]
        );
    }
}

#[tokio::test]
async fn a_view_of_another_table_stays() {
    #[derive(Table)]
    #[table(name = "pets")]
    struct Pet {
        id: i32,
        age: i32,
    }
    #[derive(Table)]
    #[table(view, name = "old_pets")]
    struct OldPet {
        id: i32,
        age: i32,
    }
    #[derive(Table)]
    #[table(view, name = "every_pet")]
    struct EveryPet {
        id: i32,
        age: i32,
    }

    // Both tables have a column `age`, and only the one of `users` changes.
    let with_pets = |schema: Schema| {
        let old = select(()).from(pets).where_(gt(pets.age, 10));
        schema
            .table(pets)
            .view(View::new(old_pets, old))
            .view(View::new(every_pet, sql!("select * from {}", pets)))
    };
    let from = with_pets(with_users());
    let new_type = with_pets(Schema::new().table(users_with_long_age));
    let new_column = with_pets(Schema::new().table(users_with_email));
    assert_eq!(migrate(&from, &new_type).await.len(), 1);
    assert_eq!(migrate(&from, &new_column).await.len(), 1);
}

#[tokio::test]
async fn a_view_that_counts_rows_stays_when_a_column_is_added() {
    #[derive(Table)]
    #[table(view, name = "user_count")]
    struct UserCount {
        users: i64,
    }

    let user_counts = || View::new(user_count, select((count(),)).from(users));
    let from = with_users().view(user_counts());
    let to = Schema::new().table(users_with_email).view(user_counts());
    assert_eq!(
        migrate(&from, &to).await,
        ["ALTER TABLE \"users\" ADD COLUMN \"email\" text;"]
    );
}

#[derive(Table)]
#[table(name = "users", ident = users_with_full_name)]
struct UserWithFullName {
    id: i32,
    full_name: String,
    age: i32,
}

// Postgres keeps the old name in the view.
#[tokio::test]
async fn a_view_with_a_star_gets_the_new_name_of_a_column() {
    #[derive(Table)]
    #[table(view, name = "everyone", ident = everyone_with_full_name)]
    struct EveryoneWithFullName {
        id: i32,
        full_name: String,
        age: i32,
    }

    let every_user = || sql!("select * from {}", users);
    let from = with_users().view(View::new(everyone, every_user()));
    let to = Schema::new()
        .table(users_with_full_name)
        .view(View::new(everyone_with_full_name, every_user()));
    let renames = [Rename::column("public.users.name", "full_name")];
    assert_eq!(
        migrate_with_renames(&from, &to, &renames).await,
        [
            "DROP VIEW \"everyone\";",
            "ALTER TABLE \"users\" RENAME COLUMN \"name\" TO \"full_name\";",
            "CREATE VIEW \"everyone\" AS (select * from \"users\");",
        ]
    );
}

// Postgres does not drop the table while `adult_names` reads it.
#[tokio::test]
async fn a_view_is_created_again_when_its_table_becomes_a_view() {
    #[derive(Table)]
    #[table(name = "adults", ident = adults_table)]
    struct AdultRow {
        id: i32,
    }

    let name_adults = || sql!("select name from users join adults using (id)");
    let from = with_users()
        .table(adults_table)
        .view(View::new(adult_names, name_adults()));
    let to = with_users()
        .view(View::new(adult_names, name_adults()))
        .view(View::new(adults, adults_of_users()));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"adult_names\";",
            "DROP TABLE \"adults\";",
            "CREATE VIEW \"adults\" AS (select \"id\" from \"users\" where \"users\".\"age\" >= 18);",
            "CREATE VIEW \"adult_names\" AS (select name from users join adults using (id));",
        ]
    );
}

#[tokio::test]
async fn views_that_read_a_view_are_created_again_with_it() {
    #[derive(Table)]
    #[table(view, name = "adult_count")]
    struct AdultCount {
        adults: i64,
    }

    // `adult_count` has the name `adults` too, as a column that it returns.
    let schema = |the_table: Schema| {
        let count_adults = select((count(),)).from(adult_names);
        let name_adults = sql!("select name from users join adults using (id)");
        the_table
            .view(View::new(adult_count, count_adults))
            .view(MaterializedView::new(adult_names, name_adults))
            .view(View::new(adults, adults_of_users()))
            .view(names_of_users())
    };
    let from = schema(with_users());
    let to = schema(Schema::new().table(users_with_long_age));
    assert_eq!(
        migrate(&from, &to).await,
        [
            "DROP VIEW \"adult_count\";",
            "DROP MATERIALIZED VIEW \"adult_names\";",
            "DROP VIEW \"adults\";",
            "ALTER TABLE \"users\" ALTER COLUMN \"age\" SET DATA TYPE bigint USING \"age\"::bigint;",
            "CREATE VIEW \"adults\" AS (select \"id\" from \"users\" where \"users\".\"age\" >= 18);",
            "CREATE MATERIALIZED VIEW \"adult_names\" AS (select name from users join adults using (id));",
            "CREATE VIEW \"adult_count\" AS (select count(*) as \"adults\" from \"adult_names\");",
        ]
    );
}

// `age` is a column in the first view and the name of the second one, which reads the first.
#[tokio::test]
async fn views_that_seem_to_read_each_other_keep_the_order_of_the_schema() {
    #[derive(Table)]
    #[table(view, name = "age")]
    struct Age {
        id: i32,
    }

    let schema = with_users()
        .view(View::new(adults, adults_of_users()))
        .view(View::new(age, select(()).from(adults)));
    let statements = create(&schema).await;
    assert!(statements[1].starts_with("CREATE VIEW \"adults\""));
    assert!(statements[2].starts_with("CREATE VIEW \"age\""));
    assert_eq!(
        migrate(&schema, &with_users()).await,
        ["DROP VIEW \"age\";", "DROP VIEW \"adults\";"]
    );
}

#[tokio::test]
async fn a_view_and_a_table_can_take_the_name_of_each_other() {
    #[derive(Table)]
    #[table(name = "adults", ident = adults_table)]
    struct AdultRow {
        id: i32,
    }

    let with_view = with_users().view(View::new(adults, adults_of_users()));
    let with_table = with_users().table(adults_table);
    let create_view =
        "CREATE VIEW \"adults\" AS (select \"id\" from \"users\" where \"users\".\"age\" >= 18);";
    let create_table = "CREATE TABLE \"adults\" (\n\t\"id\" integer NOT NULL\n);\n";
    assert_eq!(
        migrate(&with_view, &with_table).await,
        ["DROP VIEW \"adults\";", create_table]
    );
    assert_eq!(
        migrate(&with_table, &with_view).await,
        ["DROP TABLE \"adults\";", create_view]
    );
}

#[tokio::test]
async fn a_view_moves_with_its_renamed_schema() {
    #[derive(Table)]
    #[table(view, schema = "old", name = "adults", ident = old_adults)]
    struct OldAdult {
        id: i32,
    }
    #[derive(Table)]
    #[table(view, schema = "new", name = "adults", ident = new_adults)]
    struct NewAdult {
        id: i32,
    }

    let from = Schema::new().view(View::new(old_adults, sql!("select 1 as id")));
    let to = Schema::new().view(View::new(new_adults, sql!("select 1 as id")));
    assert_eq!(
        migrate_with_renames(&from, &to, &[Rename::schema("old", "new")]).await,
        ["ALTER SCHEMA \"old\" RENAME TO \"new\";\n"]
    );
}

#[tokio::test]
async fn a_view_that_becomes_materialized_is_created_again() {
    let plain = with_users().view(View::new(adults, adults_of_users()));
    let materialized = with_users().view(MaterializedView::new(adults, adults_of_users()));
    let query = "AS (select \"id\" from \"users\" where \"users\".\"age\" >= 18);";
    assert_eq!(
        migrate(&plain, &materialized).await,
        [
            "DROP VIEW \"adults\";".to_owned(),
            format!("CREATE MATERIALIZED VIEW \"adults\" {query}"),
        ]
    );
    assert_eq!(
        migrate(&materialized, &plain).await,
        [
            "DROP MATERIALIZED VIEW \"adults\";".to_owned(),
            format!("CREATE VIEW \"adults\" {query}"),
        ]
    );
}

#[test]
fn generate_reads_a_view_back_and_check_sees_its_change() {
    let folder = Folder::new("generate_reads_a_view_back_and_check_sees_its_change");
    let schema = with_users().view(View::new(adults, adults_of_users()));
    folder.generate(&schema, "first");
    assert_eq!(
        folder.run(&schema, &["generate", "--name", "same"]).ok(),
        folder.run(&schema, &["generate", "--name", "again"]).ok()
    );
    assert_eq!(folder.migrations().len(), 1);
    assert!(folder.run(&schema, &["check"]).is_ok());

    let older = select((users.id,)).from(users).where_(gte(users.age, 21));
    let changed = with_users().view(View::new(adults, older));
    let error = folder.run(&changed, &["check"]).err().unwrap_or_default();
    assert!(error.contains("view `public.adults` is changed"), "{error}");

    // No question about lost data: a view has no data of its own.
    let second = folder.generate(&with_users(), "second");
    assert!(folder.sql(&second).contains("DROP VIEW \"adults\";"));
    let ddl = &folder.snapshot(&second)["ddl"];
    let is_view = |entry: &Json| entry["entityType"] == "views";
    assert!(!ddl.as_array().is_some_and(|ddl| ddl.iter().any(is_view)));
}

// Every view is dropped before anything new is created.
#[test]
fn a_new_sequence_can_have_the_name_of_a_removed_view() {
    let folder = Folder::new("a_new_sequence_can_have_the_name_of_a_removed_view");
    let with_view = with_users().view(View::new(adults, adults_of_users()));
    folder.generate(&with_view, "first");
    let to = with_users().sequence(Sequence::new("adults"));
    let second = folder.generate(&to, "second");
    let sql = folder.sql(&second);
    assert!(sql.find("DROP VIEW") < sql.find("CREATE SEQUENCE"), "{sql}");
}

#[tokio::test]
async fn an_existing_view_is_never_created_or_dropped() {
    let query = || View::new(adults, adults_of_users());
    let listed = with_users().view(query());
    assert_eq!(migrate(&with_users(), &with_users()).await, NOTHING);
    assert_eq!(migrate(&listed, &listed).await, NOTHING);
}
