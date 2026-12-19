//! Tests for the shell commands the user typed with `!`, which are prompts
//! of kind bash, against synthetic history.

use core::error::Error;

use serde_json::Value;

use super::{History, fixture_time, json_lines, strings};
use crate::testing::{TestResult, check_eq};

/// A session where the user asks for a deploy, runs a command with `!`
/// that writes to both outputs, runs another that writes nothing, and
/// thanks the assistant.
const LINES: [&str; 6] = [
    r#"{"type":"user","uuid":"s-1","sessionId":"ssss","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"deploy please"}}"#,
    r#"{"type":"assistant","uuid":"s-2","parentUuid":"s-1","sessionId":"ssss","timestamp":"2026-10-15T00:00:01Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Push it yourself."}]}}"#,
    r#"{"type":"user","uuid":"s-3","parentUuid":"s-2","sessionId":"ssss","timestamp":"2026-10-15T00:00:02Z","message":{"role":"user","content":"<bash-input>git push</bash-input>"}}"#,
    r#"{"type":"user","uuid":"s-4","parentUuid":"s-3","sessionId":"ssss","timestamp":"2026-10-15T00:00:03Z","message":{"role":"user","content":"<bash-stdout>To origin\n * main -&gt; main</bash-stdout><bash-stderr>warning: &lt;slow&gt;</bash-stderr>"}}"#,
    r#"{"type":"user","uuid":"s-5","parentUuid":"s-4","sessionId":"ssss","timestamp":"2026-10-15T00:00:04Z","message":{"role":"user","content":"<bash-input>true</bash-input>"}}"#,
    r#"{"type":"user","uuid":"s-6","parentUuid":"s-5","sessionId":"ssss","timestamp":"2026-10-15T00:00:05Z","message":{"role":"user","content":"thanks"}}"#,
];

/// A history with the session `ssss` holding `LINES`.
fn history() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write("-Users-alice-shell/ssss.jsonl", fixture_time()?, &LINES)?;
    Ok(history)
}

#[test]
fn a_command_typed_with_a_bang_is_a_bash_prompt_with_its_output() -> TestResult {
    let history = history()?;
    let prompts = json_lines(history.run(&["records", "--session", "ssss", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "kind"),
        &vec!["text", "bash", "bash", "text"],
        "kinds",
    )?;
    check_eq(
        &strings(&prompts, "text"),
        &vec!["deploy please", "!git push", "!true", "thanks"],
        "texts",
    )?;
    check_eq(
        &strings(&prompts, "bash_output"),
        &vec![
            "<missing>",
            "To origin\n * main -> main\nwarning: <slow>",
            "<missing>",
            "<missing>",
        ],
        "outputs",
    )?;
    let turns: Vec<Option<u64>> = prompts
        .iter()
        .map(|prompt| prompt.get("turn").and_then(Value::as_u64))
        .collect();
    check_eq(&turns, &vec![Some(1), Some(2), Some(3), Some(4)], "turns")?;
    Ok(())
}

#[test]
fn the_output_is_masked_cut_by_tool_chars_and_can_be_left_out() -> TestResult {
    let history = history()?;
    let masked = json_lines(history.run(&[
        "records",
        "--session",
        "ssss",
        "--kind",
        "bash",
        "--mask-values",
        r#"{"remote": ["origin"]}"#,
    ]))?;
    check_eq(
        &strings(&masked, "bash_output").first().copied(),
        &Some("To \u{FF3B}remote1\u{FF3D}\n * main -> main\nwarning: <slow>"),
        "masked",
    )?;
    check_eq(
        &masked
            .first()
            .and_then(|prompt| prompt.get("redacted"))
            .and_then(Value::as_bool),
        &Some(true),
        "redacted",
    )?;
    let cut = json_lines(history.run(&[
        "records",
        "--session",
        "ssss",
        "--kind",
        "bash",
        "--tool-chars",
        "9",
    ]))?;
    check_eq(
        &strings(&cut, "bash_output").first().copied(),
        &Some("To origin\u{2026} (32 more characters, next: 10-18)"),
        "cut",
    )?;
    let left_out = json_lines(history.run(&[
        "records",
        "--session",
        "ssss",
        "--kind",
        "bash",
        "--fields",
        "!bash_output",
    ]))?;
    check_eq(
        &left_out
            .iter()
            .any(|prompt| prompt.get("bash_output").is_some()),
        &false,
        "left out",
    )?;
    Ok(())
}

#[test]
fn markdown_html_and_the_digest_show_a_command_as_a_prompt() -> TestResult {
    let history = history()?;
    let md = history
        .run(&["records", "--session", "ssss", "--format", "md"])
        .out;
    check_eq(&md.matches(" - Prompt - `ssss`\n").count(), &4, &md)?;
    check_eq(
        &md.contains(
            "```text\n!git push\n```\n\n- Output\n\n```text\nTo origin\n * main -> main\nwarning: <slow>\n```\n",
        ),
        &true,
        &md,
    )?;
    let html = history
        .run(&["records", "--session", "ssss", "--format", "html"])
        .out;
    check_eq(
        &html.contains(
            "<details class=\"output\">\n<summary>Output</summary>\n<pre>\nTo origin\n * main -&gt; main\nwarning: &lt;slow&gt;</pre>\n</details>",
        ),
        &true,
        &html,
    )?;
    let digest = history.run(&["digest", "--session", "ssss"]).out;
    check_eq(&digest.contains("- `!git push`\n"), &true, &digest)?;
    Ok(())
}

#[test]
fn a_command_keeps_its_characters_and_can_be_superseded() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-shell/tttt.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:00Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Ready."}]}}"#,
            r#"{"type":"user","uuid":"t-2","parentUuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"<bash-input>echo '&amp;' && ls > out</bash-input>"}}"#,
            r#"{"type":"user","uuid":"t-3","parentUuid":"t-2","sessionId":"tttt","timestamp":"2026-10-15T00:00:02Z","message":{"role":"user","content":"<bash-stdout>partial"}}"#,
            r#"{"type":"user","uuid":"t-4","parentUuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:03Z","message":{"role":"user","content":"never mind"}}"#,
        ],
    )?;
    let prompts = json_lines(history.run(&["records", "--session", "tttt", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "text"),
        &vec!["!echo '&amp;' && ls > out", "never mind"],
        "texts",
    )?;
    check_eq(
        &strings(&prompts, "bash_output"),
        &vec!["partial", "<missing>"],
        "outputs",
    )?;
    let superseded: Vec<Option<bool>> = prompts
        .iter()
        .map(|prompt| prompt.get("superseded").and_then(Value::as_bool))
        .collect();
    check_eq(&superseded, &vec![Some(true), Some(false)], "superseded")?;
    Ok(())
}
