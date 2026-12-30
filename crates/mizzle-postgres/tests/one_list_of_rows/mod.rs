//! Reads a table through `record[]`, for the tests of every column type. It takes
//! the place of the relational queries in Drizzle's tests, which read each type a
//! second time, as JSON.

use mizzle::NestedRows;
use mizzle::prelude::*;
use mizzle_postgres::Error;

/// Every row of `table`, sorted by its first column, in one list that Postgres
/// returns as one value. `casts` holds the columns that need one and their types,
/// such as `("mood", "text")`, because the driver does not know an enum in a
/// record.
pub async fn read_as_one_list<T: Table>(
    db: &impl Session<Error = Error>,
    _table: T,
    casts: &[(&str, &str)],
) -> Result<Vec<T::Row>, Error>
where
    T::Row: Send,
{
    let fields: Vec<String> = T::COLUMNS
        .iter()
        .map(|column| {
            let cast = casts.iter().find(|(name, _)| *name == column.name);
            let cast = cast.map_or(String::new(), |(_, sql_type)| format!("::{sql_type}"));
            format!("\"{}\"{cast}", column.name)
        })
        .collect();
    let sql = format!(
        "select coalesce(array_agg(row({}) order by \"{}\"), '{{}}') from \"{}\"",
        fields.join(", "),
        T::COLUMNS[0].name,
        T::NAME,
    );
    let lists: Vec<(NestedRows<T::Row>,)> = db.query_raw(&sql, &[]).await?;
    Ok(lists.into_iter().flat_map(|(rows,)| rows.0).collect())
}
