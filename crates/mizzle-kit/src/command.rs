//! The commands of the kit, as a small program of the service: [`run`] reads the
//! arguments of the process and [`run_with_args`] takes them as a list.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use mizzle::Schema;

use crate::arguments::{Command, parse};
use crate::check::{CheckError, check};
use crate::generate::{generate, generate_custom, generate_merge};
use crate::{FolderError, RenameError, SchemaError};

/// Runs the command in the arguments of the process, and prints its result.
///
/// Call it in an example of the service, because an example can use a
/// dev-dependency:
///
/// ```no_run
/// // examples/migrations.rs
/// use std::process::ExitCode;
///
/// use mizzle::{Schema, Table};
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// fn schema() -> Schema {
///     Schema::new().table(users)
/// }
///
/// fn main() -> ExitCode {
///     mizzle_kit::run(&schema(), concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"))
/// }
/// ```
///
/// ```sh
/// cargo run --example migrations -- generate --name create_users
/// cargo run --example migrations -- generate --custom --name backfill_names
/// cargo run --example migrations -- generate --merge --name join_notes_and_tags
/// cargo run --example migrations -- check
/// cargo run --example migrations -- generate --help
/// ```
///
/// # `generate`
///
/// It needs no database. It compares the schema with the newest snapshot in the folder, and
/// writes a folder such as `20261224120000_create_users` with the SQL and the next snapshot.
/// It also writes `mod.rs`, which embeds all migrations in the binary as a list of
/// [`Migration`](mizzle::Migration).
///
/// # New names
///
/// Something with a new name looks the same as something that is gone and something new. What
/// `generate` does then depends on what it is:
///
/// - A schema with its tables, a table, a column or a sequence: it writes nothing, and prints
///   the possible arguments, such as `--rename table public.users accounts`.
/// - An enum is created again, which rewrites every table that uses it.
/// - A label of an enum: the enum is created again, and the migration fails when a row has the
///   old label.
/// - A view is created again. It loses its grants, and a materialized view also its indexes.
/// - A constraint or an index is created again, which can take long and lock a large table.
///
/// With `--rename` the migration only changes the name. It can repeat, `generate --help` has an
/// example for each kind, and it works as [`Rename`](crate::Rename) does:
/// `--rename table public.users crm.users` moves the table to another schema. A view that reads
/// a renamed one is still created again, because its query has another name in it.
///
/// A renamed table keeps the names of its constraints and of the sequence of its identity
/// column. After `users` became `accounts`, the primary key of a new table `users` needs a
/// name of its own, and `generate` says so. Or give the old one the name of its table first, in
/// a migration before: `--rename constraint public.accounts.users_pkey accounts_pkey`.
///
/// # Changes that can lose data
///
/// `generate` deletes a table, a column or a sequence only with an argument such as
/// `--confirm-data-loss column public.users.email`. A new type of a column needs it too when
/// it can cut or change a value, such as `text` to `varchar(10)`. It is not needed for
/// `integer` to `bigint`. A column that becomes generated needs it, because Postgres then
/// computes its values. In `migration.sql`, a comment that starts with `-- Data loss:`
/// stands above each of these statements.
///
/// # Labels of an enum
///
/// A new label is a migration of its own, before the one with the other changes, because
/// Postgres cannot use a label in the transaction that adds it. It cannot remove or move a
/// label at all. `generate` creates the enum again then, which rewrites every table that uses
/// it. No row can still have a removed label, or the migration fails and changes nothing. Give
/// such rows another label first, in a migration of `generate --custom`. A view, a check, an
/// index or a generated column whose SQL casts to the enum is created again too.
///
/// # An index on a large table
///
/// `CREATE INDEX` blocks every write to its table until it is done. To avoid that, let
/// `generate` write a migration with only the index, and change its SQL before it runs
/// anywhere. Add `CONCURRENTLY`, and a first line that says to run it without a transaction:
///
/// ```sql
/// -- no-transaction
/// CREATE INDEX CONCURRENTLY "orders_status_index" ON "orders" ("status");
/// ```
///
/// The docs of `migrate` in `mizzle-postgres` say what to do when it fails.
///
/// # Two git branches
///
/// When two branches each added a migration, both follow the same one, and `generate` and
/// `check` fail after the merge. If no shared database has run one of them, delete it and run
/// `generate` again. Otherwise `generate --merge` joins them: it writes a migration without
/// SQL that follows both. It refuses when both changed the same thing, and when the schema has
/// a change that neither branch has. It also refuses when a migration of one branch would fail
/// after one of the other branch, or undo it. For example, one branch changes a view, and the
/// other one changes the type of a column under it: that migration creates the view again as it
/// was. The error names each such pair.
///
/// Each branch can remove one of the last two uses of an enum or a Postgres schema. No migration
/// drops it then, so `check` fails after the merge, and the next `generate` drops it.
///
/// # `check`
///
/// It does the same as the function [`check()`](crate::check()).
///
/// # Where `mod.rs` belongs
///
/// Include it in `main.rs`, not in the library of the service:
///
/// ```text
/// #[path = "../migrations/mod.rs"]
/// mod migrations;
/// ```
///
/// The example is built with the library. If the library had the module, the command
/// could not run while `mod.rs` is missing, has conflict markers of git or names a
/// deleted migration, and only the command repairs it.
pub fn run(schema: &Schema, folder: impl AsRef<Path>) -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned());
    match run_with_args(schema, folder, args) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the command in `args`, without the name of the program, and returns the
/// message to print. [`run`] does the same with the arguments of the process.
///
/// ```
/// use mizzle::{Schema, Table};
/// use mizzle_kit::run_with_args;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let folder = std::env::temp_dir().join(format!("mizzle-kit-doctest-{}", std::process::id()));
/// let schema = Schema::new().table(users);
/// let message = run_with_args(&schema, &folder, ["generate", "--name", "create_users"])?;
/// assert!(message.starts_with("Your SQL migration: "));
///
/// let message = run_with_args(&schema, &folder, ["generate", "--name", "again"])?;
/// assert!(message.starts_with("No schema changes"));
/// # std::fs::remove_dir_all(folder)?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Fails when the arguments are wrong, when the folder cannot be read or written, when
/// no migration can be written for the schema, or when `check` finds a difference. Only
/// an error while writing leaves files behind.
pub fn run_with_args<I>(
    schema: &Schema,
    folder: impl AsRef<Path>,
    args: I,
) -> Result<String, CommandError>
where
    I: IntoIterator,
    I::Item: Into<String>,
{
    let folder = folder.as_ref();
    let command = match parse(args.into_iter().map(Into::into)) {
        Ok(command) => command,
        Err(help) if help.kind() == ErrorKind::DisplayHelp => {
            return Ok(help.to_string().trim_end().to_owned());
        }
        Err(error) => return Err(CommandError::usage(error)),
    };
    let sql_paths = match command {
        Command::Check => {
            check(schema, folder)?;
            return Ok("The migrations match the schema.".to_owned());
        }
        Command::Generate(args) if args.custom => vec![generate_custom(folder, &args.name)?],
        Command::Generate(args) if args.merge => vec![generate_merge(schema, folder, &args.name)?],
        Command::Generate(args) => {
            let renames = args.renames().map_err(CommandError::usage)?;
            let confirmations = args.confirmations().map_err(CommandError::usage)?;
            generate(schema, folder, &args.name, &renames, &confirmations)?
        }
    };
    Ok(message_about(&sql_paths))
}

/// What `generate` says about the migrations that it wrote.
fn message_about(sql_paths: &[PathBuf]) -> String {
    let paths: Vec<String> = (sql_paths.iter())
        .map(|path| path.display().to_string())
        .collect();
    match paths.as_slice() {
        [] => "No schema changes, nothing to migrate. `mod.rs` is up to date.".to_owned(),
        [path] => format!("Your SQL migration: {path}"),
        paths => format!(
            "Your SQL migrations, two because Postgres cannot use a new label of an enum in \
             the migration that adds it:\n  {}",
            paths.join("\n  ")
        ),
    }
}

/// Why a command failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CommandError {
    /// The arguments are wrong.
    #[error("{problem}")]
    Usage {
        /// What is wrong, and how to use the command.
        problem: String,
    },
    /// The migrations folder cannot be used.
    #[error(transparent)]
    Folder(#[from] FolderError),
    /// No migration can create the schema.
    #[error(transparent)]
    Schema(#[from] SchemaError),
    /// A `--rename` does not fit the last migration and the schema.
    #[error(transparent)]
    Rename(#[from] RenameError),
    /// The migration deletes a table, a column or a sequence, or gives a column a type that
    /// can change its values. What is gone can also have a new name, which only the user knows.
    #[error(
        "this migration can lose data, so nothing was written. Add one line for each change \
         to the command:\n\n{}",
        questions.join("\n\n")
    )]
    LosesData {
        /// The changes, each with the possible arguments: `--rename` or
        /// `--confirm-data-loss`.
        questions: Vec<String>,
    },
    /// A `--confirm-data-loss` names something that keeps its data.
    #[error("`{argument}` fits no change that can lose data: remove it, or correct the name")]
    UnusedConfirmation {
        /// The whole argument, such as `--confirm-data-loss table public.users`.
        argument: String,
    },
    /// A new table, view, enum, index, primary key, unique constraint or sequence has the name of
    /// something else in its Postgres schema, also of something that the same migration removes
    /// later. Postgres compares the first 63 bytes. A renamed table keeps the names of its
    /// constraints and of the sequence of its identity column.
    #[error(
        "a new name is taken, so nothing was written. Postgres would refuse it or choose one that \
         the migrations do not know. Use another name, or remove what has it in a migration \
         before:\n- {}",
        taken_names.join("\n- ")
    )]
    TakenNames {
        /// The new things, each with what has its name and how to name it.
        taken_names: Vec<String>,
    },
    /// `--merge` in a folder where no two migrations follow the same one.
    #[error(
        "there is nothing to merge, because no two migrations follow the same one: \
         run `generate` without `--merge`"
    )]
    NothingToMerge,
    /// The migrations of two git branches do not go together: one of them would fail or undo a
    /// change of the other one, at least in one order.
    #[error(
        "the branches cannot be merged, so nothing was written. These changes do not go \
         together:\n- {}\n\n\
         Delete the migrations of one branch, and run `generate` again. First undo their \
         changes by hand in each database that ran them",
        conflicts.join("\n- ")
    )]
    BranchesConflict {
        /// One text for each, such as
        /// ``column `public.users.email`, which both branches changed``.
        conflicts: Vec<String>,
    },
    /// The schema has a change that no branch has, or not all changes of the branches.
    #[error(
        "the schema in the code is not what the branches make together, so nothing was written. \
         A merge has no SQL: take every other change out of the code, and run `generate` for it \
         after the merge:\n- {}",
        differences.join("\n- ")
    )]
    MoreThanAMerge {
        /// The changes, such as ``column `public.users.email` is new``.
        differences: Vec<String>,
    },
    /// The command `check` failed.
    #[error(transparent)]
    Check(#[from] CheckError),
}

impl CommandError {
    /// [`run`] writes `error: ` in front of every error, so clap's own goes.
    fn usage(error: clap::Error) -> Self {
        let message = error.to_string();
        let problem = message.strip_prefix("error: ").unwrap_or(&message);
        Self::Usage {
            problem: problem.trim_end().to_owned(),
        }
    }
}
