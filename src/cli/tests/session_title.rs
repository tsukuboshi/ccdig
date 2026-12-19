//! Tests for `session_title` of `sessions`: the session's last title, as
//! a record of `records` names it.

use serde_json::{Value, json};

use super::{History, fixture_time, json_lines};
use crate::testing::{TestResult, check_eq};

#[test]
fn sessions_write_the_last_title_as_session_title() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/tttt.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"no title yet"}}"#,
        ],
    )?;
    let sessions = json_lines(history.run_week(&[
        "sessions",
        "--fields",
        "session,session_title,session_titles",
    ]))?;
    let titles: Vec<(Value, Value)> = sessions
        .iter()
        .map(|session| {
            (
                session.get("session").cloned().unwrap_or_default(),
                session.get("session_title").cloned().unwrap_or_default(),
            )
        })
        .collect();
    check_eq(
        &titles,
        &vec![
            (json!("tttt"), Value::Null),
            (
                json!("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"),
                json!("Reader buffer size"),
            ),
            (
                json!("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"),
                json!("Weekly report draft"),
            ),
        ],
        "the last titles",
    )?;
    Ok(())
}

#[test]
fn the_session_title_of_a_session_is_that_of_its_records() -> TestResult {
    let history = History::new("root")?;
    let id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let session = json_lines(history.run_week(&["sessions", "--session", id]))?;
    let records = json_lines(history.run_week(&["records", "--session", id, "--limit", "1"]))?;
    let title = |lines: &[Value]| {
        lines
            .first()
            .and_then(|line| line.get("session_title"))
            .cloned()
    };
    check_eq(&title(&session), &title(&records), "session_title")?;
    check_eq(&title(&session).is_some(), &true, "written")?;
    Ok(())
}
