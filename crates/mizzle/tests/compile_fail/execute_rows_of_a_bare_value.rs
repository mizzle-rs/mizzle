// A row is a struct or a tuple, not a value.
// drizzle-orm/type-tests/pg/execute.ts:56
use mizzle::prelude::*;

async fn ids<D: Session>(db: &D) {
    let _ = db.execute(sql!("select 1 as id")).rows::<i32>().await;
}

fn main() {}
