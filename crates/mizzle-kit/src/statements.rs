//! The statements that lead from one list of entities to the next, as `ddlDiff`
//! does (`drizzle-kit/src/dialects/postgres/diff.ts:70`). Each function below gives
//! its statements with a [`Step`], and the steps put them in order.

mod foreign_keys;
mod renames;
mod step;

use foreign_keys::change_foreign_keys;
use renames::rename;
use step::Step;

use crate::alter_column::{alter_column, drop_expression};
use crate::change_sql::{
    drop_column, drop_constraint, drop_enum, drop_index, drop_schema, drop_table, rename_label,
    replace_check,
};
use crate::converted_columns::ConvertedColumns;
use crate::create_sql::{
    NewTable, add_check, add_column, add_foreign_key, add_primary_key, add_unique_constraint,
    create_enum, create_index, create_schema, create_table, is_written_on_its_column,
};
use crate::dependencies::is_dropped_with;
use crate::differences::{changed, find_same, missing_in, primary_key};
use crate::entity::{ColumnEntity, Entity, PrimaryKeyEntity, TableEntity};
use crate::recreated_columns::RecreatedColumns;
use crate::renamed_entities::RenamedEntities;
use crate::replaced_enums::{ReplacedEnums, add_labels, only_adds_labels};
use crate::sequence::{alter_sequence, create_sequence, drop_sequence};
use crate::view_options::alter_view;
use crate::views::{ChangesUnderViews, ReplacedViews, create_view, drop_view};

/// An entity that changed, before and after the migration.
type Change<'a> = (&'a Entity, &'a Entity);

/// What a migration changes, for the functions that write its statements.
struct Migration<'a> {
    /// The state before the migration, but with the new names.
    previous: &'a [Entity],
    /// `previous` without the recreated columns, and without what Postgres drops together with
    /// them. A recreated column is dropped, and then it is new.
    kept: &'a [Entity],
    current: &'a [Entity],
    /// Pairs of old and new.
    renames: &'a [(Entity, Entity)],
    /// What `current` does not have. A table stands for its columns, indexes and constraints,
    /// because Postgres drops them together.
    removed: Vec<&'a Entity>,
    /// What differs between `kept` and `current`.
    changed: Vec<Change<'a>>,
    converted_columns: ConvertedColumns<'a>,
    recreated_columns: RecreatedColumns<'a>,
    replaced_enums: ReplacedEnums<'a>,
}

impl Migration<'_> {
    fn is_new(&self, entity: &Entity) -> bool {
        find_same(self.kept, entity).is_none()
    }

    /// Whether Postgres drops `entity`, an index or a constraint, together with a removed column.
    fn drops_a_column_of(&self, entity: &Entity) -> bool {
        (self.removed.iter()).any(
            |removed| matches!(removed, Entity::Column(column) if is_dropped_with(entity, column)),
        )
    }

    /// Whether `key` has a new generated column. Such a column is added later than the others,
    /// and the key after it.
    fn has_new_generated_column(&self, key: &PrimaryKeyEntity) -> bool {
        self.current.iter().any(|entity| {
            matches!(entity, Entity::Column(column)
                if column.generated.is_some() && key.columns.contains(&column.name))
                && entity.belongs_to(&key.schema, &key.table)
                && self.is_new(entity)
        })
    }

    /// Whether the statement that adds a generated column creates `key` too, as in Drizzle.
    fn is_added_with_its_column(&self, key: &PrimaryKeyEntity) -> bool {
        let old_key = primary_key(self.kept, &key.schema, &key.table);
        let is_new = old_key.is_none_or(|old_key| old_key.name != key.name);
        is_new && is_written_on_its_column(key) && self.has_new_generated_column(key)
    }
}

/// The statements that lead from `previous`, before its renames, to `current`.
pub(crate) fn statements_between(previous: &RenamedEntities, current: &[Entity]) -> Vec<String> {
    let RenamedEntities {
        entities: previous,
        renames,
        labels,
    } = previous;
    let all_changed = changed(previous, current);
    let mut replaced_enums = ReplacedEnums::new(previous, current, &all_changed, renames);
    let converted_columns = ConvertedColumns::new(&all_changed, renames, &replaced_enums);
    let recreated_columns = RecreatedColumns::new(previous, current, renames, &converted_columns);
    replaced_enums.leave_out(&recreated_columns);
    let kept = recreated_columns.remove_from(previous);
    let migration = Migration {
        previous,
        kept: &kept,
        current,
        renames,
        removed: missing_in(current, previous),
        changed: changed(&kept, current),
        converted_columns,
        recreated_columns,
        replaced_enums,
    };

    let mut statements = rename(renames);
    let rename_labels = labels.iter().map(rename_label);
    statements.extend(rename_labels.map(|sql| (Step::RenameLabel, sql)));
    statements.extend(create_new(&migration));
    statements.extend(change_enums(&migration));
    statements.extend(alter_sequences(&migration));
    statements.extend(drop_removed(&migration));
    statements.extend(drop_recreated_columns(&migration));
    statements.extend(alter_columns(&migration));
    statements.extend(replace_changed(&migration));
    statements.extend(create_again(&migration));
    statements.extend(change_foreign_keys(&migration));
    statements.extend(replace_views(&migration));
    // The sort is stable, so each step keeps the order of the schema.
    statements.sort_by_key(|(step, _)| *step);
    statements.into_iter().map(|(_, sql)| sql).collect()
}

fn create_new(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let new_entities: Vec<&Entity> = (migration.current.iter())
        .filter(|entity| migration.is_new(entity))
        .collect();
    let is_in_new_table = |entity: &Entity| {
        new_entities.iter().any(|new| {
            matches!(new, Entity::Table(table) if entity.belongs_to(&table.schema, &table.name))
        })
    };

    let mut statements = Vec::new();
    for &entity in &new_entities {
        let statement = match entity {
            Entity::Schema(schema) => (Step::CreateSchema, create_schema(schema)),
            Entity::Enum(new) => (Step::CreateEnum, create_enum(new)),
            Entity::Sequence(new) => (Step::CreateSequence, create_sequence(new)),
            Entity::Table(table) => create_new_table(table, migration),
            Entity::Index(index) => (Step::CreateIndex, create_index(index)),
            Entity::ForeignKey(key) => (Step::AddForeignKey, add_foreign_key(key)),
            // See `replace_views`.
            Entity::View(_) => continue,
            // `create table` holds the four kinds below.
            _ if is_in_new_table(entity) => continue,
            Entity::Column(column) => add_new_column(column, migration),
            Entity::PrimaryKey(key) if migration.is_added_with_its_column(key) => continue,
            Entity::PrimaryKey(key) if migration.has_new_generated_column(key) => {
                (Step::AddPrimaryKeyOfGeneratedColumn, add_primary_key(key))
            }
            Entity::PrimaryKey(key) => (Step::AddPrimaryKey, add_primary_key(key)),
            Entity::UniqueConstraint(constraint) => {
                (Step::AddUniqueConstraint, add_unique_constraint(constraint))
            }
            Entity::Check(check) => (Step::AddCheck, add_check(check)),
        };
        statements.push(statement);
    }
    statements
}

fn create_new_table(table: &TableEntity, migration: &Migration<'_>) -> (Step, String) {
    let mut new = NewTable {
        table,
        columns: Vec::new(),
        primary_key: None,
        unique_constraints: Vec::new(),
        checks: Vec::new(),
    };
    let mut step = Step::CreateTable;
    for entity in migration.current {
        if !entity.belongs_to(&table.schema, &table.name) {
            continue;
        }
        if migration.replaced_enums.are_used_by(entity) {
            step = Step::CreateTableOfReplacedEnum;
        }
        match entity {
            Entity::Column(column) => new.columns.push(column),
            Entity::PrimaryKey(key) => new.primary_key = Some(key),
            Entity::UniqueConstraint(constraint) => new.unique_constraints.push(constraint),
            Entity::Check(check) => new.checks.push(check),
            // They have statements of their own.
            _ => {}
        }
    }
    (step, create_table(&new))
}

fn add_new_column(column: &ColumnEntity, migration: &Migration<'_>) -> (Step, String) {
    let key = primary_key(migration.current, &column.schema, &column.table);
    let with_key = key.is_some_and(|key| {
        key.columns.contains(&column.name) && migration.is_added_with_its_column(key)
    });
    let step = if column.generated.is_some() {
        Step::AddGeneratedColumn
    } else {
        Step::AddColumn
    };
    (step, add_column(column, key, with_key))
}

fn change_enums(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for (old, new) in &migration.changed {
        if let (Entity::Enum(old), Entity::Enum(new)) = (old, new)
            && only_adds_labels(old, new)
        {
            let add = add_labels(old, new).into_iter();
            statements.extend(add.map(|sql| (Step::AddLabel, sql)));
        }
    }
    let replace = migration.replaced_enums.statements().into_iter();
    statements.extend(replace.map(|sql| (Step::ReplaceEnum, sql)));
    statements
}

fn alter_sequences(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for (old, new) in &migration.changed {
        if let (Entity::Sequence(old), Entity::Sequence(new)) = (old, new) {
            statements.push((Step::AlterSequence, alter_sequence(old, new)));
        }
    }
    statements
}

fn drop_removed(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for &entity in &migration.removed {
        let statement = match entity {
            Entity::Schema(old) => (Step::DropSchema, drop_schema(old)),
            Entity::Enum(old) => (Step::DropEnum, drop_enum(old)),
            Entity::Sequence(old) => (Step::DropSequence, drop_sequence(old)),
            Entity::Table(old) => (Step::DropTable, drop_table(old)),
            Entity::Column(old) => {
                let step = if old.generated.is_some() {
                    Step::DropGeneratedColumn
                } else if migration.replaced_enums.are_used_by(entity) {
                    Step::DropColumnOfReplacedEnum
                } else {
                    Step::DropColumn
                };
                (step, drop_column(old))
            }
            Entity::Index(old) => (Step::DropIndex, drop_index(old)),
            Entity::PrimaryKey(old) => {
                let sql = drop_constraint(&old.schema, &old.table, &old.name);
                (Step::DropPrimaryKey, sql)
            }
            Entity::UniqueConstraint(old) => {
                let sql = drop_constraint(&old.schema, &old.table, &old.name);
                (Step::DropUniqueConstraint, sql)
            }
            Entity::Check(old) => {
                let sql = drop_constraint(&old.schema, &old.table, &old.name);
                (Step::DropCheck, sql)
            }
            // See `change_foreign_keys` and `replace_views`.
            Entity::ForeignKey(_) | Entity::View(_) => continue,
        };
        statements.push(statement);
    }
    statements
}

fn drop_recreated_columns(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let drop = |column: &ColumnEntity| {
        let step = if column.generated.is_some() {
            Step::DropGeneratedColumn
        } else {
            Step::DropColumnThatBecomesGenerated
        };
        (step, drop_column(column))
    };
    migration.recreated_columns.iter().map(drop).collect()
}

fn alter_columns(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for (old, new) in &migration.changed {
        if let (Entity::Column(old), Entity::Column(new)) = (old, new) {
            if old.generated.is_some() && new.generated.is_none() {
                statements.push((Step::DropExpression, drop_expression(new)));
            }
            let key = primary_key(migration.current, &new.schema, &new.table);
            // A key with a new generated column is added later.
            let in_primary_key = key.is_some_and(|key| {
                key.columns.contains(&new.name) && !migration.has_new_generated_column(key)
            });
            let old = migration.replaced_enums.column_after(old, new);
            let alter = alter_column(&old, new, in_primary_key).into_iter();
            statements.extend(alter.map(|sql| (Step::AlterColumn, sql)));
        }
    }
    statements
}

/// The indexes and constraints that changed, without the foreign keys. One that lost a
/// column is only created, because Postgres dropped the old one with the column.
fn replace_changed(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for (old, new) in &migration.changed {
        // See `create_again`.
        if migration.converted_columns.are_named_in(old) {
            continue;
        }
        let is_gone = migration.drops_a_column_of(old);
        match new {
            Entity::PrimaryKey(new) => {
                if !is_gone {
                    let sql = drop_constraint(&new.schema, &new.table, &new.name);
                    statements.push((Step::ReplacePrimaryKey, sql));
                }
                let step = if migration.has_new_generated_column(new) {
                    Step::AddPrimaryKeyOfGeneratedColumn
                } else {
                    Step::ReplacePrimaryKey
                };
                statements.push((step, add_primary_key(new)));
            }
            Entity::UniqueConstraint(new) if is_gone => {
                statements.push((Step::AddUniqueConstraint, add_unique_constraint(new)));
            }
            Entity::UniqueConstraint(new) => {
                let sql = drop_constraint(&new.schema, &new.table, &new.name);
                statements.push((Step::ReplaceUniqueConstraint, sql));
                statements.push((Step::ReplaceUniqueConstraint, add_unique_constraint(new)));
            }
            Entity::Index(new) if is_gone => {
                statements.push((Step::CreateIndex, create_index(new)));
            }
            Entity::Index(new) => {
                statements.push((Step::ReplaceIndex, drop_index(new)));
                statements.push((Step::ReplaceIndex, create_index(new)));
            }
            Entity::Check(new) if is_gone => statements.push((Step::AddCheck, add_check(new))),
            Entity::Check(new) => statements.push((Step::ReplaceCheck, replace_check(new))),
            // They have functions of their own.
            Entity::ForeignKey(_)
            | Entity::Schema(_)
            | Entity::Enum(_)
            | Entity::Table(_)
            | Entity::Column(_)
            | Entity::Sequence(_)
            | Entity::View(_) => {}
        }
    }
    statements
}

/// The checks and the indexes with an expression that names a converted column, or that casts to
/// an enum which is created again. They are dropped before that and created after it, also when
/// they did not change themselves, which Drizzle does not do.
fn create_again(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for old in migration.kept {
        if !migration.converted_columns.are_named_in(old) {
            continue;
        }
        // `drop_removed` has the statement for one that is gone.
        match find_same(migration.current, old) {
            Some(Entity::Index(new)) => {
                statements.push((Step::DropIndex, drop_index(new)));
                statements.push((Step::CreateIndex, create_index(new)));
            }
            Some(Entity::Check(new)) => {
                let drop = drop_constraint(&new.schema, &new.table, &new.name);
                statements.push((Step::DropCheck, drop));
                statements.push((Step::AddCheck, add_check(new)));
            }
            _ => {}
        }
    }
    statements
}

/// Drops and creates the views with another query, and those that Postgres cannot keep while
/// something under them changes. The others only get their new options.
fn replace_views(migration: &Migration<'_>) -> Vec<(Step, String)> {
    let views = ReplacedViews::new(
        migration.previous,
        migration.current,
        migration.renames,
        &changes_under_views(migration),
    );
    let drop = (views.dropped.iter()).map(|view| (Step::DropView, drop_view(view)));
    let alter = (views.kept.iter())
        .flat_map(|(old, new)| alter_view(old, new))
        .map(|sql| (Step::AlterView, sql));
    let create = (views.created.iter()).map(|view| (Step::CreateView, create_view(view)));
    drop.chain(alter).chain(create).collect()
}

fn changes_under_views<'a>(migration: &'a Migration<'_>) -> ChangesUnderViews<'a> {
    let mut changes = ChangesUnderViews {
        blocked_columns: Vec::new(),
        columns_for_a_star: Vec::new(),
        removed_tables: Vec::new(),
        replaced_enums: migration.replaced_enums.with_old_names().collect(),
    };
    changes
        .blocked_columns
        .extend(migration.converted_columns.iter());
    changes
        .blocked_columns
        .extend(migration.recreated_columns.iter());
    for entity in &migration.removed {
        match entity {
            Entity::Column(column) => changes.blocked_columns.push(column),
            Entity::Table(table) => changes.removed_tables.push(&table.name),
            _ => {}
        }
    }
    let new_entities = missing_in(migration.previous, migration.current);
    let renamed_entities = migration.renames.iter().map(|(_, new)| new);
    for entity in new_entities.into_iter().chain(renamed_entities) {
        if let Entity::Column(column) = entity {
            changes.columns_for_a_star.push(column);
        }
    }
    changes
}
