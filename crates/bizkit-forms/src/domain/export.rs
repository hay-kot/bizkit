//! Submissions as CSV (RFC 4180, CRLF line ends).

use std::collections::BTreeSet;

use super::{FieldDef, Submission};

/// The most rows one export holds.
pub(crate) const MAX_ROWS: usize = 50_000;
/// The most CSV one export holds, in bytes, header included.
pub(crate) const MAX_BYTES: usize = 8 * 1024 * 1024;

/// What an export may still add before it hits a limit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budget {
    rows: usize,
    bytes: usize,
}

impl Budget {
    pub(crate) const fn new(rows: usize, bytes: usize) -> Self {
        Self { rows, bytes }
    }

    /// Takes a chunk of `len` bytes out of the budget. False, and nothing
    /// taken, when it no longer fits.
    pub(crate) const fn take(&mut self, len: usize) -> bool {
        if len > self.bytes {
            return false;
        }
        self.bytes -= len;
        true
    }

    /// Takes one row out of the budget. False when none is left.
    pub(crate) const fn take_row(&mut self) -> bool {
        if self.rows == 0 {
            return false;
        }
        self.rows -= 1;
        true
    }
}

/// The data columns: the defined field names in definition order, then the
/// sorted keys the data has beyond them, so removed or renamed fields stay
/// exportable.
pub(crate) fn columns(defs: &[FieldDef], data_keys: BTreeSet<String>) -> Vec<String> {
    let mut columns: Vec<String> = defs.iter().map(|def| def.name.clone()).collect();
    let extra: Vec<String> = data_keys.into_iter().filter(|key| !columns.contains(key)).collect();
    columns.extend(extra);
    columns
}

/// The header line: `id`, `created_at`, `status`, then `columns`.
pub(crate) fn header(columns: &[String]) -> String {
    let mut out = String::new();
    push_row(
        &mut out,
        ["id", "created_at", "status"]
            .into_iter()
            .map(str::to_owned)
            .chain(columns.iter().cloned()),
    );
    out
}

/// One submission's line. Several values of a field join with `; `.
pub(crate) fn row(columns: &[String], submission: &Submission) -> String {
    let created =
        submission.created_at.to_rfc3339().unwrap_or_else(|_| submission.created_at.0.to_string());
    let fixed = [submission.id.to_string(), created, submission.status.as_str().to_owned()];
    let values = columns.iter().map(|column| {
        submission.data.get(column).map_or_else(String::new, |value| value.values().join("; "))
    });
    let mut out = String::new();
    push_row(&mut out, fixed.into_iter().chain(values));
    out
}

/// A file-name-safe form of `name`.
pub(crate) fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() { "form".to_owned() } else { trimmed.to_owned() }
}

fn push_row(out: &mut String, cells: impl Iterator<Item = String>) {
    for (i, cell) in cells.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&escape(&cell));
    }
    out.push_str("\r\n");
}

/// Quotes a cell when needed, and defuses cells a spreadsheet would run as
/// a formula by prefixing `'`. Negative numbers get the prefix too.
fn escape(cell: &str) -> String {
    let risky =
        cell.starts_with(['\t', '\r']) || cell.trim_start().starts_with(['=', '+', '-', '@']);
    let defused = if risky { format!("'{cell}") } else { cell.to_owned() };
    if defused.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", defused.replace('"', "\"\""))
    } else {
        defused
    }
}

#[cfg(test)]
mod tests {
    use bizkit_core::time::UnixMillis;

    use super::*;
    use crate::domain::{FieldKind, FieldValue, SubmissionStatus};

    fn submission(data: &[(&str, FieldValue)]) -> Submission {
        Submission {
            id: "0190a5d0-0000-7000-8000-000000000001".parse().unwrap(),
            form_id: "0190a5d0-0000-7000-8000-000000000002".parse().unwrap(),
            status: SubmissionStatus::Inbox,
            spam_reason: None,
            data: data.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect(),
            user_agent: None,
            referer: None,
            created_at: UnixMillis(1_800_000_000_000),
        }
    }

    fn one(text: &str) -> FieldValue {
        FieldValue::One(text.to_owned())
    }

    fn keys(rows: &[Submission]) -> BTreeSet<String> {
        rows.iter().flat_map(|s| s.data.keys().cloned()).collect()
    }

    #[test]
    fn quotes_defuses_and_joins() {
        let rows = [submission(&[
            ("name", one("Ada, \"the\" first")),
            ("note", one("=HYPERLINK(\"x\")")),
            ("tags", FieldValue::Many(vec!["a".to_owned(), "b".to_owned()])),
            ("=evil", one(" @x")),
        ])];
        let columns = columns(&[], keys(&rows));
        assert_eq!(header(&columns), "id,created_at,status,'=evil,name,note,tags\r\n");
        assert_eq!(
            row(&columns, &rows[0]),
            "0190a5d0-0000-7000-8000-000000000001,2027-01-15T08:00:00Z,inbox,' @x,\"Ada, \"\"the\"\" first\",\"'=HYPERLINK(\"\"x\"\")\",a; b\r\n"
        );
    }

    #[test]
    fn every_formula_start_is_defused() {
        for risky in ["=1", "+1", "-1", "@a", "\tx", "\rx"] {
            assert!(escape(risky).trim_start_matches('"').starts_with('\''), "{risky:?}");
        }
        assert_eq!(escape("fine"), "fine");
    }

    #[test]
    fn defined_columns_come_first_and_removed_fields_stay() {
        let defs = [FieldDef {
            name: "email".to_owned(),
            label: None,
            kind: FieldKind::Email,
            required: false,
            max_length: None,
            options: Vec::new(),
            multiple: false,
        }];
        let rows = [submission(&[("old", one("x")), ("email", one("a@b.io"))])];
        let columns = columns(&defs, keys(&rows));
        assert_eq!(header(&columns), "id,created_at,status,email,old\r\n");
    }

    #[test]
    fn the_budget_stops_rows_and_bytes() {
        let mut budget = Budget::new(2, 10);
        assert!(budget.take_row() && budget.take(6));
        assert!(!budget.take(5), "over the byte limit");
        assert!(budget.take(4), "exactly what is left");
        assert!(budget.take_row());
        assert!(!budget.take_row(), "out of rows");
    }

    #[test]
    fn slugs_for_file_names() {
        assert_eq!(slug("Contact us!"), "contact-us");
        assert_eq!(slug("   "), "form");
        assert_eq!(slug("Ünïcode Form"), "n-code-form");
    }

    #[test]
    fn rows_are_as_wide_as_the_header() {
        let rows = [submission(&[("a", one("x,\ny")), ("b", one("\"q\""))])];
        let columns = columns(&[], keys(&rows));
        let cells = |line: String| {
            let mut count = 1;
            let mut quoted = false;
            for c in line.chars() {
                match c {
                    '"' => quoted = !quoted,
                    ',' if !quoted => count += 1,
                    _ => {}
                }
            }
            count
        };
        assert_eq!(cells(header(&columns)), cells(row(&columns, &rows[0])));
    }
}
