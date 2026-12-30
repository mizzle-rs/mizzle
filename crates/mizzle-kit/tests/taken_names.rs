//! `generate` refuses a new primary key or unique constraint whose name is taken. Postgres
//! would create it as `users_pkey1` without an error, and the snapshot would be wrong.
//! Drizzle writes such a migration.

mod migration;
mod migrations_folder;

use migration::{History, create, migrate, migrate_rows, migrate_with_renames};
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Index, Schema, Sequence, UniqueConstraint, View, define};
use mizzle_kit::Rename;

#[derive(Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_without_key)]
struct UserWithoutKey {
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(name = "accounts")]
struct Account {
    #[column(primary_key)]
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(schema = "crm", name = "accounts", ident = crm_accounts)]
struct CrmAccount {
    #[column(primary_key)]
    id: i32,
    email: String,
}

const USERS_BECOME_ACCOUNTS: [&str; 4] = ["--rename", "table", "public.users", "accounts"];

/// A folder in which `users` became `accounts`, whose key is still `users_pkey`.
#[expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]
fn folder_with_renamed_users(test: &str) -> Folder {
    let folder = Folder::new(test);
    folder.generate(&Schema::new().table(users), "create_users");
    let renamed = Schema::new().table(accounts);
    folder
        .generate_next(&renamed, &USERS_BECOME_ACCOUNTS)
        .unwrap();
    folder
}

#[expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]
fn assert_refused(folder: &Folder, schema: &Schema, args: &[&str], conflict: &str) {
    let migrations = folder.migrations();
    let error = folder.generate_next(schema, args).unwrap_err();
    assert!(error.contains(conflict), "{error}");
    assert_eq!(folder.migrations(), migrations);
}

const KEY_OF_ACCOUNTS_IS_IN_THE_WAY: &str = "\n- primary key `public.users.users_pkey`: \
     primary key `public.accounts.users_pkey` has this name";

#[test]
fn a_new_table_cannot_take_the_names_that_a_renamed_table_kept() {
    let folder = Folder::new("a_new_table_cannot_take_the_names");
    let first = Schema::new().table(define(users).unique(users.email));
    folder.generate(&first, "create_users");
    let renamed = Schema::new().table(define(accounts).unique(accounts.email));
    folder
        .generate_next(&renamed, &USERS_BECOME_ACCOUNTS)
        .unwrap();
    let migrations = folder.migrations();

    let both = renamed.table(define(users).unique(users.email));
    assert_eq!(
        folder.generate_next(&both, &[]),
        Err(
            "a new name is taken, so nothing was written. Postgres would refuse it or choose one \
             that the migrations do not know. Use another name, or remove what has it in a \
             migration before:\n\
             - primary key `public.users.users_pkey`: \
             primary key `public.accounts.users_pkey` has this name. \
             Use `define(..).primary_key_name(\"..\")`\n\
             - unique constraint `public.users.users_email_key`: \
             unique constraint `public.accounts.users_email_key` has this name. \
             Use `UniqueConstraint::on(..).name(\"..\")`"
                .to_owned()
        )
    );
    assert_eq!(folder.migrations(), migrations);
}

#[tokio::test]
async fn a_new_table_with_names_of_its_own_is_created_beside_the_renamed_one() {
    let folder = folder_with_renamed_users("a_new_table_with_names_of_its_own");
    let new_users = define(users)
        .primary_key_name("users_pk")
        .unique(UniqueConstraint::on(users.email).name("users_email"));
    let both = Schema::new().table(accounts).table(new_users);
    folder.generate_next(&both, &[]).unwrap();

    let mut history = History::start(&Schema::new().table(users));
    let rename = Rename::table("public.users", "accounts");
    history.next(&Schema::new().table(accounts), &[rename]);
    assert_eq!(
        history.next(&both, &[]),
        ["CREATE TABLE \"users\" (\n\
             \t\"id\" integer,\n\
             \t\"email\" text NOT NULL CONSTRAINT \"users_email\" UNIQUE,\n\
             \tCONSTRAINT \"users_pk\" PRIMARY KEY(\"id\")\n\
             );\n"]
    );
    history.run().await;
}

// Written on the column, it would be a bare `PRIMARY KEY` too.
#[test]
fn the_default_name_written_out_is_refused_as_well() {
    let folder = folder_with_renamed_users("the_default_name_written_out");
    let new_users = define(users).primary_key_name("users_pkey");
    let both = Schema::new().table(accounts).table(new_users);
    assert_refused(&folder, &both, &[], KEY_OF_ACCOUNTS_IS_IN_THE_WAY);
}

// `create table` runs before anything is dropped.
#[test]
fn a_new_table_cannot_take_a_name_that_the_same_migration_frees() {
    let folder = folder_with_renamed_users("a_name_that_the_same_migration_frees");
    let only_users = Schema::new().table(users);
    let delete = ["--confirm-data-loss", "table", "public.accounts"];
    assert_refused(&folder, &only_users, &delete, KEY_OF_ACCOUNTS_IS_IN_THE_WAY);

    let new_name = define(accounts).primary_key_name("accounts_pk");
    let accounts_with_new_name = Schema::new().table(new_name);
    let both = accounts_with_new_name.clone().table(users);
    assert_refused(&folder, &both, &[], KEY_OF_ACCOUNTS_IS_IN_THE_WAY);

    // One after another they work.
    folder.generate_next(&accounts_with_new_name, &[]).unwrap();
    folder.generate_next(&both, &[]).unwrap();
}

// The table moves only after `create table`.
#[test]
fn a_new_table_cannot_take_a_name_that_moves_to_another_schema() {
    let folder = folder_with_renamed_users("a_name_that_moves_to_another_schema");
    let to = Schema::new().table(crm_accounts).table(users);
    let moves = ["--rename", "table", "public.accounts", "crm.accounts"];
    assert_refused(&folder, &to, &moves, KEY_OF_ACCOUNTS_IS_IN_THE_WAY);
}

// The schema gets its new name before `create table`.
#[test]
fn a_new_table_cannot_take_a_name_from_a_renamed_schema() {
    #[derive(Table)]
    #[table(schema = "sales", name = "accounts", ident = sales_accounts)]
    struct SalesAccount {
        #[column(primary_key)]
        id: i32,
        email: String,
    }
    #[derive(Table)]
    #[table(schema = "sales", name = "people", ident = sales_people)]
    struct SalesPerson {
        #[column(primary_key)]
        id: i32,
    }
    let folder = Folder::new("a_name_from_a_renamed_schema");
    let old_key = define(crm_accounts).primary_key_name("people_pkey");
    folder.generate(&Schema::new().table(old_key), "create_accounts");

    let new_key = define(sales_accounts).primary_key_name("accounts_pk");
    let to = Schema::new().table(new_key).table(sales_people);
    assert_refused(
        &folder,
        &to,
        &["--rename", "schema", "crm", "sales"],
        "primary key `sales.people.people_pkey`: \
         primary key `sales.accounts.people_pkey` has this name",
    );
}

#[test]
fn a_new_key_of_an_old_table_cannot_take_a_name() {
    let folder = folder_with_renamed_users("a_new_key_of_an_old_table");
    let without_key = Schema::new().table(accounts).table(users_without_key);
    folder.generate_next(&without_key, &[]).unwrap();

    let with_key = Schema::new().table(accounts).table(users);
    assert_refused(&folder, &with_key, &[], KEY_OF_ACCOUNTS_IS_IN_THE_WAY);
}

// Nothing is renamed: the names of the table and the column give the same text.
#[test]
fn two_new_tables_cannot_have_one_name_for_their_constraints() {
    #[derive(Table)]
    #[table(name = "order")]
    struct Order {
        line_id: i32,
    }
    #[derive(Table)]
    #[table(name = "order_line")]
    struct OrderLine {
        id: i32,
    }
    let folder = Folder::new("two_new_tables_cannot_have_one_name");
    folder.generate(&Schema::new().table(order), "create_order");

    let both = Schema::new()
        .table(define(order).unique(order.line_id))
        .table(define(order_line).unique(order_line.id));
    assert_refused(
        &folder,
        &both,
        &[],
        "unique constraint `public.order_line.order_line_id_key`: \
         unique constraint `public.order.order_line_id_key` has this name",
    );
}

#[test]
fn an_index_and_a_table_take_a_name_too() {
    #[derive(Table)]
    #[table(name = "users_pkey")]
    struct UserPkey {
        id: i32,
    }
    let folder = Folder::new("an_index_and_a_table_take_a_name");
    let index = Index::on(accounts.email).name("users_pkey");
    let with_index = Schema::new().table(define(accounts).index(index));
    folder.generate(&with_index, "create_accounts");
    assert_refused(
        &folder,
        &with_index.table(users),
        &[],
        "index `public.accounts.users_pkey` has this name",
    );

    let folder = Folder::new("a_table_takes_a_name");
    let with_table = Schema::new().table(users_pkey);
    folder.generate(&with_table, "create_users_pkey");
    assert_refused(
        &folder,
        &with_table.table(users),
        &[],
        "table `public.users_pkey` has this name",
    );
}

// Each Postgres schema has its own names.
#[tokio::test]
async fn the_same_name_in_another_schema_is_allowed() {
    let folder = Folder::new("the_same_name_in_another_schema");
    let schema = Schema::new()
        .table(define(accounts).unique(accounts.email))
        .table(define(crm_accounts).unique(crm_accounts.email));
    folder.generate(&schema, "create_accounts");
    create(&schema).await;
}

// A constraint is dropped before one is added to a table that exists.
#[tokio::test]
async fn a_name_can_move_from_one_old_table_to_another() {
    let folder = Folder::new("a_name_can_move");
    let from = Schema::new()
        .table(define(accounts).unique(UniqueConstraint::on(accounts.email).name("one_email")))
        .table(users);
    let to = Schema::new()
        .table(accounts)
        .table(define(users).unique(UniqueConstraint::on(users.email).name("one_email")));
    folder.generate(&from, "create_accounts");
    folder.generate_next(&to, &[]).unwrap();
    migrate(&from, &to).await;
}

// Postgres would drop the old key together with its column, but only after the new key is added. So
// the old one needs a statement of its own.
#[tokio::test]
async fn a_new_key_can_take_the_name_of_a_key_that_goes_with_its_column() {
    #[derive(Table)]
    #[table(name = "accounts", ident = accounts_without_id)]
    struct AccountWithoutId {
        email: String,
    }

    let (_, tables) = migrate_rows(
        &Schema::new()
            .table(define(accounts).primary_key_name("users_pkey"))
            .table(users_without_key),
        &Schema::new().table(accounts_without_id).table(users),
        "",
        "select conrelid::regclass from pg_constraint \
         where conname = 'users_pkey' and conrelid in ('accounts'::regclass, 'users'::regclass)",
    )
    .await;
    assert_eq!(tables, ["users"]);
}

#[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
#[pg_enum(name = "status")]
enum Status {
    Open,
}

#[derive(Table)]
#[table(name = "tasks")]
struct Task {
    status: Status,
}

#[derive(Table)]
#[table(name = "tasks", ident = tasks_with_key)]
struct TaskWithKey {
    status_id: Option<i32>,
}

#[derive(Table)]
#[table(name = "status", ident = statuses)]
struct StatusRow {
    id: i32,
}

// Postgres gives a table a type of its name, and the new one comes before the old one is dropped.
#[test]
fn an_enum_and_a_table_cannot_swap_a_name_in_one_migration() {
    let with_enum = Schema::new().table(tasks);
    let with_table = Schema::new().table(tasks_with_key).table(statuses);

    let folder = Folder::new("an_enum_becomes_a_table");
    folder.generate(&with_enum, "create_tasks");
    let lose_status = ["--confirm-data-loss", "column", "public.tasks.status"];
    assert_refused(
        &folder,
        &with_table,
        &lose_status,
        "table `public.status`: enum `public.status` has this name",
    );

    let folder = Folder::new("a_table_becomes_an_enum");
    folder.generate(&with_table, "create_tasks");
    let lose_table = [
        "--confirm-data-loss",
        "table",
        "public.status",
        "--confirm-data-loss",
        "column",
        "public.tasks.status_id",
    ];
    assert_refused(
        &folder,
        &with_enum,
        &lose_table,
        "enum `public.status`: table `public.status` has this name",
    );
}

#[test]
fn a_new_index_cannot_have_the_name_of_a_table() {
    let folder = Folder::new("an_index_with_the_name_of_a_table");
    folder.generate(&Schema::new().table(users).table(accounts), "create_users");
    let index = Index::on(users.email).name("accounts");
    assert_refused(
        &folder,
        &Schema::new()
            .table(define(users).index(index))
            .table(accounts),
        &[],
        "index `public.users.accounts`: table `public.accounts` has this name",
    );
}

#[derive(Table)]
#[table(name = "a_rather_long_table_name_for_measurements_of_devices", ident = measurements)]
struct Measurement {
    first_measured_at: String,
    first_measured_by: String,
}

// Postgres cuts both default names to the same 63 bytes.
#[test]
fn names_that_postgres_cuts_to_the_same_text_are_refused() {
    let folder = Folder::new("names_that_are_cut");
    let definition = define(measurements)
        .index(Index::on(measurements.first_measured_at))
        .index(Index::on(measurements.first_measured_by));
    let empty = Schema::new();
    folder.generate(&empty.clone().table(users), "create_users");
    assert_refused(
        &folder,
        &empty.table(users).table(definition),
        &[],
        "Use `Index::on(..).name(\"..\")`",
    );
}

// Postgres drops the table before it creates the view, and renames the enum before the table.
#[tokio::test]
async fn a_name_that_is_free_in_time_can_be_taken() {
    #[derive(Table)]
    #[table(view, name = "status", ident = status_view)]
    #[expect(dead_code, reason = "the view is never read")]
    struct StatusView {
        email: String,
    }
    let query = select((users.email,)).from(users);
    let with_view = Schema::new()
        .table(users)
        .view(View::new(status_view, query));
    let folder = Folder::new("a_table_becomes_a_view");
    let with_table = Schema::new().table(users).table(statuses);
    folder.generate(&with_table, "create_users");
    let lose_table = ["--confirm-data-loss", "table", "public.status"];
    folder.generate_next(&with_view, &lose_table).unwrap();
    migrate(&with_table, &with_view).await;

    #[derive(Debug, Clone, Copy, PartialEq, IntoValue, FromValue)]
    #[pg_enum(name = "task_status")]
    enum TaskStatus {
        Open,
    }
    #[derive(Table)]
    #[table(name = "tasks", ident = renamed_tasks)]
    struct RenamedTask {
        status: TaskStatus,
    }
    let folder = Folder::new("an_enum_is_renamed_for_a_table");
    let old = Schema::new().table(tasks);
    folder.generate(&old, "create_tasks");
    let new = Schema::new().table(renamed_tasks).table(statuses);
    let rename = ["--rename", "enum", "public.status", "task_status"];
    folder.generate_next(&new, &rename).unwrap();
    let renames = [Rename::enum_("public.status", "task_status")];
    migrate_with_renames(&old, &new, &renames).await;
}

#[tokio::test]
async fn a_table_can_take_the_old_name_of_a_sequence() {
    let old = Schema::new().sequence(Sequence::new("status"));
    let new = Schema::new()
        .sequence(Sequence::new("status_numbers"))
        .table(statuses);
    let folder = Folder::new("a_table_takes_the_name_of_a_sequence");
    folder.generate(&old, "create_status");

    let rename = ["--rename", "sequence", "public.status", "status_numbers"];
    folder.generate_next(&new, &rename).unwrap();
    let renames = [Rename::sequence("public.status", "status_numbers")];
    migrate_with_renames(&old, &new, &renames).await;
}
