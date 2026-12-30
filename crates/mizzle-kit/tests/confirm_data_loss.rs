//! `generate --confirm-data-loss`, run on folders under `target/tmp`: which changes
//! `generate` asks about, and how it takes the answer.

mod migration;
mod migrations_folder;

use migration::migrate_rows;
use migrations_folder::Folder;
use mizzle::prelude::*;
use mizzle::{Schema, define};

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
    email: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_without_email)]
struct UserWithoutEmail {
    id: i32,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_mail)]
struct UserWithMail {
    id: i32,
    mail: String,
}

#[derive(Table)]
#[table(name = "users", ident = users_with_short_email)]
struct UserWithShortEmail {
    id: i32,
    #[column(sql_type = "varchar(3)")]
    email: String,
}

#[derive(Table)]
#[table(name = "accounts", ident = accounts_with_short_mail)]
struct AccountWithShortMail {
    id: i32,
    #[column(sql_type = "varchar(3)")]
    mail: String,
}

#[derive(Table)]
#[table(schema = "crm", name = "users", ident = crm_users)]
struct CrmUser {
    id: i32,
}

#[derive(Table)]
#[table(schema = "crm", name = "notes", ident = crm_notes)]
struct CrmNote {
    id: i32,
}

#[derive(Table)]
#[table(schema = "sales", name = "orders", ident = sales_orders)]
struct SalesOrder {
    id: i32,
}

/// The error with the questions of `generate`.
fn questions(questions: &str) -> String {
    format!(
        "this migration can lose data, so nothing was written. Add one line for each change \
         to the command:\n\n{questions}"
    )
}

#[test]
fn a_removed_column_is_deleted_after_a_confirmation() {
    let folder = Folder::new("a_removed_column_is_deleted");
    let first = folder.generate(&Schema::new().table(users), "create_users");
    let next = Schema::new().table(users_without_email);

    assert_eq!(
        folder.generate_next(&next, &[]),
        Err(questions(
            "column `public.users.email` is gone:\n  \
             if deleted: --confirm-data-loss column public.users.email"
        ))
    );
    assert_eq!(folder.migrations(), [first]);

    let confirmation = ["--confirm-data-loss", "column", "public.users.email"];
    folder.generate_next(&next, &confirmation).unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "-- Data loss: deletes the column with all its values.\n\
         ALTER TABLE \"users\" DROP COLUMN \"email\";"
    );
}

#[test]
fn a_removed_table_is_deleted_after_a_confirmation() {
    let folder = Folder::new("a_removed_table_is_deleted");
    let first = Schema::new().table(define(users).index(users.email));
    folder.generate(&first, "create_users");

    assert_eq!(
        folder.generate_next(&Schema::new(), &[]),
        Err(questions(
            "table `public.users` is gone:\n  \
             if deleted: --confirm-data-loss table public.users"
        ))
    );

    let confirmation = ["--confirm-data-loss", "table", "public.users"];
    folder.generate_next(&Schema::new(), &confirmation).unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "-- Data loss: deletes the table with all its rows.\nDROP TABLE \"users\";"
    );
}

#[test]
fn a_type_that_can_change_values_needs_a_confirmation() {
    let folder = Folder::new("a_type_that_can_change_values");
    folder.generate(&Schema::new().table(users), "create_users");
    let next = Schema::new().table(users_with_short_email);

    assert_eq!(
        folder.generate_next(&next, &[]),
        Err(questions(
            "column `public.users.email` changes from `text` to `varchar(3)`, which can cut or \
             change its values:\n  \
             if intended: --confirm-data-loss column public.users.email"
        ))
    );

    let confirmation = ["--confirm-data-loss", "column", "public.users.email"];
    folder.generate_next(&next, &confirmation).unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "-- Data loss: the new type can cut or change the values of the column.\n\
         ALTER TABLE \"users\" ALTER COLUMN \"email\" SET DATA TYPE varchar(3) USING \"email\"::varchar(3);"
    );
}

// The comment belongs to the statement that loses the data, not to the ones around it.
#[test]
fn only_the_statement_that_loses_data_has_a_comment() {
    #[derive(Table)]
    #[table(name = "users", ident = before)]
    struct Before {
        #[column(default = "1")]
        level: String,
    }
    #[derive(Table)]
    #[table(name = "users", ident = after)]
    struct After {
        #[column(default = 1)]
        level: i32,
        name: Option<String>,
    }
    let folder = Folder::new("only_the_statement_that_loses_data");
    folder.generate(&Schema::new().table(before), "create_users");

    let confirmation = ["--confirm-data-loss", "column", "public.users.level"];
    folder
        .generate_next(&Schema::new().table(after), &confirmation)
        .unwrap();

    assert_eq!(
        folder.sql(&folder.newest()),
        "ALTER TABLE \"users\" ADD COLUMN \"name\" text;--> statement-breakpoint\n\
         ALTER TABLE \"users\" ALTER COLUMN \"level\" DROP DEFAULT;--> statement-breakpoint\n\
         -- Data loss: the new type can cut or change the values of the column.\n\
         ALTER TABLE \"users\" ALTER COLUMN \"level\" SET DATA TYPE integer USING \"level\"::integer;--> statement-breakpoint\n\
         ALTER TABLE \"users\" ALTER COLUMN \"level\" SET DEFAULT 1;"
    );
}

#[test]
fn a_confirmation_answers_the_question_of_a_rename() {
    let folder = Folder::new("a_confirmation_answers_the_question");
    folder.generate(&Schema::new().table(users), "create_users");
    let next = Schema::new().table(users_with_mail);

    assert_eq!(
        folder.generate_next(&next, &[]),
        Err(questions(
            "column `public.users.email` is gone:\n  \
             if renamed: --rename column public.users.email mail\n  \
             if deleted: --confirm-data-loss column public.users.email"
        ))
    );

    let confirmation = ["--confirm-data-loss", "column", "public.users.email"];
    folder.generate_next(&next, &confirmation).unwrap();
    assert_eq!(
        folder.sql(&folder.newest()),
        "ALTER TABLE \"users\" ADD COLUMN \"mail\" text NOT NULL;--> statement-breakpoint\n\
         -- Data loss: deletes the column with all its values.\n\
         ALTER TABLE \"users\" DROP COLUMN \"email\";"
    );
}

#[test]
fn every_change_needs_its_own_confirmation() {
    let folder = Folder::new("every_change_needs_its_own");
    let first = Schema::new().table(users).table(crm_users);
    folder.generate(&first, "create_users");
    let next = Schema::new().table(users_with_short_email);

    let confirmation = ["--confirm-data-loss", "table", "crm.users"];
    let error = folder.generate_next(&next, &confirmation).unwrap_err();
    assert!(!error.contains("crm.users"), "{error}");
    assert!(error.contains("column `public.users.email`"), "{error}");

    let other = ["--confirm-data-loss", "column", "public.users.email"];
    folder
        .generate_next(&next, &[confirmation, other].concat())
        .unwrap();
}

// As `--rename`, a confirmation takes the new name of what is around the column.
#[test]
fn a_confirmation_of_a_renamed_column_has_its_new_name() {
    let folder = Folder::new("a_confirmation_of_a_renamed_column");
    folder.generate(&Schema::new().table(users), "create_users");
    let next = Schema::new().table(accounts_with_short_mail);
    let renames = [
        "--rename",
        "table",
        "public.users",
        "accounts",
        "--rename",
        "column",
        "public.accounts.email",
        "mail",
    ];

    let error = folder.generate_next(&next, &renames).unwrap_err();
    let line = "--confirm-data-loss column public.accounts.mail";
    assert!(error.contains(line), "{error}");

    let args: Vec<&str> = renames.into_iter().chain(line.split(' ')).collect();
    folder.generate_next(&next, &args).unwrap();
}

#[test]
fn a_removed_schema_is_confirmed_as_a_whole_or_by_table() {
    let folder = Folder::new("a_removed_schema_is_confirmed");
    let first = Schema::new().table(crm_users).table(crm_notes);
    let migration = folder.generate(&first, "create_crm");
    let next = Schema::new().table(sales_orders);

    assert_eq!(
        folder.generate_next(&next, &[]),
        Err(questions(
            "schema `crm` is gone:\n  \
             if renamed: --rename schema crm sales\n  \
             if deleted: --confirm-data-loss schema crm"
        ))
    );

    // It is clear now that the schema has no new name.
    let users_only = ["--confirm-data-loss", "table", "crm.users"];
    assert_eq!(
        folder.generate_next(&next, &users_only),
        Err(questions(
            "table `crm.notes` is gone:\n  \
             if renamed: --rename table crm.notes sales.orders\n  \
             if deleted: --confirm-data-loss table crm.notes"
        ))
    );
    assert_eq!(folder.migrations(), [migration]);

    folder
        .generate_next(&next, &["--confirm-data-loss", "schema", "crm"])
        .unwrap();
    let sql = folder.sql(&folder.newest());
    let comment = "-- Data loss: deletes the table with all its rows.\n";
    assert_eq!(sql.matches(comment).count(), 2, "{sql}");
    assert!(sql.ends_with("DROP SCHEMA \"crm\";\n"), "{sql}");
}

// A table can only have moved to a schema that exists already.
#[test]
fn without_a_new_schema_the_tables_of_a_removed_one_are_asked_for() {
    let folder = Folder::new("without_a_new_schema");
    folder.generate(&Schema::new().table(crm_users), "create_crm");

    assert_eq!(
        folder.generate_next(&Schema::new().table(users), &[]),
        Err(questions(
            "table `crm.users` is gone:\n  \
             if renamed: --rename table crm.users public.users\n  \
             if deleted: --confirm-data-loss table crm.users"
        ))
    );
}

// `crm` still has a table, so the user means something else than what would happen.
#[test]
fn a_schema_that_stays_cannot_be_confirmed() {
    let folder = Folder::new("a_schema_that_stays");
    let first = Schema::new().table(crm_users).table(crm_notes);
    folder.generate(&first, "create_crm");
    let next = Schema::new().table(crm_users);

    let error = folder
        .generate_next(&next, &["--confirm-data-loss", "schema", "crm"])
        .unwrap_err();

    assert!(
        error.contains("--confirm-data-loss table crm.notes"),
        "{error}"
    );
}

#[test]
fn a_confirmation_of_another_kind_accepts_nothing() {
    let folder = Folder::new("a_confirmation_of_another_kind");
    folder.generate(&Schema::new().table(users), "create_users");
    let next = Schema::new().table(users_without_email);

    let as_a_table = ["--confirm-data-loss", "table", "public.users.email"];
    let error = folder.generate_next(&next, &as_a_table).unwrap_err();

    let line = "--confirm-data-loss column public.users.email";
    assert!(error.contains(line), "{error}");
}

#[test]
fn a_confirmation_that_nothing_needs_is_an_error() {
    let folder = Folder::new("a_confirmation_that_nothing_needs");
    let first = folder.generate(&Schema::new().table(users), "create_users");
    let deletes_email = ["--confirm-data-loss", "column", "public.users.email"];

    for (next, args, unused) in [
        // Nothing changed.
        (
            Schema::new().table(users),
            deletes_email.to_vec(),
            "column public.users.email",
        ),
        // Another change is confirmed, and this one has a wrong name.
        (
            Schema::new().table(users_without_email),
            [
                deletes_email,
                ["--confirm-data-loss", "column", "public.users.id"],
            ]
            .concat(),
            "column public.users.id",
        ),
        // It keeps its data.
        (
            Schema::new().table(users_with_mail),
            [
                &deletes_email[..],
                &["--rename", "column", "public.users.email", "mail"],
            ]
            .concat(),
            "column public.users.email",
        ),
    ] {
        assert_eq!(
            folder.generate_next(&next, &args),
            Err(format!(
                "`--confirm-data-loss {unused}` fits no change that can lose data: remove it, or \
                 correct the name"
            ))
        );
    }
    assert_eq!(folder.migrations(), [first]);
}

/// Types that change into those of [`SafeAfter`].
#[derive(Table)]
#[table(name = "samples", ident = safe_before)]
struct SafeBefore {
    #[column(sql_type = "smallint")]
    small_to_big: String,
    #[column(sql_type = "bigint")]
    big_to_integer: String,
    #[column(sql_type = "int4")]
    other_name: String,
    #[column(sql_type = "integer")]
    integer_to_numeric: String,
    #[column(sql_type = "numeric(10,2)")]
    more_scale: String,
    #[column(sql_type = "numeric(10,2)")]
    any_scale: String,
    #[column(sql_type = "real")]
    real_to_double: String,
    #[column(sql_type = "varchar(4)")]
    longer: String,
    #[column(sql_type = "varchar(4)")]
    varchar_to_text: String,
    #[column(sql_type = "char(4)")]
    char_to_varchar: String,
    #[column(sql_type = "char(4)")]
    longer_char: String,
    #[column(sql_type = "integer")]
    integer_to_text: String,
    #[column(sql_type = "numeric(10,2)")]
    numeric_to_text: String,
    #[column(sql_type = "uuid")]
    uuid_to_text: String,
    #[column(sql_type = "boolean")]
    boolean_to_text: String,
    #[column(sql_type = "timestamp(3)")]
    more_digits: String,
    #[column(sql_type = "timestamp(3) with time zone")]
    more_digits_with_zone: String,
    #[column(sql_type = "date")]
    date_to_timestamp: String,
    #[column(sql_type = "integer[]")]
    array: String,
}

#[derive(Table)]
#[table(name = "samples", ident = safe_after)]
struct SafeAfter {
    #[column(sql_type = "bigint")]
    small_to_big: String,
    #[column(sql_type = "integer")]
    big_to_integer: String,
    #[column(sql_type = "integer")]
    other_name: String,
    #[column(sql_type = "numeric(12,2)")]
    integer_to_numeric: String,
    #[column(sql_type = "numeric(10,4)")]
    more_scale: String,
    #[column(sql_type = "numeric")]
    any_scale: String,
    #[column(sql_type = "double precision")]
    real_to_double: String,
    #[column(sql_type = "VARCHAR(8)")]
    longer: String,
    #[column(sql_type = "text")]
    varchar_to_text: String,
    #[column(sql_type = "character varying(4)")]
    char_to_varchar: String,
    #[column(sql_type = "char(8)")]
    longer_char: String,
    #[column(sql_type = "text")]
    integer_to_text: String,
    #[column(sql_type = "varchar")]
    numeric_to_text: String,
    #[column(sql_type = "text")]
    uuid_to_text: String,
    #[column(sql_type = "text")]
    boolean_to_text: String,
    #[column(sql_type = "timestamp")]
    more_digits: String,
    #[column(sql_type = "timestamptz")]
    more_digits_with_zone: String,
    #[column(sql_type = "timestamp")]
    date_to_timestamp: String,
    #[column(sql_type = "bigint[]")]
    array: String,
}

// A question that is always answered with yes is soon answered without reading it.
#[tokio::test]
async fn a_type_that_keeps_every_value_needs_no_confirmation() {
    let from = Schema::new().table(safe_before);
    let to = Schema::new().table(safe_after);
    let folder = Folder::new("a_type_that_keeps_every_value");
    folder.generate(&from, "create_samples");
    let second = folder.generate(&to, "wider_types");
    assert!(!folder.sql(&second).contains("Data loss"));

    // One row, before and after.
    let values = "(-32768, 2147483647, -2147483648, 2147483647, 12345678.99 / 100, 12345678.99, \
        0.1, 'ab  ', 'ab  ', 'ab', 'ab', -7, 1.50, \
        '9aa0da26-2827-4763-88a4-7a10cf210150', true, '2026-01-02 03:04:05.678', \
        '2026-01-02 03:04:05.678+02', '2026-01-02', '{1,2147483647}')";
    let (_, rows) = migrate_rows(
        &from,
        &to,
        &format!("insert into samples values {values}"),
        "select concat_ws('|', small_to_big, big_to_integer, other_name, integer_to_numeric, \
         more_scale, any_scale, real_to_double::real, longer, varchar_to_text, char_to_varchar, \
         longer_char, integer_to_text, numeric_to_text, uuid_to_text, boolean_to_text, \
         more_digits, more_digits_with_zone at time zone 'UTC', date_to_timestamp, array_to_text) \
         from (select *, \"array\"::text as array_to_text from samples) as samples",
    )
    .await;
    assert_eq!(
        rows,
        [
            "-32768|2147483647|-2147483648|2147483647.00|123456.7900|12345678.99|0.1|ab  |ab  |ab|\
          ab      |-7|1.50|9aa0da26-2827-4763-88a4-7a10cf210150|true|2026-01-02 03:04:05.678|\
          2026-01-02 01:04:05.678|2026-01-02 00:00:00|{1,2147483647}"
        ]
    );
}

#[test]
fn a_type_that_can_change_a_value_is_never_safe() {
    #[derive(Table)]
    #[table(name = "samples", ident = before)]
    struct Before {
        #[column(sql_type = "text")]
        text_to_varchar: String,
        #[column(sql_type = "varchar(10)")]
        shorter: String,
        #[column(sql_type = "varchar(4)")]
        varchar_to_char: String,
        #[column(sql_type = "char(4)")]
        char_without_length: String,
        #[column(sql_type = "numeric(10,2)")]
        less_scale: String,
        #[column(sql_type = "numeric")]
        fixed_scale: String,
        #[column(sql_type = "numeric(10,2)")]
        scale_of_zero: String,
        #[column(sql_type = "integer")]
        negative_scale: String,
        #[column(sql_type = "numeric")]
        numeric_to_integer: String,
        #[column(sql_type = "integer")]
        integer_to_real: String,
        #[column(sql_type = "double precision")]
        double_to_real: String,
        #[column(sql_type = "timestamp")]
        zone_of_the_session: String,
        #[column(sql_type = "date")]
        midnight_of_the_session: String,
        #[column(sql_type = "timestamptz")]
        only_the_date: String,
        #[column(sql_type = "timestamp")]
        less_digits: String,
        #[column(sql_type = "json")]
        repeated_keys: String,
        #[column(sql_type = "text")]
        another_dimension: String,
        #[column(sql_type = "app.mood")]
        unknown_type: String,
    }
    #[derive(Table)]
    #[table(name = "samples", ident = after)]
    struct After {
        #[column(sql_type = "varchar(10)")]
        text_to_varchar: String,
        #[column(sql_type = "varchar(3)")]
        shorter: String,
        #[column(sql_type = "char(4)")]
        varchar_to_char: String,
        #[column(sql_type = "char")]
        char_without_length: String,
        #[column(sql_type = "numeric(10,1)")]
        less_scale: String,
        #[column(sql_type = "numeric(10,2)")]
        fixed_scale: String,
        #[column(sql_type = "numeric(10)")]
        scale_of_zero: String,
        #[column(sql_type = "numeric(3,-2)")]
        negative_scale: String,
        #[column(sql_type = "integer")]
        numeric_to_integer: String,
        #[column(sql_type = "real")]
        integer_to_real: String,
        #[column(sql_type = "real")]
        double_to_real: String,
        #[column(sql_type = "timestamp with time zone")]
        zone_of_the_session: String,
        #[column(sql_type = "timestamptz")]
        midnight_of_the_session: String,
        #[column(sql_type = "date")]
        only_the_date: String,
        #[column(sql_type = "timestamp(3)")]
        less_digits: String,
        #[column(sql_type = "jsonb")]
        repeated_keys: String,
        #[column(sql_type = "text[]")]
        another_dimension: String,
        #[column(sql_type = "text")]
        unknown_type: String,
    }
    let folder = Folder::new("a_type_that_can_change_a_value");
    folder.generate(&Schema::new().table(before), "create_samples");

    let error = folder
        .generate_next(&Schema::new().table(after), &[])
        .unwrap_err();

    for column in <AfterTable as Table>::COLUMNS {
        let line = format!("--confirm-data-loss column public.samples.{}", column.name);
        assert!(error.contains(&line), "`{line}` is missing in: {error}");
    }
}
