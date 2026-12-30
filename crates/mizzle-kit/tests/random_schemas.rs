//! Runs migrations between random schemas on Postgres. After each one the database must be the
//! same as one that got the newest schema at once. It finds combinations of changes that nobody
//! thought of: the other tests change one or two things at a time.
//!
//! A normal run takes a few seeds. After a change of `statements.rs` or of what it uses, take
//! many, for example `RANDOM_SCHEMAS=0..2000 mise exec -- cargo test -p mizzle-kit
//! --all-features --test random_schemas`. A failure names its seed: `RANDOM_SCHEMAS=17..18`
//! runs only that one.

#![expect(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod random_schema;

use mizzle_kit::Snapshot;
use random_schema::database::{assert_same, catalog, create_database, run};
use random_schema::{Choices, RandomSchema, seeds};
use tokio_postgres::Client;

const MIGRATIONS_PER_SEED: u64 = 4;

#[tokio::test]
async fn migrations_lead_to_the_database_of_the_newest_schema() {
    let seeds = seeds(0..25);
    // Two databases, because both sides create the same tables in `public`.
    let migrated = create_database(&format!("random_schemas_{}_migrated", seeds.start)).await;
    let created = create_database(&format!("random_schemas_{}_created", seeds.start)).await;
    for seed in seeds {
        // No transaction commits, so each seed starts with an empty database.
        migrated.batch_execute("begin").await.unwrap();
        check_migrations(seed, &migrated, &created).await;
        migrated.batch_execute("rollback").await.unwrap();
    }
}

async fn check_migrations(seed: u64, migrated: &Client, created: &Client) {
    let nothing = RandomSchema::empty().snapshot("an-id", "the-id-before");
    let mut choices = Choices {
        seed,
        migrations: Vec::new(),
        one_in: 5,
    };
    let mut schema = RandomSchema::new(&choices);
    let mut newest = schema.snapshot("an-id", "the-id-before");
    run(seed, migrated, &newest.statements_since(&nothing)).await;

    for number in 1..=MIGRATIONS_PER_SEED {
        choices = choices.after(number);
        let next = RandomSchema::new(&choices);
        let renames = next.renames_since(&schema);
        let next_snapshot = next
            .snapshot("an-id", "the-id-before")
            .after(&newest, &renames)
            .unwrap();
        let migration = next_snapshot.statements_since(&newest);
        run(seed, migrated, &migration).await;

        created.batch_execute("begin").await.unwrap();
        let create = with_every_name(&next_snapshot).statements_since(&nothing);
        run(seed, created, &create).await;
        let (actual, expected) = (catalog(migrated).await, catalog(created).await);
        created.batch_execute("rollback").await.unwrap();

        assert_same(seed, &actual, &expected, &migration.join("\n"));
        (schema, newest) = (next, next_snapshot);
    }
}

/// A renamed table keeps the default names of its constraints and indexes. A new database would
/// give them new ones, unless the statements name them.
fn with_every_name(snapshot: &Snapshot) -> Snapshot {
    let json = snapshot.to_json().unwrap();
    let json = json.replace("\"nameExplicit\": false", "\"nameExplicit\": true");
    Snapshot::from_json(&json).unwrap()
}
