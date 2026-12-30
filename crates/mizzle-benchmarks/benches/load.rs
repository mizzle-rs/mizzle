//! Load test: 256 tasks share a pool of 16 connections, with mizzle against raw
//! tokio-postgres on the same queries.
//!
//! The other benchmarks time one query at a time. This one shows what a busy
//! service sees: the queries per second of all tasks, the time that one query
//! takes with its wait for a connection, and the memory of the process.
//!
//! Each side runs in a process of its own, because the peak memory of a process
//! never goes down. The sides take turns, and the table shows the median of all
//! rounds. Run with `cargo bench -p mizzle-benchmarks --bench load`, on Linux. It
//! needs the database from `mise run db:up`, and takes about a minute.

#![expect(
    clippy::expect_used,
    reason = "a benchmark without its database cannot run"
)]

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::{NoTls, Row};
use tokio::runtime::{Builder, Runtime};
use tokio::time::{Instant, sleep_until};

const TASKS: i64 = 256;
const POOL_SIZE: usize = 16;
const WORKER_THREADS: usize = 4;
const WARM_UP: Duration = Duration::from_millis(500);
const MEASURED: Duration = Duration::from_secs(2);
const ROUNDS: usize = 5;

const ONE_ROW: &str = "select by primary key";
const PAGE: &str = "select a page of 100 rows";
const RAW: &str = "tokio-postgres";
const MIZZLE: &str = "mizzle";

/// The first argument of a process that measures one side.
const MEASURE: &str = "measure";

#[derive(Debug, Table)]
#[table(schema = "load_test", name = "orders")]
struct Order {
    id: i64,
    status: String,
    total_cents: i64,
    note: Option<String>,
}

/// A stored table, because all connections must see the same one.
const CREATE_TABLE: &str = "
    drop schema if exists load_test cascade;
    create schema load_test;
    create table load_test.orders (
        id bigint primary key,
        status text not null,
        total_cents bigint not null,
        note text
    );
    insert into load_test.orders
    select id, 'placed', id * 100, case when id % 2 = 0 then 'gift' end
    from generate_series(1, 10000) as id;
    analyze load_test.orders;
";

const DROP_TABLE: &str = "drop schema load_test cascade";

/// The queries ask for the ids from 1 to this one, so every page is full.
const LAST_ID: i64 = 9_900;

const SELECT_BY_ID: &str = r#"select "id", "status", "total_cents", "note" from "load_test"."orders" where "load_test"."orders"."id" = $1"#;

const SELECT_PAGE: &str = r#"select "id", "status", "total_cents", "note" from "load_test"."orders" where "load_test"."orders"."id" > $1 order by "load_test"."orders"."id" limit $2"#;

fn order_from_row(row: &Row) -> Order {
    Order {
        id: row.get(0),
        status: row.get(1),
        total_cents: row.get(2),
        note: row.get(3),
    }
}

async fn one_row_raw(pool: Pool, id: i64) -> Vec<Order> {
    let client = pool.get().await.expect("the pool gives a connection");
    let statement = client
        .prepare_cached(SELECT_BY_ID)
        .await
        .expect("statement prepares");
    let rows = client.query(&statement, &[&id]).await.expect("query runs");
    rows.iter().map(order_from_row).collect()
}

async fn one_row_mizzle(db: Database, id: i64) -> Vec<Order> {
    let query = db.select(()).from(orders).where_(eq(orders.id, id));
    query.all().await.expect("query runs")
}

async fn page_raw(pool: Pool, after: i64) -> Vec<Order> {
    let client = pool.get().await.expect("the pool gives a connection");
    let statement = client
        .prepare_cached(SELECT_PAGE)
        .await
        .expect("statement prepares");
    let rows = client
        .query(&statement, &[&after, &100_i64])
        .await
        .expect("query runs");
    rows.iter().map(order_from_row).collect()
}

async fn page_mizzle(db: Database, after: i64) -> Vec<Order> {
    db.select(())
        .from(orders)
        .where_(gt(orders.id, after))
        .order_by(orders.id)
        .limit(100)
        .all()
        .await
        .expect("query runs")
}

/// Both sides must run the same SQL, or the numbers compare different work.
fn assert_same_sql() {
    let by_id = select(()).from(orders).where_(eq(orders.id, 1_i64));
    assert_eq!(by_id.to_sql().0, SELECT_BY_ID);
    let page = select(())
        .from(orders)
        .where_(gt(orders.id, 1_i64))
        .order_by(orders.id)
        .limit(100);
    assert_eq!(page.to_sql().0, SELECT_PAGE);
}

/// How many queries took how long, in steps of 10 µs. Its size does not depend
/// on the number of queries, so a faster side does not need more memory for it.
struct Latencies(Vec<AtomicU32>);

impl Latencies {
    const STEP_MICROS: usize = 10;

    /// Up to one second. The last step also counts every slower query.
    fn new() -> Self {
        Self((0..100_000).map(|_| AtomicU32::new(0)).collect())
    }

    fn add(&self, latency: Duration) {
        let micros = usize::try_from(latency.as_micros()).unwrap_or(usize::MAX);
        let step = (micros / Self::STEP_MICROS).min(self.0.len() - 1);
        self.0[step].fetch_add(1, Ordering::Relaxed);
    }

    fn count(&self) -> u32 {
        self.0.iter().map(|step| step.load(Ordering::Relaxed)).sum()
    }

    /// The time in milliseconds that `share` of the queries did not exceed.
    fn percentile(&self, share: f64) -> f64 {
        let wanted = f64::from(self.count()) * share;
        let mut seen = 0;
        let step = self.0.iter().position(|step| {
            seen += step.load(Ordering::Relaxed);
            f64::from(seen) >= wanted
        });
        let micros = (step.unwrap_or(self.0.len()) + 1) * Self::STEP_MICROS;
        Duration::from_micros(micros as u64).as_secs_f64() * 1000.0
    }
}

/// What one process measured: queries per second, p50 and p99 in milliseconds,
/// and the peak memory in MiB.
type Measurement = [f64; 4];

/// Runs `query` in all tasks at once, each with one id after the other.
async fn run_load<Q, F>(pool: &Pool, rows_per_query: usize, query: Q) -> Measurement
where
    Q: Fn(i64) -> F + Clone + Send + 'static,
    F: Future<Output = Vec<Order>> + Send,
{
    let latencies = Arc::new(Latencies::new());
    let measured_from = Instant::now() + WARM_UP;
    let end = measured_from + MEASURED;

    let run_task = |task: i64| {
        let (query, latencies) = (query.clone(), Arc::clone(&latencies));
        async move {
            let mut id = task * (LAST_ID / TASKS);
            loop {
                id = id % LAST_ID + 1;
                let started = Instant::now();
                let rows = query(id).await;
                let finished = Instant::now();
                assert_eq!(rows.len(), rows_per_query);
                if finished >= end {
                    break;
                }
                if finished >= measured_from {
                    latencies.add(finished - started);
                }
            }
        }
    };
    let tasks: Vec<_> = (0..TASKS)
        .map(|task| tokio::spawn(run_task(task)))
        .collect();

    sleep_until(measured_from + MEASURED / 2).await;
    let status = pool.status();
    assert_eq!(status.size, POOL_SIZE);
    assert!(status.waiting > 0, "the pool is not full: {status:?}");

    for task in tasks {
        task.await.expect("the task does not panic");
    }
    [
        f64::from(latencies.count()) / MEASURED.as_secs_f64(),
        latencies.percentile(0.50),
        latencies.percentile(0.99),
        peak_memory_mib(),
    ]
}

/// The most memory that this process had at one time.
fn peak_memory_mib() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has this file");
    let kib: f64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:")?.strip_suffix("kB"))
        .and_then(|value| value.trim().parse().ok())
        .expect("the file has the peak memory");
    kib / 1024.0
}

fn start() -> (Runtime, Pool) {
    let runtime = Builder::new_multi_thread()
        .worker_threads(WORKER_THREADS)
        .enable_all()
        .build()
        .expect("tokio runtime starts");
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is set in mise.toml");
    let config = url.parse().expect("DATABASE_URL is a valid URL");
    let pool = Pool::builder(Manager::new(config, NoTls))
        .max_size(POOL_SIZE)
        .build()
        .expect("the pool settings are valid");
    (runtime, pool)
}

fn run_sql(sql: &str) {
    let (runtime, pool) = start();
    runtime.block_on(async {
        let client = pool
            .get()
            .await
            .expect("cannot connect: start Postgres with `mise run db:up`");
        client.batch_execute(sql).await.expect("the SQL runs");
    });
}

/// Measures one side in this process, and prints the numbers for the process
/// that started it.
fn measure(workload: &str, side: &str) {
    let (runtime, pool) = start();
    let raw = pool.clone();
    let db = Database::new(pool.clone());
    let measurement = runtime.block_on(async {
        match (workload, side) {
            (ONE_ROW, RAW) => run_load(&pool, 1, move |id| one_row_raw(raw.clone(), id)).await,
            (ONE_ROW, MIZZLE) => run_load(&pool, 1, move |id| one_row_mizzle(db.clone(), id)).await,
            (PAGE, RAW) => run_load(&pool, 100, move |id| page_raw(raw.clone(), id)).await,
            (PAGE, MIZZLE) => run_load(&pool, 100, move |id| page_mizzle(db.clone(), id)).await,
            other => unreachable!("no such load: {other:?}"),
        }
    });
    println!("{}", measurement.map(|number| number.to_string()).join(" "));
}

/// [`measure`] in a new process.
fn measure_in_new_process(workload: &str, side: &str) -> Measurement {
    let program = std::env::current_exe().expect("the path of this program is known");
    let output = Command::new(program)
        .args([MEASURE, workload, side])
        .stderr(Stdio::inherit())
        .output()
        .expect("the process starts");
    assert!(output.status.success(), "{workload} with {side} failed");
    let printed = String::from_utf8(output.stdout).expect("the numbers are text");
    let numbers: Vec<f64> = printed
        .split_whitespace()
        .map(|number| number.parse().expect("this is a number"))
        .collect();
    numbers.try_into().expect("there are four numbers")
}

/// The median of each number.
fn median(rounds: &[Measurement]) -> Measurement {
    std::array::from_fn(|index| {
        let mut numbers: Vec<f64> = rounds.iter().map(|round| round[index]).collect();
        numbers.sort_by(f64::total_cmp);
        numbers[numbers.len() / 2]
    })
}

fn compare(workload: &str) {
    let mut raw = Vec::new();
    let mut mizzle = Vec::new();
    for _ in 0..ROUNDS {
        raw.push(measure_in_new_process(workload, RAW));
        mizzle.push(measure_in_new_process(workload, MIZZLE));
    }

    println!("\n{workload}, {TASKS} tasks on {POOL_SIZE} connections");
    println!("| Side | Queries/s | Slowest to fastest round | p50 ms | p99 ms | Peak memory MiB |");
    println!("|---|---|---|---|---|---|");
    for (side, rounds) in [(RAW, &raw), (MIZZLE, &mizzle)] {
        let [per_second, p50, p99, memory] = median(rounds);
        let slowest = rounds.iter().map(|round| round[0]).fold(f64::MAX, f64::min);
        let fastest = rounds.iter().map(|round| round[0]).fold(0.0, f64::max);
        println!(
            "| {side} | {per_second:.0} | {slowest:.0} to {fastest:.0} | {p50:.2} | {p99:.2} | {memory:.1} |"
        );
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let [first, workload, side] = arguments.as_slice()
        && first == MEASURE
    {
        measure(workload, side);
        return;
    }

    assert_same_sql();
    run_sql(CREATE_TABLE);
    compare(ONE_ROW);
    compare(PAGE);
    run_sql(DROP_TABLE);
}
