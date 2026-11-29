//! Query language descriptors.  A session declares the languages it
//! executes; the console, completion, and statement-splitting all consult
//! the descriptor instead of assuming SQL.

/// How a script buffer splits into executable statements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementSplitter {
    /// The lexical SQL splitter (quotes, comments, brackets,
    /// dollar-quotes) — `db::split_statements`.
    SqlLexical,
    /// The whole buffer is one statement (JSON DSLs, single-command
    /// protocols).
    WholeBuffer,
}

/// What the completion pipeline offers in this language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    /// Keywords plus the session catalog's identifiers.
    SqlCatalog,
    /// No completion pipeline wired yet.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageDescriptor {
    /// Stable language id — the value [`crate::provider::QueryRequest`]
    /// carries.  Builtin ids are static.
    pub id: &'static str,
    pub label: &'static str,
    pub splitter: StatementSplitter,
    pub completion: CompletionKind,
    /// Line-comment marker, when the language has one.
    pub line_comment: Option<&'static str>,
    /// Block-comment markers, when the language has them.
    pub block_comment: Option<(&'static str, &'static str)>,
}

/// The SQL family's single language.
pub const SQL_LANGUAGE: LanguageDescriptor = LanguageDescriptor {
    id: "sql",
    label: "SQL",
    splitter: StatementSplitter::SqlLexical,
    completion: CompletionKind::SqlCatalog,
    line_comment: Some("--"),
    block_comment: Some(("/*", "*/")),
};
