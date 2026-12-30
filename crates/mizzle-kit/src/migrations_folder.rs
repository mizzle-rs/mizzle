//! [`MigrationsFolder`]: the folder with the migrations of a service. Each
//! migration is a folder in it, as drizzle-kit writes them:
//!
//! ```text
//! migrations/
//!   mod.rs                          all migrations as Rust, for the binary
//!   20261224120000_create_orders/
//!     migration.sql
//!     snapshot.json                 names the migration before it by its id
//! ```

use std::path::{Path, PathBuf};
use std::{fs, io};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use crate::merge::ends_of;
use crate::snapshot::{NO_MIGRATION, Snapshot};

const SQL_FILE: &str = "migration.sql";
const SNAPSHOT_FILE: &str = "snapshot.json";

/// The time in front of a name, in UTC.
const TIME_FORMAT: &str = "%Y%m%d%H%M%S";
const TIME_LENGTH: usize = 14;

/// Why the migrations folder cannot be used.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FolderError {
    /// The file system refused to read or write something.
    #[error("cannot access `{}`: {error}", path.display())]
    Io {
        /// The file or the folder.
        path: PathBuf,
        /// The error of the operating system.
        error: io::Error,
    },
    /// A `snapshot.json` is broken, or another version of drizzle-kit wrote it.
    #[error("`{}` is not a snapshot of format 8: {error}", path.display())]
    InvalidSnapshot {
        /// The file.
        path: PathBuf,
        /// What is wrong in it.
        error: serde_json::Error,
    },
    /// Only one of the two files of a migration is there.
    #[error(
        "migration `{migration}` has no `{file}`: restore the file from git, or delete the folder"
    )]
    MissingFile {
        /// The name of the migration.
        migration: String,
        /// The name of the missing file.
        file: &'static str,
    },
    /// The name of a migration says when it was written, and this one does not.
    #[error(
        "migration `{migration}` does not start with a time, \
         such as `20261224120000_create_orders`: rename its folder"
    )]
    NameWithoutTime {
        /// The name of the migration.
        migration: String,
    },
    /// The migration before this one is not in the folder.
    #[error(
        "migration `{migration}` follows the snapshot {parent_id}, which is not in the folder: \
         restore its migration from git, or delete `{migration}` and every later migration, \
         and run `generate` again"
    )]
    MissingParent {
        /// The name of the migration.
        migration: String,
        /// The id of the missing snapshot.
        parent_id: String,
    },
    /// Migrations run in the order of their names, which must be that of the history.
    #[error(
        "migration `{migration}` follows `{parent}` but sorts before it, \
         so it would run first: rename its folder"
    )]
    SortsBeforeParent {
        /// The name of the migration.
        migration: String,
        /// The name of the migration before it.
        parent: String,
    },
    /// Two migrations have one id, usually because a folder was copied.
    #[error(
        "migration `{migration}` has the id of `{other}` in its `snapshot.json`: delete it, and \
         write a migration of your own with `generate --custom`"
    )]
    RepeatedId {
        /// The name of the migration.
        migration: String,
        /// The name of the earlier migration with this id.
        other: String,
    },
    /// Several migrations are the last one, usually after a merge of two git branches.
    #[error(
        "the history has more than one end, {}: \
         delete one that no shared database has run yet, and run `generate` again. \
         If a shared database has run each of them, run `generate --merge --name <name>`",
        quoted(migrations)
    )]
    SeveralEnds {
        /// The names of the last migrations.
        migrations: Vec<String>,
    },
}

/// The names as `` `a` and `b` ``.
fn quoted(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    names.join(" and ")
}

/// The folder and the migrations in it, sorted by name. Their history was checked.
#[derive(Debug)]
pub(crate) struct MigrationsFolder {
    path: PathBuf,
    migrations: Vec<StoredMigration>,
}

#[derive(Debug)]
struct StoredMigration {
    name: String,
    time: DateTime,
    snapshot: Snapshot,
}

impl MigrationsFolder {
    /// Reads every migration. A folder that does not exist has none.
    pub(crate) fn read(path: &Path) -> Result<Self, FolderError> {
        let mut migrations = Vec::new();
        for name in subfolders(path)? {
            migrations.extend(read_migration(path, name)?);
        }
        migrations.sort_by(|a, b| a.name.cmp(&b.name));
        check_history(&migrations)?;
        Ok(Self {
            path: path.to_owned(),
            migrations,
        })
    }

    /// The snapshot of the last migration, or an empty one when there is none.
    pub(crate) fn last_snapshot(&self) -> Result<Snapshot, FolderError> {
        match ends_of(&self.snapshots()).as_slice() {
            [] => Ok(Snapshot::before_the_first()),
            [end] => Ok((*end).clone()),
            ends => Err(FolderError::SeveralEnds {
                migrations: (self.migrations.iter())
                    .filter(|migration| ends.contains(&&migration.snapshot))
                    .map(|migration| migration.name.clone())
                    .collect(),
            }),
        }
    }

    /// The snapshot of every migration, each one after those that it follows.
    pub(crate) fn snapshots(&self) -> Vec<&Snapshot> {
        self.migrations.iter().map(|it| &it.snapshot).collect()
    }

    /// Writes a migration that follows all others, and returns the path of its SQL.
    /// `mod.rs` does not list it until [`write_mod_rs`](Self::write_mod_rs).
    pub(crate) fn add(
        &mut self,
        name: &str,
        snapshot: Snapshot,
        sql: &str,
    ) -> Result<PathBuf, FolderError> {
        let time = self.next_time();
        let name = format!("{}_{name}", time.strftime(TIME_FORMAT));
        let folder = self.path.join(&name);
        let snapshot_path = folder.join(SNAPSHOT_FILE);
        let sql_path = folder.join(SQL_FILE);

        let json = snapshot
            .to_json()
            .map_err(|error| FolderError::InvalidSnapshot {
                path: snapshot_path.clone(),
                error,
            })?;
        fs::create_dir_all(&folder).map_err(io_error(&folder))?;
        // The snapshot comes last: a migration without it is refused, and a half-written one
        // is no JSON. Half-written SQL would run.
        fs::write(&sql_path, sql).map_err(io_error(&sql_path))?;
        fs::write(&snapshot_path, json).map_err(io_error(&snapshot_path))?;

        self.migrations.push(StoredMigration {
            name,
            time,
            snapshot,
        });
        Ok(sql_path)
    }

    /// Writes the list of all migrations as Rust. It replaces the whole file, which
    /// may have conflict markers of git in it.
    pub(crate) fn write_mod_rs(&self) -> Result<(), FolderError> {
        let path = self.mod_rs_path();
        fs::create_dir_all(&self.path).map_err(io_error(&self.path))?;
        fs::write(&path, self.mod_rs()).map_err(io_error(&path))
    }

    /// Whether [`write_mod_rs`](Self::write_mod_rs) would change nothing. Line ends do
    /// not count, because git can write `\r\n` on Windows.
    pub(crate) fn mod_rs_is_up_to_date(&self) -> Result<bool, FolderError> {
        let path = self.mod_rs_path();
        match fs::read_to_string(&path) {
            Ok(code) => Ok(code.lines().eq(self.mod_rs().lines())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(io_error(&path)(error)),
        }
    }

    pub(crate) fn mod_rs_path(&self) -> PathBuf {
        self.path.join("mod.rs")
    }

    fn mod_rs(&self) -> String {
        let mut code = String::from(
            "//! The migrations of this folder. `generate` writes this file, do not edit it.\n\n\
             use mizzle::Migration;\n\n\
             #[rustfmt::skip]\n\
             pub const MIGRATIONS: &[Migration] = &[\n",
        );
        for StoredMigration { name, .. } in &self.migrations {
            let sql_file = format!("{name}/{SQL_FILE}");
            code.push_str(&format!(
                "    Migration::new({name:?}, include_str!({sql_file:?})),\n"
            ));
        }
        code.push_str("];\n");
        code
    }

    /// Now, or one second after the newest migration when that is later: its author
    /// may have had a clock ahead of this one.
    fn next_time(&self) -> DateTime {
        let now = TimeZone::UTC.to_datetime(Timestamp::now());
        match self.migrations.last() {
            Some(newest) => now.max(newest.time.saturating_add(1.second())),
            None => now,
        }
    }
}

/// The names of the folders in `path`.
fn subfolders(path: &Path) -> Result<Vec<String>, FolderError> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(path)(error)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_error(path))?;
        if entry.path().is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// The migration in the folder `name`, or `None` when the folder is something else.
fn read_migration(path: &Path, name: String) -> Result<Option<StoredMigration>, FolderError> {
    let folder = path.join(&name);
    let snapshot_path = folder.join(SNAPSHOT_FILE);
    let missing_file = match (folder.join(SQL_FILE).exists(), snapshot_path.exists()) {
        (true, true) => None,
        (false, false) => return Ok(None),
        (true, false) => Some(SNAPSHOT_FILE),
        (false, true) => Some(SQL_FILE),
    };
    if let Some(file) = missing_file {
        return Err(FolderError::MissingFile {
            migration: name,
            file,
        });
    }

    let time = name
        .get(..TIME_LENGTH)
        .and_then(|time| DateTime::strptime(TIME_FORMAT, time).ok());
    let Some(time) = time else {
        return Err(FolderError::NameWithoutTime { migration: name });
    };

    let json = fs::read_to_string(&snapshot_path).map_err(io_error(&snapshot_path))?;
    let snapshot = Snapshot::from_json(&json).map_err(|error| FolderError::InvalidSnapshot {
        path: snapshot_path,
        error,
    })?;
    Ok(Some(StoredMigration {
        name,
        time,
        snapshot,
    }))
}

/// Fails when a migration follows one that is missing or that sorts after it. So the
/// first of `migrations` follows none, and at least one is not followed.
fn check_history(migrations: &[StoredMigration]) -> Result<(), FolderError> {
    for (position, migration) in migrations.iter().enumerate() {
        let id = migration.snapshot.id();
        if let Some(other) = migrations[..position]
            .iter()
            .find(|other| other.snapshot.id() == id)
        {
            return Err(FolderError::RepeatedId {
                migration: migration.name.clone(),
                other: other.name.clone(),
            });
        }
        for parent_id in migration.snapshot.prev_ids() {
            if parent_id == NO_MIGRATION {
                continue;
            }
            let parent = migrations
                .iter()
                .find(|other| other.snapshot.id() == parent_id);
            let Some(parent) = parent else {
                return Err(FolderError::MissingParent {
                    migration: migration.name.clone(),
                    parent_id: parent_id.clone(),
                });
            };
            if migration.name <= parent.name {
                return Err(FolderError::SortsBeforeParent {
                    migration: migration.name.clone(),
                    parent: parent.name.clone(),
                });
            }
        }
    }
    Ok(())
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> FolderError {
    let path = path.to_owned();
    |error| FolderError::Io { path, error }
}
