// SPDX-License-Identifier: GPL-2.0-only
//! The DocumentsProvider's cursor rows, in the projection Java passes (plan-goal5 4.1). Column
//! names and flag values are those of `DocumentsContract.Root` and `DocumentsContract.Document`.

/// One cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Null,
    Long(i64),
    Str(String),
}

/// Rows under their columns, for a `MatrixCursor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    /// What the other app shows above the rows, with a warning sign: [`EXTRA_ERROR`] of the cursor.
    pub warning: Option<String>,
}

/// `DocumentsContract.EXTRA_ERROR`.
pub const EXTRA_ERROR: &str = "error";

/// `Root.FLAG_LOCAL_ONLY`.
pub const ROOT_FLAG_LOCAL_ONLY: i64 = 1 << 1;

/// `Root.FLAG_SUPPORTS_IS_CHILD`: `Provider.isChildDocument` answers, so the system picker offers
/// the root to `ACTION_OPEN_DOCUMENT_TREE`.
pub const ROOT_FLAG_SUPPORTS_IS_CHILD: i64 = 1 << 4;

/// A root's flags, these two and no other (documents-provider.md, *Roots*).
pub const ROOT_FLAGS: i64 = ROOT_FLAG_LOCAL_ONLY | ROOT_FLAG_SUPPORTS_IS_CHILD;

/// A root's columns when Java passes no projection.
pub const ROOT_COLUMNS: &[&str] = &["root_id", "flags", "title", "summary", "document_id"];

/// A document's columns when Java passes no projection.
pub const DOCUMENT_COLUMNS: &[&str] = &[
    "document_id",
    "_display_name",
    "mime_type",
    "_size",
    "last_modified",
    "flags",
];

/// A root: one open volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootRow {
    pub root_id: String,
    pub title: String,
    pub summary: String,
    pub document_id: String,
}

impl RootRow {
    fn value(&self, column: &str) -> Value {
        match column {
            "root_id" => Value::Str(self.root_id.clone()),
            "flags" => Value::Long(ROOT_FLAGS),
            "title" => Value::Str(self.title.clone()),
            "summary" => Value::Str(self.summary.clone()),
            "document_id" => Value::Str(self.document_id.clone()),
            _ => Value::Null,
        }
    }
}

/// A document: a directory or a regular file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocRow {
    pub document_id: String,
    pub name: String,
    pub mime: &'static str,
    /// None for a directory.
    pub size: Option<u64>,
    /// Milliseconds since the epoch; None when not known (a locked root).
    pub mtime_ms: Option<i64>,
}

impl DocRow {
    fn value(&self, column: &str) -> Value {
        match column {
            "document_id" => Value::Str(self.document_id.clone()),
            "_display_name" => Value::Str(self.name.clone()),
            "mime_type" => Value::Str(self.mime.to_string()),
            "_size" => self.size.map_or(Value::Null, |s| {
                Value::Long(i64::try_from(s).unwrap_or(i64::MAX))
            }),
            "last_modified" => self.mtime_ms.map_or(Value::Null, Value::Long),
            // None of the writing flags, nor any other (documents-provider.md, *Documents*).
            "flags" => Value::Long(0),
            _ => Value::Null,
        }
    }
}

/// @projection, or @default when Java passed none (null).
fn columns(projection: Option<&[String]>, default: &[&str]) -> Vec<String> {
    projection.map_or_else(
        || default.iter().map(|c| (*c).to_string()).collect(),
        <[String]>::to_vec,
    )
}

/// @roots in @projection; a column no root has is null.
pub fn root_table(roots: &[RootRow], projection: Option<&[String]>) -> Table {
    let columns = columns(projection, ROOT_COLUMNS);
    let rows = roots
        .iter()
        .map(|r| columns.iter().map(|c| r.value(c)).collect())
        .collect();
    Table {
        columns,
        rows,
        warning: None,
    }
}

/// @docs in @projection; a column no document has is null.
pub fn doc_table(docs: &[DocRow], projection: Option<&[String]>) -> Table {
    let columns = columns(projection, DOCUMENT_COLUMNS);
    let rows = docs
        .iter()
        .map(|d| columns.iter().map(|c| d.value(c)).collect())
        .collect();
    Table {
        columns,
        rows,
        warning: None,
    }
}

/// @sec and @nsec since the epoch in milliseconds, as `last_modified` holds them (rounded down).
pub fn millis(sec: i64, nsec: u32) -> i64 {
    sec.saturating_mul(1000)
        .saturating_add(i64::from(nsec / 1_000_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> DocRow {
        DocRow {
            document_id: "u:1:5".into(),
            name: "hello.txt".into(),
            mime: "text/plain",
            size: Some(29),
            mtime_ms: Some(1_700_000_000_123),
        }
    }

    #[test]
    fn a_document_in_the_default_projection_and_in_one_of_its_own() {
        let t = doc_table(&[file()], None);
        assert_eq!(t.columns, DOCUMENT_COLUMNS);
        assert_eq!(
            t.rows,
            [vec![
                Value::Str("u:1:5".into()),
                Value::Str("hello.txt".into()),
                Value::Str("text/plain".into()),
                Value::Long(29),
                Value::Long(1_700_000_000_123),
                Value::Long(0),
            ]]
        );
        let projection = ["flags".to_string(), "icon".into(), "_size".into()];
        let t = doc_table(&[file()], Some(&projection));
        assert_eq!(t.columns, projection);
        assert_eq!(t.rows, [vec![Value::Long(0), Value::Null, Value::Long(29)]]);
    }

    #[test]
    fn a_root_is_local_only_and_supports_is_child_and_a_directory_has_no_size() {
        let root = RootRow {
            root_id: "u".into(),
            title: "abfs-smoke".into(),
            summary: "usb:1-1".into(),
            document_id: "u:1:4096".into(),
        };
        let t = root_table(&[root], None);
        assert_eq!(t.columns, ROOT_COLUMNS);
        assert_eq!(t.rows[0][1], Value::Long(18));
        let dir = DocRow {
            size: None,
            mime: crate::mime::DIR,
            ..file()
        };
        let t = doc_table(&[dir], Some(&["_size".to_string(), "mime_type".into()]));
        assert_eq!(
            t.rows,
            [vec![Value::Null, Value::Str(crate::mime::DIR.into())]]
        );
    }

    #[test]
    fn milliseconds_round_down_and_saturate() {
        assert_eq!(millis(1, 999_999_999), 1999);
        assert_eq!(millis(-1, 500_000_000), -500);
        assert_eq!(millis(i64::MAX, 0), i64::MAX);
    }
}
