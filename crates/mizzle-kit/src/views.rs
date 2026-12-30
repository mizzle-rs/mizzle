//! The views that a migration drops and creates, as drizzle-kit does
//! (`drizzle-kit/src/dialects/postgres/diff.ts`, `convertor.ts`). Another query is `drop view`
//! and `create view`. Only the options of a view are altered (`view_options.rs`).
//!
//! Unlike in Drizzle, an unchanged view is also dropped and created again when it is in the
//! way of another change ([`ReplacedViews`]). Postgres does not change or drop a column or an
//! enum that a view uses, or a view that another view reads.

use crate::differences::find_same;
use crate::entity::{ColumnEntity, Entity, EnumEntity, ViewEntity};
use crate::names_in_sql::{casts_to, mentions, mentions_every_column};
use crate::quoting::{name_in_schema, quoted};
use crate::view_options::options_clause;

pub(crate) fn create_view(view: &ViewEntity) -> String {
    let name = name_in_schema(&view.schema, &view.name);
    let options = options_clause(view);
    let no_data = if view.with_no_data == Some(true) {
        " WITH NO DATA"
    } else {
        ""
    };
    format!(
        "CREATE {} {name}{options} AS ({}){no_data};",
        view.sql_kind(),
        view.definition
    )
}

pub(crate) fn drop_view(view: &ViewEntity) -> String {
    let name = name_in_schema(&view.schema, &view.name);
    format!("DROP {} {name};", view.sql_kind())
}

/// Runs before the view moves to another schema, as in Drizzle.
pub(crate) fn rename_view(old: &ViewEntity, new_name: &str) -> String {
    let name = name_in_schema(&old.schema, &old.name);
    format!(
        "ALTER {} {name} RENAME TO {};",
        old.sql_kind(),
        quoted(new_name)
    )
}

/// `new` is still in the schema of `old`, but has its new name already. It is altered as the
/// kind that it was, because a view that becomes materialized is created again later.
pub(crate) fn move_view(old: &ViewEntity, new: &ViewEntity) -> String {
    let name = name_in_schema(&old.schema, &new.name);
    let schema = quoted(&new.schema);
    format!("ALTER {} {name} SET SCHEMA {schema};", old.sql_kind())
}

/// What a migration changes under the views.
pub(crate) struct ChangesUnderViews<'a> {
    /// The columns that are dropped or get another type.
    pub(crate) blocked_columns: Vec<&'a ColumnEntity>,
    /// The columns that are added or get another name. Postgres writes out the `*` of a view
    /// when it creates the view, so the view would not have them.
    pub(crate) columns_for_a_star: Vec<&'a ColumnEntity>,
    /// The names of the tables that are dropped. A new view can have such a name.
    pub(crate) removed_tables: Vec<&'a str>,
    /// The enums that are created again.
    pub(crate) replaced_enums: Vec<&'a EnumEntity>,
}

impl ChangesUnderViews<'_> {
    fn are_used_by(&self, view: &ViewEntity) -> bool {
        let sql = &view.definition;
        let has_a_star = mentions_every_column(sql);
        let is_blocked = |column: &&ColumnEntity| {
            mentions(sql, &column.table) && (has_a_star || mentions(sql, &column.name))
        };
        let is_in_its_star = |column: &&ColumnEntity| has_a_star && mentions(sql, &column.table);
        self.blocked_columns.iter().any(is_blocked)
            || self.columns_for_a_star.iter().any(is_in_its_star)
            || self.removed_tables.iter().any(|table| mentions(sql, table))
            || self.replaced_enums.iter().any(|it| casts_to(sql, it))
    }
}

/// What a migration does with the views, each list in the order of the statements.
pub(crate) struct ReplacedViews<'a> {
    /// A view that is dropped and created again is in this list and in the next one.
    pub(crate) dropped: Vec<&'a ViewEntity>,
    pub(crate) created: Vec<&'a ViewEntity>,
    /// The other views, as pairs of old and new. Their options can differ.
    pub(crate) kept: Vec<(&'a ViewEntity, &'a ViewEntity)>,
}

impl<'a> ReplacedViews<'a> {
    /// `previous` has the views with their new names, and `renames` has the old ones.
    pub(crate) fn new(
        previous: &'a [Entity],
        current: &'a [Entity],
        renames: &[(Entity, Entity)],
        changes: &ChangesUnderViews<'_>,
    ) -> Self {
        let mut dropped: Vec<&ViewEntity> = Vec::new();
        let mut kept: Vec<(&ViewEntity, &ViewEntity)> = Vec::new();
        for view in in_order_of_creation(previous, renames) {
            let reads_a_dropped_view = dropped.iter().any(|other| reads(view, other, renames));
            match with_same_query(current, view) {
                Some(new) if !reads_a_dropped_view && !changes.are_used_by(view) => {
                    kept.push((view, new));
                }
                _ => dropped.push(view),
            }
        }
        dropped.reverse();

        let mut created = in_order_of_creation(current, &[]);
        created.retain(|view| !kept.iter().any(|(_, new)| new == view));
        Self {
            dropped,
            created,
            kept,
        }
    }
}

/// `view` in `entities`, unless it has another query or another kind there.
fn with_same_query<'a>(entities: &'a [Entity], view: &ViewEntity) -> Option<&'a ViewEntity> {
    match find_same(entities, &Entity::View(view.clone()))? {
        Entity::View(new)
            if new.definition == view.definition && new.materialized == view.materialized =>
        {
            Some(new)
        }
        _ => None,
    }
}

/// The views of `entities`, each after the views that it reads, and otherwise in the order
/// of the schema.
fn in_order_of_creation<'a>(
    entities: &'a [Entity],
    renames: &[(Entity, Entity)],
) -> Vec<&'a ViewEntity> {
    let mut waiting: Vec<&ViewEntity> = Vec::new();
    for entity in entities {
        if let Entity::View(view) = entity {
            waiting.push(view);
        }
    }

    let mut ordered = Vec::new();
    while !waiting.is_empty() {
        let reads_no_waiting_view =
            |view: &&ViewEntity| !waiting.iter().any(|other| reads(view, other, renames));
        // Two views can seem to read each other, when one has a column with the name of the
        // other. Then the order of the schema decides.
        let next = waiting.iter().position(reads_no_waiting_view).unwrap_or(0);
        ordered.push(waiting.remove(next));
    }
    ordered
}

/// Whether the query of `view` names `other`. A rename changes no query, so a query from before
/// `renames` has the old name of `other`.
pub(crate) fn reads(view: &ViewEntity, other: &ViewEntity, renames: &[(Entity, Entity)]) -> bool {
    let old_name = renames.iter().find_map(|rename| match rename {
        (Entity::View(old), Entity::View(new))
            if new.schema == other.schema && new.name == other.name =>
        {
            Some(&old.name)
        }
        _ => None,
    });
    view != other && mentions(&view.definition, old_name.unwrap_or(&other.name))
}
