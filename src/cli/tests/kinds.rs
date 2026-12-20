//! Tests for the kinds of record and the flags for them, against the
//! history in `testdata/kinds/root`.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, fixture_time, json_lines, strings};
use crate::testing::{TestResult, check_eq};

/// A session of two turns: a prompt, a reply, a call and its result, then
/// an answer to a question in the second turn.
const TURNS: [&str; 9] = [
    r#"{"type":"assistant","uuid":"n-0","sessionId":"nnnn","timestamp":"2026-10-15T00:00:00Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Before any prompt"}]}}"#,
    r#"{"type":"user","uuid":"n-1","sessionId":"nnnn","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"list the files"}}"#,
    r#"{"type":"assistant","uuid":"n-2","sessionId":"nnnn","timestamp":"2026-10-15T00:00:02Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Listing"},{"type":"tool_use","id":"t-n1","name":"Bash","input":{"command":"ls"}}]}}"#,
    r#"{"type":"user","uuid":"n-3","sessionId":"nnnn","timestamp":"2026-10-15T00:00:03Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-n1","content":"Cargo.toml"}]}}"#,
    r#"{"type":"assistant","uuid":"n-4","sessionId":"nnnn","timestamp":"2026-10-15T00:00:04Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"One file"}]}}"#,
    r#"{"type":"user","uuid":"n-5","sessionId":"nnnn","timestamp":"2026-10-15T00:00:05Z","message":{"role":"user","content":"which one?"}}"#,
    r#"{"type":"assistant","uuid":"n-6","sessionId":"nnnn","timestamp":"2026-10-15T00:00:06Z","message":{"model":"claude-fable-5-2","content":[{"type":"tool_use","id":"t-n2","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
    r#"{"type":"user","uuid":"n-7","sessionId":"nnnn","timestamp":"2026-10-15T00:00:07Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-n2","content":"Your questions have been answered: \"Which?\"=\"Cargo.toml\". You can now continue with these answers in mind."}]}}"#,
    r#"{"type":"assistant","uuid":"n-8","sessionId":"nnnn","timestamp":"2026-10-15T00:00:08Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Cargo.toml it is"}]}}"#,
];

/// A session with a question answered 90.5 seconds after it was asked,
/// and a command that never got a result.
const TIMED: [&str; 4] = [
    r#"{"type":"user","uuid":"w-1","sessionId":"wwww","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"ask me"}}"#,
    r#"{"type":"assistant","uuid":"w-2","sessionId":"wwww","timestamp":"2026-10-15T00:00:02Z","message":{"model":"claude-fable-5-2","content":[{"type":"tool_use","id":"t-w1","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
    r#"{"type":"user","uuid":"w-3","sessionId":"wwww","timestamp":"2026-10-15T00:01:32.5Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-w1","content":"Your questions have been answered: \"Which?\"=\"A\". You can now continue with these answers in mind."}]}}"#,
    r#"{"type":"assistant","uuid":"w-4","sessionId":"wwww","timestamp":"2026-10-15T00:02:00Z","message":{"model":"claude-fable-5-2","content":[{"type":"tool_use","id":"t-w2","name":"Bash","input":{"command":"sleep 100"}}]}}"#,
];

/// A session where Claude Code wrote a result on the line before its call,
/// though 19 ms after it.
const RESULT_FIRST: [&str; 3] = [
    r#"{"type":"user","uuid":"r-1","sessionId":"rfrf","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"read it"}}"#,
    r#"{"type":"user","uuid":"r-3","sessionId":"rfrf","timestamp":"2026-10-15T00:00:02.429Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-r1","content":"the file"}]}}"#,
    r#"{"type":"assistant","uuid":"r-2","sessionId":"rfrf","timestamp":"2026-10-15T00:00:02.410Z","message":{"model":"claude-fable-5-2","content":[{"type":"tool_use","id":"t-r1","name":"Read","input":{"file_path":"a.txt"}}]}}"#,
];

/// The JSON Lines `args` print, parsed.
fn records(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    json_lines(history.run(args))
}

/// The `turn` of each record in `records`.
fn turns(records: &[Value]) -> Vec<Option<u64>> {
    records
        .iter()
        .map(|record| record.get("turn").and_then(Value::as_u64))
        .collect()
}

#[test]
fn replies_are_the_assistant_text_blocks() -> TestResult {
    let history = History::new("kinds/root")?;
    let main = records(&history, &["records", "--type", "reply"])?;
    check_eq(
        &strings(&main, "text"),
        &vec!["I will run the tests.", "Done."],
        "texts",
    )?;
    check_eq(
        &strings(&main, "skill"),
        &vec!["tdd", "<missing>"],
        "skills",
    )?;
    check_eq(
        &strings(&main, "session_title"),
        &vec!["Shopping cart", "Shopping cart"],
        "titles",
    )?;
    let all = records(&history, &["records", "--type", "reply", "--subagents"])?;
    check_eq(
        &strings(&all, "subagent"),
        &vec!["<missing>", "<missing>", "agent-7"],
        "with sub-agents",
    )?;
    Ok(())
}

#[test]
fn tools_are_the_calls_with_their_input() -> TestResult {
    let history = History::new("kinds/root")?;
    let calls = records(&history, &["records", "--type", "call"])?;
    check_eq(&strings(&calls, "tool"), &vec!["Bash", "Read"], "tools")?;
    check_eq(
        &calls.first().and_then(|call| call.get("input")).cloned(),
        &Some(serde_json::json!({"command": "cargo test", "description": "Run tests"})),
        "input",
    )?;
    for (args, want) in [
        (
            &["records", "--type", "call", "--tool", "Bash"][..],
            vec!["t-1"],
        ),
        (
            &["records", "--type", "call", "--skill", "tdd"][..],
            vec!["t-1"],
        ),
        (
            &["records", "--type", "call", "--grep", r#""cargo test""#][..],
            vec!["t-1"],
        ),
        // Grouped by file: the session, then its sub-agent.
        (
            &["records", "--type", "call", "--subagents"][..],
            vec!["t-1", "t-2", "t-3"],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, "tool_use_id"),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn results_carry_the_call_they_answer() -> TestResult {
    let history = History::new("kinds/root")?;
    let results = records(&history, &["records", "--type", "result"])?;
    check_eq(
        &strings(&results, "tool_use_id"),
        &vec!["t-1", "t-2", "t-9"],
        "results",
    )?;
    check_eq(
        &strings(&results, "tool"),
        &vec!["Bash", "Read", "<missing>"],
        "paired tools",
    )?;
    check_eq(
        &results
            .get(2)
            .and_then(|result| result.get("input"))
            .cloned(),
        &Some(Value::Null),
        "orphan input",
    )?;
    for (args, want) in [
        (
            &["records", "--type", "result", "--status", "error"][..],
            vec!["t-1"],
        ),
        (
            &["records", "--type", "result", "--tool", "Read"][..],
            vec!["t-2"],
        ),
        (
            &["records", "--type", "result", "--skill", "tdd"][..],
            vec!["t-1"],
        ),
        (
            &[
                "records",
                "--type",
                "result",
                "--subagents",
                "--tool",
                "Grep",
            ][..],
            vec!["t-3"],
        ),
        // The day range must not cut the call off from its result.
        (
            &[
                "records",
                "--type",
                "result",
                "--since",
                "2026-10-13",
                "--tz",
                "UTC",
                "--tool",
                "Bash",
            ][..],
            vec!["t-1"],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, "tool_use_id"),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn grep_sees_the_text_after_masking() -> TestResult {
    let history = History::new("kinds/root")?;
    let masked = records(
        &history,
        &["records", "--type", "result", "--grep", "EXAMPLEEXAMPLE"],
    )?;
    check_eq(&masked.len(), &0, "masked")?;
    let read = records(&history, &["records", "--type", "result", "--tool", "Read"])?;
    check_eq(
        &read
            .first()
            .and_then(|result| result.get("redacted"))
            .cloned(),
        &Some(Value::Bool(true)),
        "redacted",
    )?;
    let plain = records(
        &history,
        &[
            "records",
            "--type",
            "result",
            "--no-mask",
            "--grep",
            "EXAMPLEEXAMPLE",
        ],
    )?;
    check_eq(&strings(&plain, "tool_use_id"), &vec!["t-2"], "unmasked")?;
    for (args, want) in [
        (
            &["records", "--type", "reply", "--grep", "^done"][..],
            vec![],
        ),
        (
            &["records", "--type", "reply", "--igrep", "^done"][..],
            vec!["Done."],
        ),
        // Patterns add up across the levels; a record needs to match one.
        (
            &[
                "--igrep", "^done", "records", "--type", "reply", "--grep", "^I ",
            ][..],
            vec!["I will run the tests.", "Done."],
        ),
        // A leading ! leaves out what matches.
        (
            &["records", "--type", "reply", "--igrep", "!^done"][..],
            vec!["I will run the tests."],
        ),
        (
            &[
                "records", "--type", "reply", "--grep", "run", "--grep", "!tests",
            ][..],
            vec![],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, "text"),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn place_and_time_filters_apply_to_every_kind() -> TestResult {
    let history = History::new("kinds/root")?;
    for (args, want) in [
        (
            &["records", "--type", "reply", "--branch", "main"][..],
            1_usize,
        ),
        (&["records", "--type", "reply", "--session", "dddd"][..], 2),
        (&["records", "--type", "reply", "--session", "eeee"][..], 0),
        (&["records", "--type", "reply", "--project", "shop"][..], 2),
        (
            &[
                "records",
                "--type",
                "reply",
                "--since",
                "2026-10-14",
                "--tz",
                "UTC",
            ][..],
            1,
        ),
        (&["records", "--type", "call", "--limit", "1"][..], 1),
        (&["records", "--type", "prompt"][..], 1),
    ] {
        check_eq(&records(&history, args)?.len(), &want, &args.join(" "))?;
    }
    Ok(())
}

#[test]
fn results_in_markdown_carry_the_tool_and_the_status() -> TestResult {
    let history = History::new("kinds/root")?;
    let out = history
        .run(&[
            "records", "--type", "result", "--format", "md", "--tz", "UTC",
        ])
        .out;
    check_eq(&out.starts_with("# Records\n"), &true, "heading")?;
    check_eq(
        &out.contains(" - Tool result - `dddddddd`\n- Tool: `Bash`\n- Error: yes\n"),
        &true,
        "failed call",
    )?;
    check_eq(&out.contains("- Tool: (unknown)\n"), &true, "orphan")?;
    Ok(())
}

#[test]
fn a_mistyped_sibling_block_hides_only_itself_from_results() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write(
        "-Users-alice-shop/eeee.jsonl",
        super::fixture_time()?,
        &[concat!(
            r#"{"type":"user","uuid":"e-1","timestamp":"2026-10-13T03:00:00Z","message":{"content":["#,
            r#"{"type":"tool_result","tool_use_id":"t-5","content":"kept"},{"type":"text","text":5}]}}"#,
        )],
    )?;
    let results = records(
        &history,
        &["records", "--type", "result", "--session", "eeee"],
    )?;
    check_eq(&strings(&results, "text"), &vec!["kept"], "results")?;
    Ok(())
}

#[test]
fn kind_filters_let_the_kinds_without_the_fact_through() -> TestResult {
    let history = History::new("kinds/root")?;
    for (args, want) in [
        (
            &["records", "--type", "prompt,call", "--tool", "Bash"][..],
            vec!["prompt", "call"],
        ),
        (
            &["records", "--type", "prompt,result", "--status", "error"][..],
            vec!["prompt", "result"],
        ),
        (
            &["records", "--type", "reply,result", "--tool", "Bash"][..],
            vec!["reply", "result", "reply"],
        ),
        (
            &["records", "--type", "prompt,reply,call", "--skill", "tdd"][..],
            vec!["prompt", "reply", "call"],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, "type"),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn a_kind_filter_without_a_kind_it_applies_to_is_an_error() -> TestResult {
    let history = History::new("kinds/root")?;
    for (args, prefix) in [
        (
            &["records", "--type", "prompt,reply", "--tool", "Bash"][..],
            "ccdig: --tool needs --type call or result",
        ),
        (
            &["records", "--type", "call", "--status", "error"][..],
            "ccdig: --status needs --type result",
        ),
        (
            &["records", "--type", "prompt", "--denial", "user-rejected"][..],
            "ccdig: --denial needs --type result",
        ),
        (
            &["records", "--type", "prompt", "--skill", "tdd"][..],
            "ccdig: --skill needs --type reply, thinking, call, or result",
        ),
        (
            &["records", "--type", "prompt", "--subagents"][..],
            "ccdig: --subagents needs --type reply, thinking, call, or result",
        ),
    ] {
        let ran = history.run(args);
        let name = args.join(" ");
        check_eq(&ran.code, &2, &name)?;
        check_eq(
            &ran.err.starts_with(prefix),
            &true,
            &format!("{name}: {}", ran.err),
        )?;
        check_eq(&ran.out.as_str(), &"", &name)?;
    }
    Ok(())
}

#[test]
fn kind_filters_without_type_list_the_kinds_they_apply_to() -> TestResult {
    let history = History::new("kinds/root")?;
    for (args, want) in [
        // With none of them, prompts and replies; --tool-chars and
        // --subagents pick no kinds of their own.
        (&["records"][..], vec!["prompt", "reply", "reply"]),
        (
            &["records", "--tool-chars", "5"][..],
            vec!["prompt", "reply", "reply"],
        ),
        (
            &["records", "--subagents"][..],
            vec!["prompt", "reply", "reply", "reply"],
        ),
        (&["records", "--tool", "Bash"][..], vec!["call", "result"]),
        (&["records", "--status", "error"][..], vec!["result"]),
        (
            &["records", "--skill", "tdd"][..],
            vec!["reply", "call", "result"],
        ),
        (
            &["records", "--skill", "tdd", "--tool", "Bash"][..],
            vec!["call", "result"],
        ),
        (
            &["records", "--tool", "Bash", "--status", "error"][..],
            vec!["result"],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, "type"),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn a_leading_bang_leaves_out_a_name() -> TestResult {
    let history = History::new("kinds/root")?;
    for (args, key, want) in [
        (
            &["records", "--type", "reply", "--session", "!dddd"][..],
            "text",
            vec![],
        ),
        (
            &["records", "--type", "reply", "--project", "!blog"][..],
            "text",
            vec!["I will run the tests.", "Done."],
        ),
        (
            &["records", "--type", "reply", "--branch", "!main"][..],
            "text",
            vec!["I will run the tests."],
        ),
        (
            &["records", "--type", "reply", "--skill", "!tdd"][..],
            "text",
            vec!["Done."],
        ),
        // Without --type, the kinds --tool applies to; a result whose call
        // was not found has no tool to leave out.
        (
            &["records", "--tool", "!Bash"][..],
            "tool_use_id",
            vec!["t-2", "t-2", "t-9"],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, key),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn a_call_carries_its_result_masked_without_type_result() -> TestResult {
    let history = History::new("kinds/root")?;
    let calls = records(&history, &["records", "--type", "call"])?;
    let result_of = |index: usize| calls.get(index)?.get("result");
    check_eq(
        &result_of(0),
        &Some(&json!({
            "status": "error",
            "denial": null,
            "text": "test failed: cart is empty",
        })),
        "the failed test run",
    )?;
    let read = result_of(1)
        .and_then(|result| result.get("text"))
        .and_then(Value::as_str)
        .ok_or("no result text for the read")?;
    check_eq(&read.contains("EXAMPLEEXAMPLE"), &false, read)?;
    let alone = records(&history, &["records", "--type", "result", "--tool", "Read"])?;
    check_eq(
        &strings(&alone, "text"),
        &vec![read],
        "masked as the result alone",
    )?;
    check_eq(
        &calls.get(1).and_then(|call| call.get("redacted")),
        &Some(&json!(true)),
        "a call whose result was masked is redacted",
    )?;
    Ok(())
}

#[test]
fn calls_that_carry_their_results_are_said_on_stderr_and_in_the_count() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write("-Users-alice-shop/nnnn.jsonl", fixture_time()?, &TURNS)?;
    let both = "ccdig: 2 tool calls carry their results; leave them out with --fields '!result'\n";
    let one = "ccdig: 1 tool call carries its result; leave it out with --fields '!result'\n";
    for (args, err) in [
        (vec!["--type", "call"], both),
        (vec!["--type", "prompt,reply,call", "--format", "md"], both),
        (vec!["--type", "call", "--format", "html"], both),
        (vec!["--type", "call", "--tool", "Bash"], one),
        (vec!["--type", "call", "--fields", "!result"], ""),
        (vec!["--type", "call", "--fields", "tool,input"], ""),
        (vec!["--type", "prompt,reply"], ""),
        (vec!["--type", "result"], ""),
    ] {
        let mut full = vec!["records", "--session", "nnnn"];
        full.extend_from_slice(&args);
        let ran = history.run(&full);
        let label = args.join(" ");
        check_eq(&ran.code, &0, &label)?;
        check_eq(ran.err.as_str(), err, &label)?;
    }
    for (args, line) in [
        (
            vec!["--format", "md"],
            "- Records: 2 (call 2), 2 calls with their results\n",
        ),
        (
            vec!["--format", "md", "--tool", "Bash"],
            "- Records: 1 (call 1), 1 call with its result\n",
        ),
        (
            vec!["--format", "md", "--lang", "ja"],
            // "- 記録: 2 (call 2)、結果付きの call 2"
            "- \u{8a18}\u{9332}: 2 (call 2)\u{3001}\u{7d50}\u{679c}\u{4ed8}\u{304d}\u{306e} call 2\n",
        ),
        (
            vec!["--format", "md", "--fields", "!result"],
            "- Records: 2 (call 2)\n",
        ),
        (
            vec!["--format", "html"],
            "<p class=\"count\">Records: 2 (call 2), 2 calls with their results</p>",
        ),
    ] {
        let mut full = vec!["records", "--session", "nnnn", "--type", "call"];
        full.extend_from_slice(&args);
        let ran = history.run(&full);
        check_eq(&ran.out.contains(line), &true, &ran.out)?;
    }
    Ok(())
}

#[test]
fn a_launched_agent_shows_no_notes_meant_for_claude_code() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write(
        "-Users-alice-shop/llll.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"l-1","sessionId":"llll","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-l1","name":"Agent","input":{"description":"Look around","prompt":"Find the cart"}},{"type":"tool_use","id":"t-l2","name":"Bash","input":{"command":"cat notes.txt"}}]}}"#,
            r#"{"type":"user","uuid":"l-2","sessionId":"llll","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-l1","content":[{"type":"text","text":"Async agent launched successfully.\nagentId: a0 (internal ID - do not mention to user. Use SendMessage with to: 'a0' to continue this agent.)\noutput_file: /tmp/a0.output"}]},{"type":"tool_result","tool_use_id":"t-l2","content":"Async agent launched successfully.\nagentId: a0"}]}}"#,
        ],
    )?;
    let base = ["records", "--session", "llll", "--type"];
    let calls = records(&history, &[&base[..], &["call"]].concat())?;
    let carried: Vec<Option<&str>> = calls
        .iter()
        .map(|call| {
            call.get("result")
                .and_then(|result| result.get("text"))
                .and_then(Value::as_str)
        })
        .collect();
    check_eq(
        &carried,
        &vec![
            Some("Async agent launched successfully."),
            Some("Async agent launched successfully.\nagentId: a0"),
        ],
        "carried by the calls",
    )?;
    let results = records(&history, &[&base[..], &["result"]].concat())?;
    check_eq(
        &strings(&results, "text"),
        &vec![
            "Async agent launched successfully.",
            "Async agent launched successfully.\nagentId: a0",
        ],
        "the results alone",
    )?;
    Ok(())
}

#[test]
fn a_call_without_a_result_in_its_file_has_a_null_result() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write(
        "-Users-alice-shop/eeee.jsonl",
        super::fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"e-1","sessionId":"eeee","timestamp":"2026-10-13T03:00:00Z","message":{"content":[{"type":"tool_use","id":"t-e1","name":"Bash","input":{"command":"sleep 100"}}]}}"#,
        ],
    )?;
    let calls = records(
        &history,
        &["records", "--session", "eeee", "--type", "call"],
    )?;
    check_eq(
        &calls.first().and_then(|call| call.get("result")),
        &Some(&Value::Null),
        "interrupted call",
    )?;
    Ok(())
}

#[test]
fn markdown_shows_a_result_under_its_call_and_not_again() -> TestResult {
    let history = History::new("kinds/root")?;
    let ran = history.run(&["records", "--type", "call,result", "--format", "md"]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.out
            .contains("```\n- Result: error\n```text\ntest failed: cart is empty\n```\n"),
        &true,
        &ran.out,
    )?;
    check_eq(&ran.out.matches(" - Tool call - `").count(), &2, &ran.out)?;
    // Only the result whose call is not in the file stands alone.
    check_eq(
        &ran.out.matches(" - Tool result - `dddddddd`\n").count(),
        &1,
        &ran.out,
    )?;
    check_eq(
        &ran.out
            .contains("- Records: 3 (call 2, result 1), 2 calls with their results\n"),
        &true,
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn markdown_says_when_a_call_has_no_result() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write(
        "-Users-alice-shop/ffff.jsonl",
        super::fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"f-1","sessionId":"ffff","timestamp":"2026-10-13T03:00:00Z","message":{"content":[{"type":"tool_use","id":"t-f1","name":"Bash","input":{"command":"sleep 100"}}]}}"#,
        ],
    )?;
    let ran = history.run(&[
        "records",
        "--session",
        "ffff",
        "--type",
        "call",
        "--format",
        "md",
    ]);
    check_eq(
        &ran.out.ends_with("```\n- Result: (none)\n"),
        &true,
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn tool_chars_cuts_the_result_a_call_carries() -> TestResult {
    let history = History::new("kinds/root")?;
    let calls = records(
        &history,
        &[
            "records",
            "--type",
            "call",
            "--tool",
            "Bash",
            "--tool-chars",
            "5",
        ],
    )?;
    check_eq(
        &calls
            .first()
            .and_then(|call| call.get("result"))
            .and_then(|result| result.get("text")),
        &Some(&json!("test \u{2026} (21 more characters, next: 6-10)")),
        "cut result",
    )?;
    Ok(())
}

#[test]
fn markdown_keeps_a_matched_result_whose_call_is_context() -> TestResult {
    let history = History::new("kinds/root")?;
    let ran = history.run(&[
        "records",
        "--type",
        "call,result",
        "--igrep",
        "cart is empty",
        "--around-records",
        "1",
        "--format",
        "md",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.out.contains("- Records: 1 (result 1) + "),
        &true,
        &ran.out,
    )?;
    check_eq(
        &ran.out.matches(" - Tool result - `dddddddd`\n").count(),
        &1,
        &ran.out,
    )?;
    check_eq(&ran.out.matches("cart is empty").count(), &1, &ran.out)?;
    check_eq(
        &ran.out
            .contains(" - Tool call (context) - `Bash` (error) - `dddddddd`\n"),
        &true,
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn a_reply_the_harness_wrote_in_place_of_none_is_dropped() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-shop/ssss.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"s-1","sessionId":"ssss","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"go"}}"#,
            r#"{"type":"assistant","uuid":"s-2","sessionId":"ssss","timestamp":"2026-10-15T00:00:01Z","message":{"model":"<synthetic>","content":[{"type":"text","text":"No response requested."}]}}"#,
            r#"{"type":"assistant","uuid":"s-3","sessionId":"ssss","timestamp":"2026-10-15T00:00:02Z","message":{"model":"<synthetic>","content":[{"type":"text","text":"Partly written before the stop"}]}}"#,
            r#"{"type":"assistant","uuid":"s-4","sessionId":"ssss","timestamp":"2026-10-15T00:00:03Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"No response requested."}]}}"#,
        ],
    )?;
    let replies = records(
        &history,
        &["records", "--session", "ssss", "--type", "reply"],
    )?;
    check_eq(
        &strings(&replies, "text"),
        &vec!["Partly written before the stop", "No response requested."],
        "replies",
    )?;
    Ok(())
}

#[test]
fn turn_keeps_the_records_of_the_turns_it_names() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-shop/nnnn.jsonl", fixture_time()?, &TURNS)?;
    let base = ["records", "--session", "nnnn", "--type", "reply"];
    for (turn, want) in [
        (vec!["--turn", "1"], vec![Some(1), Some(1)]),
        (vec!["--turn", "0,2"], vec![Some(0), Some(2)]),
        (vec!["--turn", "2", "--turn", "0"], vec![Some(0), Some(2)]),
        (vec!["--turn", "1-2"], vec![Some(1), Some(1), Some(2)]),
        (vec!["--turn", "0-0,2-2"], vec![Some(0), Some(2)]),
        (vec!["--turn", "!1"], vec![Some(0), Some(2)]),
        (
            vec!["--turn", "0-2", "--turn", "!0"],
            vec![Some(1), Some(1), Some(2)],
        ),
        (vec!["--turn", "5"], vec![]),
    ] {
        let replies = records(&history, &[&base[..], turn.as_slice()].concat())?;
        check_eq(&turns(&replies), &want, &turn.join(" "))?;
    }
    let md = history.run(&[&base[..], &["--turn", "2", "--format", "md"]].concat());
    check_eq(&md.out.contains(" - turn 2 - Reply"), &true, &md.out)?;
    check_eq(&md.out.contains(" - turn 1 - "), &false, &md.out)?;
    for value in ["2-1", "x", "1-", "1-2-3", ""] {
        let ran = history.run(&[&base[..], &["--turn", value]].concat());
        check_eq(&ran.code, &2, value)?;
        check_eq(
            &ran.err,
            &format!(
                "ccdig: --turn: {value:?} is not a turn or a range of turns from low to high, such as 3 or 1-3\n"
            ),
            value,
        )?;
    }
    Ok(())
}

#[test]
fn every_record_names_the_turn_of_the_prompt_it_follows() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-shop/nnnn.jsonl", fixture_time()?, &TURNS)?;
    let base = ["records", "--session", "nnnn"];
    let replies = records(&history, &[&base[..], &["--type", "reply"]].concat())?;
    check_eq(
        &turns(&replies),
        &vec![Some(0), Some(1), Some(1), Some(2)],
        "replies alone",
    )?;
    let all = records(
        &history,
        &[&base[..], &["--type", "prompt,reply,call,result"]].concat(),
    )?;
    check_eq(
        &strings(&all, "type"),
        &vec![
            "reply", "prompt", "reply", "call", "result", "reply", "prompt", "call", "result",
            "prompt", "reply",
        ],
        "types",
    )?;
    check_eq(
        &turns(&all),
        &vec![
            Some(0),
            Some(1),
            Some(1),
            Some(1),
            Some(1),
            Some(1),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
        ],
        "every kind",
    )?;
    let md = history
        .run(
            &[
                &base[..],
                &["--type", "reply", "--format", "md", "--tz", "Asia/Tokyo"],
            ]
            .concat(),
        )
        .out;
    check_eq(
        &md.contains("### 2026-10-15T09:00:08+09:00 - turn 2 - Reply (final) - `nnnn`\n"),
        &true,
        &md,
    )?;
    check_eq(
        &md.contains("### 2026-10-15T09:00:00+09:00 - Reply (final) - `nnnn`\n"),
        &true,
        &md,
    )?;
    Ok(())
}

/// A session whose one response thinks with text, without text twice, and
/// then replies, with `secret` in the thinking.
fn history_with_thoughts(secret: &str) -> Result<History, Box<dyn Error>> {
    let history = History::new("kinds/root")?;
    let response = json!({
        "type": "assistant",
        "uuid": "t-2",
        "sessionId": "tttt",
        "timestamp": "2026-10-15T00:00:02Z",
        "message": {
            "id": "msg_t",
            "model": "claude-fable-5-2",
            "usage": {"input_tokens": 3_i32, "output_tokens": 40_i32},
            "content": [
                {"type": "thinking", "thinking": "", "signature": "s1"},
                {"type": "thinking", "thinking": format!("try password={secret} first"), "signature": "s2"},
                {"type": "redacted_thinking", "data": "opaque"},
                {"type": "text", "text": "Trying it."},
            ],
        },
    })
    .to_string();
    history.write(
        "-Users-alice-shop/tttt.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"log in"}}"#,
            &response,
        ],
    )?;
    Ok(history)
}

#[test]
fn thinking_lists_the_blocks_with_text_masked_and_the_tokens_on_the_first() -> TestResult {
    // Assembled at run time so that no secret-shaped literal is committed.
    let secret = "a1B2".repeat(5);
    let history = history_with_thoughts(&secret)?;
    let ran = history.run(&[
        "records",
        "--session",
        "tttt",
        "--type",
        "thinking,reply",
        "--mask-report",
        "text",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    let listed = json_lines(ran)?;
    check_eq(
        &strings(&listed, "type"),
        &vec!["thinking", "reply"],
        "the empty and redacted blocks are left out",
    )?;
    check_eq(
        &strings(&listed, "text"),
        &vec!["try password=***REDACTED*** first", "Trying it."],
        "texts",
    )?;
    check_eq(
        &strings(&listed, "model"),
        &vec!["claude-fable-5-2", "claude-fable-5-2"],
        "models",
    )?;
    check_eq(&turns(&listed), &vec![Some(1), Some(1)], "turns")?;
    let usage: Vec<Option<u64>> = listed
        .iter()
        .map(|record| record.pointer("/usage/output").and_then(Value::as_u64))
        .collect();
    check_eq(&usage, &vec![Some(40), None], "tokens on the first record")?;
    let report = history.run(&[
        "records",
        "--session",
        "tttt",
        "--type",
        "thinking",
        "--mask-report",
        "text",
    ]);
    check_eq(
        report.err.as_str(),
        "ccdig: masked 1 by credential-assignment\n",
        "mask report",
    )?;
    check_eq(&report.out.contains(&secret), &false, "no secret")?;
    Ok(())
}

/// A session `ffff` of two turns: the first has a reply that says what it
/// is doing, a thinking block, a tool call, and the reply that answers;
/// the second has one reply, in a response with a tool call after it.
fn history_with_final_replies() -> Result<History, Box<dyn Error>> {
    let history = History::new("kinds/root")?;
    let line = |uuid: &str, role: &str, at: &str, content: &Value| {
        json!({
            "type": role,
            "uuid": uuid,
            "sessionId": "ffff",
            "timestamp": format!("2026-10-15T00:00:{at}Z"),
            "message": {"role": role, "model": "claude-fable-5-2", "content": content},
        })
        .to_string()
    };
    let text = |words: &str| json!([{"type": "text", "text": words}]);
    let call =
        json!({"type": "tool_use", "id": "toolu_f", "name": "Bash", "input": {"command": "ls"}});
    history.write(
        "-Users-alice-shop/ffff.jsonl",
        fixture_time()?,
        &[
            &line("f-1", "user", "01", &json!("look into it")),
            &line("f-2", "assistant", "02", &text("Looking into it.")),
            &line(
                "f-3",
                "assistant",
                "03",
                &json!([{"type": "thinking", "thinking": "list first", "signature": "s"}, call]),
            ),
            &line(
                "f-4",
                "user",
                "04",
                &json!([{"type": "tool_result", "tool_use_id": "toolu_f", "content": "a b"}]),
            ),
            &line("f-5", "assistant", "05", &text("There are two files.")),
            &line("f-6", "user", "06", &json!("thanks")),
            &line(
                "f-7",
                "assistant",
                "07",
                &json!([{"type": "text", "text": "Glad to help."}, call]),
            ),
        ],
    )?;
    Ok(history)
}

#[test]
fn a_reply_says_whether_it_is_the_last_of_its_turn_and_final_keeps_those() -> TestResult {
    let history = history_with_final_replies()?;
    let listed = |flags: &[&str]| -> Result<Vec<Value>, Box<dyn Error>> {
        let mut args = vec!["records", "--session", "ffff", "--type", "reply,thinking"];
        args.extend_from_slice(flags);
        let ran = history.run(&args);
        check_eq(&ran.code, &0, &ran.err)?;
        Ok(json_lines(ran)?
            .iter()
            .map(|record| json!([record.get("type"), record.get("text"), record.get("final")]))
            .collect())
    };
    check_eq(
        &listed(&[])?,
        &vec![
            json!(["reply", "Looking into it.", false]),
            json!(["thinking", "list first", null]),
            json!(["reply", "There are two files.", true]),
            json!(["reply", "Glad to help.", true]),
        ],
        "every record",
    )?;
    check_eq(
        &listed(&["--final", "true"])?,
        &vec![
            json!(["thinking", "list first", null]),
            json!(["reply", "There are two files.", true]),
            json!(["reply", "Glad to help.", true]),
        ],
        "the last reply of each turn, and the thinking as it is",
    )?;
    check_eq(
        &listed(&["--final", "false"])?,
        &vec![
            json!(["reply", "Looking into it.", false]),
            json!(["thinking", "list first", null]),
        ],
        "the replies before the last",
    )?;
    Ok(())
}

#[test]
fn markdown_marks_the_last_reply_of_a_turn_in_its_heading() -> TestResult {
    let history = history_with_final_replies()?;
    let headings = |flags: &[&str]| -> Vec<String> {
        let mut args = vec![
            "records",
            "--session",
            "ffff",
            "--type",
            "reply",
            "--format",
            "md",
            "--tz",
            "UTC",
        ];
        args.extend_from_slice(flags);
        history
            .run(&args)
            .out
            .lines()
            .filter(|line| line.starts_with("### "))
            .map(str::to_owned)
            .collect()
    };
    check_eq(
        &headings(&[]),
        &vec![
            "### 2026-10-15T00:00:02+00:00 - turn 1 - Reply - `ffff`".to_owned(),
            "### 2026-10-15T00:00:05+00:00 - turn 1 - Reply (final) - `ffff`".to_owned(),
            "### 2026-10-15T00:00:07+00:00 - turn 2 - Reply (final) - `ffff`".to_owned(),
        ],
        "English",
    )?;
    check_eq(
        &headings(&["--lang", "ja", "--final", "true"]),
        &vec![
            "### 2026-10-15T00:00:05+00:00 - \u{30bf}\u{30fc}\u{30f3} 1 - \u{8fd4}\u{7b54} (\u{6700}\u{7d42}) - `ffff`".to_owned(),
            "### 2026-10-15T00:00:07+00:00 - \u{30bf}\u{30fc}\u{30f3} 2 - \u{8fd4}\u{7b54} (\u{6700}\u{7d42}) - `ffff`".to_owned(),
        ],
        "Japanese, the last replies alone",
    )?;
    check_eq(
        &headings(&["--fields", "!final"])
            .iter()
            .any(|line| line.contains("final")),
        &false,
        "--fields leaves the mark out",
    )?;
    Ok(())
}

#[test]
fn final_is_the_last_reply_in_the_history_whatever_the_filters_keep() -> TestResult {
    let history = history_with_final_replies()?;
    let ran = history.run(&[
        "records",
        "--session",
        "ffff",
        "--type",
        "reply",
        "--until",
        "2026-10-15T09:00:03",
        "--tz",
        "Asia/Tokyo",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    let listed: Vec<Value> = json_lines(ran)?
        .iter()
        .map(|record| json!([record.get("text"), record.get("final")]))
        .collect();
    check_eq(
        &listed,
        &vec![json!(["Looking into it.", false])],
        "a later reply of the turn is out of the range",
    )?;
    Ok(())
}

#[test]
fn final_true_moves_the_tokens_of_a_response_to_its_reply_that_stays() -> TestResult {
    let history = History::new("kinds/root")?;
    let response = json!({
        "type": "assistant",
        "uuid": "u-2",
        "sessionId": "uuuu",
        "timestamp": "2026-10-15T00:00:02Z",
        "message": {
            "id": "msg_u",
            "model": "claude-fable-5-2",
            "usage": {"input_tokens": 3_i32, "output_tokens": 40_i32},
            "content": [
                {"type": "text", "text": "Looking."},
                {"type": "text", "text": "Done."},
            ],
        },
    })
    .to_string();
    history.write(
        "-Users-alice-shop/uuuu.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"u-1","sessionId":"uuuu","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"go"}}"#,
            &response,
        ],
    )?;
    let ran = history.run(&[
        "records",
        "--session",
        "uuuu",
        "--type",
        "reply",
        "--final",
        "true",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    let listed: Vec<Value> = json_lines(ran)?
        .iter()
        .map(|record| json!([record.get("text"), record.pointer("/usage/output")]))
        .collect();
    check_eq(
        &listed,
        &vec![json!(["Done.", 40_u64])],
        "the tokens are on the reply that stays",
    )?;
    Ok(())
}

#[test]
fn a_reply_without_a_time_is_never_listed_so_it_is_not_the_last() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write(
        "-Users-alice-shop/tttt.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"go"}}"#,
            r#"{"type":"assistant","uuid":"t-2","sessionId":"tttt","timestamp":"2026-10-15T00:00:02Z","message":{"role":"assistant","content":[{"type":"text","text":"Done."}]}}"#,
            r#"{"type":"assistant","uuid":"t-3","sessionId":"tttt","message":{"role":"assistant","content":[{"type":"text","text":"No time."}]}}"#,
        ],
    )?;
    let ran = history.run(&["records", "--session", "tttt", "--type", "reply"]);
    check_eq(&ran.code, &0, &ran.err)?;
    let listed: Vec<Value> = json_lines(ran)?
        .iter()
        .map(|record| json!([record.get("text"), record.get("final")]))
        .collect();
    check_eq(
        &listed,
        &vec![json!(["Done.", true])],
        "the reply listed is the last",
    )?;
    Ok(())
}

#[test]
fn final_needs_replies_and_cannot_go_with_around() -> TestResult {
    let history = history_with_final_replies()?;
    for (args, want) in [
        (
            &["records", "--type", "prompt", "--final", "true"][..],
            "ccdig: --final needs --type reply\n",
        ),
        (
            &[
                "records",
                "--igrep",
                "files",
                "--around-records",
                "1",
                "--final",
                "true",
            ][..],
            "ccdig: --final cannot be used with --around-records\n",
        ),
    ] {
        let ran = history.run(args);
        check_eq(&ran.code, &2, &ran.err)?;
        check_eq(ran.err.as_str(), want, &ran.err)?;
    }
    Ok(())
}

#[test]
fn stats_count_the_thinking_blocks_without_text_apart() -> TestResult {
    let history = history_with_thoughts(&"a1B2".repeat(5))?;
    let by_model = records(
        &history,
        &[
            "stats",
            "--session",
            "tttt",
            "--type",
            "thinking",
            "--by",
            "model",
        ],
    )?;
    let [ref group] = by_model[..] else {
        return Err(format!("want one group, got {by_model:?}").into());
    };
    check_eq(
        &group.get("model"),
        &Some(&json!("claude-fable-5-2")),
        "model",
    )?;
    check_eq(&group.get("count"), &Some(&json!(1_i32)), "with text")?;
    check_eq(
        &group.get("empty_thinking_count"),
        &Some(&json!(2_i32)),
        "without text",
    )?;
    check_eq(
        &group.get("chars"),
        &Some(&json!("try password=***REDACTED*** first".chars().count())),
        "the text alone is counted",
    )?;
    check_eq(
        &group.get("session_count"),
        &Some(&json!(1_i32)),
        "session_count",
    )?;
    let by_type = records(
        &history,
        &[
            "stats",
            "--session",
            "tttt",
            "--type",
            "thinking,reply",
            "--by",
            "type",
        ],
    )?;
    check_eq(
        &by_type
            .iter()
            .map(|line| {
                (
                    line.get("type").cloned(),
                    line.get("empty_thinking_count").cloned(),
                )
            })
            .collect::<Vec<_>>(),
        &vec![
            (Some(json!("reply")), Some(json!(0_i32))),
            (Some(json!("thinking")), Some(json!(2_i32))),
        ],
        "by type",
    )?;
    let table = history.run(&[
        "stats",
        "--session",
        "tttt",
        "--type",
        "thinking",
        "--by",
        "model",
        "--format",
        "md",
        "--fields",
        "model,count,empty_thinking_count,chars",
    ]);
    check_eq(&table.code, &0, &table.err)?;
    check_eq(
        &table.out.lines().skip(4).collect::<Vec<_>>(),
        &vec![
            "| Model | Count | Empty thinking count | Chars |",
            "| --- | ---: | ---: | ---: |",
            "| `claude-fable-5-2` | 1 | 2 | 33 |",
        ],
        "markdown",
    )?;
    let replies = records(&history, &["stats", "--session", "tttt", "--type", "reply"])?;
    check_eq(
        &replies
            .iter()
            .all(|line| line.get("empty_thinking_count") == Some(&Value::Null)),
        &true,
        "no empty count without thinking",
    )?;
    Ok(())
}

#[test]
fn sessions_count_the_thinking_a_search_matches() -> TestResult {
    let history = history_with_thoughts(&"a1B2".repeat(5))?;
    let found = records(
        &history,
        &[
            "sessions",
            "--session",
            "tttt",
            "--grep",
            "password|Trying",
            "--type",
            "thinking",
        ],
    )?;
    let [ref session] = found[..] else {
        return Err(format!("want one session, got {found:?}").into());
    };
    check_eq(
        &session.get("match_counts"),
        &Some(&json!({"thinking": 1_i32})),
        "matches",
    )?;
    check_eq(
        &session.pointer("/first_match/type"),
        &Some(&json!("thinking")),
        "first match",
    )?;
    Ok(())
}

#[test]
fn a_call_carries_when_its_result_came_and_how_long_it_took() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write("-Users-alice-shop/wwww.jsonl", fixture_time()?, &TIMED)?;
    let calls = records(
        &history,
        &[
            "records",
            "--session",
            "wwww",
            "--type",
            "call",
            "--tz",
            "Asia/Tokyo",
            "--fields",
            "tool_use_id,result_at,duration_ms",
        ],
    )?;
    check_eq(
        &calls,
        &vec![
            json!({
                "tool_use_id": "t-w1",
                "result_at": "2026-10-15T09:01:32.5+09:00",
                "duration_ms": 90_500_u64,
            }),
            json!({
                "tool_use_id": "t-w2",
                "result_at": null,
                "duration_ms": null,
            }),
        ],
        "the answer took 90.5 s; the command has no result",
    )?;
    Ok(())
}

#[test]
fn a_call_carries_a_result_written_on_a_line_before_it() -> TestResult {
    let history = History::new("kinds/root")?;
    history.write(
        "-Users-alice-shop/rfrf.jsonl",
        fixture_time()?,
        &RESULT_FIRST,
    )?;
    let calls = records(
        &history,
        &[
            "records",
            "--session",
            "rfrf",
            "--type",
            "call",
            "--fields",
            "result,duration_ms",
        ],
    )?;
    check_eq(
        &calls,
        &vec![json!({
            "result": {"status": "ok", "denial": null, "text": "the file"},
            "duration_ms": 19_u64,
        })],
        "the result and the time it took",
    )?;
    Ok(())
}
