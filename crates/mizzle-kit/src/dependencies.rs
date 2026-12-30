//! Which entity uses which other one: what Postgres drops together with a column, what a foreign
//! key needs, and what the SQL of a check, an index, a column or a view names.

use crate::entity::{ColumnEntity, Entity, EnumEntity, ForeignKeyEntity};
use crate::names_in_sql::{casts_to, mentions};
use crate::quoting::text_literal;

/// Whether `entity` is an index or a constraint that Postgres drops together with
/// `column`. Dropping it once more would fail.
pub(crate) fn is_dropped_with(entity: &Entity, column: &ColumnEntity) -> bool {
    if !entity.belongs_to(&column.schema, &column.table) {
        return false;
    }
    let name = &column.name;
    match entity {
        Entity::Index(index) => {
            let is_key = (index.columns.iter()).any(|key| !key.is_expression && key.value == *name);
            is_key || uses_in_expression(entity, column)
        }
        Entity::ForeignKey(key) => key.columns.contains(name),
        Entity::PrimaryKey(key) => key.columns.contains(name),
        Entity::UniqueConstraint(constraint) => constraint.columns.contains(name),
        Entity::Check(_) => uses_in_expression(entity, column),
        Entity::Schema(_)
        | Entity::Enum(_)
        | Entity::Table(_)
        | Entity::Column(_)
        | Entity::Sequence(_)
        | Entity::View(_) => false,
    }
}

/// Whether `entity` is a check, a generated column, or an index with an expression or a
/// condition, whose SQL names `column`.
pub(crate) fn uses_in_expression(entity: &Entity, column: &ColumnEntity) -> bool {
    entity.belongs_to(&column.schema, &column.table)
        && (expressions(entity).iter()).any(|sql| mentions(sql, &column.name))
}

/// Whether the SQL of `entity` names the enum or the sequence `used`.
pub(crate) fn uses_enum_or_sequence(entity: &Entity, used: &Entity) -> bool {
    expressions_and_default(entity)
        .iter()
        .any(|sql| match used {
            // `nextval('invoice_numbers')` has the name in a text.
            Entity::Sequence(sequence) => mentions(&sql.replace('\'', " "), &sequence.name),
            Entity::Enum(it) => mentions(sql, &it.name),
            _ => false,
        })
}

/// Whether the SQL of `entity` casts something to the enum `it`, see [`casts_to`].
pub(crate) fn casts_to_enum(entity: &Entity, it: &EnumEntity) -> bool {
    (expressions_and_default(entity).iter()).any(|sql| casts_to(sql, it))
}

/// Whether the SQL of `entity` has `label` as a text, `'placed'`, or in the text of an array,
/// `'{placed,shipped}'`.
pub(crate) fn has_label(entity: &Entity, label: &str) -> bool {
    expressions_and_default(entity).iter().any(|sql| {
        let mut texts = sql.split('\'').skip(1).step_by(2);
        sql.contains(&text_literal(label))
            || texts.any(|text| text.starts_with('{') && text.contains(label))
    })
}

fn expressions_and_default(entity: &Entity) -> Vec<&str> {
    let mut parts = expressions(entity);
    if let Entity::Column(column) = entity {
        parts.extend(column.default.as_deref());
    }
    parts
}

/// The SQL of `entity` that can name a column. The default of a column cannot.
fn expressions(entity: &Entity) -> Vec<&str> {
    match entity {
        Entity::Index(index) => {
            let keys = index.columns.iter().filter(|key| key.is_expression);
            let mut expressions: Vec<&str> = keys.map(|key| key.value.as_str()).collect();
            expressions.extend(index.condition.as_deref());
            expressions
        }
        Entity::Check(check) => vec![&check.value],
        Entity::Column(column) => {
            let generated = column.generated.iter();
            generated.map(|it| it.expression.as_str()).collect()
        }
        Entity::View(view) => vec![&view.definition],
        _ => Vec::new(),
    }
}

/// Whether Postgres refuses to drop `entity` while the foreign key exists: the table
/// and the columns that it references, and what makes these columns unique.
pub(crate) fn needs(key: &ForeignKeyEntity, entity: &Entity) -> bool {
    if let Entity::Table(table) = entity {
        return table.schema == key.schema_to && table.name == key.table_to;
    }
    if !entity.belongs_to(&key.schema_to, &key.table_to) {
        return false;
    }
    match entity {
        Entity::Column(column) => key.columns_to.contains(&column.name),
        Entity::PrimaryKey(target) => same_columns(&target.columns, &key.columns_to),
        Entity::UniqueConstraint(target) => same_columns(&target.columns, &key.columns_to),
        Entity::Index(index) => {
            let columns: Vec<String> = index.columns.iter().map(|key| key.value.clone()).collect();
            index.is_unique && same_columns(&columns, &key.columns_to)
        }
        Entity::Schema(_)
        | Entity::Enum(_)
        | Entity::Table(_)
        | Entity::ForeignKey(_)
        | Entity::Check(_)
        | Entity::Sequence(_)
        | Entity::View(_) => false,
    }
}

/// Whether the foreign key references `column` or belongs to it.
pub(crate) fn uses_column(key: &ForeignKeyEntity, column: &ColumnEntity) -> bool {
    let is_own = column.schema == key.schema && column.table == key.table;
    let is_target = column.schema == key.schema_to && column.table == key.table_to;
    (is_own && key.columns.contains(&column.name))
        || (is_target && key.columns_to.contains(&column.name))
}

/// A foreign key can name the columns of a unique constraint in another order.
fn same_columns(left: &[String], right: &[String]) -> bool {
    left.len() == right.len() && left.iter().all(|column| right.contains(column))
}
