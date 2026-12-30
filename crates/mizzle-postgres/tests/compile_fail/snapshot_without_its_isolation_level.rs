// drizzle-orm/type-tests/pg/transaction.ts:14, :16, :18, :24 and :26. Only
// `repeatable read` and `serializable` can use a snapshot.
use mizzle_postgres::TransactionOptions;

fn main() {
    let snapshot = "00000003-0000001B-1";
    let _ = TransactionOptions::repeatable_read_from(snapshot);
    let _ = TransactionOptions::serializable_from(snapshot);

    let _ = TransactionOptions::new().snapshot(snapshot);
    let _ = TransactionOptions::read_committed_from(snapshot);
    let _ = TransactionOptions::read_uncommitted_from(snapshot);
}
