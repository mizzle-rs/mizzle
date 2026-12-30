//! Writes the migrations of two random git branches. Where `generate --merge` accepts them, one
//! database can run the first branch before the second one, another database the other way round,
//! and a third one their migrations in turn. Every order must work and lead to the same database.
//! It finds changes that do not go together, but that no rule in `merge/conflicts.rs` names.
//!
//! A normal run takes a few seeds. After a change of `merge.rs` or of what it uses, take many, for
//! example `RANDOM_SCHEMAS=0..2000 mise exec -- cargo test -p mizzle-kit --all-features --test
//! random_merges`. A failure names its seed: `RANDOM_SCHEMAS=17..18` runs only that one.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test loudly"
)]

mod migrations_folder;
mod random_schema;

use std::fs;

use migrations_folder::Folder;
use mizzle::Schema;
use mizzle_kit::{CommandError, Snapshot, run_with_args};
use random_schema::database::{assert_same, catalog, create_database, run};
use random_schema::{Choices, RandomSchema, seeds};
use tokio_postgres::Client;

const NO_MIGRATION: &str = "00000000-0000-0000-0000-000000000000";
/// The id of the first migration, which both branches follow.
const BASE: &str = "0";

#[tokio::test]
async fn every_order_of_two_merged_branches_leads_to_the_same_database() {
    let seeds = seeds(0..150);
    let name = format!("random_merges_{}", seeds.start);
    let client = create_database(&name).await;
    for seed in seeds {
        check_merge(seed, &Folder::new(&name), &client).await;
    }
}

async fn check_merge(seed: u64, folder: &Folder, client: &Client) {
    // Few changes, because most branches with many cannot be merged.
    let choices = Choices {
        seed,
        migrations: Vec::new(),
        one_in: 60,
    };
    let base = RandomSchema::new(&choices).snapshot(BASE, NO_MIGRATION);
    write(folder, BASE, &base);

    // The first digit of a number is the branch, and the second one the migration in it.
    let numbers: [&[u64]; 2] = match seed % 3 {
        0 => [&[11], &[21]],
        1 => [&[11, 12], &[21]],
        _ => [&[11, 12], &[21, 22]],
    };
    let [ours, theirs] = numbers.map(|numbers| branch(folder, &base, &choices, numbers));
    if ours.concat().is_empty() || theirs.concat().is_empty() || !is_merged(folder) {
        return;
    }

    let nothing = RandomSchema::empty().snapshot(NO_MIGRATION, NO_MIGRATION);
    let orders = [
        [&ours[..], &theirs].concat(),
        [&theirs[..], &ours].concat(),
        in_turn(&ours, &theirs),
    ];
    let mut first: Option<Vec<String>> = None;
    for order in orders {
        let statements = order.concat();
        // No transaction commits, so each order starts with an empty database.
        client.batch_execute("begin").await.unwrap();
        run(seed, client, &base.statements_since(&nothing)).await;
        run(seed, client, &statements).await;
        let database = catalog(client).await;
        client.batch_execute("rollback").await.unwrap();
        match &first {
            Some(first) => assert_same(seed, &database, first, &statements.join("\n")),
            None => first = Some(database),
        }
    }
}

/// The first migration of each branch, and then the second one of each.
fn in_turn(ours: &[Vec<String>], theirs: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut order = Vec::new();
    for position in 0..ours.len().max(theirs.len()) {
        order.extend(ours.get(position).cloned());
        order.extend(theirs.get(position).cloned());
    }
    order
}

/// Writes a migration for each of `numbers` after `base`, and gives the statements of each.
fn branch(
    folder: &Folder,
    base: &Snapshot,
    choices: &Choices,
    numbers: &[u64],
) -> Vec<Vec<String>> {
    let mut choices = choices.clone();
    let mut schema = RandomSchema::new(&choices);
    let mut previous = base.clone();
    let mut previous_id = BASE.to_owned();
    let mut migrations = Vec::new();
    for number in numbers {
        choices = choices.after(*number);
        let next = RandomSchema::new(&choices);
        let renames = next.renames_since(&schema);
        let id = number.to_string();
        let snapshot = next.snapshot(&id, &previous_id);
        let snapshot = snapshot.after(&previous, &renames).unwrap();
        migrations.push(snapshot.statements_since(&previous));
        write(folder, &id, &snapshot);
        (schema, previous, previous_id) = (next, snapshot, id);
    }
    migrations
}

/// Only its snapshot matters for a merge.
fn write(folder: &Folder, id: &str, snapshot: &Snapshot) {
    let folder = folder.path.join(format!("202601010000{id:0>2}_migration"));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("snapshot.json"), snapshot.to_json().unwrap()).unwrap();
    fs::write(folder.join("migration.sql"), "").unwrap();
}

/// Whether `generate --merge` finds no conflict. No schema in Rust fits the random one, so it
/// writes nothing in any case.
fn is_merged(folder: &Folder) -> bool {
    let args = ["generate", "--merge", "--name", "merge"];
    match run_with_args(&Schema::new(), &folder.path, args) {
        Err(CommandError::MoreThanAMerge { .. }) => true,
        Err(CommandError::BranchesConflict { .. }) => false,
        other => panic!("{other:?}"),
    }
}
