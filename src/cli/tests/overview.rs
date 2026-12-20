//! Tests for what `sessions` tells of each session at a glance: the first
//! prompt and the models that answered.

use core::error::Error;

use serde_json::Value;

use super::{History, fixture_time, the_session};
use crate::testing::{TestResult, check_eq};

#[test]
fn models_lists_each_model_that_answered_once_in_the_order_it_first_answered() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/oooo.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"o-1","sessionId":"oooo","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"count the posts"}}"#,
            r#"{"type":"assistant","uuid":"o-2","sessionId":"oooo","timestamp":"2026-10-15T00:00:10Z","message":{"id":"msg_1","model":"claude-haiku-5-5","content":[{"type":"text","text":"Counting."}],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
            r#"{"type":"assistant","uuid":"o-3","sessionId":"oooo","timestamp":"2026-10-15T00:00:11Z","message":{"id":"msg_1","model":"claude-haiku-5-5","content":[{"type":"tool_use","id":"toolu_o1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
            r#"{"type":"assistant","uuid":"o-4","sessionId":"oooo","timestamp":"2026-10-15T00:00:20Z","message":{"id":"msg_2","model":"claude-fable-5-2","content":[{"type":"text","text":"Three."}],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
            r#"{"type":"assistant","uuid":"o-5","sessionId":"oooo","timestamp":"2026-10-15T00:00:30Z","message":{"id":"msg_3","model":"claude-haiku-5-5","content":[{"type":"text","text":"Done."}],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
        ],
    )?;
    let session = the_session(&history, "oooo", &[])?;
    check_eq(
        &session.get("models"),
        &Some(&serde_json::json!(["claude-haiku-5-5", "claude-fable-5-2"])),
        &session.to_string(),
    )?;
    Ok(())
}

#[test]
fn a_session_without_a_reply_has_no_models() -> TestResult {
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
        &session.get("models"),
        &Some(&serde_json::json!([])),
        &session.to_string(),
    )?;
    Ok(())
}

/// Adds session `ffff` to `history`, whose prompts are `prompts` in order,
/// a minute apart.
fn with_prompts(history: &History, prompts: &[&str]) -> Result<(), Box<dyn Error>> {
    let lines: Vec<String> = prompts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            serde_json::json!({
                "type": "user",
                "uuid": format!("f-{index}"),
                "sessionId": "ffff",
                "timestamp": format!("2026-10-15T00:0{index}:00Z"),
                "message": {"role": "user", "content": text},
            })
            .to_string()
        })
        .collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/ffff.jsonl", fixture_time()?, &refs)?;
    Ok(())
}

#[test]
fn first_prompt_is_the_first_selected_prompt_on_one_line() -> TestResult {
    let history = History::new("root")?;
    with_prompts(&history, &["fix the login\npage, please", "and the tests"])?;
    let session = the_session(&history, "ffff", &[])?;
    check_eq(
        &session.get("first_prompt"),
        &Some(&Value::from("fix the login page, please")),
        &session.to_string(),
    )?;
    let later = the_session(&history, "ffff", &["--grep", "!login"])?;
    check_eq(
        &later.get("first_prompt"),
        &Some(&Value::from("and the tests")),
        &format!("a pattern with a leading ! leaves out the first: {later}"),
    )?;
    Ok(())
}

#[test]
fn first_prompt_is_masked_and_cut_to_200_characters() -> TestResult {
    let history = History::new("root")?;
    let key_id = format!("AKIA{}", "Q".repeat(16));
    let long = format!("rotate {key_id} {}", "x".repeat(300));
    with_prompts(&history, &[&long])?;
    let session = the_session(&history, "ffff", &[])?;
    let first = session
        .get("first_prompt")
        .and_then(Value::as_str)
        .unwrap_or_default();
    check_eq(&first.contains(&key_id), &false, first)?;
    check_eq(&first.starts_with("rotate ***REDACTED*** x"), &true, first)?;
    check_eq(&first.ends_with(" more characters)"), &true, first)?;
    check_eq(
        &first
            .split('\u{2026}')
            .next()
            .map(|kept| kept.chars().count()),
        &Some(200),
        first,
    )?;
    Ok(())
}

#[test]
fn first_prompt_folds_each_paste_so_the_words_typed_after_it_show() -> TestResult {
    let history = History::new("root")?;
    let pasted = format!("line one\n{}\n", "x".repeat(300));
    let prompt = format!(
        "```\n<pasted_content id=\"49b5\">\n{pasted}</pasted_content id=\"49b5\">\n```\nmake a plan from this feedback"
    );
    with_prompts(&history, &[&prompt])?;
    let session = the_session(&history, "ffff", &[])?;
    check_eq(
        &session.get("first_prompt"),
        &Some(&Value::from(
            "``` [pasted 309 chars: line one\u{2026}] ``` make a plan from this feedback",
        )),
        &session.to_string(),
    )?;
    let kept = the_session(&history, "ffff", &["--keep-pastes"])?;
    let first = kept
        .get("first_prompt")
        .and_then(Value::as_str)
        .unwrap_or_default();
    check_eq(
        &first.starts_with("``` <pasted_content id=\"49b5\"> line one x"),
        &true,
        first,
    )?;
    check_eq(&first.contains("make a plan"), &false, first)?;
    let help = history.run(&["sessions", "-h"]).out;
    check_eq(&help.contains("--keep-pastes "), &true, &help)?;
    let table = history
        .run(&[
            "sessions",
            "--session",
            "ffff",
            "--format",
            "md",
            "--fields",
            "first_prompt",
            "--lang",
            "ja",
        ])
        .out;
    check_eq(
        &table.contains("\\`\\`\\` \\[\u{8cbc}\u{308a}\u{4ed8}\u{3051} 309 \u{6587}\u{5b57}: line one\u{2026}\\] \\`\\`\\` make a plan from this feedback"),
        &true,
        &table,
    )?;
    Ok(())
}

#[test]
fn models_leave_out_the_replies_claude_code_wrote_itself() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/ssss.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"s-1","sessionId":"ssss","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"count the posts"}}"#,
            r#"{"type":"assistant","uuid":"s-2","sessionId":"ssss","timestamp":"2026-10-15T00:00:10Z","message":{"id":"msg_1","model":"<synthetic>","content":[{"type":"text","text":"API Error: overloaded"}],"usage":{"input_tokens":0,"output_tokens":0}}}"#,
            r#"{"type":"assistant","uuid":"s-3","sessionId":"ssss","timestamp":"2026-10-15T00:00:20Z","message":{"id":"msg_2","model":"claude-fable-5-2","content":[{"type":"text","text":"Three."}],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
        ],
    )?;
    let session = the_session(&history, "ssss", &[])?;
    check_eq(
        &session.get("models"),
        &Some(&serde_json::json!(["claude-fable-5-2"])),
        &session.to_string(),
    )?;
    Ok(())
}

#[test]
fn models_are_masked_as_the_model_of_a_record_is_and_counted() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/kkkk.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"k-1","sessionId":"kkkk","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"count the posts"}}"#,
            r#"{"type":"assistant","uuid":"k-2","sessionId":"kkkk","timestamp":"2026-10-15T00:00:10Z","message":{"id":"msg_1","model":"acme-proxy-model","content":[{"type":"text","text":"Three."}],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
        ],
    )?;
    let values = ["--mask-values", r#"{"org": ["acme"]}"#];
    let session = the_session(&history, "kkkk", &values)?;
    let models = session
        .get("models")
        .map_or_else(String::new, Value::to_string);
    check_eq(&models.contains("acme"), &false, &models)?;
    let mut args = vec!["sessions", "--session", "kkkk", "--mask-report", "text"];
    args.extend_from_slice(&values);
    let ran = history.run_week(&args);
    check_eq(
        &ran.err.contains("1 by values/org"),
        &true,
        &format!("the report counts the model: {}", ran.err),
    )?;
    Ok(())
}

/// Adds session `tttt` to `history`, with a prompt, a title line of each
/// of `titles` in order, and a prompt after them.
fn with_titles(history: &History, titles: &[&str]) -> Result<(), Box<dyn Error>> {
    let mut lines = vec![
        r#"{"type":"user","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"start"}}"#.to_owned(),
    ];
    lines.extend(titles.iter().map(|title| {
        serde_json::json!({"type": "ai-title", "sessionId": "tttt", "aiTitle": title}).to_string()
    }));
    lines.push(
        r#"{"type":"user","uuid":"t-2","sessionId":"tttt","timestamp":"2026-10-15T00:01:00Z","message":{"role":"user","content":"go on"}}"#.to_owned(),
    );
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/tttt.jsonl", fixture_time()?, &refs)?;
    Ok(())
}

#[test]
fn session_titles_lists_every_title_once_each_time_it_changes() -> TestResult {
    let history = History::new("root")?;
    with_titles(
        &history,
        &[
            "Plan the move",
            "Plan the move",
            "Move the blog",
            "Plan the move",
        ],
    )?;
    let session = the_session(&history, "tttt", &[])?;
    check_eq(
        &session.get("session_titles"),
        &Some(&serde_json::json!([
            "Plan the move",
            "Move the blog",
            "Plan the move"
        ])),
        &session.to_string(),
    )?;
    // The last title, as the records name it.
    check_eq(
        &session.get("session_title"),
        &Some(&serde_json::json!("Plan the move")),
        &session.to_string(),
    )?;
    Ok(())
}

#[test]
fn the_title_column_shows_the_first_and_the_last_title_even_when_named() -> TestResult {
    let history = History::new("root")?;
    with_titles(
        &history,
        &["Plan the move", "Fix the links", "Move the blog"],
    )?;
    let table = |fields: &[&str]| {
        let mut args = vec!["sessions", "--session", "tttt", "--format", "md"];
        args.extend_from_slice(fields);
        history.run_week(&args).out
    };
    let default = table(&[]);
    check_eq(
        &default.contains(" | Plan the move \u{2192} Move the blog |"),
        &true,
        &default,
    )?;
    // --fields picks the columns, not what is in them.
    let named = table(&["--fields", "session,session_titles"]);
    check_eq(
        &named.contains(" | Plan the move \u{2192} Move the blog |"),
        &true,
        &named,
    )?;
    let one = History::new("root")?;
    with_titles(&one, &["Plan the move", "Plan the move"])?;
    let same = one
        .run_week(&["sessions", "--session", "tttt", "--format", "md"])
        .out;
    check_eq(&same.contains(" | Plan the move |"), &true, &same)?;
    check_eq(&same.contains('\u{2192}'), &false, &same)?;
    Ok(())
}

#[test]
fn the_mask_report_counts_each_title_of_a_session_once() -> TestResult {
    let history = History::new("root")?;
    let key = format!("AKIA{}", "Q".repeat(16));
    let lines = [
        r#"{"type":"user","uuid":"k-1","sessionId":"kkkk","timestamp":"2026-10-13T00:00:00Z","message":{"role":"user","content":"rotate it"}}"#.to_owned(),
        serde_json::json!({"type": "ai-title", "sessionId": "kkkk", "aiTitle": format!("Rotate {key} key")}).to_string(),
        r#"{"type":"user","uuid":"k-2","sessionId":"kkkk","timestamp":"2026-10-13T12:00:00Z","message":{"role":"user","content":"go on"}}"#.to_owned(),
        serde_json::json!({"type": "ai-title", "sessionId": "kkkk", "aiTitle": "Plain title"}).to_string(),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/kkkk.jsonl", fixture_time()?, &refs)?;
    for since in ["2026-10-13", "2026-10-13T06:00"] {
        let ran = history.run(&[
            "sessions",
            "--session",
            "kkkk",
            "--since",
            since,
            "--until",
            "2026-10-19",
            "--tz",
            "UTC",
            "--mask-report",
            "json",
        ]);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(ran.err.as_str(), "{\"masked\":{\"aws-key-id\":1}}\n", since)?;
    }
    Ok(())
}

#[test]
fn session_titles_is_empty_without_a_title() -> TestResult {
    let history = History::new("root")?;
    with_titles(&history, &[])?;
    let session = the_session(&history, "tttt", &[])?;
    check_eq(
        &session.get("session_titles"),
        &Some(&serde_json::json!([])),
        &session.to_string(),
    )?;
    Ok(())
}

#[test]
fn a_copy_lists_its_own_titles_and_not_those_it_inherits() -> TestResult {
    let history = History::new("root")?;
    let prompt = |uuid: &str, session: &str, at: &str| {
        serde_json::json!({"type": "user", "uuid": uuid, "sessionId": session, "timestamp": at, "message": {"role": "user", "content": format!("prompt {uuid}")}}).to_string()
    };
    let title = |session: &str, text: &str| {
        serde_json::json!({"type": "ai-title", "sessionId": session, "aiTitle": text}).to_string()
    };
    let original = vec![
        prompt("o-1", "kkkk", "2026-10-13T01:00:00Z"),
        title("kkkk", "A"),
        prompt("o-2", "kkkk", "2026-10-13T02:00:00Z"),
        title("kkkk", "B"),
    ];
    let mut titled = original.clone();
    titled.extend([
        prompt("c-1", "mmmm", "2026-10-13T03:00:00Z"),
        title("mmmm", "C"),
    ]);
    let mut untitled = original.clone();
    untitled.push(prompt("d-1", "nnnn", "2026-10-13T04:00:00Z"));
    for (file, lines) in [("kkkk", &original), ("mmmm", &titled), ("nnnn", &untitled)] {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        history.write(
            &format!("-Users-alice-blog/{file}.jsonl"),
            fixture_time()?,
            &refs,
        )?;
    }
    let ran = history.run_week(&[
        "sessions",
        "--project",
        "blog",
        "--fields",
        "session,session_titles",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    let rows: Vec<Value> = ran
        .out
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<_, _>>()?;
    let listed: Vec<(Option<&Value>, Option<&Value>)> = rows
        .iter()
        .filter(|row| {
            row.get("session")
                .and_then(Value::as_str)
                .is_some_and(|id| id.len() == 4 && id != "aaaa")
        })
        .map(|row| (row.get("session"), row.get("session_titles")))
        .collect();
    check_eq(
        &listed,
        &vec![
            (
                Some(&serde_json::json!("nnnn")),
                Some(&serde_json::json!(["B"])),
            ),
            (
                Some(&serde_json::json!("mmmm")),
                Some(&serde_json::json!(["C"])),
            ),
            (
                Some(&serde_json::json!("kkkk")),
                Some(&serde_json::json!(["A", "B"])),
            ),
        ],
        &ran.out,
    )?;
    Ok(())
}
