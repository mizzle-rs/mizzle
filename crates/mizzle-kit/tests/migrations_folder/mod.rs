//! A migrations folder under `target/tmp`, for the tests of the commands.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]
#![allow(dead_code, reason = "not every test file uses every helper")]

use std::fs;
use std::path::PathBuf;

use mizzle::Schema;
use mizzle_kit::run_with_args;
use serde_json::{Value as Json, json};

/// A migrations folder for one test.
pub struct Folder {
    pub path: PathBuf,
}

impl Folder {
    /// The folder does not exist yet. `test` is the name of the test.
    pub fn new(test: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
        let folder = Self { path };
        for old in [&folder.path, &folder.other_branches()] {
            if old.exists() {
                fs::remove_dir_all(old).unwrap();
            }
        }
        folder
    }

    /// Where the migrations of other git branches are.
    fn other_branches(&self) -> PathBuf {
        self.path.with_extension("other_branches")
    }

    /// The message of the command, or the text of its error.
    pub fn run(&self, schema: &Schema, args: &[&str]) -> Result<String, String> {
        run_with_args(schema, &self.path, args.iter().copied()).map_err(|error| error.to_string())
    }

    /// Generates a migration and gives the name of its folder.
    pub fn generate(&self, schema: &Schema, name: &str) -> String {
        self.run(schema, &["generate", "--name", name]).unwrap();
        self.newest()
    }

    /// `generate --name next` with more arguments. Gives its message, or the text of its error.
    pub fn generate_next(&self, schema: &Schema, args: &[&str]) -> Result<String, String> {
        self.run(schema, &[&["generate", "--name", "next"], args].concat())
    }

    /// The names of the migrations, oldest first.
    pub fn migrations(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.path)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    pub fn newest(&self) -> String {
        self.migrations().pop().unwrap()
    }

    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.path.join(file)).unwrap()
    }

    pub fn sql(&self, migration: &str) -> String {
        self.read(&format!("{migration}/migration.sql"))
    }

    pub fn snapshot(&self, migration: &str) -> Json {
        serde_json::from_str(&self.read(&format!("{migration}/snapshot.json"))).unwrap()
    }

    pub fn write_snapshot(&self, migration: &str, snapshot: &Json) {
        let path = self.path.join(migration).join("snapshot.json");
        fs::write(path, snapshot.to_string()).unwrap();
    }

    pub fn rename(&self, from: &str, to: &str) {
        fs::rename(self.path.join(from), self.path.join(to)).unwrap();
    }

    pub fn delete(&self, migration: &str) {
        fs::remove_dir_all(self.path.join(migration)).unwrap();
    }

    /// The path of a file, as an error message shows it.
    pub fn display(&self, file: &str) -> String {
        self.path.join(file).display().to_string()
    }

    /// Takes a migration out of the folder, as a switch to another git branch does.
    pub fn move_to_other_branch(&self, migration: &str) {
        let other_branches = self.other_branches();
        fs::create_dir_all(&other_branches).unwrap();
        fs::rename(self.path.join(migration), other_branches.join(migration)).unwrap();
    }

    /// Puts every migration of the other git branches back into the folder.
    pub fn bring_other_branches_back(&self) {
        for entry in fs::read_dir(self.other_branches()).unwrap() {
            let entry = entry.unwrap();
            fs::rename(entry.path(), self.path.join(entry.file_name())).unwrap();
        }
    }

    /// Adds a migration beside `migration`, after the same one, as a merge of two git
    /// branches does. Gives the name of its folder.
    pub fn add_other_branch(&self, migration: &str) -> &'static str {
        let mut snapshot = self.snapshot(migration);
        snapshot["id"] = json!("the-id-of-the-other-branch");
        let theirs = "29990101000000_theirs";
        let folder = self.path.join(theirs);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("migration.sql"), self.sql(migration)).unwrap();
        fs::write(folder.join("snapshot.json"), snapshot.to_string()).unwrap();
        theirs
    }
}
