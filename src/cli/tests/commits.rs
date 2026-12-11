//! Tests for the `commits` of `sessions`: the commits each session made,
//! read from what its `git commit` calls printed.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, fixture_time, the_session};
use crate::testing::{TestResult, check_eq};

/// A Bash call of session `session` with `id` that runs `command`.
fn call(uuid: &str, session: &str, at: &str, id: &str, command: &str) -> String {
    json!({
        "type": "assistant",
        "uuid": uuid,
        "sessionId": session,
        "timestamp": at,
        "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}]},
    })
    .to_string()
}

/// The result of call `id` of session `session`, with `output`.
fn result(uuid: &str, session: &str, at: &str, id: &str, output: &str, failed: bool) -> String {
    json!({
        "type": "user",
        "uuid": uuid,
        "sessionId": session,
        "timestamp": at,
        "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "content": output, "is_error": failed}]},
    })
    .to_string()
}

/// The lines of session `cccc`: a prompt, then a commit, the same commit
/// amended, a commit whose hook failed the call after it was made, and a
/// command that printed a line like a commit's.
fn committing() -> Vec<String> {
    let key = format!("AKIA{}", "Q".repeat(16));
    vec![
        json!({"type": "user", "uuid": "c-1", "sessionId": "cccc", "timestamp": "2026-10-15T00:00:00Z", "message": {"role": "user", "content": "commit it"}}).to_string(),
        call("c-2", "cccc", "2026-10-15T00:00:10Z", "toolu_c1", "git add . && git commit -m 'Add parser'"),
        result("c-3", "cccc", "2026-10-15T00:00:20Z", "toolu_c1", "[main 1a2b3c4] Add parser\n 1 file changed", false),
        call("c-4", "cccc", "2026-10-15T00:00:30Z", "toolu_c2", "git commit --amend -m 'Add the parser'"),
        result("c-5", "cccc", "2026-10-15T00:00:40Z", "toolu_c2", "[main 5d6e7f8] Add the parser", false),
        call("c-6", "cccc", "2026-10-15T00:00:50Z", "toolu_c3", "git commit -m 'Rotate the key'"),
        result(
            "c-7",
            "cccc",
            "2026-10-15T00:01:00Z",
            "toolu_c3",
            &format!("[main 9a9a9a9] Rotate {key}\nhook failed"),
            true,
        ),
        call("c-8", "cccc", "2026-10-15T00:01:10Z", "toolu_c4", "cat notes.txt"),
        result("c-9", "cccc", "2026-10-15T00:01:20Z", "toolu_c4", "[main 0000000] not a commit", false),
    ]
}

/// The history with session `cccc` added.
fn history_with_commits() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let lines = committing();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/cccc.jsonl", fixture_time()?, &refs)?;
    Ok(history)
}

#[test]
fn commits_lists_each_commit_a_session_made_with_its_subject_masked() -> TestResult {
    let history = history_with_commits()?;
    let session = the_session(&history, "cccc", &[])?;
    check_eq(
        &session.get("commits"),
        &Some(&json!([
            {"hash": "1a2b3c4", "subject": "Add parser"},
            {"hash": "5d6e7f8", "subject": "Add the parser"},
            {"hash": "9a9a9a9", "subject": "Rotate ***REDACTED***"},
        ])),
        &session.to_string(),
    )?;
    let ran = history.run_week(&["sessions", "--session", "cccc", "--mask-report", "json"]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(&ran.err.contains(r#""aws-key-id":1"#), &true, &ran.err)?;
    Ok(())
}

#[test]
fn a_session_without_a_commit_has_none() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/nnnn.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"n-1","sessionId":"nnnn","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hello"}}"#,
        ],
    )?;
    let session = the_session(&history, "nnnn", &[])?;
    check_eq(
        &session.get("commits"),
        &Some(&json!([])),
        &session.to_string(),
    )?;
    Ok(())
}

#[test]
fn a_resumed_copy_does_not_list_the_commits_of_the_original_again() -> TestResult {
    let history = history_with_commits()?;
    let mut copy: Vec<String> = committing();
    copy.push(
        json!({"type": "user", "uuid": "d-1", "sessionId": "dddd", "timestamp": "2026-10-16T00:00:00Z", "message": {"role": "user", "content": "go on"}}).to_string(),
    );
    let refs: Vec<&str> = copy.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/dddd.jsonl", fixture_time()?, &refs)?;
    let ran = history.run_week(&["sessions", "--session", "cccc", "--session", "dddd"]);
    check_eq(&ran.code, &0, &ran.err)?;
    let counts: Vec<usize> = ran
        .out
        .lines()
        .map(|line| -> Result<usize, Box<dyn Error>> {
            let session: Value = serde_json::from_str(line)?;
            Ok(session
                .get("commits")
                .and_then(Value::as_array)
                .map_or(0, Vec::len))
        })
        .collect::<Result<_, _>>()?;
    check_eq(&counts, &vec![3, 0], &ran.out)?;
    Ok(())
}

#[test]
fn a_result_written_before_its_call_still_gives_the_commit() -> TestResult {
    let history = History::new("root")?;
    let lines = [
        json!({"type": "user", "uuid": "e-1", "sessionId": "eeee", "timestamp": "2026-10-15T00:00:00Z", "message": {"role": "user", "content": "commit it"}}).to_string(),
        result(
            "e-3",
            "eeee",
            "2026-10-15T00:00:20Z",
            "toolu_e1",
            "[main 2b3c4d5] Early result",
            false,
        ),
        call(
            "e-2",
            "eeee",
            "2026-10-15T00:00:10Z",
            "toolu_e1",
            "git commit -m 'Early result'",
        ),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/eeee.jsonl", fixture_time()?, &refs)?;
    let session = the_session(&history, "eeee", &[])?;
    check_eq(
        &session.get("commits"),
        &Some(&json!([{"hash": "2b3c4d5", "subject": "Early result"}])),
        &session.to_string(),
    )?;
    Ok(())
}

#[test]
fn a_copy_does_not_take_the_commits_of_an_original_a_search_leaves_out() -> TestResult {
    let history = history_with_commits()?;
    let mut copy: Vec<String> = committing();
    copy.push(
        json!({"type": "user", "uuid": "d-1", "sessionId": "dddd", "timestamp": "2026-10-16T00:00:00Z", "message": {"role": "user", "content": "deploy now"}}).to_string(),
    );
    let refs: Vec<&str> = copy.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/dddd.jsonl", fixture_time()?, &refs)?;
    // Without --session, which would leave the original unread.
    let ran = history.run_week(&["sessions", "--project", "blog", "--igrep", "deploy"]);
    check_eq(&ran.code, &0, &ran.err)?;
    let listed: Vec<Value> = ran
        .out
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<_, _>>()?;
    let commits: Vec<(Option<&Value>, Option<&Value>)> = listed
        .iter()
        .map(|session| (session.get("session_id"), session.get("commits")))
        .collect();
    check_eq(
        &commits,
        &vec![(Some(&json!("dddd")), Some(&json!([])))],
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn the_commits_column_shows_only_when_fields_names_it() -> TestResult {
    let history = history_with_commits()?;
    let all = history
        .run_week(&["sessions", "--session", "cccc", "--format", "md"])
        .out;
    check_eq(&all.contains("Commits"), &false, &all)?;
    let named = history
        .run_week(&[
            "sessions",
            "--session",
            "cccc",
            "--format",
            "md",
            "--fields",
            "session_id,commits",
        ])
        .out;
    check_eq(
        &named.contains(
            "| `cccc` | `1a2b3c4` Add parser, `5d6e7f8` Add the parser, `9a9a9a9` Rotate \\*\\*\\*REDACTED\\*\\*\\* |",
        ),
        &true,
        &named,
    )?;
    Ok(())
}
