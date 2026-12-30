//! Reads the snapshot of a schema back as JSON, for the tests that compare its
//! entries.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use mizzle::Schema;
use mizzle_kit::Snapshot;
use serde_json::Value as Json;

pub const ORIGIN: &str = "00000000-0000-0000-0000-000000000000";

/// The snapshot file of `schema`, parsed.
pub fn snapshot_file(schema: &Schema) -> Json {
    let snapshot = Snapshot::new(schema, "an-id", [ORIGIN]).unwrap();
    serde_json::from_str(&snapshot.to_json().unwrap()).unwrap()
}

/// The entries of one kind, such as `columns`.
pub fn entries(schema: &Schema, entity_type: &str) -> Vec<Json> {
    let file = snapshot_file(schema);
    let ddl = file["ddl"].as_array().unwrap();
    ddl.iter()
        .filter(|entry| entry["entityType"] == entity_type)
        .cloned()
        .collect()
}

/// The field `field` of every entry of one kind.
pub fn field_of_entries(schema: &Schema, entity_type: &str, field: &str) -> Vec<Json> {
    let entries = entries(schema, entity_type);
    entries.iter().map(|entry| entry[field].clone()).collect()
}

/// The message of the error that refuses `schema`.
pub fn error_of(schema: &Schema) -> String {
    let error = Snapshot::new(schema, "an-id", [ORIGIN]).unwrap_err();
    error.to_string()
}
