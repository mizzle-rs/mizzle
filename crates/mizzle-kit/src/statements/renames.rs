//! The statements that give things their new names, or move them to another Postgres schema.

use super::step::Step;
use crate::change_sql::{
    move_enum, move_table, rename_column, rename_constraint, rename_enum, rename_index,
    rename_schema, rename_table,
};
use crate::entity::Entity;
use crate::sequence::{move_sequence, rename_sequence};
use crate::views::{move_view, rename_view};

/// The statements for `renames`, which are pairs of old and new.
pub(super) fn rename(renames: &[(Entity, Entity)]) -> Vec<(Step, String)> {
    let mut statements = Vec::new();
    for rename in renames {
        match rename {
            (Entity::Schema(old), Entity::Schema(new)) => {
                statements.push((Step::RenameSchema, rename_schema(old, new)));
            }
            (Entity::Enum(old), Entity::Enum(new)) => {
                if old.schema != new.schema {
                    statements.push((Step::MoveEnum, move_enum(old, &new.schema)));
                }
                if old.name != new.name {
                    let sql = rename_enum(&new.schema, &old.name, &new.name);
                    statements.push((Step::RenameEnum, sql));
                }
            }
            (Entity::Sequence(old), Entity::Sequence(new)) => {
                if old.schema != new.schema {
                    statements.push((Step::MoveSequence, move_sequence(old, &new.schema)));
                }
                if old.name != new.name {
                    let sql = rename_sequence(&new.schema, &old.name, &new.name);
                    statements.push((Step::RenameSequence, sql));
                }
            }
            (Entity::Table(old), Entity::Table(new)) => {
                if old.name != new.name {
                    statements.push((Step::RenameTable, rename_table(old, &new.name)));
                }
                if old.schema != new.schema {
                    statements.push((Step::MoveTable, move_table(&old.schema, new)));
                }
            }
            (Entity::Column(old), Entity::Column(new)) => {
                statements.push((Step::RenameColumn, rename_column(old, new)));
            }
            (Entity::View(old), Entity::View(new)) => {
                if old.name != new.name {
                    statements.push((Step::RenameView, rename_view(old, &new.name)));
                }
                if old.schema != new.schema {
                    statements.push((Step::MoveView, move_view(old, new)));
                }
            }
            (Entity::ForeignKey(old), Entity::ForeignKey(new)) => {
                // Its table moves later.
                let schema = schema_before_the_move(&old.schema, &old.table, renames);
                let schema = schema.unwrap_or(&old.schema);
                let sql = rename_constraint(schema, &old.table, &old.name, &new.name);
                statements.push((Step::RenameForeignKey, sql));
            }
            (Entity::Check(old), Entity::Check(new)) => {
                let sql = rename_constraint(&old.schema, &old.table, &old.name, &new.name);
                statements.push((Step::RenameCheck, sql));
            }
            (Entity::UniqueConstraint(old), Entity::UniqueConstraint(new)) => {
                let sql = rename_constraint(&old.schema, &old.table, &old.name, &new.name);
                statements.push((Step::RenameUniqueConstraint, sql));
            }
            (Entity::PrimaryKey(old), Entity::PrimaryKey(new)) => {
                let sql = rename_constraint(&old.schema, &old.table, &old.name, &new.name);
                statements.push((Step::RenamePrimaryKey, sql));
            }
            (Entity::Index(old), Entity::Index(new)) => {
                statements.push((Step::RenameIndex, rename_index(old, &new.name)));
            }
            _ => {}
        }
    }
    statements
}

/// The schema that a table which moves to another one has before that. `schema` and `table` are
/// its new names.
pub(super) fn schema_before_the_move<'a>(
    schema: &str,
    table: &str,
    renames: &'a [(Entity, Entity)],
) -> Option<&'a String> {
    renames.iter().find_map(|rename| match rename {
        (Entity::Table(old), Entity::Table(new))
            if old.schema != new.schema && new.schema == schema && new.name == table =>
        {
            Some(&old.schema)
        }
        _ => None,
    })
}
