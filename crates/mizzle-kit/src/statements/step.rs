//! [`Step`]: the order in which the statements of a migration run.

/// The order of the statements, which is Drizzle's (`diff.ts:1051`) except for the steps with a
/// comment. Foreign keys go before what they reference and come after it. A constraint is renamed
/// before every statement that names it, and before a column is dropped, which can take it along.
/// `Replace..` is for what keeps its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
    CreateSchema,
    RenameSchema,
    // Before new tables come, because a table can take the name of a view.
    RenameView,
    MoveView,
    DropView,
    AlterView,
    CreateEnum,
    MoveEnum,
    RenameEnum,
    RenameLabel,
    AddLabel,
    CreateSequence,
    MoveSequence,
    RenameSequence,
    AlterSequence,
    CreateTable,
    RenameTable,
    RenameForeignKey,
    DropForeignKey,
    // Before another table moves, which can bring an index of the same name into the schema.
    DropTable,
    MoveTable,
    DropForeignKeyOfMovedTable,
    RenameColumn,
    DropUniqueConstraint,
    RenameCheck,
    DropCheck,
    RenameIndex,
    DropIndex,
    DropPrimaryKey,
    RenameUniqueConstraint,
    RenamePrimaryKey,
    // The old expression goes before the columns that it uses are dropped or converted, and the
    // new one comes after them, in `AddGeneratedColumn`.
    DropExpression,
    DropGeneratedColumn,
    // After the old expressions, which can use the column. Its constraints and indexes go with it,
    // before they are in the way.
    DropColumnThatBecomesGenerated,
    // The old column goes before its enum, and the new one comes after it.
    DropColumnOfReplacedEnum,
    ReplaceEnum,
    CreateTableOfReplacedEnum,
    AddColumn,
    AddPrimaryKey,
    DropColumn,
    ReplacePrimaryKey,
    AlterColumn,
    AddGeneratedColumn,
    AddPrimaryKeyOfGeneratedColumn,
    ReplaceIndex,
    AddUniqueConstraint,
    ReplaceUniqueConstraint,
    CreateIndex,
    AddForeignKey,
    ReplaceForeignKey,
    AddCheck,
    ReplaceCheck,
    CreateView,
    DropEnum,
    DropSequence,
    DropSchema,
}
