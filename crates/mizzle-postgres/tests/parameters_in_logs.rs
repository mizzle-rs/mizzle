//! tokio-postgres logs the parameters of each query at the level `debug`.

mod common;

use std::sync::{Mutex, PoisonError};

use common::connect;
use mizzle::prelude::*;

static LOGGED: Mutex<String> = Mutex::new(String::new());

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let mut logged = LOGGED.lock().unwrap_or_else(PoisonError::into_inner);
        logged.push_str(&format!("{}\n", record.args()));
    }

    fn flush(&self) {}
}

#[tokio::test]
async fn the_log_of_tokio_postgres_does_not_show_parameters() {
    log::set_logger(&Logger).unwrap();
    log::set_max_level(log::LevelFilter::Debug);
    let db = connect("").await;

    db.execute(sql!("select {}::text", "hunter2"))
        .await
        .unwrap();

    let logged = LOGGED.lock().unwrap();
    assert!(logged.contains("with parameters"), "{logged}");
    assert!(!logged.contains("hunter2"), "{logged}");
}
