//! Tests for the note `records` writes on stderr when a search left the
//! tool calls and results out by default and some of them match too.

use core::error::Error;

use serde_json::json;

use super::{History, Ran, fixture_time};
use crate::testing::{TestResult, check_eq, time};

/// The session the tests write.
const SESSION: &str = "eeee";

/// The note for one call.
const ONE: &str = "ccdig: 1 tool call also matches; list it with --type prompt,reply,call";

/// The note for one call and one result.
const BOTH: &str =
    "ccdig: 1 tool call and 1 result also match; list them with --type prompt,reply,call,result";

/// The note that the one call listed carries its result.
const CARRIED: &str = "ccdig: 1 tool call carries its result; leave it out with --fields '!result'";

/// A prompt of session `SESSION`, typed at `at`.
fn prompt(uuid: &str, at: &str, text: &str) -> String {
    json!({
        "type": "user",
        "uuid": uuid,
        "sessionId": SESSION,
        "timestamp": at,
        "message": {"role": "user", "content": text},
    })
    .to_string()
}

/// A reply of session `SESSION`, written at `at`.
fn reply(uuid: &str, at: &str, text: &str) -> String {
    json!({
        "type": "assistant",
        "uuid": uuid,
        "sessionId": SESSION,
        "timestamp": at,
        "message": {"content": [{"type": "text", "text": text}]},
    })
    .to_string()
}

/// A Write call of session `SESSION`, made at `at`, that writes `content`.
fn write_call(uuid: &str, id: &str, at: &str, content: &str) -> String {
    json!({
        "type": "assistant",
        "uuid": uuid,
        "sessionId": SESSION,
        "timestamp": at,
        "message": {"content": [{
            "type": "tool_use",
            "id": id,
            "name": "Write",
            "input": {"file_path": "/home/tester/notes/report.md", "content": content},
        }]},
    })
    .to_string()
}

/// A history whose session `SESSION` has a prompt, a reply that mentions
/// the comparison, and a Write call whose content does, with its result.
fn history_with_a_written_note() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        &format!("-home-tester-notes/{SESSION}.jsonl"),
        fixture_time()?,
        &[
            &prompt("e-1", "2026-10-13T01:00:00Z", "draft the weekly report"),
            &reply(
                "e-2",
                "2026-10-13T01:00:10Z",
                "I added the comparison of the specs.",
            ),
            &write_call(
                "e-3",
                "t-1",
                "2026-10-13T01:00:20Z",
                "## Comparison\n\nThe two specs differ in scope.",
            ),
            &json!({
                "type": "user",
                "uuid": "e-4",
                "sessionId": SESSION,
                "timestamp": "2026-10-13T01:00:30Z",
                "message": {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "t-1", "content": "File written: comparison saved"},
                ]},
            })
            .to_string(),
        ],
    )?;
    Ok(history)
}

/// Checks that `ran` ended with status 0 and wrote `note` alone on
/// stderr, or nothing when `note` is empty.
fn check_note(ran: &Ran, note: &str) -> TestResult {
    check_eq(&ran.code, &0, &ran.err)?;
    let want = if note.is_empty() {
        String::new()
    } else {
        format!("{note}\n")
    };
    check_eq(ran.err.as_str(), want.as_str(), "stderr")?;
    Ok(())
}

/// Runs `args` on session `SESSION` of `history`.
fn run(history: &History, args: &[&str]) -> Ran {
    let mut full = vec!["--session", SESSION];
    full.extend_from_slice(args);
    history.run(&full)
}

#[test]
fn a_search_says_how_many_calls_and_results_match_too_and_how_to_list_them() -> TestResult {
    let history = history_with_a_written_note()?;
    let ran = run(&history, &["records", "--igrep", "comparison"]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(&ran.out.lines().count(), &1, "the reply alone")?;
    check_eq(&ran.out.contains("\"type\":\"reply\""), &true, &ran.out)?;
    // The result says "comparison" too.
    check_note(&ran, BOTH)?;
    // The run the note suggests lists the call and the result it counted.
    let listed = run(
        &history,
        &[
            "records",
            "--igrep",
            "comparison",
            "--type",
            "prompt,reply,call,result",
        ],
    );
    // That run says the call carries its result, which may be what the
    // search did not want to show.
    check_note(&listed, CARRIED)?;
    check_eq(
        &(
            listed.out.matches("\"type\":\"call\"").count(),
            listed.out.matches("\"type\":\"result\"").count(),
        ),
        &(1, 1),
        &listed.out,
    )?;
    // A result alone is counted alone.
    let result = run(&history, &["records", "--igrep", "saved"]);
    check_note(
        &result,
        "ccdig: 1 result also matches; list it with --type prompt,reply,result",
    )?;
    Ok(())
}

#[test]
fn the_note_counts_the_calls_when_no_prompt_or_reply_matches() -> TestResult {
    let history = History::new("root")?;
    history.write(
        &format!("-home-tester-notes/{SESSION}.jsonl"),
        fixture_time()?,
        &[
            &prompt("e-1", "2026-10-13T01:00:00Z", "draft it"),
            &write_call("e-2", "t-1", "2026-10-13T01:00:10Z", "the plan, part one"),
            &write_call("e-3", "t-2", "2026-10-13T01:00:20Z", "the plan, part two"),
        ],
    )?;
    let ran = run(&history, &["records", "--grep", "plan", "--format", "md"]);
    check_note(
        &ran,
        "ccdig: 2 tool calls also match; list them with --type prompt,reply,call",
    )?;
    Ok(())
}

#[test]
fn no_note_when_the_kinds_are_chosen_or_nothing_else_matches() -> TestResult {
    let history = history_with_a_written_note()?;
    for (args, why) in [
        (
            &["records", "--igrep", "comparison", "--type", "prompt,reply"][..],
            "--type given",
        ),
        (
            &[
                "records",
                "--igrep",
                "comparison",
                "--type",
                "prompt,reply,call",
                "--fields",
                "!result",
            ][..],
            "the calls are listed",
        ),
        (
            &[
                "records",
                "--igrep",
                "comparison",
                "--tool",
                "Write",
                "--fields",
                "!result",
            ][..],
            "--tool picks the kinds",
        ),
        (
            &["records", "--igrep", "comparison", "--kind", "text"][..],
            "--kind picks the prompts",
        ),
        (&["records", "--igrep", "weekly"][..], "no call matches"),
        (&["records", "--igrep", "!weekly"][..], "no pattern to find"),
        (&["records"][..], "no search"),
        (
            &["sessions", "--igrep", "comparison"][..],
            "sessions counts its own matches",
        ),
        (
            &["stats", "--igrep", "comparison"][..],
            "stats counts what it reads",
        ),
        (
            &["digest", "--igrep", "comparison"][..],
            "digest lists prompts",
        ),
    ] {
        let ran = run(&history, args);
        check_eq(&ran.code, &0, &format!("{why}: {}", ran.err))?;
        check_eq(ran.err.as_str(), "", why)?;
    }
    Ok(())
}

#[test]
fn the_note_does_not_fail_a_run_under_on_skip_fail() -> TestResult {
    let history = history_with_a_written_note()?;
    let ran = run(
        &history,
        &["records", "--igrep", "comparison", "--on-skip", "fail"],
    );
    check_note(&ran, BOTH)?;
    Ok(())
}

#[test]
fn a_call_copied_into_a_resumed_session_counts_once() -> TestResult {
    let history = history_with_a_written_note()?;
    // A resumed session starts with a copy of the earlier lines, IDs
    // included.
    history.write(
        "-home-tester-notes/ffff.jsonl",
        fixture_time()?,
        &[&write_call(
            "e-3",
            "t-1",
            "2026-10-13T01:00:20Z",
            "## Comparison\n\nThe two specs differ in scope.",
        )],
    )?;
    let ran = history.run(&[
        "records",
        "--session",
        SESSION,
        "--session",
        "ffff",
        "--igrep",
        "comparison",
    ]);
    check_note(&ran, BOTH)?;
    Ok(())
}

#[test]
fn a_call_out_of_the_range_is_not_counted() -> TestResult {
    let history = History::new("root")?;
    history.write(
        &format!("-home-tester-notes/{SESSION}.jsonl"),
        time("2026-10-16T00:00:00Z")?,
        &[
            &write_call("e-1", "t-1", "2026-10-13T01:00:00Z", "the comparison"),
            &prompt("e-2", "2026-10-15T01:00:00Z", "and the comparison?"),
        ],
    )?;
    let ran = run(
        &history,
        &[
            "records",
            "--igrep",
            "comparison",
            "--since",
            "2026-10-15",
            "--tz",
            "UTC",
        ],
    );
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(&ran.out.lines().count(), &1, "the prompt")?;
    check_note(&ran, "")?;
    Ok(())
}

#[test]
fn a_call_that_matches_only_before_masking_is_not_counted() -> TestResult {
    // Built at run time, so secret scanners do not flag the source.
    let key_id = format!("AKIA{}", "Q".repeat(16));
    let history = History::new("root")?;
    history.write(
        &format!("-home-tester-notes/{SESSION}.jsonl"),
        fixture_time()?,
        &[
            &prompt("e-1", "2026-10-13T01:00:00Z", "save the key"),
            &write_call(
                "e-2",
                "t-1",
                "2026-10-13T01:00:10Z",
                &format!("aws_access_key_id = {key_id}"),
            ),
        ],
    )?;
    let ran = run(&history, &["records", "--grep", "QQQQ"]);
    check_note(&ran, "")?;
    // The call is there to count once masking leaves the text the pattern
    // looks for.
    let masked = run(&history, &["records", "--grep", "aws_access_key_id"]);
    check_note(&masked, ONE)?;
    Ok(())
}
