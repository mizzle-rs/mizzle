//! Migrations folders with two git branches, for the tests of `generate --merge`. A test file
//! that uses it also has `mod migration` and `mod migrations_folder`.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]
#![allow(dead_code, reason = "not every test file uses every helper")]

use mizzle::Schema;

use crate::migration;
use crate::migrations_folder::Folder;

pub const MERGE: [&str; 4] = ["generate", "--merge", "--name", "merge"];

/// The migrations of one git branch: the schema after each, and further arguments.
pub type Branch<'a> = &'a [(Schema, &'a [&'a str])];

/// A folder where two git branches follow the migration to `base`. Gives the names of the
/// first migration and of those of both branches.
pub fn two_branches(test: &str, base: &Schema, branches: [Branch<'_>; 2]) -> (Folder, Vec<String>) {
    let folder = Folder::new(test);
    let first = folder.generate(base, "base");
    let mut names = vec![first.clone()];
    for (branch, name) in branches.into_iter().zip(["ours", "theirs"]) {
        for (schema, args) in branch {
            let args = [&["generate", "--name", name], *args].concat();
            folder.run(schema, &args).unwrap();
            names.push(folder.newest());
        }
        for migration in folder.migrations() {
            if migration != first {
                folder.move_to_other_branch(&migration);
            }
        }
    }
    folder.bring_other_branches_back();
    (folder, names)
}

/// Checks that `generate --merge` names exactly these conflicts, whichever branch is newer.
pub fn assert_refused(
    test: &str,
    base: &Schema,
    [ours, theirs]: [Branch<'_>; 2],
    conflicts: &[&str],
) {
    let list = format!(" together:\n- {}\n\n", conflicts.join("\n- "));
    for (order, branches) in [("", [ours, theirs]), ("_reversed", [theirs, ours])] {
        let (folder, _) = two_branches(&format!("{test}{order}"), base, branches);
        let migrations = folder.migrations();

        let error = folder.run(base, &MERGE).unwrap_err();

        assert!(error.contains(&list), "{test}{order}: {error}");
        assert_eq!(folder.migrations(), migrations);
    }
}

/// Merges two branches of one migration each, and runs them on Postgres in both orders.
pub async fn assert_merged(test: &str, base: &Schema, branches: [Branch<'_>; 2], both: &Schema) {
    let (folder, names) = two_branches(test, base, branches);
    folder.run(both, &MERGE).unwrap();
    folder.run(both, &["check"]).unwrap();
    for order in [[0, 1, 2], [0, 2, 1]] {
        migration::run(&order.map(|migration| folder.sql(&names[migration]))).await;
    }
}
