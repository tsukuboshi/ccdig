//! Tests for the plan of an `ExitPlanMode` call whose input Claude Code
//! wrote empty, as when the plan file was written in the same message,
//! against synthetic history.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, as_words, fixture_time, json_lines};
use crate::testing::{TestResult, check_eq};

/// The text of a plan turned down without a comment.
const REJECTED: &str = "The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed.";

/// The plan file every session writes.
const PLAN_FILE: &str = "/Users/alice/.claude/plans/blog.md";

/// An assistant message `msg` with one call of `tool` with `input`.
fn call(msg: &str, id: &str, tool: &str, input: &Value) -> Value {
    json!({"id": msg, "content": [{"type": "tool_use", "id": id, "name": tool, "input": input}]})
}

/// A user message with the result `text` of the call `id`.
fn result(id: &str, text: &str, is_error: bool) -> Value {
    json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": text}]})
}

/// Writes session `id` into `history`, with a line for each of `messages`
/// a second apart, in the minute the last digit of `id` names after
/// 2026-10-15T00:00. A result that is an error was turned down.
fn session(history: &History, id: &str, messages: &[Value]) -> TestResult {
    let minute = id.chars().last().unwrap_or('0');
    let lines: Vec<String> = messages
        .iter()
        .enumerate()
        .map(|(second, message)| {
            let user = message.get("role").is_some();
            let mut entry = json!({
                "type": if user { "user" } else { "assistant" },
                "uuid": format!("{id}-{second}"),
                "sessionId": id,
                "timestamp": format!("2026-10-15T00:0{minute}:{second:02}Z"),
                "message": message,
            });
            if message.pointer("/content/0/is_error") == Some(&Value::Bool(true))
                && let Some(object) = entry.as_object_mut()
            {
                object.insert("toolDenialKind".to_owned(), json!("user-rejected"));
            }
            entry.to_string()
        })
        .collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write(
        &format!("-Users-alice-blog/{id}.jsonl"),
        fixture_time()?,
        &refs,
    )?;
    Ok(())
}

/// A history with four sessions whose plan is turned down with the input
/// of `ExitPlanMode` empty: `pw01` wrote the plan file in the same message,
/// `pw02` in an earlier one, `pw03` edited it after writing it, and `pw04`
/// never wrote it. `pw01` then shows a plan that is in its input.
fn history() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let write = call(
        "m1",
        "t-w1",
        "Write",
        &json!({"file_path": PLAN_FILE, "content": "# Plan\n\n- step one\n"}),
    );
    let written = result("t-w1", "File created", false);
    let empty = |msg: &str| call(msg, "t-e1", "ExitPlanMode", &json!({}));
    let turned_down = result("t-e1", REJECTED, true);
    let shown = call(
        "m2",
        "t-e2",
        "ExitPlanMode",
        &json!({"plan": "# Plan\n\n- step two\n", "planFilePath": PLAN_FILE}),
    );
    let edit = call(
        "m2",
        "t-d1",
        "Edit",
        &json!({"file_path": PLAN_FILE, "old_string": "one", "new_string": "1"}),
    );
    for (id, messages) in [
        (
            "pw01",
            vec![
                write.clone(),
                empty("m1"),
                written.clone(),
                turned_down.clone(),
                shown,
            ],
        ),
        (
            "pw02",
            vec![write.clone(), written, empty("m2"), turned_down.clone()],
        ),
        ("pw03", vec![write, edit, empty("m3"), turned_down.clone()]),
        ("pw04", vec![empty("m1"), turned_down]),
    ] {
        session(&history, id, &messages)?;
    }
    Ok(history)
}

#[test]
fn plan_source_says_whether_the_plan_was_in_the_input_or_a_plan_file() -> TestResult {
    let history = history()?;
    let calls = json_lines(history.run(&[
        "records",
        "--session",
        "pw01",
        "--session",
        "pw04",
        "--type",
        "call",
        "--tool",
        "ExitPlanMode,Write",
        "--fields",
        "session,tool,plan_source",
    ]))?;
    let want = vec![
        json!({"session": "pw01", "tool": "Write", "plan_source": null}),
        json!({"session": "pw01", "tool": "ExitPlanMode", "plan_source": "file"}),
        json!({"session": "pw01", "tool": "ExitPlanMode", "plan_source": "input"}),
        json!({"session": "pw04", "tool": "ExitPlanMode", "plan_source": null}),
    ];
    check_eq(&calls, &want, "the sources of the plans")?;
    Ok(())
}

#[test]
fn an_empty_plan_call_takes_the_plan_file_written_before_it() -> TestResult {
    let history = history()?;
    let calls = json_lines(history.run(&[
        "records",
        "--session",
        "pw01",
        "--session",
        "pw02",
        "--session",
        "pw03",
        "--session",
        "pw04",
        "--type",
        "call",
        "--tool",
        "ExitPlanMode",
        "--fields",
        "session,input,plan_missing",
    ]))?;
    let filled = json!({"plan": "# Plan\n\n- step one\n", "planFilePath": PLAN_FILE});
    let want = vec![
        json!({"session": "pw01", "input": filled, "plan_missing": false}),
        json!({"session": "pw01", "input": {"plan": "# Plan\n\n- step two\n", "planFilePath": PLAN_FILE}, "plan_missing": false}),
        json!({"session": "pw02", "input": filled, "plan_missing": false}),
        json!({"session": "pw03", "input": {}, "plan_missing": true}),
        json!({"session": "pw04", "input": {}, "plan_missing": true}),
    ];
    check_eq(&calls, &want, "the plans of the calls")?;
    let help = history.run(&["records", "--help"]).out;
    let words = as_words(&help);
    check_eq(
        &words.contains("A call of ExitPlanMode whose input Claude Code wrote without the plan takes it from the plan file written before it, with plan_source: file, or has plan_missing: true."),
        &true,
        &help,
    )?;
    Ok(())
}

#[test]
fn a_plan_turned_down_with_an_empty_call_shows_the_plan_file() -> TestResult {
    let history = history()?;
    let prompts = json_lines(history.run(&[
        "records",
        "--session",
        "pw01",
        "--session",
        "pw02",
        "--session",
        "pw03",
        "--session",
        "pw04",
        "--kind",
        "plan",
        "--fields",
        "session,plan,approved",
    ]))?;
    let want = vec![
        json!({"session": "pw01", "plan": "# Plan\n\n- step one", "approved": false}),
        json!({"session": "pw02", "plan": "# Plan\n\n- step one", "approved": false}),
        json!({"session": "pw03", "plan": null, "approved": false}),
        json!({"session": "pw04", "plan": null, "approved": false}),
    ];
    check_eq(&prompts, &want, "the plans turned down")?;
    Ok(())
}

/// Adds five sessions to `history`: `pw05` writes the plan file at a
/// Windows path, `pw06` has its `Write` turned down, `pw07` writes two plan
/// files and names the first in its input, `pw08` has a `null` plan, and
/// `pw09` shows a plan, then calls again with an empty input.
fn more_sessions(history: &History) -> TestResult {
    let windows = r"C:\Users\alice\.claude\plans\blog.md";
    let write = |file: &str, content: &str| {
        call(
            "m1",
            "t-w1",
            "Write",
            &json!({"file_path": file, "content": content}),
        )
    };
    let empty = call("m2", "t-e1", "ExitPlanMode", &json!({}));
    let turned_down = result("t-e1", REJECTED, true);
    let other = PLAN_FILE.replace("blog", "other");
    for (id, messages) in [
        (
            "pw05",
            vec![write(windows, "# Windows"), empty.clone(), turned_down],
        ),
        (
            "pw06",
            vec![
                write(PLAN_FILE, "# Draft"),
                result("t-w1", REJECTED, true),
                empty,
            ],
        ),
        (
            "pw07",
            vec![
                write(PLAN_FILE, "# Blog"),
                write(&other, "# Other"),
                call(
                    "m2",
                    "t-e1",
                    "ExitPlanMode",
                    &json!({"planFilePath": PLAN_FILE}),
                ),
            ],
        ),
        (
            "pw08",
            vec![
                write(PLAN_FILE, "# Blog"),
                call("m2", "t-e1", "ExitPlanMode", &json!({"plan": null})),
            ],
        ),
        (
            "pw09",
            vec![
                write(PLAN_FILE, "# Blog"),
                call("m2", "t-e1", "ExitPlanMode", &json!({"plan": "# Blog"})),
                result("t-e1", "User has approved your plan.", false),
                call("m3", "t-e2", "ExitPlanMode", &json!({})),
            ],
        ),
    ] {
        session(history, id, &messages)?;
    }
    Ok(())
}

#[test]
fn a_plan_file_fills_only_the_call_it_was_written_for() -> TestResult {
    let history = History::new("root")?;
    more_sessions(&history)?;
    let calls = json_lines(history.run(&[
        "records",
        "--session",
        "pw05",
        "--session",
        "pw06",
        "--session",
        "pw07",
        "--session",
        "pw08",
        "--session",
        "pw09",
        "--type",
        "call",
        "--tool",
        "ExitPlanMode",
        "--fields",
        "session,input,plan_missing",
    ]))?;
    let windows = r"C:\Users\alice\.claude\plans\blog.md";
    let want = vec![
        json!({"session": "pw05", "input": {"plan": "# Windows", "planFilePath": windows}, "plan_missing": false}),
        json!({"session": "pw06", "input": {}, "plan_missing": true}),
        json!({"session": "pw07", "input": {"plan": "# Blog", "planFilePath": PLAN_FILE}, "plan_missing": false}),
        json!({"session": "pw08", "input": {"plan": "# Blog", "planFilePath": PLAN_FILE}, "plan_missing": false}),
        json!({"session": "pw09", "input": {"plan": "# Blog"}, "plan_missing": false}),
        json!({"session": "pw09", "input": {}, "plan_missing": true}),
    ];
    check_eq(&calls, &want, "the plans of the calls")?;
    // Read for the prompts alone, the plan file at a Windows path is read too.
    let prompts = json_lines(history.run(&[
        "records",
        "--session",
        "pw05",
        "--kind",
        "plan",
        "--fields",
        "plan",
    ]))?;
    check_eq(
        &prompts,
        &vec![json!({"plan": "# Windows"})],
        "a Windows path",
    )?;
    Ok(())
}
