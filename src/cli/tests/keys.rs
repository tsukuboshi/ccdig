//! Tests for the names of the keys, which say a concept with the word its
//! flags and the values of `--by` use.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, json_lines};
use crate::testing::{TestResult, check_eq};

/// The records `args` print from the `kinds` fixture, parsed.
fn records(args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let history = History::new("kinds/root")?;
    let mut full = vec!["records"];
    full.extend_from_slice(args);
    json_lines(history.run(&full))
}

/// The value at `pointer` of each record, `null` when it is missing.
fn at(records: &[Value], pointer: &str) -> Vec<Value> {
    records
        .iter()
        .map(|record| record.pointer(pointer).cloned().unwrap_or(Value::Null))
        .collect()
}

#[test]
fn a_result_says_its_status_as_status_takes_it() -> TestResult {
    let results = records(&["--type", "result"])?;
    check_eq(
        &at(&results, "/status"),
        &vec![json!("error"), json!("ok"), json!("ok")],
        "status",
    )?;
    check_eq(
        &at(&results, "/is_error"),
        &vec![Value::Null; 3],
        "is_error",
    )?;
    let calls = records(&["--type", "call", "--tool", "Bash", "--fields", "result"])?;
    check_eq(&at(&calls, "/result/status"), &vec![json!("error")], "call")?;
    Ok(())
}
