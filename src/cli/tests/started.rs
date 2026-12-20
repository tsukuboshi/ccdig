//! Tests for `sessions --started-since` and `--started-until`, which pick
//! sessions by when they started rather than by the prompts in a range.

use core::error::Error;

use serde_json::Value;

use super::{History, json_lines};
use crate::testing::{TestResult, check_eq, time};

/// A prompt line of session `session`.
fn prompt(uuid: &str, session: &str, at: &str, text: &str) -> String {
    serde_json::json!({
        "type": "user",
        "uuid": uuid,
        "sessionId": session,
        "timestamp": at,
        "message": {"role": "user", "content": text},
    })
    .to_string()
}

/// The fixture with four more sessions under `-work`, none of which the
/// fixture's own sessions, from 2026-10-13, start near:
///
/// - `base` starts on 2026-10-01 and is not written to again;
/// - `olds` starts on 2026-10-01 and is resumed in the same file on
///   2026-10-20;
/// - `news` starts on 2026-10-19 and goes on on 2026-10-21;
/// - `fork` is a resumed copy of `base` made on 2026-10-22: it starts with
///   `base`'s prompt, ID and time kept, under its own session ID, as
///   Claude Code writes one.
fn history() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let base = prompt("b-1", "base", "2026-10-01T09:00:00Z", "start the base");
    history.write("-work/base.jsonl", time("2026-10-01T10:00:00Z")?, &[&base])?;
    history.write(
        "-work/olds.jsonl",
        time("2026-10-20T10:00:00Z")?,
        &[
            &prompt("o-1", "olds", "2026-10-01T09:00:00Z", "start the old one"),
            &prompt("o-2", "olds", "2026-10-20T09:00:00Z", "resume the old one"),
        ],
    )?;
    history.write(
        "-work/news.jsonl",
        time("2026-10-21T10:00:00Z")?,
        &[
            &prompt("n-1", "news", "2026-10-19T09:00:00Z", "start the new one"),
            &prompt(
                "n-2",
                "news",
                "2026-10-21T09:00:00Z",
                "go on with the new one",
            ),
        ],
    )?;
    let copied = prompt("b-1", "fork", "2026-10-01T09:00:00Z", "start the base");
    history.write(
        "-work/fork.jsonl",
        time("2026-10-22T10:00:00Z")?,
        &[
            &copied,
            &prompt("f-1", "fork", "2026-10-22T09:00:00Z", "fork the base"),
        ],
    )?;
    Ok(history)
}

/// The session ID, `started_at`, and `first_prompt` of each session
/// `sessions` lists with `extra` flags, in order.
fn listed(history: &History, extra: &[&str]) -> Result<Vec<[String; 3]>, Box<dyn Error>> {
    let mut args = vec!["sessions", "--tz", "UTC"];
    args.extend_from_slice(extra);
    let text = |session: &Value, key: &str| {
        session
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("<missing>")
            .to_owned()
    };
    Ok(json_lines(history.run(&args))?
        .iter()
        .map(|session| {
            [
                text(session, "session"),
                text(session, "started_at"),
                text(session, "first_prompt"),
            ]
        })
        .collect())
}

/// One expected row of `listed`.
fn row(id: &str, started_at: &str, first_prompt: &str) -> [String; 3] {
    [
        id.to_owned(),
        started_at.to_owned(),
        first_prompt.to_owned(),
    ]
}

#[test]
fn since_lists_a_resumed_session_from_its_first_prompt_in_the_range() -> TestResult {
    let history = history()?;
    check_eq(
        &listed(&history, &["--since", "2026-10-18"])?,
        &vec![
            row("fork", "2026-10-22T09:00:00Z", "fork the base"),
            row("olds", "2026-10-20T09:00:00Z", "resume the old one"),
            row("news", "2026-10-19T09:00:00Z", "start the new one"),
        ],
        "--since",
    )?;
    Ok(())
}

#[test]
fn started_since_keeps_the_sessions_that_started_on_or_after_it() -> TestResult {
    let history = history()?;
    check_eq(
        &listed(&history, &["--started-since", "2026-10-18"])?,
        // Sessions go in the order they have without filters, where a
        // resumed copy is placed by the first record it copied.
        &vec![
            row("news", "2026-10-19T09:00:00Z", "start the new one"),
            row("fork", "2026-10-22T09:00:00Z", "fork the base"),
        ],
        "--started-since",
    )?;
    Ok(())
}

#[test]
fn started_until_keeps_the_sessions_that_started_by_its_end() -> TestResult {
    let history = history()?;
    check_eq(
        &listed(
            &history,
            &[
                "--started-since",
                "2026-10-15",
                "--started-until",
                "2026-10-19",
            ],
        )?,
        &vec![row("news", "2026-10-19T09:00:00Z", "start the new one")],
        "--started-since and --started-until",
    )?;
    Ok(())
}

#[test]
fn since_still_picks_the_prompts_of_the_sessions_started_picks() -> TestResult {
    let history = history()?;
    check_eq(
        &listed(
            &history,
            &["--started-since", "2026-10-18", "--since", "2026-10-21"],
        )?,
        &vec![
            row("fork", "2026-10-22T09:00:00Z", "fork the base"),
            row("news", "2026-10-21T09:00:00Z", "go on with the new one"),
        ],
        "--started-since and --since",
    )?;
    Ok(())
}

#[test]
fn a_bad_start_names_its_flag() -> TestResult {
    let history = history()?;
    for (args, want) in [
        (
            &["--started-since", "last week"][..],
            "ccdig: parse started-since: \"last week\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00\n",
        ),
        (
            &["--started-until", "10/19"][..],
            "ccdig: parse started-until: \"10/19\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00\n",
        ),
        (
            &[
                "--started-since",
                "2026-10-20",
                "--started-until",
                "2026-10-19",
            ][..],
            "ccdig: started-since is after started-until\n",
        ),
    ] {
        let mut full = vec!["sessions"];
        full.extend_from_slice(args);
        let ran = history.run(&full);
        check_eq(&ran.code, &2, &format!("{args:?}"))?;
        check_eq(ran.err.as_str(), want, &format!("{args:?}"))?;
    }
    Ok(())
}

#[test]
fn a_resumed_copy_picked_by_its_id_starts_at_its_own_first_prompt() -> TestResult {
    let history = history()?;
    // Only the sessions kept are checked: with --session, the session it
    // copied is not selected, so its `started_at` is that of the copied
    // prompt, as without --started-since.
    let ids = |extra: &[&str]| -> Result<Vec<String>, Box<dyn Error>> {
        Ok(listed(&history, extra)?
            .into_iter()
            .map(|[id, _, _]| id)
            .collect())
    };
    check_eq(
        &ids(&["--started-since", "2026-10-18", "--session", "fork"])?,
        &vec!["fork".to_owned()],
        "the session it copied is read to tell its own prompts",
    )?;
    check_eq(
        &ids(&["--started-until", "2026-10-02", "--session", "fork"])?,
        &Vec::<String>::new(),
        "it did not start with the prompt it copied",
    )?;
    Ok(())
}

#[test]
fn an_empty_start_is_no_start() -> TestResult {
    let history = history()?;
    check_eq(
        &listed(&history, &["--started-since", "", "--since", "2026-10-18"])?,
        &listed(&history, &["--since", "2026-10-18"])?,
        "as without --started-since",
    )?;
    Ok(())
}

#[test]
fn sessions_are_listed_newest_first_and_limit_keeps_the_latest() -> TestResult {
    let history = History::new("root")?;
    let started = |args: &[&str]| -> Result<Vec<String>, Box<dyn Error>> {
        let mut full = vec!["sessions"];
        full.extend_from_slice(args);
        Ok(json_lines(history.run(&full))?
            .iter()
            .map(|session| {
                session
                    .get("started_at")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect())
    };
    let all = started(&[])?;
    let mut newest_first = all.clone();
    newest_first.sort_by(|left, right| right.cmp(left));
    check_eq(&all, &newest_first, "newest first")?;
    check_eq(
        &started(&["--limit", "2"])?,
        &all.iter().take(2).cloned().collect::<Vec<_>>(),
        "the latest two",
    )?;
    Ok(())
}
