//! Tests for `branches` of `sessions`: every git branch the records of a
//! session were on, in the order they first appear.

use core::error::Error;

use serde_json::json;

use super::{History, fixture_time, json_lines};
use crate::testing::{TestResult, check_eq};

/// A history with session `gggg`, whose lines are on `main`, then
/// `feat/x`, then `main` again, with a line on no branch between.
fn history_with_branches() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let line = |uuid: &str, at: &str, branch: Option<&str>| {
        let mut entry = json!({"type": "user", "uuid": uuid, "sessionId": "gggg", "timestamp": at, "message": {"role": "user", "content": "go"}});
        if let (Some(name), Some(object)) = (branch, entry.as_object_mut()) {
            object.insert("gitBranch".to_owned(), json!(name));
        }
        entry.to_string()
    };
    let lines = [
        line("g-1", "2026-10-15T00:00:00Z", Some("main")),
        line("g-2", "2026-10-15T00:01:00Z", Some("feat/x")),
        line("g-3", "2026-10-15T00:02:00Z", None),
        line("g-4", "2026-10-15T00:03:00Z", Some("main")),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/gggg.jsonl", fixture_time()?, &refs)?;
    Ok(history)
}

#[test]
fn sessions_list_every_branch_their_records_were_on_once() -> TestResult {
    let history = history_with_branches()?;
    let sessions = json_lines(history.run_week(&[
        "sessions",
        "--session",
        "gggg",
        "--fields",
        "session,branch,branches",
    ]))?;
    check_eq(
        &sessions,
        &vec![json!({"session": "gggg", "branch": "main", "branches": ["main", "feat/x"]})],
        "branches",
    )?;
    Ok(())
}

#[test]
fn markdown_shows_the_branches_only_when_fields_names_them() -> TestResult {
    let history = history_with_branches()?;
    let plain = history.run_week(&["sessions", "--session", "gggg", "--format", "md"]);
    check_eq(&plain.out.contains("Branches"), &false, &plain.out)?;
    let named = history.run_week(&[
        "sessions",
        "--session",
        "gggg",
        "--format",
        "md",
        "--fields",
        "session,branches",
    ]);
    check_eq(
        &named
            .out
            .contains("| Session | Branches |\n| --- | --- |\n| `gggg` | `main`, `feat/x` |\n"),
        &true,
        &named.out,
    )?;
    Ok(())
}

#[test]
fn sessions_help_shows_how_to_find_the_sessions_of_a_branch() -> TestResult {
    let help = History::new("root")?.run(&["sessions", "--help"]).out;
    check_eq(
        &help.contains(
            "  ccdig sessions --branch feat/x --fields session,started_at,branches --format md\n",
        ),
        &true,
        &help,
    )?;
    Ok(())
}
