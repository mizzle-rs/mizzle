//! [`Snapshot`]: the state of a schema after one migration, as the file
//! `snapshot.json` in its folder. The next migration is the difference to it.

use mizzle::Schema;
use serde::{Deserialize, Serialize};

use crate::default_name::keep_default_names;
use crate::differences::{differences, find_same};
use crate::entity::Entity;
use crate::renamed_entities::RenamedEntities;
use crate::renamed_label::with_new_labels;
use crate::replaced_enums::only_adds_labels;
use crate::schema_entities::schema_entities;
use crate::statements::statements_between;
use crate::{Rename, RenameError, SchemaError};

/// The id in `prevIds` of the first migration, which follows none.
pub(crate) const NO_MIGRATION: &str = "00000000-0000-0000-0000-000000000000";

/// A `snapshot.json` in drizzle-kit's format 8: the whole schema, not only what
/// the migration changed.
///
/// ```
/// use mizzle::{Schema, Table};
/// use mizzle_kit::Snapshot;
///
/// #[derive(Table)]
/// #[table(name = "users")]
/// struct User {
///     #[column(primary_key)]
///     id: i64,
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let schema = Schema::new().table(users);
/// let no_migration = "00000000-0000-0000-0000-000000000000";
/// let snapshot = Snapshot::new(&schema, "9aa0da26-2827-4763-88a4-7a10cf210150", [no_migration])?;
/// assert!(snapshot.to_json()?.contains(r#""name": "users_pkey""#));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    version: Version,
    dialect: Dialect,
    id: String,
    prev_ids: Vec<String>,
    ddl: Vec<Entity>,
    /// What this migration renamed, such as `public.users->public.accounts`.
    renames: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Version {
    #[serde(rename = "8")]
    V8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Dialect {
    #[serde(rename = "postgres")]
    Postgres,
}

impl Snapshot {
    /// The state of `schema`. `id` is a new UUID, and `previous_ids` are the ids of
    /// the snapshots that this one follows, one unless it merges two branches.
    ///
    /// # Errors
    ///
    /// Fails when a migration cannot create a table of the schema, for example
    /// because a column has no Postgres type. The error lists every mistake.
    pub fn new<I>(
        schema: &Schema,
        id: impl Into<String>,
        previous_ids: I,
    ) -> Result<Self, SchemaError>
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        Ok(Self {
            version: Version::V8,
            dialect: Dialect::Postgres,
            id: id.into(),
            prev_ids: previous_ids.into_iter().map(Into::into).collect(),
            ddl: schema_entities(schema)?,
            renames: Vec::new(),
        })
    }

    /// This snapshot as the one after `previous`, with what was renamed in between.
    ///
    /// An index or a constraint without a name of its own keeps the name that it has in
    /// `previous`, because Postgres does not rename it with its table or its columns.
    ///
    /// ```
    /// use mizzle::{Schema, Table};
    /// use mizzle_kit::{Rename, Snapshot};
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     #[column(primary_key)]
    ///     id: i64,
    /// }
    ///
    /// #[derive(Table)]
    /// #[table(name = "accounts")]
    /// struct Account {
    ///     #[column(primary_key)]
    ///     id: i64,
    /// }
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let first = Snapshot::new(&Schema::new().table(users), "first-id", Vec::<String>::new())?;
    /// let second = Snapshot::new(&Schema::new().table(accounts), "second-id", ["first-id"])?
    ///     .after(&first, &[Rename::table("public.users", "accounts")])?;
    /// assert_eq!(
    ///     second.statements_since(&first),
    ///     ["ALTER TABLE \"users\" RENAME TO \"accounts\";"]
    /// );
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Fails when `previous` does not have the old name of a rename, or this snapshot does
    /// not have the new one. Also fails when the rename of a constraint or an index has the
    /// names of a column that is not renamed with it.
    pub fn after(mut self, previous: &Self, renames: &[Rename]) -> Result<Self, RenameError> {
        let renamed = RenamedEntities::new(&previous.ddl, &self.ddl, renames)?;
        keep_default_names(&renamed.entities, &mut self.ddl);
        self.renames = renamed.texts();
        let (read_back, _) = self.compared_with(previous);
        renamed.refuse_other_columns(&read_back)?;
        Ok(self)
    }

    /// The state before the first migration: nothing.
    pub(crate) fn before_the_first() -> Self {
        Self::of_entities(NO_MIGRATION, Vec::new())
    }

    /// A state that no file has, only to compare another one with it.
    pub(crate) fn of_entities(id: &str, entities: Vec<Entity>) -> Self {
        Self {
            version: Version::V8,
            dialect: Dialect::Postgres,
            id: id.to_owned(),
            prev_ids: Vec::new(),
            ddl: entities,
            renames: Vec::new(),
        }
    }

    /// This state with `entities`, each in place of the one that has its kind and its name.
    pub(crate) fn with_entities(&self, entities: &[&Entity]) -> Self {
        let mut snapshot = self.clone();
        let is_replaced = |old: &Entity| entities.iter().any(|new| new.is_same(old));
        snapshot.ddl.retain(|old| !is_replaced(old));
        snapshot.ddl.extend(entities.iter().copied().cloned());
        snapshot
    }

    /// The snapshot of a migration after this one that does not change the schema.
    pub(crate) fn repeated(self, id: String) -> Self {
        Self {
            id,
            prev_ids: vec![self.id],
            renames: Vec::new(),
            ..self
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn prev_ids(&self) -> &[String] {
        &self.prev_ids
    }

    pub(crate) fn entities(&self) -> &[Entity] {
        &self.ddl
    }

    /// Whether `previous` is a snapshot directly before this one.
    pub(crate) fn follows(&self, previous: &Self) -> bool {
        self.prev_ids.contains(&previous.id)
    }

    /// The SQL statements that lead from `previous` to this snapshot, in the order in
    /// which they must run. The list is empty when nothing changed.
    ///
    /// They can lose data. A table, a column or a sequence that is gone is dropped, also when
    /// it only has a new name and [`after`](Self::after) was not told so. A column with a
    /// narrower type gets shorter values, and one that becomes generated gets computed values.
    /// The command `generate` asks before all of them. It also refuses a new constraint or
    /// sequence whose name is taken, for which Postgres chooses another name or fails.
    ///
    /// Postgres refuses to use a new label of an enum in the transaction that adds it, so the
    /// command `generate` writes `ALTER TYPE .. ADD VALUE` into a migration of its own when
    /// there are other statements. This list has all of them.
    ///
    /// ```
    /// use mizzle::{Schema, Table};
    /// use mizzle_kit::Snapshot;
    ///
    /// #[derive(Table)]
    /// #[table(name = "users")]
    /// struct User {
    ///     #[column(primary_key)]
    ///     id: i64,
    ///     name: String,
    /// }
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let no_migration = "00000000-0000-0000-0000-000000000000";
    /// let id = "9aa0da26-2827-4763-88a4-7a10cf210150";
    /// let empty = Snapshot::new(&Schema::new(), no_migration, Vec::<String>::new())?;
    /// let first = Snapshot::new(&Schema::new().table(users), id, [no_migration])?;
    /// assert_eq!(
    ///     first.statements_since(&empty),
    ///     ["CREATE TABLE \"users\" (\n\t\"id\" bigint PRIMARY KEY,\n\t\"name\" text NOT NULL\n);\n"]
    /// );
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn statements_since(&self, previous: &Self) -> Vec<String> {
        let (previous, current) = self.compared_with(previous);
        statements_between(&previous, &current)
    }

    /// What a migration from `previous` to this snapshot would change, one text each.
    pub(crate) fn differences_since(&self, previous: &Self) -> Vec<String> {
        let (previous, current) = self.compared_with(previous);
        differences(&previous.entities, &current)
    }

    /// The snapshot of a migration after `previous` that only adds the new labels of this
    /// one to its enums. Nothing is renamed yet.
    pub(crate) fn only_new_labels_since(&self, previous: &Self, id: String) -> Self {
        let mut labels = previous.clone().repeated(id);
        // The same entities in the same order, with their new names.
        let (renamed, current) = self.compared_with(previous);
        for (entity, renamed) in labels.ddl.iter_mut().zip(&renamed.entities) {
            if let (Entity::Enum(old), Entity::Enum(renamed_enum)) = (entity, renamed)
                && let Some(Entity::Enum(new)) = find_same(&current, renamed)
                && only_adds_labels(renamed_enum, new)
            {
                old.values = with_new_labels(old, renamed_enum, new);
            }
        }
        labels
    }

    /// This snapshot as the one directly after `previous`.
    pub(crate) fn following(self, previous: &Self) -> Self {
        Self {
            prev_ids: vec![previous.id.clone()],
            ..self
        }
    }

    /// The entities of both, so that only real changes differ: `previous` has the new
    /// names, and this snapshot has the old default names.
    pub(crate) fn compared_with(&self, previous: &Self) -> (RenamedEntities, Vec<Entity>) {
        let previous = RenamedEntities::from_file(&previous.ddl, &self.ddl, &self.renames);
        let mut current = self.ddl.clone();
        keep_default_names(&previous.entities, &mut current);
        (previous, current)
    }

    /// The text of the file.
    ///
    /// # Errors
    ///
    /// Fails when serde cannot write the snapshot, which no schema causes.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Reads the text of the file.
    ///
    /// # Errors
    ///
    /// Fails when the text is not a snapshot in format 8, or when it has something
    /// that this crate does not know, such as a policy.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}
