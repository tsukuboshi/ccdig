//! Tests for `project_name`: the name of a project's directory without
//! the home directory Claude Code wrote at its start.

use core::error::Error;

use serde_json::Value;

use super::{History, WEEK, environment, fixture_time, json_lines};
use crate::cli::environment::Environment;
use crate::testing::{TestResult, check_eq};

/// An environment whose home is that of the projects of the fixture.
fn alice() -> Environment {
    Environment {
        home: Some("/Users/alice".into()),
        ..environment()
    }
}

/// The values of `key` of the lines `args` lists in the week, in
/// `environment`, each once, sorted.
fn values(
    history: &History,
    environment: &Environment,
    args: &[&str],
    key: &str,
) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut full = args.to_vec();
    full.extend(WEEK);
    let mut found: Vec<Value> = json_lines(history.run_in(environment, &full))?
        .iter()
        .map(|line| line.get(key).cloned().unwrap_or_default())
        .collect();
    found.sort_by_key(Value::to_string);
    found.dedup();
    Ok(found)
}

#[test]
fn project_name_leaves_out_the_home_directory() -> TestResult {
    let history = History::new("root")?;
    let names = vec![Value::from("blog"), Value::from("work-notes")];
    for args in [&["records", "--type", "prompt"][..], &["sessions"][..]] {
        check_eq(
            &values(&history, &alice(), args, "project_name")?,
            &names,
            &args.join(" "),
        )?;
    }
    // Under another home, the name is the directory's.
    check_eq(
        &values(&history, &environment(), &["sessions"], "project_name")?,
        &vec![
            Value::from("-Users-alice-blog"),
            Value::from("-Users-alice-work-notes"),
        ],
        "another home",
    )?;
    Ok(())
}

#[test]
fn project_name_leaves_out_a_windows_home_too() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "C--Users-alice-shop/wwww.jsonl",
        fixture_time()?,
        &[r#"{"type":"user","uuid":"w-1","sessionId":"wwww","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hi"}}"#],
    )?;
    let windows = Environment {
        home: Some("C:\\Users\\alice\\".into()),
        ..environment()
    };
    check_eq(
        &values(
            &history,
            &windows,
            &["sessions", "--session", "wwww"],
            "project_name",
        )?,
        &vec![Value::from("shop")],
        "a Windows home",
    )?;
    Ok(())
}

#[test]
fn the_mask_report_counts_a_masked_project_once() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-shop/uuuu.jsonl",
        fixture_time()?,
        &[r#"{"type":"user","uuid":"u-1","sessionId":"uuuu","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hi"}}"#],
    )?;
    let elsewhere = Environment {
        home: Some("/home/alice".into()),
        ..environment()
    };
    let mut args = vec![
        "records",
        "--session",
        "uuuu",
        "--mask",
        "user",
        "--mask-report",
        "text",
    ];
    args.extend(WEEK);
    let ran = history.run_in(&elsewhere, &args);
    check_eq(&ran.code, &0, &ran.err)?;
    // The project, once though project_name repeats it, and the file.
    check_eq(ran.err.as_str(), "ccdig: masked 2 by user\n", &ran.out)?;
    Ok(())
}
