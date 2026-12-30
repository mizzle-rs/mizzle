//! What a piece of SQL names, found in its text, because the kit does not parse SQL.

use crate::entity::EnumEntity;
use crate::quoting::quoted;

/// Whether SQL names a column, a table, a view or an enum, with or without quotes. A word in a
/// text does not count, but the name of a function does, as in Drizzle
/// (`drizzle-kit/src/dialects/postgres/diff.ts:594`). A migration can then fail in Postgres,
/// because the constraint that it adds still exists.
pub(crate) fn mentions(sql: &str, name: &str) -> bool {
    let code = code_of(sql);
    code.contains(&quoted(name))
        || code
            .split(|character| !is_in_a_word(character))
            .any(|word| word == name)
}

/// Whether SQL casts something to the enum `it`: `'placed'::status` or `cast(note as status)`.
///
/// The name in another place does not count, because a column often has the name of its enum. A
/// migration would then create a view again without a need, and the view loses its grants.
pub(crate) fn casts_to(sql: &str, it: &EnumEntity) -> bool {
    let (schema, name) = (&it.schema, &it.name);
    let (quoted_schema, quoted_name) = (quoted(schema), quoted(name));
    let names = [
        name.clone(),
        quoted_name.clone(),
        format!("{schema}.{name}"),
        format!("{schema}.{quoted_name}"),
        format!("{quoted_schema}.{name}"),
        format!("{quoted_schema}.{quoted_name}"),
    ];
    let code = code_of(sql);
    let mut after_colons = code.split("::").skip(1);
    let mut after_as = code.split(" as ").skip(1);
    // `select kind as status` only names a column.
    let ends_a_cast = |rest: &str| rest.trim_start().starts_with([')', '[']);
    after_colons.any(|code| after_a_name(code, &names).is_some())
        || after_as.any(|code| after_a_name(code, &names).is_some_and(ends_a_cast))
}

/// What follows the name, when `code` starts with one of `names`.
fn after_a_name<'a>(code: &'a str, names: &[String]) -> Option<&'a str> {
    let code = code.trim_start();
    let is_whole = |rest: &&str| !rest.starts_with(|next| is_in_a_word(next) || next == '.');
    (names.iter()).find_map(|name| code.strip_prefix(name.as_str()).filter(is_whole))
}

fn is_in_a_word(character: char) -> bool {
    character.is_alphanumeric() || "_$".contains(character)
}

/// Whether a query has a `*` that can stand for all columns. The one of `count(*)` does not.
pub(crate) fn mentions_every_column(sql: &str) -> bool {
    code_of(sql).replace("(*)", "").contains('*')
}

/// `sql` without its texts and `--` comments, which become a space, and in lower case except for
/// the quoted names, as Postgres reads it.
fn code_of(sql: &str) -> String {
    // Rare, so nothing is left out: a name too many is safe, and a missed one loses a constraint.
    if sql.contains("/*") || sql.contains('$') {
        return format!("{sql} {}", sql.to_ascii_lowercase());
    }
    let mut code = String::new();
    let mut rest = sql;
    while let Some(start) = rest.find(['\'', '"', '-']) {
        let (before, from_start) = rest.split_at(start);
        code.push_str(&before.to_ascii_lowercase());
        let length = if from_start.starts_with('"') {
            let length = length_of_quoted(from_start, false);
            code.push_str(&from_start[..length]);
            length
        } else if from_start.starts_with('\'') {
            code.push(' ');
            length_of_quoted(from_start, ends_with_escape_prefix(before))
        } else if from_start.starts_with("--") {
            code.push(' ');
            from_start.find('\n').unwrap_or(from_start.len())
        } else {
            code.push('-');
            1
        };
        rest = &from_start[length..];
    }
    code.push_str(&rest.to_ascii_lowercase());
    code
}

/// Whether the text after `code` is an `E'..'`, in which `\'` does not end it.
fn ends_with_escape_prefix(code: &str) -> bool {
    let before = code.strip_suffix(['e', 'E']);
    before.is_some_and(|before| !before.ends_with(is_in_a_word))
}

/// The length of the text or the name that `sql` starts with, with its quotes. A doubled quote
/// does not end it.
fn length_of_quoted(sql: &str, has_escapes: bool) -> usize {
    let quote = sql.chars().next();
    let mut characters = sql.char_indices().skip(1).peekable();
    while let Some((index, character)) = characters.next() {
        if has_escapes && character == '\\' {
            characters.next();
        } else if Some(character) == quote
            && characters
                .next_if(|(_, next)| Some(*next) == quote)
                .is_none()
        {
            return index + 1;
        }
    }
    sql.len()
}
