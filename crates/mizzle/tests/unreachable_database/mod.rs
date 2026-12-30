//! A database for the tests that must not reach one: they check that a query is
//! refused before it runs, or only build queries that start from a database.

use mizzle::{FromRow, ParamRef, QueryError, RowStream, Session};

/// A database that fails the test when a query reaches it.
pub struct UnreachableDatabase;

impl Session for UnreachableDatabase {
    type Error = QueryError;

    async fn query_raw<R: FromRow + Send>(
        &self,
        sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<Vec<R>, QueryError> {
        unreachable!("the database got `{sql}`")
    }

    async fn stream_raw<R: FromRow + Send + 'static>(
        &self,
        sql: &str,
        _params: &[ParamRef<'_>],
    ) -> Result<RowStream<'_, R, QueryError>, QueryError> {
        unreachable!("the database got `{sql}`")
    }

    async fn execute_raw(&self, sql: &str, _params: &[ParamRef<'_>]) -> Result<u64, QueryError> {
        unreachable!("the database got `{sql}`")
    }
}
