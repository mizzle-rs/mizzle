//! The options of a view: `with` of its entry in a snapshot, and the SQL that sets and
//! changes them, the same as drizzle-kit (`drizzle-kit/src/dialects/postgres/drizzle.ts:718`,
//! `convertor.ts:80`).

use mizzle::{CheckOption, SchemaView, VacuumIndexCleanup};
use serde::{Deserialize, Serialize};

use crate::entity::ViewEntity;
use crate::quoting::{name_in_schema, quoted};

/// The table access method of a view that names none.
pub(crate) const DEFAULT_ACCESS_METHOD: &str = "heap";

const DEFAULT_TABLESPACE: &str = "pg_default";

/// What stands in `with (..)`. The first three belong to a plain view, the others to a
/// materialized one. The file has all of them, as in Drizzle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ViewOptionsEntity {
    check_option: Option<String>,
    security_barrier: Option<bool>,
    security_invoker: Option<bool>,
    autovacuum_enabled: Option<bool>,
    autovacuum_freeze_max_age: Option<i32>,
    autovacuum_freeze_min_age: Option<i32>,
    autovacuum_freeze_table_age: Option<i32>,
    autovacuum_multixact_freeze_max_age: Option<i32>,
    autovacuum_multixact_freeze_min_age: Option<i32>,
    autovacuum_multixact_freeze_table_age: Option<i32>,
    autovacuum_vacuum_cost_delay: Option<f64>,
    autovacuum_vacuum_cost_limit: Option<i32>,
    autovacuum_vacuum_scale_factor: Option<f64>,
    autovacuum_vacuum_threshold: Option<i32>,
    fillfactor: Option<i32>,
    log_autovacuum_min_duration: Option<i32>,
    parallel_workers: Option<i32>,
    toast_tuple_target: Option<i32>,
    user_catalog_table: Option<bool>,
    vacuum_index_cleanup: Option<String>,
    vacuum_truncate: Option<bool>,
}

/// `None` for a view without any option, which is `null` in the file.
pub(crate) fn view_options_entity(view: &SchemaView) -> Option<ViewOptionsEntity> {
    let options = view.options;
    let parameters = view.storage_parameters;
    let entity = ViewOptionsEntity {
        check_option: options.check_option.map(|it| check_option(it).to_owned()),
        security_barrier: options.security_barrier,
        security_invoker: options.security_invoker,
        autovacuum_enabled: parameters.autovacuum_enabled,
        autovacuum_freeze_max_age: parameters.autovacuum_freeze_max_age,
        autovacuum_freeze_min_age: parameters.autovacuum_freeze_min_age,
        autovacuum_freeze_table_age: parameters.autovacuum_freeze_table_age,
        autovacuum_multixact_freeze_max_age: parameters.autovacuum_multixact_freeze_max_age,
        autovacuum_multixact_freeze_min_age: parameters.autovacuum_multixact_freeze_min_age,
        autovacuum_multixact_freeze_table_age: parameters.autovacuum_multixact_freeze_table_age,
        autovacuum_vacuum_cost_delay: parameters.autovacuum_vacuum_cost_delay,
        autovacuum_vacuum_cost_limit: parameters.autovacuum_vacuum_cost_limit,
        autovacuum_vacuum_scale_factor: parameters.autovacuum_vacuum_scale_factor,
        autovacuum_vacuum_threshold: parameters.autovacuum_vacuum_threshold,
        fillfactor: parameters.fillfactor,
        log_autovacuum_min_duration: parameters.log_autovacuum_min_duration,
        parallel_workers: parameters.parallel_workers,
        toast_tuple_target: parameters.toast_tuple_target,
        user_catalog_table: parameters.user_catalog_table,
        vacuum_index_cleanup: (parameters.vacuum_index_cleanup)
            .map(|it| vacuum_index_cleanup(it).to_owned()),
        vacuum_truncate: parameters.vacuum_truncate,
    };
    (entity != ViewOptionsEntity::default()).then_some(entity)
}

fn check_option(option: CheckOption) -> &'static str {
    match option {
        CheckOption::Local => "local",
        CheckOption::Cascaded => "cascaded",
    }
}

fn vacuum_index_cleanup(cleanup: VacuumIndexCleanup) -> &'static str {
    match cleanup {
        VacuumIndexCleanup::Auto => "auto",
        VacuumIndexCleanup::Off => "off",
        VacuumIndexCleanup::On => "on",
    }
}

impl ViewOptionsEntity {
    /// The name and the value of every option that is set, as SQL.
    fn sql(&self) -> Vec<(&'static str, String)> {
        fn text<V: ToString>(value: &Option<V>) -> Option<String> {
            value.as_ref().map(V::to_string)
        }
        #[rustfmt::skip]
        let options = [
            ("check_option", text(&self.check_option)),
            ("security_barrier", text(&self.security_barrier)),
            ("security_invoker", text(&self.security_invoker)),
            ("autovacuum_enabled", text(&self.autovacuum_enabled)),
            ("autovacuum_freeze_max_age", text(&self.autovacuum_freeze_max_age)),
            ("autovacuum_freeze_min_age", text(&self.autovacuum_freeze_min_age)),
            ("autovacuum_freeze_table_age", text(&self.autovacuum_freeze_table_age)),
            ("autovacuum_multixact_freeze_max_age", text(&self.autovacuum_multixact_freeze_max_age)),
            ("autovacuum_multixact_freeze_min_age", text(&self.autovacuum_multixact_freeze_min_age)),
            ("autovacuum_multixact_freeze_table_age", text(&self.autovacuum_multixact_freeze_table_age)),
            ("autovacuum_vacuum_cost_delay", text(&self.autovacuum_vacuum_cost_delay)),
            ("autovacuum_vacuum_cost_limit", text(&self.autovacuum_vacuum_cost_limit)),
            ("autovacuum_vacuum_scale_factor", text(&self.autovacuum_vacuum_scale_factor)),
            ("autovacuum_vacuum_threshold", text(&self.autovacuum_vacuum_threshold)),
            ("fillfactor", text(&self.fillfactor)),
            ("log_autovacuum_min_duration", text(&self.log_autovacuum_min_duration)),
            ("parallel_workers", text(&self.parallel_workers)),
            ("toast_tuple_target", text(&self.toast_tuple_target)),
            ("user_catalog_table", text(&self.user_catalog_table)),
            ("vacuum_index_cleanup", text(&self.vacuum_index_cleanup)),
            ("vacuum_truncate", text(&self.vacuum_truncate)),
        ];
        (options.into_iter())
            .filter_map(|(name, value)| Some((name, value?)))
            .collect()
    }
}

/// The options of a new view between its name and its query. Drizzle does not quote the
/// tablespace here, only in [`alter_view`].
pub(crate) fn options_clause(view: &ViewEntity) -> String {
    let mut sql = String::new();
    if let Some(access_method) = &view.using {
        sql.push_str(&format!(" USING {}", quoted(access_method)));
    }
    let options = sql_options(view);
    if !options.is_empty() {
        sql.push_str(&format!(" WITH ({})", assignments(&options)));
    }
    if let Some(tablespace) = &view.tablespace {
        sql.push_str(&format!(" TABLESPACE {}", quoted(tablespace)));
    }
    sql
}

/// The statements that give a view the options of `new`, whose query is the same.
pub(crate) fn alter_view(old: &ViewEntity, new: &ViewEntity) -> Vec<String> {
    let old_options = sql_options(old);
    let new_options = sql_options(new);
    let set: Vec<_> = (new_options.iter())
        .filter(|option| !old_options.contains(option))
        .cloned()
        .collect();
    let reset: Vec<&str> = (old_options.iter())
        .map(|(name, _)| *name)
        .filter(|name| !new_options.iter().any(|(new, _)| new == name))
        .collect();

    let mut changes = Vec::new();
    if !set.is_empty() {
        changes.push(format!("SET ({})", assignments(&set)));
    }
    if !reset.is_empty() {
        changes.push(format!("RESET ({})", reset.join(", ")));
    }
    if old.tablespace != new.tablespace {
        let tablespace = new.tablespace.as_deref().unwrap_or(DEFAULT_TABLESPACE);
        changes.push(format!("SET TABLESPACE {}", quoted(tablespace)));
    }
    if gets_other_access_method(old, new) {
        let access_method = new.using.as_deref().unwrap_or(DEFAULT_ACCESS_METHOD);
        changes.push(format!("SET ACCESS METHOD {}", quoted(access_method)));
    }

    let name = name_in_schema(&new.schema, &new.name);
    let alter = |change| format!("ALTER {} {name} {change};", new.sql_kind());
    changes.into_iter().map(alter).collect()
}

/// Whether `using` is another one. Leaving out `heap`, the default, is no change, but writing
/// it out is one, as in Drizzle (`diff.ts:928`).
pub(crate) fn gets_other_access_method(old: &ViewEntity, new: &ViewEntity) -> bool {
    let drops_the_default =
        new.using.is_none() && old.using.as_deref() == Some(DEFAULT_ACCESS_METHOD);
    old.using != new.using && !drops_the_default
}

fn sql_options(view: &ViewEntity) -> Vec<(&'static str, String)> {
    view.with
        .as_ref()
        .map(ViewOptionsEntity::sql)
        .unwrap_or_default()
}

fn assignments(options: &[(&'static str, String)]) -> String {
    let options: Vec<String> = (options.iter())
        .map(|(name, value)| format!("{name} = {value}"))
        .collect();
    options.join(", ")
}
