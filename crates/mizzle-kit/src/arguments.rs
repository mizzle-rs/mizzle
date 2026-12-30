//! The command line of the kit, which clap parses: [`Command`] is what the user asked for.
//! The doc comments of the commands and options are their help.

use clap::error::ErrorKind;
use clap::{Args, Parser, Subcommand};

use crate::Rename;
use crate::data_loss::Confirmation;

/// Write and check the migrations of this service
#[derive(Debug, Parser)]
#[command(
    // The name of the example in the docs of `run`. The kit cannot know the real one.
    name = "migrations",
    no_binary_name = true,
    // A second `--name` replaces the first.
    args_override_self = true,
    // No command is an error, not a request for help.
    arg_required_else_help = false
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Write a migration for what changed in the schema
    Generate(Generate),
    /// Fail if `generate` has something to write
    Check,
}

#[derive(Debug, Args)]
pub(crate) struct Generate {
    /// The name of the migration: letters, digits and `_`
    #[arg(long, value_parser = migration_name)]
    pub(crate) name: String,

    /// Write an empty migration for your own SQL
    #[arg(long, conflicts_with_all = ["merge", "rename", "confirm_data_loss"])]
    pub(crate) custom: bool,

    /// Join git branches that both have a migration
    #[arg(long, conflicts_with_all = ["rename", "confirm_data_loss"])]
    pub(crate) merge: bool,

    /// Keep the data of what has a new name in the code. Can repeat
    ///
    /// --rename schema crm sales
    /// --rename table public.users accounts
    /// --rename column public.users.email mail
    /// --rename constraint public.users.users_email_key users_email_unique
    /// --rename index public.users.users_age_index users_by_age
    /// --rename enum public.status order_status
    /// --rename label public.status.new open
    /// --rename sequence public.numbers invoice_numbers
    /// --rename view public.adults grown_ups
    #[arg(
        long,
        num_args = 3,
        value_names = ["KIND", "OLD", "NEW"],
        allow_hyphen_values = true,
        verbatim_doc_comment
    )]
    rename: Vec<String>,

    /// Delete what is gone from the code, or accept a type that can change values. Can repeat
    ///
    /// --confirm-data-loss schema crm
    /// --confirm-data-loss table public.users
    /// --confirm-data-loss column public.users.email
    /// --confirm-data-loss sequence public.numbers
    #[arg(
        long,
        num_args = 2,
        value_names = ["KIND", "NAME"],
        allow_hyphen_values = true,
        verbatim_doc_comment
    )]
    confirm_data_loss: Vec<String>,
}

/// Parses the arguments, without the name of the program. A request for help is an error
/// of the kind [`ErrorKind::DisplayHelp`], as always in clap.
pub(crate) fn parse(args: impl Iterator<Item = String>) -> Result<Command, clap::Error> {
    let arguments = Arguments::try_parse_from(args.map(std::ffi::OsString::from))?;
    Ok(arguments.command)
}

impl Generate {
    pub(crate) fn renames(&self) -> Result<Vec<Rename>, clap::Error> {
        // clap checked that each `--rename` has three values.
        let (renames, _) = self.rename.as_chunks();
        renames.iter().map(rename).collect()
    }

    pub(crate) fn confirmations(&self) -> Result<Vec<Confirmation>, clap::Error> {
        let (confirmations, _) = self.confirm_data_loss.as_chunks();
        confirmations.iter().map(confirmation).collect()
    }
}

fn rename([kind, from, to]: &[String; 3]) -> Result<Rename, clap::Error> {
    match kind.as_str() {
        "schema" => Ok(Rename::schema(from, to)),
        "enum" => Ok(Rename::enum_(from, to)),
        "label" => Ok(Rename::label(from, to)),
        "sequence" => Ok(Rename::sequence(from, to)),
        "table" => Ok(Rename::table(from, to)),
        "column" => Ok(Rename::column(from, to)),
        "constraint" => Ok(Rename::constraint(from, to)),
        "index" => Ok(Rename::index(from, to)),
        "view" => Ok(Rename::view(from, to)),
        _ => Err(invalid_value(format!(
            "`--rename` knows no `{kind}`: \
             use `schema`, `enum`, `label`, `sequence`, `table`, `column`, `constraint`, \
             `index` or `view`"
        ))),
    }
}

fn confirmation([kind, name]: &[String; 2]) -> Result<Confirmation, clap::Error> {
    let known_kinds = ["schema", "table", "column", "sequence"];
    match known_kinds.into_iter().find(|known| known == kind) {
        Some(kind) => Ok(Confirmation {
            kind,
            name: name.clone(),
        }),
        None => Err(invalid_value(format!(
            "`--confirm-data-loss` knows no `{kind}`: \
             use `schema`, `table`, `column` or `sequence`"
        ))),
    }
}

/// An error with the usage of `generate`, like those of clap.
fn invalid_value(problem: String) -> clap::Error {
    Generate::augment_args(clap::Command::new("generate")).error(ErrorKind::InvalidValue, problem)
}

/// The name becomes a folder and a part of the Rust code in `mod.rs`.
fn migration_name(name: &str) -> Result<String, &'static str> {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    if name.is_empty() || !name.bytes().all(is_allowed) {
        return Err("use letters, digits and `_`");
    }
    Ok(name.to_owned())
}
