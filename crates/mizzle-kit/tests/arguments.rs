//! The command line of the kit: its help, and what it does with wrong arguments.
//! clap writes most of the messages, so these tests also show what a user reads.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod migrations_folder;

use migrations_folder::Folder;
use mizzle::Schema;
use mizzle::prelude::*;

#[derive(Table)]
#[table(name = "users")]
struct User {
    id: i32,
}

fn schema() -> Schema {
    Schema::new().table(users)
}

const HELP: &str = "\
Write and check the migrations of this service

Usage: migrations <COMMAND>

Commands:
  generate  Write a migration for what changed in the schema
  check     Fail if `generate` has something to write
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help";

/// The help without the spaces that clap leaves in empty lines.
fn help(folder: &Folder, args: &[&str]) -> String {
    let help = folder.run(&schema(), args).unwrap();
    let lines: Vec<&str> = help.lines().map(str::trim_end).collect();
    lines.join("\n")
}

#[test]
fn help_prints_the_commands() {
    let folder = Folder::new("help_prints_the_commands");
    for arg in ["help", "--help", "-h"] {
        assert_eq!(help(&folder, &[arg]), HELP);
    }
    assert!(!folder.path.exists());
}

const GENERATE_HELP: &str = "\
Write a migration for what changed in the schema

Usage: generate [OPTIONS] --name <NAME>

Options:
      --name <NAME>
          The name of the migration: letters, digits and `_`

      --custom
          Write an empty migration for your own SQL

      --merge
          Join git branches that both have a migration

      --rename <KIND> <OLD> <NEW>
          Keep the data of what has a new name in the code. Can repeat

          --rename schema crm sales
          --rename table public.users accounts
          --rename column public.users.email mail
          --rename constraint public.users.users_email_key users_email_unique
          --rename index public.users.users_age_index users_by_age
          --rename enum public.status order_status
          --rename label public.status.new open
          --rename sequence public.numbers invoice_numbers
          --rename view public.adults grown_ups

      --confirm-data-loss <KIND> <NAME>
          Delete what is gone from the code, or accept a type that can change values. Can repeat

          --confirm-data-loss schema crm
          --confirm-data-loss table public.users
          --confirm-data-loss column public.users.email
          --confirm-data-loss sequence public.numbers

  -h, --help
          Print help (see a summary with '-h')";

const CHECK_HELP: &str = "\
Fail if `generate` has something to write

Usage: check

Options:
  -h, --help  Print help";

#[test]
fn each_command_has_its_own_help() {
    let folder = Folder::new("each_command_has_its_own_help");
    for args in [["generate", "--help"], ["help", "generate"]] {
        assert_eq!(help(&folder, &args), GENERATE_HELP);
    }
    for args in [["check", "--help"], ["check", "-h"], ["help", "check"]] {
        assert_eq!(help(&folder, &args), CHECK_HELP);
    }
    assert!(!folder.path.exists());
}

/// Every case is refused with its problem and a hint at the help, and writes no file.
fn assert_refused(test: &str, cases: &[(&[&str], &str)]) {
    let folder = Folder::new(test);
    for (args, problem) in cases {
        let error = folder.run(&schema(), args).unwrap_err();
        assert!(
            error.starts_with(&format!("{problem}\n\n")),
            "{args:?}: {error}"
        );
        assert!(
            error.ends_with("\n\nFor more information, try '--help'."),
            "{args:?}: {error}"
        );
    }
    assert!(!folder.path.exists());
}

#[test]
fn a_wrong_command_is_an_error() {
    assert_refused(
        "a_wrong_command_is_an_error",
        &[
            (
                &[],
                "'migrations' requires a subcommand but one was not provided\n  \
                 [subcommands: generate, check, help]",
            ),
            (&["push"], "unrecognized subcommand 'push'"),
            (&["--name"], "unexpected argument '--name' found"),
            (&["check", "--name"], "unexpected argument '--name' found"),
        ],
    );
}

#[test]
fn wrong_arguments_of_generate_are_an_error() {
    assert_refused(
        "wrong_arguments_of_generate_are_an_error",
        &[
            (
                &["generate"],
                "the following required arguments were not provided:\n  --name <NAME>",
            ),
            (
                &["generate", "--name"],
                "a value is required for '--name <NAME>' but none was supplied",
            ),
            (
                &["generate", "--name", "--custom"],
                "a value is required for '--name <NAME>' but none was supplied",
            ),
            (
                &["generate", "create_users"],
                "unexpected argument 'create_users' found",
            ),
            (
                &["generate", "--custom=yes", "--name", "next"],
                "unexpected value 'yes' for '--custom' found; no more were expected",
            ),
        ],
    );
}

#[test]
fn wrong_arguments_of_a_rename_are_an_error() {
    assert_refused(
        "wrong_arguments_of_a_rename_are_an_error",
        &[
            (
                &[
                    "generate",
                    "--name",
                    "next",
                    "--rename",
                    "table",
                    "public.users",
                ],
                "3 values required for '--rename <KIND> <OLD> <NEW>' but 2 were provided",
            ),
            (
                &[
                    "generate",
                    "--name",
                    "next",
                    "--rename",
                    "check",
                    "public.users.age_check",
                    "adult_check",
                ],
                "`--rename` knows no `check`: use `schema`, `enum`, `label`, `sequence`, `table`, `column`, `constraint`, `index` or `view`",
            ),
        ],
    );
}

#[test]
fn wrong_arguments_of_a_confirmation_are_an_error() {
    assert_refused(
        "wrong_arguments_of_a_confirmation_are_an_error",
        &[
            (
                &["generate", "--name", "next", "--confirm-data-loss", "table"],
                "2 values required for '--confirm-data-loss <KIND> <NAME>' but 1 was provided",
            ),
            (
                &[
                    "generate",
                    "--name",
                    "next",
                    "--confirm-data-loss",
                    "index",
                    "users_index",
                ],
                "`--confirm-data-loss` knows no `index`: use `schema`, `table`, `column` or `sequence`",
            ),
        ],
    );
}

// `--custom` does not look at the schema, and `--merge` writes no SQL.
#[test]
fn a_custom_migration_and_a_merge_take_no_other_option() {
    let folder = Folder::new("custom_and_merge_take_no_other_option");
    let options: [&[&str]; 4] = [
        &["--custom"],
        &["--merge"],
        &["--rename", "table", "public.users", "accounts"],
        &["--confirm-data-loss", "table", "public.users"],
    ];
    for (kind, option) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3)] {
        let (kind, option) = (options[kind], options[option]);
        for args in [[kind, option], [option, kind]] {
            let args = [&["generate", "--name", "next"], args[0], args[1]].concat();
            let error = folder.run(&schema(), &args).unwrap_err();
            let first_line = error.lines().next().unwrap();
            assert!(first_line.contains("cannot be used with"), "{error}");
            assert!(first_line.contains(kind[0]), "{error}");
            assert!(first_line.contains(option[0]), "{error}");
        }
    }
    assert!(!folder.path.exists());
}

// The name is a folder and a part of the Rust code in `mod.rs`.
#[test]
fn a_name_is_letters_digits_and_underscores() {
    for name in ["", "add email", "../users", "a\"b", "żółw"] {
        let problem =
            format!("invalid value '{name}' for '--name <NAME>': use letters, digits and `_`");
        assert_refused(
            "a_name_is_letters_digits_and_underscores",
            &[(&["generate", "--name", name], &problem)],
        );
    }
}

#[test]
fn options_can_stand_in_any_order_and_repeat() {
    let folder = Folder::new("options_can_stand_in_any_order_and_repeat");
    let args = [
        "generate",
        "--custom",
        "--name=first",
        "--custom",
        "--name",
        "second",
    ];

    folder.run(&schema(), &args).unwrap();

    assert!(folder.newest().ends_with("_second"));
}

// A label can be any text and a schema any name, also one that looks like an option.
#[test]
fn a_name_of_the_schema_can_start_with_a_hyphen() {
    let folder = Folder::new("a_name_of_the_schema_can_start_with_a_hyphen");
    folder.generate(&schema(), "create_users");
    let cases: [&[&str]; 2] = [
        &["--rename", "label", "-crm.level.low", "-1"],
        &["--confirm-data-loss", "table", "-crm.users"],
    ];

    for args in cases {
        let args = [&["generate"], args, &["--name", "next"]].concat();
        let error = folder.run(&schema(), &args).unwrap_err();

        // The arguments are fine, but nothing has this name.
        assert!(error.contains("-crm."), "{error}");
        assert!(!error.contains("try '--help'"), "{error}");
    }
}
