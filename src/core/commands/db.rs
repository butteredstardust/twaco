//! The command policy around temporary database Things.

use super::{Access, Effects, Mode, Notices};
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::Solution;
use crate::core::{db, profile};

/// The database operation requested by an adapter.
#[derive(Clone, Debug)]
pub enum DbRequest {
    Execute {
        sql: String,
        options: db::Options,
        profile: String,
    },
    Clean {
        mode: Mode,
        profile: String,
    },
}

/// How many rows a summarised query result keeps.
const SUMMARY_ROWS: usize = 20;

/// Add `columns` and `total_rows` to a serialised query report, and keep the first 20 rows
/// unless `detail` is set.
///
/// WARNING: this changes `value["result"]` in place. A value without a `result` object is left alone.
pub fn summarise(value: &mut serde_json::Value, detail: bool) {
    use serde_json::{json, Value};
    let Some(result) = value.get_mut("result").and_then(Value::as_object_mut) else {
        return;
    };
    let total = result
        .get("rows")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let columns: Vec<String> = result
        .get("dataShape")
        .and_then(|shape| shape.get("fieldDefinitions"))
        .and_then(Value::as_object)
        .map(|fields| fields.keys().cloned().collect())
        .or_else(|| {
            result
                .get("rows")
                .and_then(Value::as_array)
                .and_then(|rows| rows.first())
                .and_then(Value::as_object)
                .map(|row| row.keys().cloned().collect())
        })
        .unwrap_or_default();
    if !detail {
        if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
            rows.truncate(SUMMARY_ROWS);
        }
    }
    result.insert("total_rows".to_string(), json!(total));
    result.insert("columns".to_string(), json!(columns));
}

/// The completed database operation.
#[derive(Debug)]
pub enum DbOutcome {
    Executed {
        report: db::Report,
        effects: Effects,
    },
    Cleaned {
        things: Vec<db::Swept>,
        effects: Effects,
    },
}

impl DbOutcome {
    /// The access this operation used or may have used.
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    pub(crate) const fn effects(&self) -> Effects {
        match self {
            Self::Executed { effects, .. } | Self::Cleaned { effects, .. } => *effects,
        }
    }
}

/// A remote that can run and sweep temporary Database Things.
pub trait Remote: db::Remote + db::Sweeper {}

impl<T: db::Remote + db::Sweeper + ?Sized> Remote for T {}

/// A failure before a typed database outcome could be produced.
#[derive(Debug, thiserror::Error)]
pub enum DbCommandError {
    #[error("{0}")]
    Profile(profile::ProfileError),
    #[error("{0}")]
    Database(db::DbError),
}

impl Coded for DbCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Profile(error) => error.code(),
            Self::Database(error) => error.code(),
        }
    }
}

/// Plan or run SQL, or plan or remove stale temporary Things. These operations only change the
/// server, so no workspace lock is needed.
pub fn execute<R, F>(
    solution: &Solution,
    request: &DbRequest,
    open: F,
    _: &mut Notices,
) -> Result<DbOutcome, DbCommandError>
where
    R: Remote,
    F: FnOnce(profile::Profile) -> R,
{
    let profile_name = match request {
        DbRequest::Execute { profile, .. } | DbRequest::Clean { profile, .. } => profile,
    };
    let profile = profile::load(&solution.root, profile_name).map_err(DbCommandError::Profile)?;
    let remote = open(profile.clone());
    match request {
        DbRequest::Execute { sql, options, .. } => {
            let report = db::execute(&remote, solution, &profile, sql, options)
                .map_err(DbCommandError::Database)?;
            let server = if report.applied {
                Access::Write
            } else {
                Access::Read
            };
            Ok(DbOutcome::Executed {
                report,
                effects: Effects::new(Access::Read, server),
            })
        }
        DbRequest::Clean { mode, .. } => {
            let apply = matches!(mode, Mode::Apply);
            let things = db::sweep(&remote, apply).map_err(DbCommandError::Database)?;
            Ok(DbOutcome::Cleaned {
                things,
                effects: Effects::new(
                    Access::Read,
                    if apply { Access::Write } else { Access::Read },
                ),
            })
        }
    }
}

#[cfg(test)]
mod summary_tests {
    use super::summarise;
    use serde_json::json;

    #[test]
    fn a_summary_names_columns_counts_rows_and_keeps_the_first_twenty() {
        let rows: Vec<_> = (0..25).map(|n| json!({"id": n, "name": "x"})).collect();
        let report = json!({"result": {"rows": rows}});
        let mut summary = report.clone();
        summarise(&mut summary, false);
        assert_eq!(summary["result"]["total_rows"], 25);
        assert_eq!(summary["result"]["rows"].as_array().unwrap().len(), 20);
        assert_eq!(summary["result"]["columns"], json!(["id", "name"]));
        let mut detailed = report;
        summarise(&mut detailed, true);
        assert_eq!(detailed["result"]["rows"].as_array().unwrap().len(), 25);
        assert_eq!(detailed["result"]["total_rows"], 25);
    }

    #[test]
    fn a_data_shape_names_the_columns_when_there_are_no_rows() {
        let mut report =
            json!({"result": {"rows": [], "dataShape": {"fieldDefinitions": {"a": {}, "b": {}}}}});
        summarise(&mut report, false);
        assert_eq!(report["result"]["columns"], json!(["a", "b"]));
        assert_eq!(report["result"]["total_rows"], 0);
        let mut bare = json!({"note": "no result"});
        summarise(&mut bare, false);
        assert_eq!(bare, json!({"note": "no result"}));
    }
}
