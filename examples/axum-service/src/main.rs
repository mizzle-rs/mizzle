//! A JSON API for users with axum.
//! Run it with `mise run db:up` and `mise exec -- cargo run -p axum-service`, then:
//!
//! ```sh
//! curl -i localhost:3000/users --json '{"email": "ada@example.com", "name": "Ada"}'
//! curl -i localhost:3000/users
//! curl -i localhost:3000/users/1
//! curl -i -X DELETE localhost:3000/users/1
//! ```
//!
//! It reads `DATABASE_URL`, which `mise.toml` sets for the test Postgres.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use mizzle::prelude::*;
use mizzle_postgres::Database;
use mizzle_postgres::deadpool_postgres::{Manager, Pool};
use mizzle_postgres::tokio_postgres::NoTls;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

/// A row of the table, and the JSON of a response.
#[derive(Debug, Table, Serialize)]
#[table(schema = "axum_service", name = "users")]
struct User {
    #[column(primary_key, generated_always_as_identity)]
    id: i64,
    email: String,
    name: String,
}

/// The JSON of a request. It has no id, because Postgres numbers the users.
#[derive(Debug, Deserialize)]
struct NewUser {
    email: String,
    name: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = connect()?;
    create_table(&db).await?;

    let listener = TcpListener::bind("127.0.0.1:3000").await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app(db)).await?;
    Ok(())
}

/// The routes. axum clones the `Database` for each request, and all clones share one pool.
fn app(db: Database) -> Router {
    Router::new()
        .route("/users", get(list_users).post(create_user))
        .route("/users/{id}", get(read_user).delete(delete_user))
        .with_state(db)
}

async fn list_users(State(db): State<Database>) -> Result<Json<Vec<User>>, ApiError> {
    let found = db
        .select(())
        .from(users)
        .order_by(users.id)
        .limit(100)
        .all()
        .await?;
    Ok(Json(found))
}

async fn create_user(
    State(db): State<Database>,
    Json(new_user): Json<NewUser>,
) -> Result<(StatusCode, Json<User>), ApiError> {
    let row = PartialRow::new(users)
        .set(users.email, new_user.email)
        .set(users.name, new_user.name);
    let created = db.insert(users).values(&row).returning().one().await;

    match created {
        Ok(user) => Ok((StatusCode::CREATED, Json(user))),
        Err(error) if error.is_unique_violation("users_email_key") => Err(ApiError::EmailTaken),
        Err(error) => Err(error.into()),
    }
}

async fn read_user(
    State(db): State<Database>,
    Path(id): Path<i64>,
) -> Result<Json<User>, ApiError> {
    let user = db
        .select(())
        .from(users)
        .where_(eq(users.id, id))
        .optional()
        .await?;
    user.map(Json).ok_or(ApiError::NotFound)
}

async fn delete_user(
    State(db): State<Database>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let deleted_rows = db.delete(users).where_(eq(users.id, id)).await?;
    if deleted_rows == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Why a request failed. The `?` of a handler turns a database error into one.
#[derive(Debug)]
enum ApiError {
    NotFound,
    EmailTaken,
    Database(mizzle_postgres::Error),
}

impl From<mizzle_postgres::Error> for ApiError {
    fn from(error: mizzle_postgres::Error) -> Self {
        Self::Database(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "no such user").into_response(),
            Self::EmailTaken => (StatusCode::CONFLICT, "this email is taken").into_response(),
            // The error contains the SQL, so it goes to the log and not to the caller.
            Self::Database(error) => {
                eprintln!("database error: {error}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    }
}

/// `examples/basic` shows the timeouts that a service needs here.
fn connect() -> Result<Database, Box<dyn std::error::Error>> {
    let config = std::env::var("DATABASE_URL")?.parse()?;
    let pool = Pool::builder(Manager::new(config, NoTls)).build()?;
    Ok(Database::new(pool))
}

/// Keeps the example short. Use migrations in a service, see `examples/service-with-migrations`.
async fn create_table(db: &Database) -> Result<(), mizzle_postgres::Error> {
    db.execute(sql!("create schema if not exists axum_service"))
        .await?;
    db.execute(sql!(
        "create table if not exists axum_service.users (
            id bigint primary key generated always as identity,
            email text not null constraint users_email_key unique,
            name text not null
        )"
    ))
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    /// Sends a request to the routes, and returns the status and the body.
    async fn send(db: &Database, method: &str, path: &str, body: &Value) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app(db.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    /// Needs `mise run db:up`. It is one test, because the table is shared.
    #[tokio::test]
    async fn a_user_is_created_read_and_deleted() {
        let db = connect().unwrap();
        create_table(&db).await.unwrap();
        // A run that failed can leave its user behind.
        let email = "test@example.com";
        db.delete(users)
            .where_(eq(users.email, email))
            .await
            .unwrap();
        let new_user = json!({"email": email, "name": "Ada"});

        let (status, body) = send(&db, "POST", "/users", &new_user).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let user: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(user["email"], email);
        let path = format!("/users/{}", user["id"]);

        let (status, _) = send(&db, "POST", "/users", &new_user).await;
        assert_eq!(status, StatusCode::CONFLICT);

        let (status, body) = send(&db, "GET", &path, &Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), user);

        let (status, _) = send(&db, "DELETE", &path, &Value::Null).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = send(&db, "GET", &path, &Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
