//! [`Rename`]: a schema, an enum, a label, a sequence, a table, a column, a constraint, an index
//! or a view that has a new name. Two snapshots alone cannot tell it from one that is gone and a
//! new one, so the user says it. `renamed_entities.rs` applies it.

use crate::entity::Entity;

/// A new name for a schema, an enum, a label of an enum, a sequence, a table, a column, a
/// constraint, an index or a view, which keeps its data.
///
/// The old name has the schema and the table in front, `public.users.email`. When one of
/// these is renamed too, write its new name there. The order of the renames does not
/// matter.
///
/// ```
/// use mizzle_kit::Rename;
///
/// let renames = [
///     Rename::table("public.users", "accounts"),
///     Rename::column("public.accounts.email", "mail"),
/// ];
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub(crate) kind: RenamedKind,
    pub(crate) from: String,
    pub(crate) to: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenamedKind {
    Schema,
    Enum,
    Label,
    Sequence,
    Table,
    Column,
    Constraint,
    Index,
    View,
}

impl RenamedKind {
    /// The order in which the renames are applied. An enum, a sequence, a table and a view are
    /// found by the new name of their schema, a label by that of its enum, and a column, a
    /// constraint and an index by that of their table.
    pub(crate) const IN_ORDER: [Self; 9] = [
        Self::Schema,
        Self::Enum,
        Self::Label,
        Self::Sequence,
        Self::Table,
        Self::Column,
        Self::Constraint,
        Self::Index,
        Self::View,
    ];

    /// The word after `--rename`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Schema => "schema",
            Self::Enum => "enum",
            Self::Label => "label",
            Self::Sequence => "sequence",
            Self::Table => "table",
            Self::Column => "column",
            Self::Constraint => "constraint",
            Self::Index => "index",
            Self::View => "view",
        }
    }

    /// Whether `entity` is of this kind. The constraints of a table share one set of names in
    /// Postgres, so they are one kind here. A label is not an entity.
    pub(crate) fn has(self, entity: &Entity) -> bool {
        match self {
            Self::Constraint => matches!(
                entity,
                Entity::PrimaryKey(_)
                    | Entity::UniqueConstraint(_)
                    | Entity::ForeignKey(_)
                    | Entity::Check(_)
            ),
            _ => entity.kind() == self.as_str(),
        }
    }
}

impl Rename {
    /// Renames the Postgres schema `from`, with all its tables.
    #[must_use]
    pub fn schema(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Schema, from, to)
    }

    /// Renames the Postgres enum `from`, such as `public.status`, for every column that has
    /// it. `to` is a name, or a name with another schema, which moves the enum there.
    ///
    /// Without it the enum is created again under its new name, which loses no data but
    /// rewrites every table that uses it.
    #[must_use]
    pub fn enum_(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Enum, from, to)
    }

    /// Renames the label `from` of a Postgres enum, such as `public.status.placed`, in every
    /// row. It rewrites no table.
    ///
    /// Without it the enum is created again, and the migration fails when a row has the old
    /// label.
    #[must_use]
    pub fn label(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Label, from, to)
    }

    /// Renames the sequence `from`, such as `public.numbers`, which keeps its next number.
    /// `to` is a name, or a name with another schema, which moves the sequence there. The
    /// sequence of an identity column has its name in the attribute of the column instead.
    #[must_use]
    pub fn sequence(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Sequence, from, to)
    }

    /// Renames the table `from`, such as `public.users`. `to` is a name, or a name with
    /// another schema, `crm.users`, which moves the table there.
    #[must_use]
    pub fn table(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Table, from, to)
    }

    /// Renames the column `from`, such as `public.users.email`.
    #[must_use]
    pub fn column(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Column, from, to)
    }

    /// Renames the constraint `from`, such as `public.users.users_email_key`: a primary key, a
    /// unique constraint, a foreign key or a check.
    ///
    /// Without it the constraint is dropped and created again under its new name. Postgres then
    /// builds the index of a primary key or a unique constraint again, and checks every row.
    #[must_use]
    pub fn constraint(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Constraint, from, to)
    }

    /// Renames the index `from`, such as `public.users.users_email_index`, with its table in
    /// front.
    ///
    /// Without it the index is dropped and built again under its new name.
    #[must_use]
    pub fn index(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::Index, from, to)
    }

    /// Renames the view `from`, such as `public.adults`, plain or materialized. `to` is a
    /// name, or a name with another schema, which moves the view there.
    ///
    /// Without it the view is created again under its new name. It loses its grants then, and
    /// a materialized one also its indexes, and it runs its query again.
    #[must_use]
    pub fn view(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self::new(RenamedKind::View, from, to)
    }

    pub(crate) fn new(kind: RenamedKind, from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            kind,
            from: from.into(),
            to: to.into(),
        }
    }
}

/// Why a [`Rename`] does not fit the last migration and the schema.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RenameError {
    /// The last migration does not have the old name.
    #[error(
        "cannot rename {kind} `{from}`: the last migration has no such {kind}. {}",
        how_to_write(kind)
    )]
    UnknownOldName {
        /// The word after `--rename`, such as `table`.
        kind: &'static str,
        /// The old name.
        from: String,
    },
    /// The schema in the code has the old name, so nothing is renamed.
    #[error("cannot rename {kind} `{from}`: the schema in the code still has it")]
    OldNameInUse {
        /// The word after `--rename`, such as `table`.
        kind: &'static str,
        /// The old name.
        from: String,
    },
    /// The schema in the code does not have the new name, or the last migration has it
    /// already.
    #[error(
        "cannot rename {kind} `{from}` to `{to}`: \
         the schema in the code has no new {kind} of this name"
    )]
    UnknownNewName {
        /// The word after `--rename`, such as `table`.
        kind: &'static str,
        /// The old name.
        from: String,
        /// The new name.
        to: String,
    },
    /// A column has the old and the new name of a renamed constraint or index, and no rename
    /// names it. The snapshot cannot tell them apart, so the column would be renamed too.
    #[error(
        "cannot rename `{from}` to `{to}` without the column that has the same names: the \
         snapshot does not say what a rename belongs to, so the column would be renamed too. \
         Rename the column as well, or leave this rename out, and the constraint or the index \
         is created again"
    )]
    AlsoRenamesColumn {
        /// The old name, with the schema and the table.
        from: String,
        /// The new name, with the schema and the table.
        to: String,
    },
}

fn how_to_write(kind: &str) -> String {
    match kind {
        "schema" => {
            "`public` cannot be renamed, but its tables can move to another schema".to_owned()
        }
        "label" => "Write `schema.enum.label`, with the new names of a renamed schema and a \
                    renamed enum"
            .to_owned(),
        "column" | "constraint" | "index" => format!(
            "Write `schema.table.{kind}`, with the new names of a renamed schema and a renamed table"
        ),
        _ => format!("Write `schema.{kind}`, with the new name of a renamed schema"),
    }
}
