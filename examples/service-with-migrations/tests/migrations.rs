//! Fails when a table changed and nobody ran `examples/migrations.rs`.

use service_with_migrations::schema;

#[test]
fn migrations_match_the_schema() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

    if let Err(error) = mizzle_kit::check(&schema(), folder) {
        panic!("{error}");
    }
}
