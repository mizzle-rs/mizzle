//! The names that an enum in `public` cannot have. Postgres looks for a type in its own
//! schema first, also when the name is in quotes, so a column of an enum `interval` would
//! silently become an `interval`.

/// The types of Postgres 17 that a user could name an enum after, and the serials, which are
/// no types but have a meaning in `create table`.
#[rustfmt::skip]
const BUILT_IN_TYPES: [&str; 60] = [
    "bigserial", "bit", "bool", "box", "bpchar", "bytea", "char", "cid", "cidr", "circle",
    "date", "daterange", "float4", "float8", "inet", "int2", "int4", "int4range", "int8",
    "int8range", "internal", "interval", "json", "jsonb", "jsonpath", "line", "lseg", "macaddr",
    "macaddr8", "money", "name", "numeric", "numrange", "oid", "path", "point", "polygon",
    "record", "refcursor", "serial", "smallserial", "text", "tid", "time", "timestamp",
    "timestamptz", "timetz", "trigger", "tsquery", "tsrange", "tstzrange", "tsvector",
    "unknown", "uuid", "varbit", "varchar", "void", "xid", "xid8", "xml",
];

pub(crate) fn is_built_in_type(name: &str) -> bool {
    BUILT_IN_TYPES.contains(&name)
}
