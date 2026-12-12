//! Tests for the names of the keys, which say a concept with the word its
//! flags and the values of `--by` use.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, fixture_time, json_lines};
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

#[test]
fn records_and_sessions_name_the_session_and_the_branch_as_their_flags_do() -> TestResult {
    let history = History::new("kinds/root")?;
    for args in [&["records", "--type", "result"][..], &["sessions"][..]] {
        let lines = json_lines(history.run(args))?;
        let label = args.join(" ");
        check_eq(
            &at(&lines, "/session").first(),
            &Some(&json!("dddddddd-dddd-4ddd-8ddd-dddddddddddd")),
            &label,
        )?;
        check_eq(
            &at(&lines, "/branch").first(),
            &Some(&json!("feat/cart")),
            &label,
        )?;
        for old in ["/session_id", "/git_branch"] {
            check_eq(&at(&lines, old).first(), &Some(&Value::Null), &label)?;
        }
    }
    Ok(())
}

#[test]
fn the_times_are_named_with_at() -> TestResult {
    let history = History::new("kinds/root")?;
    // (the command, the keys it writes, the keys it no longer writes)
    for (args, new, old) in [
        (&["sessions"][..], &["/modified_at"][..], &["/mtime"][..]),
        (
            &["stats", "--by", "session"][..],
            &["/first_at", "/last_at"][..],
            &["/first", "/last"][..],
        ),
        (
            &["records", "--type", "call", "--tool", "Bash"][..],
            &["/result_at"][..],
            &["/result_timestamp"][..],
        ),
    ] {
        let lines = json_lines(history.run(args))?;
        let label = args.join(" ");
        for key in new {
            check_eq(
                &at(&lines, key).first().is_some_and(Value::is_string),
                &true,
                &format!("{label}: {key}"),
            )?;
        }
        for key in old {
            check_eq(
                &at(&lines, key).first(),
                &Some(&Value::Null),
                &format!("{label}: {key}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn a_slash_command_is_named_slash_command() -> TestResult {
    let history = History::new("root")?;
    let prompts = json_lines(history.run(&["records", "--type", "prompt", "--kind", "slash"]))?;
    check_eq(
        &at(&prompts, "/slash_command")
            .first()
            .is_some_and(|value| value.as_str().is_some_and(|name| name.starts_with('/'))),
        &true,
        "slash_command",
    )?;
    check_eq(
        &at(&prompts, "/command").first(),
        &Some(&Value::Null),
        "command",
    )?;
    Ok(())
}

#[test]
fn a_prompt_writes_null_for_what_its_kind_has_not() -> TestResult {
    let history = History::new("root")?;
    let prompts = json_lines(history.run(&[
        "records",
        "--type",
        "prompt",
        "--kind",
        "text",
        "--fields",
        "plan,approved,bash_output,slash_command,permission_mode,redacted",
        "--limit",
        "1",
    ]))?;
    check_eq(
        &prompts,
        &vec![json!({
            "plan": null,
            "approved": null,
            "bash_output": null,
            "slash_command": null,
            "permission_mode": null,
            "redacted": false,
        })],
        "a text prompt",
    )?;
    Ok(())
}

#[test]
fn a_thinking_block_has_no_final() -> TestResult {
    let thinking = records(&["--type", "thinking", "--fields", "final"])?;
    check_eq(&thinking, &vec![json!({"final": null})], "thinking")?;
    let replies = records(&["--type", "reply", "--fields", "final"])?;
    check_eq(
        &at(&replies, "/final"),
        &vec![json!(false), json!(true)],
        "replies",
    )?;
    let kept = records(&[
        "--type",
        "reply,thinking",
        "--final",
        "true",
        "--fields",
        "type",
    ])?;
    check_eq(
        &at(&kept, "/type"),
        &vec![json!("thinking"), json!("reply")],
        "--final keeps the thinking",
    )?;
    Ok(())
}

#[test]
fn a_record_of_the_session_itself_has_no_skill_or_subagent() -> TestResult {
    let fields = "skill,subagent,subagent_type,subagent_description,parent_tool_use_id";
    let none = json!({
        "subagent": null,
        "subagent_type": null,
        "subagent_description": null,
        "parent_tool_use_id": null,
    });
    let results = records(&["--type", "result", "--fields", fields])?;
    check_eq(&results.first(), &Some(&none), "a result")?;
    let replies = records(&["--type", "reply", "--fields", fields])?;
    let mut last = none;
    if let Some(keys) = last.as_object_mut() {
        keys.insert("skill".to_owned(), Value::Null);
    }
    check_eq(&replies.last(), &Some(&last), "a reply without a skill")?;
    check_eq(
        &at(&replies, "/skill").first(),
        &Some(&json!("tdd")),
        "a reply in a skill",
    )?;
    Ok(())
}

#[test]
fn a_call_that_ran_has_no_denial() -> TestResult {
    let results = records(&["--type", "result", "--fields", "denial"])?;
    check_eq(&at(&results, "/denial"), &vec![Value::Null; 3], "results")?;
    let calls = records(&["--type", "call", "--tool", "Bash", "--fields", "result"])?;
    check_eq(&at(&calls, "/result/denial"), &vec![Value::Null], "call")?;
    Ok(())
}

#[test]
fn a_result_whose_call_is_not_found_has_no_tool() -> TestResult {
    let results = records(&["--type", "result", "--fields", "tool_use_id,tool,input"])?;
    check_eq(
        &results.last(),
        &Some(&json!({"tool_use_id": "t-9", "tool": null, "input": null})),
        "t-9",
    )?;
    Ok(())
}

#[test]
fn only_a_call_of_exit_plan_mode_says_whether_its_plan_is_missing() -> TestResult {
    let calls = records(&["--type", "call", "--fields", "tool,plan_missing"])?;
    check_eq(
        &calls,
        &vec![
            json!({"tool": "Bash", "plan_missing": null}),
            json!({"tool": "Read", "plan_missing": null}),
        ],
        "calls of other tools",
    )?;
    Ok(())
}

#[test]
fn a_line_that_does_not_say_its_head_writes_null() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/nnnn.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","sessionId":"nnnn","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hello"}}"#,
        ],
    )?;
    let prompts = json_lines(history.run(&[
        "records",
        "--session",
        "nnnn",
        "--fields",
        "agent_version,session_title,session_title_then,cwd,branch,source",
    ]))?;
    check_eq(
        &prompts,
        &vec![json!({
            "agent_version": null,
            "session_title": null,
            "session_title_then": null,
            "cwd": null,
            "branch": null,
            "source": {"file": "$ROOT/-Users-alice-blog/nnnn.jsonl", "line": 1_u8, "uuid": null},
        })],
        "a bare line",
    )?;
    let sessions =
        json_lines(history.run(&["sessions", "--session", "nnnn", "--fields", "cwd,branch"]))?;
    check_eq(
        &sessions,
        &vec![json!({"cwd": null, "branch": null})],
        "its session",
    )?;
    Ok(())
}

#[test]
fn stats_by_session_and_week_count_one_of_each() -> TestResult {
    let history = History::new("kinds/root")?;
    let lines = json_lines(history.run(&[
        "stats",
        "--by",
        "session,week",
        "--fields",
        "session_count,week_count",
    ]))?;
    check_eq(
        &lines,
        &vec![json!({"session_count": 1_u8, "week_count": 1_u8})],
        "by session and week",
    )?;
    Ok(())
}

#[test]
fn a_table_by_session_or_week_shows_its_counts_of_1_only_when_named() -> TestResult {
    let history = History::new("kinds/root")?;
    // (the flags, the head of the table)
    for (args, want) in [
        (
            &["--by", "week"][..],
            "| Week | Week start | Week end | Count | Chars | Session count | First at |",
        ),
        (
            &["--by", "week", "--fields", "week,week_count"][..],
            "| Week | Week count |",
        ),
        (
            &["--by", "session", "--fields", "session,session_count"][..],
            "| Session | Session count |",
        ),
    ] {
        let mut full = vec!["stats", "--format", "md"];
        full.extend_from_slice(args);
        let table = history.run(&full);
        check_eq(&table.out.contains(want), &true, &table.out)?;
    }
    Ok(())
}

#[test]
fn stats_writes_null_for_what_the_types_picked_do_not_carry() -> TestResult {
    let history = History::new("kinds/root")?;
    let ran = history.run(&[
        "stats",
        "--type",
        "prompt",
        "--fields",
        "count,empty_thinking_count,usage,call_durations_ms",
    ]);
    check_eq(&ran.err, &String::new(), "no error")?;
    check_eq(
        &json_lines(ran)?,
        &vec![json!({
            "count": 1_u8,
            "empty_thinking_count": null,
            "usage": null,
            "call_durations_ms": null,
        })],
        "prompts",
    )?;
    Ok(())
}

#[test]
fn stats_without_by_writes_a_line_of_count_0_when_no_record_is_left() -> TestResult {
    let history = History::new("kinds/root")?;
    let none = history.run(&["stats", "--since", "2099-01-01"]);
    check_eq(&none.code, &0, &none.err)?;
    check_eq(
        &json_lines(none)?,
        &vec![json!({
            "count": 0_u8,
            "empty_thinking_count": null,
            "chars": 0_u8,
            "session_count": 0_u8,
            "week_count": 0_u8,
            "first_at": null,
            "last_at": null,
            "usage": null,
            "call_durations_ms": null,
        })],
        "without --by",
    )?;
    let by = history.run(&["stats", "--since", "2099-01-01", "--by", "tool"]);
    check_eq(&by.out, &String::new(), "with --by")?;
    Ok(())
}

#[test]
fn stats_of_thinking_without_records_counts_0_empty_blocks() -> TestResult {
    let history = History::new("kinds/root")?;
    let lines = json_lines(history.run(&[
        "stats",
        "--type",
        "thinking",
        "--since",
        "2099-01-01",
        "--fields",
        "count,empty_thinking_count",
    ]))?;
    check_eq(
        &lines,
        &vec![json!({"count": 0_u8, "empty_thinking_count": 0_u8})],
        "thinking",
    )?;
    let table = history.run(&[
        "stats",
        "--type",
        "thinking",
        "--since",
        "2099-01-01",
        "--format",
        "md",
    ]);
    check_eq(
        &table.out.contains("| Count | Empty thinking count |"),
        &true,
        &table.out,
    )?;
    Ok(())
}

#[test]
fn flags_for_types_that_share_none_list_every_type_each_applies_to() -> TestResult {
    // (the flags, the types of the records listed)
    for (args, want) in [
        // --kind applies to prompts and --tool to calls and results.
        (
            &["--kind", "text,slash", "--tool", "Bash,Edit"][..],
            vec!["prompt", "call", "result"],
        ),
        // Flags that share a type still list it alone.
        (&["--tool", "Bash", "--status", "error"][..], vec!["result"]),
        (&["--tool", "Bash"][..], vec!["call", "result"]),
    ] {
        let mut full = args.to_vec();
        full.extend(["--fields", "type"]);
        check_eq(
            &at(&records(&full)?, "/type"),
            &want.into_iter().map(Value::from).collect::<Vec<_>>(),
            &args.join(" "),
        )?;
    }
    Ok(())
}
