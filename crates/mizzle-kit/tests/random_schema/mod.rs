//! [`RandomSchema`]: a schema that is made of random choices, as the entries of a snapshot.
//!
//! Each choice has a name, such as `type of t0c1`, and depends only on that name and the seed. So
//! the schema after a migration can take a few choices again, and keep all the others.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail the test loudly"
)]

pub mod database;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use mizzle_kit::{Rename, Snapshot};
use serde_json::{Value as Json, json};

#[derive(Clone)]
pub struct Choices {
    pub seed: u64,
    /// A number for each migration that came before. Two git branches have different ones.
    pub migrations: Vec<u64>,
    /// A migration makes one choice in so many again.
    pub one_in: u64,
}

/// The variable `RANDOM_SCHEMAS`, such as `0..2000`, or `default`.
pub fn seeds(default: Range<u64>) -> Range<u64> {
    let Ok(seeds) = std::env::var("RANDOM_SCHEMAS") else {
        return default;
    };
    let (start, end) = seeds.split_once("..").expect("a range such as `0..2000`");
    start.parse().unwrap()..end.parse().unwrap()
}

impl Choices {
    /// The same choices after the migration `number`.
    pub fn after(&self, number: u64) -> Self {
        let mut next = self.clone();
        next.migrations.push(number);
        next
    }

    fn number(&self, choice: &str, options: usize) -> usize {
        let is_made_again = |migration: &&u64| {
            hash((self.seed, *migration, choice, "again")).is_multiple_of(self.one_in)
        };
        let last = self.migrations.iter().rev().find(is_made_again);
        (hash((self.seed, last, choice)) % options as u64) as usize
    }

    fn one_of<T: Copy>(&self, choice: &str, options: &[T]) -> T {
        options[self.number(choice, options.len())]
    }

    fn one_in(&self, options: usize, choice: &str) -> bool {
        self.number(choice, options) == 0
    }

    /// `id`, or a second name, which is a rename when the choice is made again.
    fn name_of(&self, id: &str) -> String {
        // The kit guesses the name of the sequence of a serial, and does not find it after a
        // rename (#136). So the table with the serials keeps its names.
        if id.starts_with(TABLE_WITH_SERIALS) {
            return id.to_owned();
        }
        let suffix = self.one_of(&format!("name of {id}"), &["", "", "_new"]);
        format!("{id}{suffix}")
    }

    fn schema_of(&self, id: &str) -> &'static str {
        if id != TABLE_WITH_SERIALS && self.one_in(4, &format!("schema of {id}")) {
            self.other_schema()
        } else {
            "public"
        }
    }

    /// The second label of the enum `id`, which can get another name.
    fn second_label(&self, id: &str) -> &'static str {
        self.one_of(&format!("second label of {id}"), &["2", "2", "two"])
    }

    /// A value of the type for `what`, as SQL. The labels of both enums always have `1` and the
    /// second one.
    fn literal(&self, what: &str, sql_type: &str) -> String {
        match enum_of(sql_type) {
            Some(id) if self.one_in(2, &format!("label for {what}")) => {
                let label = self.second_label(id);
                if sql_type.ends_with("[]") {
                    format!("'{{{label}}}'")
                } else {
                    format!("'{label}'")
                }
            }
            _ => literal(sql_type).to_owned(),
        }
    }

    fn other_schema(&self) -> &'static str {
        self.one_of("other schema", &["shop", "shop", "store"])
    }
}

const TABLE_WITH_SERIALS: &str = "t0";

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// An entry of a snapshot. `id` stays the same when a migration renames it.
struct Entry {
    id: String,
    json: Json,
}

struct Table {
    id: String,
    schema: &'static str,
    name: String,
    columns: Vec<Column>,
    /// The columns of the primary key.
    key: Vec<String>,
    /// The columns with a unique constraint of their own.
    unique: Vec<String>,
}

struct Column {
    id: String,
    name: String,
    /// The type, where `e0` and `e1` stand for the enums.
    sql_type: &'static str,
    is_generated: bool,
}

pub struct RandomSchema {
    entries: Vec<Entry>,
}

impl RandomSchema {
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn new(choices: &Choices) -> Self {
        let mut schema = Self::empty();
        schema.add_sequence(choices);
        let mut tables = Vec::new();
        for id in ["t0", "t1", "t2"] {
            if !choices.one_in(6, &format!("no {id}")) {
                tables.push(schema.add_table(choices, id));
            }
        }
        for table in &tables {
            schema.add_indexes(choices, table);
            schema.add_checks(choices, table);
            schema.add_foreign_keys(choices, table, &tables);
        }
        if !tables.is_empty() {
            schema.add_views(choices, &tables);
        }
        schema.add_enums(choices);
        schema.add_other_schema(choices);
        schema
    }

    /// Its entries are in the order in which the kit writes them.
    pub fn snapshot(&self, id: &str, previous_id: &str) -> Snapshot {
        let kinds = [
            "schemas",
            "enums",
            "tables",
            "columns",
            "indexes",
            "fks",
            "pks",
            "uniques",
            "checks",
            "sequences",
            "views",
        ];
        let mut entries: Vec<&Json> = self.entries.iter().map(|entry| &entry.json).collect();
        entries.sort_by_key(|entry| kinds.iter().position(|kind| entry["entityType"] == *kind));
        let file = json!({
            "version": "8", "dialect": "postgres", "id": id, "prevIds": [previous_id],
            "ddl": entries, "renames": [],
        });
        Snapshot::from_json(&file.to_string()).unwrap()
    }

    /// The renames for everything that has another name than in `old`.
    pub fn renames_since(&self, old: &Self) -> Vec<Rename> {
        let mut renames = Vec::new();
        for Entry {
            id,
            json: old_entry,
        } in &old.entries
        {
            let Some(new) = self.entries.iter().find(|entry| entry.id == *id) else {
                continue;
            };
            let text = |entry: &Json, field: &str| entry[field].as_str().unwrap_or("").to_owned();
            let (old_name, new_name) = (text(old_entry, "name"), text(&new.json, "name"));
            let (old_schema, new_schema) = (text(old_entry, "schema"), text(&new.json, "schema"));
            let has_same_name = (&old_schema, &old_name) == (&new_schema, &new_name);
            if has_same_name && old_entry["entityType"] != "enums" {
                continue;
            }

            // What a renamed schema or table holds is found by its new name.
            let old_schema = self.new_name_of_schema(old, &old_schema);
            let from = format!("{old_schema}.{old_name}");
            let to = format!("{new_schema}.{new_name}");
            let from_in_table = format!("{new_schema}.{}.{old_name}", text(&new.json, "table"));
            let kind = text(old_entry, "entityType");
            match kind.as_str() {
                "schemas" => renames.push(Rename::schema(old_name, new_name)),
                "tables" | "sequences" | "views" if from == to => {}
                "enums" => {
                    if from != to {
                        renames.push(Rename::enum_(from, &to));
                    }
                    renames.extend(rename_of_label(old_entry, &new.json, &to));
                }
                "tables" => renames.push(Rename::table(from, to)),
                "sequences" => renames.push(Rename::sequence(from, to)),
                "views" => renames.push(Rename::view(from, to)),
                _ if old_name == new_name => {}
                "columns" => renames.push(Rename::column(from_in_table, new_name)),
                "indexes" => renames.push(Rename::index(from_in_table, new_name)),
                _ => renames.push(Rename::constraint(from_in_table, new_name)),
            }
        }
        renames
    }

    /// The name that the Postgres schema `name` of `old` has now.
    fn new_name_of_schema(&self, old: &Self, name: &str) -> String {
        let is_renamed = old
            .entries
            .iter()
            .any(|entry| entry.json["entityType"] == "schemas" && entry.json["name"] == name);
        let new = (self.entries.iter()).find(|entry| entry.json["entityType"] == "schemas");
        match new {
            Some(new) if is_renamed => new.json["name"].as_str().unwrap_or(name).to_owned(),
            _ => name.to_owned(),
        }
    }

    fn add(&mut self, id: &str, json: Json) {
        self.entries.push(Entry {
            id: id.to_owned(),
            json,
        });
    }

    /// Adds something that belongs to `table`.
    fn add_to(&mut self, table: &Table, id: &str, entity_type: &str, name: &str, mut json: Json) {
        json["entityType"] = json!(entity_type);
        json["schema"] = json!(table.schema);
        json["table"] = json!(table.name);
        json["name"] = json!(name);
        self.add(id, json);
    }

    /// The sequence that a default can use, `nextval('numbers')`.
    fn add_sequence(&mut self, choices: &Choices) {
        let increment = choices.one_of("increment", &["1", "2"]);
        self.add(
            "numbers",
            json!({
                "entityType": "sequences", "schema": choices.schema_of("numbers"),
                "name": choices.name_of("numbers"), "incrementBy": increment, "minValue": "1",
                "maxValue": choices.one_of("maximum", &["1000", "9223372036854775807"]),
                "startWith": "1", "cacheSize": 1, "cycle": choices.one_in(2, "cycle"),
            }),
        );
    }

    fn add_table(&mut self, choices: &Choices, id: &str) -> Table {
        let mut table = Table {
            id: id.to_owned(),
            schema: choices.schema_of(id),
            name: choices.name_of(id),
            columns: Vec::new(),
            key: Vec::new(),
            unique: Vec::new(),
        };
        self.add(
            id,
            json!({
                "entityType": "tables", "schema": table.schema, "name": table.name,
                "isRlsEnabled": false,
            }),
        );

        let ids = ["c0", "c1", "c2", "c3", "c4"].map(|column| format!("{id}{column}"));
        let has_column = |column: &&String| {
            column.ends_with("c0") || !choices.one_in(5, &format!("no {column}"))
        };
        let ids: Vec<&String> = ids.iter().filter(has_column).collect();
        // A key and a unique constraint choose from the same columns.
        let columns_of = |what: &str| -> Vec<String> {
            let columns: &[usize] = choices.one_of(
                &format!("columns of {what}"),
                &[&[0], &[1], &[2], &[0, 1], &[1, 2], &[2, 1]],
            );
            let ids = columns.iter().filter_map(|&position| ids.get(position));
            ids.map(|id| choices.name_of(id)).collect()
        };
        if !choices.one_in(4, &format!("no key of {id}")) {
            table.key = columns_of(&format!("key of {id}"));
        }
        for column in &ids {
            self.add_column(choices, &mut table, column);
        }
        if !table.key.is_empty() {
            let is_named = choices.one_in(3, &format!("name the key of {id}"));
            let default_name = format!("{}_pkey", table.name);
            let named = choices.name_of(&format!("{id}key"));
            let name = if is_named { named } else { default_name };
            let json = json!({ "nameExplicit": is_named, "columns": table.key });
            // A default name is no rename.
            let id = format!("{id}key{is_named}");
            let id = if is_named {
                id
            } else {
                format!("{id} of {name}")
            };
            self.add_to(&table, &id, "pks", &name, json);
        }

        let unique = format!("{id}u");
        let columns = columns_of(&unique);
        if !choices.one_in(3, &format!("no {unique}"))
            && !columns.is_empty()
            && columns != table.key
        {
            let nulls_not_distinct = choices.one_in(3, &format!("nulls of {unique}"));
            let json = json!({
                "nameExplicit": true, "columns": columns, "nullsNotDistinct": nulls_not_distinct,
            });
            self.add_to(&table, &unique, "uniques", &choices.name_of(&unique), json);
            if let [column] = columns.as_slice() {
                table.unique.push(column.clone());
            }
        }
        table
    }

    fn add_column(&mut self, choices: &Choices, table: &mut Table, id: &str) {
        let sql_type = choices.one_of(&format!("type of {id}"), types_of(choices, id));
        let name = choices.name_of(id);
        let mut json = json!({
            "type": sql_type.trim_end_matches("[]"), "typeSchema": null,
            "notNull": table.key.contains(&name) || choices.one_in(2, &format!("not null of {id}")),
            "dimensions": usize::from(sql_type.ends_with("[]")),
            "default": null, "generated": null, "identity": null,
        });
        if let Some(pg_enum) = enum_of(sql_type) {
            json["type"] = json!(choices.name_of(pg_enum));
            json["typeSchema"] = json!(choices.schema_of(pg_enum));
        }

        let mut is_generated = false;
        match choices.number(&format!("value of {id}"), 6) {
            _ if sql_type.ends_with("serial") => json["notNull"] = json!(true),
            0 => json["default"] = json!(choices.literal(id, sql_type)),
            1 if is_integer(sql_type) => {
                let sequence = name_in_schema(choices, "numbers");
                json["default"] = json!(format!("nextval('{sequence}')"));
            }
            1 if is_text(sql_type) => {
                if let Some(value) = self.enum_value(choices, id) {
                    json["default"] = json!(value);
                }
            }
            2 if ["integer", "bigint"].contains(&sql_type) => {
                json["notNull"] = json!(true);
                json["identity"] = identity(choices, id, sql_type);
            }
            3 => {
                is_generated = true;
                let expression = generated(table, sql_type);
                json["generated"] = json!({ "as": expression, "type": "stored" });
            }
            _ => {}
        }
        self.add_to(table, id, "columns", &name, json);
        table.columns.push(Column {
            id: id.to_owned(),
            name,
            sql_type,
            is_generated,
        });
    }
    fn add_indexes(&mut self, choices: &Choices, table: &Table) {
        for number in 0..2 {
            let id = format!("{}i{number}", table.id);
            if choices.one_in(3, &format!("no {id}")) {
                continue;
            }
            let key = |value: &str, is_expression: bool| {
                json!({
                    "value": value, "isExpression": is_expression, "asc": true,
                    "nullsFirst": choices.one_in(2, &format!("nulls of {id}")), "opclass": null,
                })
            };
            let column = table.column(choices, &format!("column of {id}"));
            let second = table.column(choices, &format!("second column of {id}"));
            let mut keys = vec![key(&column.name, false)];
            let mut filter = Json::Null;
            match choices.number(&format!("form of {id}"), 4) {
                0 => {
                    let expression = format!("({})", self.condition(choices, &id, column));
                    keys = vec![key(&expression, true)];
                }
                1 => filter = json!(self.condition(choices, &id, second)),
                2 => keys.push(key(&second.name, false)),
                _ => {}
            }
            let json = json!({
                "nameExplicit": true, "columns": keys, "where": filter, "method": "btree",
                "isUnique": choices.one_in(3, &format!("unique {id}")), "concurrently": false,
                "with": choices.one_of(&format!("with of {id}"), &["", "", "fillfactor=70"]),
            });
            self.add_to(table, &id, "indexes", &choices.name_of(&id), json);
        }
    }

    fn add_checks(&mut self, choices: &Choices, table: &Table) {
        for number in 0..2 {
            let id = format!("{}check{number}", table.id);
            if choices.one_in(3, &format!("no {id}")) {
                continue;
            }
            let column = table.column(choices, &format!("column of {id}"));
            let json = json!({ "value": self.condition(choices, &id, column) });
            self.add_to(table, &id, "checks", &choices.name_of(&id), json);
        }
    }

    fn add_foreign_keys(&mut self, choices: &Choices, table: &Table, tables: &[Table]) {
        for column in &table.columns {
            let id = format!("{}fkey", column.id);
            let target = &tables[choices.number(&format!("target of {id}"), tables.len())];
            // Postgres needs a key or a unique constraint on exactly the referenced columns.
            let can_be_referenced = |other: &&Column| {
                target.key == [other.name.as_str()] || target.unique.contains(&other.name)
            };
            let is_comparable = |other: &&Column| {
                let types = [column.sql_type, other.sql_type];
                types[0] == types[1]
                    || types.iter().all(|it| is_integer(it))
                    || types.iter().all(|it| is_text(it))
            };
            let mut columns = target.columns.iter().filter(can_be_referenced);
            let Some(to) = columns.find(is_comparable) else {
                continue;
            };
            if choices.one_in(4, &format!("no {id}")) {
                continue;
            }
            let json = json!({
                "nameExplicit": true, "columns": [column.name], "schemaTo": target.schema,
                "tableTo": target.name, "columnsTo": [to.name], "onUpdate": "NO ACTION",
                "onDelete": choices.one_of(&format!("action of {id}"), &["NO ACTION", "CASCADE"]),
            });
            self.add_to(table, &id, "fks", &choices.name_of(&id), json);
        }
    }

    fn add_views(&mut self, choices: &Choices, tables: &[Table]) {
        let mut last_view = None;
        for id in ["v0", "v1", "v2"] {
            if choices.one_in(3, &format!("no {id}")) {
                continue;
            }
            let table = &tables[choices.number(&format!("table of {id}"), tables.len())];
            let other = &tables[choices.number(&format!("other table of {id}"), tables.len())];
            let column = table.column(choices, &format!("column of {id}"));
            let (from, name) = (table.path(), &column.name);
            let definition = match (choices.number(&format!("query of {id}"), 5), last_view) {
                (0, _) => format!("select * from {from}"),
                (1, _) => format!("select \"{name}\" from {from}"),
                (2, _) => {
                    let (to, to_name) = (other.path(), &other.columns[0].name);
                    format!(
                        "select a.\"{name}\", b.\"{to_name}\" as other from {from} a cross join {to} b"
                    )
                }
                (3, Some(view)) => format!("select * from {}", name_in_schema(choices, view)),
                _ => {
                    let condition = self.condition(choices, id, column);
                    format!("select count(*) from {from} where {condition}")
                }
            };
            let materialized = choices.one_in(3, &format!("materialized {id}"));
            self.add(
                id,
                json!({
                    "entityType": "views", "schema": choices.schema_of(id),
                    "name": choices.name_of(id), "definition": definition,
                    "with": view_options(choices, id, materialized), "withNoData": null,
                    "using": null, "tablespace": null, "materialized": materialized,
                }),
            );
            last_view = Some(id);
        }
    }

    /// An enum exists when a column has its type, as in a schema in Rust.
    fn add_enums(&mut self, choices: &Choices) {
        for id in ["e0", "e1"] {
            let name = choices.name_of(id);
            let has_the_type = |entry: &Entry| {
                entry.json["type"] == name.as_str() && !entry.json["typeSchema"].is_null()
            };
            if !self.entries.iter().any(has_the_type) {
                continue;
            }
            let labels: &[&str] = choices.one_of(
                &format!("labels of {id}"),
                &[&["1", "2"], &["1", "2", "3"], &["1", "x", "2"], &["2", "1"]],
            );
            let second = choices.second_label(id);
            let labels: Vec<&str> = (labels.iter())
                .map(|label| if *label == "2" { second } else { label })
                .collect();
            let schema = choices.schema_of(id);
            let json = json!({
                "entityType": "enums", "schema": schema, "name": name, "values": labels,
            });
            self.add(id, json);
        }
    }

    fn add_other_schema(&mut self, choices: &Choices) {
        let name = choices.other_schema();
        if (self.entries.iter()).any(|entry| entry.json["schema"] == name) {
            self.add(
                "other schema",
                json!({ "entityType": "schemas", "name": name }),
            );
        }
    }

    /// A value for `what`, with a cast to the enum of the first column that has one.
    fn enum_value(&self, choices: &Choices, what: &str) -> Option<String> {
        self.entries.iter().find_map(|Entry { json, .. }| {
            let (schema, name) = (json["typeSchema"].as_str()?, json["type"].as_str()?);
            let id = if name.starts_with("e0") { "e0" } else { "e1" };
            let label = choices.literal(what, id);
            Some(format!("{label}::\"{schema}\".\"{name}\""))
        })
    }

    /// For the check, the index or the view `id`.
    fn condition(&self, choices: &Choices, id: &str, column: &Column) -> String {
        let name = format!("\"{}\"", column.name);
        match (
            choices.number(&format!("condition of {id}"), 3),
            self.enum_value(choices, id),
        ) {
            (0, _) => format!("{name} is not null"),
            (1, Some(value)) => format!("{name} is not null or {value} is null"),
            _ => format!("{name} = {}", choices.literal(id, column.sql_type)),
        }
    }
}

impl Table {
    fn column(&self, choices: &Choices, choice: &str) -> &Column {
        &self.columns[choices.number(choice, self.columns.len())]
    }

    fn path(&self) -> String {
        format!("\"{}\".\"{}\"", self.schema, self.name)
    }
}

/// `pg_enum` is the full name of the enum after the migration.
fn rename_of_label(old: &Json, new: &Json, pg_enum: &str) -> Option<Rename> {
    let second = |labels: &Json| {
        let labels = labels["values"].as_array()?;
        let label = labels
            .iter()
            .find(|label| *label == "2" || *label == "two")?;
        label.as_str().map(str::to_owned)
    };
    let (old, new) = (second(old)?, second(new)?);
    (old != new).then(|| Rename::label(format!("{pg_enum}.{old}"), new))
}

fn name_in_schema(choices: &Choices, id: &str) -> String {
    format!("\"{}\".\"{}\"", choices.schema_of(id), choices.name_of(id))
}

/// The types that the column `id` can get. Postgres has a cast from each to every other one.
fn types_of(choices: &Choices, id: &str) -> &'static [&'static str] {
    if id.starts_with(TABLE_WITH_SERIALS) && hash((choices.seed, id)).is_multiple_of(2) {
        return &["serial", "bigserial", "integer", "bigint", "text"];
    }
    match hash((choices.seed, id)) % 6 {
        0 | 1 => &["integer", "bigint", "numeric(10,2)", "text", "varchar(20)"],
        2 => &["text", "varchar(20)", "e0", "e1"],
        3 => &["e0", "e0", "e1"],
        4 => &["boolean", "text"],
        _ => &["e0[]", "e1[]"],
    }
}

fn enum_of(sql_type: &str) -> Option<&str> {
    let name = sql_type.trim_end_matches("[]");
    ["e0", "e1"].contains(&name).then_some(name)
}

fn is_integer(sql_type: &str) -> bool {
    ["integer", "bigint", "serial", "bigserial"].contains(&sql_type)
}

fn is_text(sql_type: &str) -> bool {
    ["text", "varchar(20)"].contains(&sql_type)
}

/// A value of the type, as SQL. The labels of both enums always have `1`.
fn literal(sql_type: &str) -> &'static str {
    match sql_type {
        "boolean" => "true",
        "numeric(10,2)" => "1",
        _ if is_integer(sql_type) => "1",
        _ if sql_type.ends_with("[]") => "'{1}'",
        _ => "'1'",
    }
}

/// The expression of a new generated column of `table`. It uses a column when its type allows it.
fn generated(table: &Table, sql_type: &str) -> String {
    let value = literal(sql_type);
    match table.columns.iter().find(|column| !column.is_generated) {
        Some(column) if is_integer(sql_type) || is_text(sql_type) => {
            let column = format!("\"{}\".\"{}\"", table.name, column.name);
            format!("case when {column} is null then null else {value} end")
        }
        _ => value.to_owned(),
    }
}

fn identity(choices: &Choices, id: &str, sql_type: &str) -> Json {
    let max_value = match sql_type {
        "integer" => i64::from(i32::MAX),
        _ => i64::MAX,
    };
    json!({
        "name": format!("{id}_numbers"), "increment": "1", "minValue": "1",
        "type": choices.one_of(&format!("identity of {id}"), &["always", "byDefault"]),
        "maxValue": max_value.to_string(),
        "startWith": choices.one_of(&format!("start of {id}"), &["1", "10"]),
        "cache": 1, "cycle": choices.one_in(3, &format!("cycle of {id}")),
    })
}

fn view_options(choices: &Choices, id: &str, materialized: bool) -> Json {
    let (option, value) = match (choices.number(&format!("options of {id}"), 3), materialized) {
        (0, false) => ("securityBarrier", json!(true)),
        (1, false) => ("securityInvoker", json!(true)),
        (0, true) => ("fillfactor", json!(70)),
        (1, true) => ("autovacuumEnabled", json!(false)),
        _ => return Json::Null,
    };
    json!({ option: value })
}
