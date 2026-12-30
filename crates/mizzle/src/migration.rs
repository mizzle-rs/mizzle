//! [`Migration`]: one migration of a service, embedded in its binary.

/// One migration: the name of its folder and the SQL in it.
///
/// The command `generate` of `mizzle-kit` writes the list of them as
/// `migrations/mod.rs`, so you do not write one yourself.
///
/// ```
/// use mizzle::Migration;
///
/// const MIGRATIONS: &[Migration] = &[Migration::new(
///     "20261224120000_create_users",
///     // `include_str!("20261224120000_create_users/migration.sql")` in the written file.
///     r#"CREATE TABLE "users" ("id" bigint PRIMARY KEY);"#,
/// )];
/// assert_eq!(MIGRATIONS[0].name, "20261224120000_create_users");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Migration {
    /// The name of the folder, which starts with a time in UTC. Migrations run in
    /// the order of their names.
    pub name: &'static str,
    /// The text of `migration.sql`.
    pub sql: &'static str,
}

impl Migration {
    /// A migration with the name of its folder and the text of its `migration.sql`.
    #[must_use]
    pub const fn new(name: &'static str, sql: &'static str) -> Self {
        Self { name, sql }
    }
}
