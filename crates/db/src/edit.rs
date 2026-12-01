//! Edit targets and results shared by the legacy driver plumbing and the
//! SQL adapter.  Statement generation lives in the adapter
//! (`provider::sql`), which owns the optimistic-concurrency predicates.

use crate::Dialect;

/// Identifies the table an edit targets; the adapter quotes it per
/// dialect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableRef {
    pub database: String,
    pub schema: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct EditResult {
    /// Statements executed before the result (all of them on success).
    pub statements_run: usize,
    pub rows_affected: i64,
}

/// Quote the table reference per dialect.  SQL Server uses three-part
/// names, PostgreSQL two-part, MySQL/MariaDB database-qualified, SQLite
/// bare — the database is implicit in the connection.
pub(crate) fn quote_table(t: &TableRef, dialect: Dialect) -> String {
    let q = |s: &str| dialect.quote_ident(s);
    match dialect {
        Dialect::SqlServer => format!("{}.{}.{}", q(&t.database), q(&t.schema), q(&t.name)),
        Dialect::Postgres => format!("{}.{}", q(&t.schema), q(&t.name)),
        Dialect::MySql => format!("{}.{}", q(&t.database), q(&t.name)),
        Dialect::Sqlite => q(&t.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_table_matches_engine_family() {
        let t = TableRef {
            database: "db".into(),
            schema: "public".into(),
            name: "users".into(),
        };
        assert_eq!(quote_table(&t, Dialect::SqlServer), "[db].[public].[users]");
        assert_eq!(quote_table(&t, Dialect::Postgres), "\"public\".\"users\"");
        assert_eq!(quote_table(&t, Dialect::MySql), "`db`.`users`");
        assert_eq!(quote_table(&t, Dialect::Sqlite), "\"users\"");
    }
}
