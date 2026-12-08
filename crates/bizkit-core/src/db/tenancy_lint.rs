//! The tenancy lint. Every query that touches a tenant table must filter on
//! `workspace_id`, so one workspace can never read or change another's rows.
//!
//! The lint reads the query text sqlx saved in `.sqlx/query-*.json`. For a
//! `SELECT`, `UPDATE` or `DELETE` it wants `workspace_id` after `WHERE`; for
//! an `INSERT` it wants the column in the column list. A query that is
//! unscoped on purpose says so with a SQL comment, `-- unscoped: <reason>`,
//! and the lint lists it, so a reviewer sees every exception.
//!
//! The check is textual. It can't tell that a `workspace_id` after `WHERE`
//! guards the right table in a join, so review still reads the exceptions
//! and the joins.

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

/// What the lint made of one query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The query touches none of the tenant tables.
    NotTenant,
    /// The query filters on `workspace_id`.
    Scoped,
    /// The query is unscoped on purpose, for this reason.
    Exception(String),
    /// The query touches a tenant table without scoping it.
    Violation(String),
}

/// A query the lint reported on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The query with its whitespace collapsed.
    pub sql: String,
    /// The reason for an exception, or what is wrong for a violation.
    pub detail: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\n    {}", self.detail, self.sql)
    }
}

/// The result of linting a directory of saved queries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// How many queries touched a tenant table.
    pub checked: usize,
    /// The queries that are unscoped on purpose.
    pub exceptions: Vec<Finding>,
    /// The queries that are unscoped by mistake.
    pub violations: Vec<Finding>,
}

fn words(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in sql.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() || c == '_' {
            current.push(c);
        } else {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            if c == '(' || c == ')' {
                out.push(c.to_string());
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn without_comments(sql: &str) -> String {
    let mut out = String::new();
    let mut rest = sql;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("--") {
            rest = after.find('\n').map_or("", |at| after.get(at..).unwrap_or(""));
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.find("*/").map_or("", |at| after.get(at + 2..).unwrap_or(""));
            out.push(' ');
        } else {
            let mut chars = rest.chars();
            if let Some(c) = chars.next() {
                out.push(c);
            }
            rest = chars.as_str();
        }
    }
    out
}

fn exception_reason(sql: &str) -> Option<String> {
    sql.lines().find_map(|line| {
        let (_, comment) = line.split_once("--")?;
        let reason = comment.trim().strip_prefix("unscoped:")?.trim();
        (!reason.is_empty()).then(|| reason.to_owned())
    })
}

/// The tenant tables the statement names after `FROM`, `JOIN`, `UPDATE` or
/// `INTO`.
fn touched<'a>(words: &[String], tables: &[&'a str]) -> Vec<&'a str> {
    let mut found = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if !matches!(word.as_str(), "from" | "join" | "update" | "into") {
            continue;
        }
        if let Some(next) = words.get(index + 1)
            && let Some(table) = tables.iter().find(|table| next == **table)
            && !found.contains(table)
        {
            found.push(*table);
        }
    }
    found
}

fn insert_lists_workspace(words: &[String]) -> bool {
    let Some(into) = words.iter().position(|w| w == "into") else { return false };
    let list = words.get(into + 2..).unwrap_or_default();
    if list.first().map(String::as_str) != Some("(") {
        return false;
    }
    list.iter().skip(1).take_while(|w| *w != ")").any(|w| w == "workspace_id")
}

fn where_mentions_workspace(words: &[String]) -> bool {
    words
        .iter()
        .position(|w| w == "where")
        .is_some_and(|at| words.iter().skip(at).any(|w| w == "workspace_id"))
}

/// Lints one query against the tenant `tables`.
#[must_use]
pub fn check_sql(sql: &str, tables: &[&str]) -> Verdict {
    let words = words(&without_comments(sql));
    let touched = touched(&words, tables);
    if touched.is_empty() {
        return Verdict::NotTenant;
    }
    if let Some(reason) = exception_reason(sql) {
        return Verdict::Exception(reason);
    }
    let is_insert = words.first().is_some_and(|w| matches!(w.as_str(), "insert" | "replace"));
    let scoped =
        if is_insert { insert_lists_workspace(&words) } else { where_mentions_workspace(&words) };
    if scoped {
        Verdict::Scoped
    } else {
        let wanted = if is_insert {
            "name workspace_id in the column list"
        } else {
            "filter on workspace_id after WHERE"
        };
        Verdict::Violation(format!(
            "touches {} without scoping it: {wanted}, or add `-- unscoped: <reason>`",
            touched.join(", ")
        ))
    }
}

/// Lints every `query-*.json` in `dir`.
///
/// # Errors
///
/// When the directory or a file can't be read or isn't a sqlx query file.
pub fn check_dir(dir: &Path, tables: &[&str]) -> anyhow::Result<Report> {
    let mut report = Report::default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("query-"))
                && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    for path in files {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let file: serde_json::Value =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let query = file
            .get("query")
            .and_then(serde_json::Value::as_str)
            .with_context(|| format!("{} has no query", path.display()))?;
        let collapsed = query.split_whitespace().collect::<Vec<_>>().join(" ");
        match check_sql(query, tables) {
            Verdict::NotTenant => {}
            Verdict::Scoped => report.checked += 1,
            Verdict::Exception(detail) => {
                report.checked += 1;
                report.exceptions.push(Finding { sql: collapsed, detail });
            }
            Verdict::Violation(detail) => {
                report.checked += 1;
                report.violations.push(Finding { sql: collapsed, detail });
            }
        }
    }
    Ok(report)
}

/// The `.sqlx` directory of the workspace that contains `crate_dir`.
///
/// # Errors
///
/// When no directory above `crate_dir` has a `.sqlx`.
pub fn sqlx_dir(crate_dir: &Path) -> anyhow::Result<PathBuf> {
    crate_dir
        .ancestors()
        .map(|dir| dir.join(".sqlx"))
        .find(|dir| dir.is_dir())
        .with_context(|| format!("no .sqlx directory above {}", crate_dir.display()))
}

/// Lints the saved queries of the workspace `crate_dir` belongs to, for
/// queries that touch `tables`. A module crate passes its own tables, so
/// only its queries match. Prints every exception with its reason.
///
/// # Panics
///
/// When `tables` is empty, a query touches a table without scoping it, or
/// the queries can't be read. The message lists each violation.
#[expect(clippy::print_stdout, reason = "the lint lists its exceptions for review")]
#[expect(clippy::panic, reason = "a test helper that fails the test")]
pub fn assert_tenancy(crate_dir: &Path, tables: &[&str]) -> Report {
    assert!(!tables.is_empty(), "the tenancy lint needs at least one table");
    let report = sqlx_dir(crate_dir)
        .and_then(|dir| check_dir(&dir, tables))
        .unwrap_or_else(|err| panic!("tenancy lint: {err:#}"));
    println!("tenancy lint: {} queries on {tables:?}", report.checked);
    for exception in &report.exceptions {
        println!("tenancy lint: unscoped on purpose: {exception}");
    }
    assert!(
        report.violations.is_empty(),
        "tenancy lint found queries without a workspace_id filter:\n{}",
        report.violations.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
    );
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLES: [&str; 2] = ["notes", "memberships"];

    fn verdict(sql: &str) -> Verdict {
        check_sql(sql, &TABLES)
    }

    #[test]
    fn scoped_queries_pass() {
        for sql in [
            "SELECT id FROM notes WHERE workspace_id = ? AND id = ?",
            "UPDATE notes SET body = ? WHERE workspace_id = ? AND id = ?",
            "DELETE FROM notes WHERE workspace_id = ?",
            "INSERT INTO notes (id, workspace_id, body) VALUES (?, ?, ?)",
            "INSERT OR IGNORE INTO notes (workspace_id, id) VALUES (?, ?)",
            "SELECT n.id FROM notes n JOIN users u ON u.id = n.author WHERE n.workspace_id = ?",
            "SELECT 1 WHERE EXISTS (SELECT 1 FROM notes WHERE workspace_id = ?)",
        ] {
            assert_eq!(verdict(sql), Verdict::Scoped, "{sql}");
        }
    }

    #[test]
    fn unscoped_queries_are_violations() {
        for sql in [
            "SELECT id FROM notes WHERE id = ?",
            "SELECT id FROM notes",
            "UPDATE notes SET body = ? WHERE id = ?",
            "DELETE FROM notes WHERE id = ?",
            "INSERT INTO notes (id, body) VALUES (?, ?)",
            "SELECT n.workspace_id FROM notes n WHERE n.id = ?",
            "SELECT id FROM users u JOIN notes n ON n.id = u.id WHERE u.id = ?",
            "INSERT INTO notes SELECT * FROM notes WHERE id = ?",
        ] {
            assert!(matches!(verdict(sql), Verdict::Violation(_)), "{sql}: {:?}", verdict(sql));
        }
    }

    #[test]
    fn a_comment_is_not_a_filter() {
        let line = "SELECT id FROM notes -- WHERE workspace_id = ?\n WHERE id = ?";
        assert!(matches!(verdict(line), Verdict::Violation(_)), "line comment");
        let block = "SELECT id FROM notes /* workspace_id */ WHERE id = ?";
        assert!(matches!(verdict(block), Verdict::Violation(_)), "block comment");
    }

    #[test]
    fn exceptions_carry_their_reason() {
        let sql =
            "-- unscoped: a public key is the only lookup\n SELECT id FROM notes WHERE key = ?";
        assert_eq!(verdict(sql), Verdict::Exception("a public key is the only lookup".to_owned()));
        let bare = "SELECT id FROM notes -- unscoped:\n WHERE key = ?";
        assert!(matches!(verdict(bare), Verdict::Violation(_)), "an exception needs its reason");
    }

    #[test]
    fn other_tables_are_not_checked() {
        assert_eq!(verdict("SELECT id FROM users WHERE id = ?"), Verdict::NotTenant);
        assert_eq!(verdict("SELECT id FROM notes_archive WHERE id = ?"), Verdict::NotTenant);
    }

    fn sqlx_dir_with(queries: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let sqlx = dir.path().join(".sqlx");
        std::fs::create_dir_all(&sqlx).unwrap();
        for (index, query) in queries.iter().enumerate() {
            let body = serde_json::json!({"db_name": "SQLite", "query": query});
            std::fs::write(sqlx.join(format!("query-{index}.json")), body.to_string()).unwrap();
        }
        std::fs::write(sqlx.join("notes.txt"), "ignored").unwrap();
        dir
    }

    #[test]
    fn a_directory_reports_exceptions_and_violations() {
        let dir = sqlx_dir_with(&[
            "SELECT id FROM notes WHERE workspace_id = ?",
            "-- unscoped: sweep\nDELETE FROM notes WHERE expires_at < ?",
            "SELECT id FROM notes WHERE id = ?",
            "SELECT 1",
        ]);
        let report = check_dir(&dir.path().join(".sqlx"), &TABLES).unwrap();
        assert_eq!(report.checked, 3, "queries on tenant tables");
        assert_eq!(report.exceptions.len(), 1);
        assert_eq!(report.exceptions[0].detail, "sweep");
        assert_eq!(report.violations.len(), 1);
        assert!(report.violations[0].sql.contains("WHERE id = ?"));
    }

    #[test]
    fn the_lint_finds_the_sqlx_dir_above_a_crate() {
        let dir = sqlx_dir_with(&["SELECT id FROM notes WHERE workspace_id = ?"]);
        let crate_dir = dir.path().join("crates").join("forms");
        std::fs::create_dir_all(&crate_dir).unwrap();
        let report = assert_tenancy(&crate_dir, &["notes"]);
        assert_eq!(report.checked, 1);
    }

    #[test]
    #[should_panic(expected = "tenancy lint found queries without a workspace_id filter")]
    fn assert_tenancy_panics_on_a_violation() {
        let dir = sqlx_dir_with(&["SELECT id FROM notes WHERE id = ?"]);
        assert_tenancy(dir.path(), &["notes"]);
    }

    #[test]
    #[should_panic(expected = "needs at least one table")]
    fn an_empty_table_list_is_refused() {
        assert_tenancy(Path::new("."), &[]);
    }
}
