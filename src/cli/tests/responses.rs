//! Tests for what the user answered through a dialog, a question's answers
//! and a plan approved or turned down, which are prompts too, against
//! synthetic history.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, fixture_time, json_lines, strings};
use crate::testing::{TestResult, check_eq};

/// The lines of a session where the user answers two questions in both of
/// the texts Claude Code writes, approves a plan in both, turns a plan and
/// a question down without a comment, and a tool runs.
const LINES: [&str; 14] = [
    r#"{"type":"assistant","uuid":"r-1","sessionId":"rrrr","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-q1","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
    r#"{"type":"user","uuid":"r-2","sessionId":"rrrr","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-q1","content":"Your questions have been answered: \"Which branch?\"=\"main\", \"How many commits?\"=\"one\". You can now continue with these answers in mind."}]}}"#,
    r#"{"type":"assistant","uuid":"r-3","sessionId":"rrrr","timestamp":"2026-10-15T00:01:00Z","message":{"content":[{"type":"tool_use","id":"t-q2","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
    r#"{"type":"user","uuid":"r-4","sessionId":"rrrr","timestamp":"2026-10-15T00:01:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-q2","content":"The user answered: \"Which name?\"=\"ccdig\". Read the answers carefully \u2014 they may request clarification, changes, or that you not proceed \u2014 and follow what they actually say."}]}}"#,
    r#"{"type":"assistant","uuid":"r-5","sessionId":"rrrr","timestamp":"2026-10-15T00:02:00Z","message":{"content":[{"type":"tool_use","id":"t-p1","name":"ExitPlanMode","input":{"plan":"Plan"}}]}}"#,
    r#"{"type":"user","uuid":"r-6","sessionId":"rrrr","timestamp":"2026-10-15T00:02:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-p1","is_error":true,"content":"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed."}]},"toolDenialKind":"user-rejected"}"#,
    r#"{"type":"assistant","uuid":"r-7","sessionId":"rrrr","timestamp":"2026-10-15T00:03:00Z","message":{"content":[{"type":"tool_use","id":"t-p2","name":"ExitPlanMode","input":{"plan":"Plan"}}]}}"#,
    r#"{"type":"user","uuid":"r-8","sessionId":"rrrr","timestamp":"2026-10-15T00:03:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-p2","content":"User has approved your plan. You can now start coding.\n\nApproved Plan:\nPlan"}]}}"#,
    r#"{"type":"assistant","uuid":"r-9","sessionId":"rrrr","timestamp":"2026-10-15T00:04:00Z","message":{"content":[{"type":"tool_use","id":"t-p3","name":"ExitPlanMode","input":{}}]}}"#,
    r#"{"type":"user","uuid":"r-10","sessionId":"rrrr","timestamp":"2026-10-15T00:04:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-p3","content":"User has approved exiting plan mode. You can now proceed."}]}}"#,
    r#"{"type":"assistant","uuid":"r-11","sessionId":"rrrr","timestamp":"2026-10-15T00:05:00Z","message":{"content":[{"type":"tool_use","id":"t-q3","name":"AskUserQuestion","input":{"questions":[]}},{"type":"tool_use","id":"t-b1","name":"Bash","input":{"command":"ls"}}]}}"#,
    r#"{"type":"user","uuid":"r-12","sessionId":"rrrr","timestamp":"2026-10-15T00:05:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-q3","is_error":true,"content":"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed."}]},"toolDenialKind":"user-rejected"}"#,
    r#"{"type":"user","uuid":"r-13","sessionId":"rrrr","timestamp":"2026-10-15T00:05:20Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-b1","content":"Cargo.toml"}]}}"#,
    r#"{"type":"user","uuid":"r-14","sessionId":"rrrr","timestamp":"2026-10-15T00:06:00Z","message":{"role":"user","content":"thanks"}}"#,
];

/// A session where the user approves one plan as Claude wrote it and one
/// they edited, with the result texts Claude Code writes.
const PLANS: [&str; 4] = [
    r##"{"type":"assistant","uuid":"x-1","sessionId":"xxxx","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-x1","name":"ExitPlanMode","input":{"plan":"# Plan\n\n- step one\n- step two\n"}}]}}"##,
    r#"{"type":"user","uuid":"x-2","sessionId":"xxxx","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-x1","content":"User has approved your plan. You can now start coding.\n\nYour plan has been saved to: /p.md\nYou can refer back to it if needed during implementation.\n\n## Approved Plan:\n# Plan\n\n- step one\n- step two\n"}]}}"#,
    r##"{"type":"assistant","uuid":"x-3","sessionId":"xxxx","timestamp":"2026-10-15T00:01:00Z","message":{"content":[{"type":"tool_use","id":"t-x2","name":"ExitPlanMode","input":{"plan":"# Plan\n\n- step one\n"}}]}}"##,
    r#"{"type":"user","uuid":"x-4","sessionId":"xxxx","timestamp":"2026-10-15T00:01:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-x2","content":"User has approved your plan. You can now start coding.\n\n## Approved Plan (edited by user):\n# Plan\n\n- step one, edited\n"}]}}"#,
];

/// A session where Claude Code asks two questions, one of them with
/// several options to pick and the other with a preview for each option,
/// and the user picks one of each, with a note on the first; then asks one where the user types an
/// answer of their own; then one in a version that records no answers
/// apart from its text; and the user types a prompt.
const ASKED: [&str; 7] = [
    r#"{"type":"assistant","uuid":"o-1","sessionId":"oooo","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-o1","name":"AskUserQuestion","input":{"questions":[{"question":"Which branch?","header":"Branch","multiSelect":false,"options":[{"label":"main (Recommended)","description":"The default branch","preview":"git switch main"},{"label":"develop","description":"The branch for the next release","preview":"git switch develop"}]},{"question":"Which parts?","header":"Parts","multiSelect":true,"options":[{"label":"docs","description":"README"},{"label":"code"},{"label":"tests","description":"Unit tests"}]}]}}]}}"#,
    r#"{"type":"user","uuid":"o-2","sessionId":"oooo","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-o1","content":"Your questions have been answered: \"Which branch?\"=\"main (Recommended)\" selected preview:\ngit switch main user notes: keep it short, \"Which parts?\"=\"docs, tests\". You can now continue with these answers in mind."}]},"toolUseResult":{"questions":[],"answers":{"Which branch?":"main (Recommended)","Which parts?":"docs, tests"},"annotations":{"Which branch?":{"preview":"git switch main","notes":"keep it short"}}}}"#,
    r#"{"type":"assistant","uuid":"o-3","sessionId":"oooo","timestamp":"2026-10-15T00:01:00Z","message":{"content":[{"type":"tool_use","id":"t-o2","name":"AskUserQuestion","input":{"questions":[{"question":"Which name?","header":"Name","multiSelect":false,"options":[{"label":"main","description":"Short"},{"label":"dig"}]}]}}]}}"#,
    r#"{"type":"user","uuid":"o-4","sessionId":"oooo","timestamp":"2026-10-15T00:01:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-o2","content":"The user answered: \"Which name?\"=\"main, please\". Read the answers carefully"}]},"toolUseResult":{"questions":[],"answers":{"Which name?":"main, please"},"annotations":{}}}"#,
    r#"{"type":"assistant","uuid":"o-5","sessionId":"oooo","timestamp":"2026-10-15T00:02:00Z","message":{"content":[{"type":"tool_use","id":"t-o3","name":"AskUserQuestion","input":{"questions":[{"question":"Which tag?","header":"Tag","multiSelect":false,"options":[{"label":"v1"},{"label":"v2"}]}]}}]}}"#,
    r#"{"type":"user","uuid":"o-6","sessionId":"oooo","timestamp":"2026-10-15T00:02:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-o3","content":"Your questions have been answered: \"Which tag?\"=\"v1\". You can now continue with these answers in mind."}]},"toolUseResult":"an old text"}"#,
    r#"{"type":"user","uuid":"o-7","sessionId":"oooo","timestamp":"2026-10-15T00:03:00Z","message":{"role":"user","content":"thanks"}}"#,
];

/// A history with the session `jjjj`, where the user turns a plan down
/// with a comment, another without, and a command with a comment.
fn history_with_comments() -> Result<History, Box<dyn Error>> {
    let said = r"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). To tell you how to proceed, the user said:\nOne PR, please.";
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/jjjj.jsonl",
        fixture_time()?,
        &[
            r##"{"type":"assistant","uuid":"j-1","sessionId":"jjjj","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-j1","name":"ExitPlanMode","input":{"plan":"# First\n"}}]}}"##,
            &format!(
                r#"{{"type":"user","uuid":"j-2","sessionId":"jjjj","timestamp":"2026-10-15T00:00:10Z","toolDenialKind":"user-rejected","userFeedback":"One PR, please.","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t-j1","is_error":true,"content":"{said}"}}]}}}}"#
            ),
            r##"{"type":"assistant","uuid":"j-3","sessionId":"jjjj","timestamp":"2026-10-15T00:01:00Z","message":{"content":[{"type":"tool_use","id":"t-j2","name":"ExitPlanMode","input":{"plan":"# Second"}}]}}"##,
            r#"{"type":"user","uuid":"j-4","sessionId":"jjjj","timestamp":"2026-10-15T00:01:10Z","toolDenialKind":"user-rejected","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-j2","is_error":true,"content":"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed."}]}}"#,
            r#"{"type":"assistant","uuid":"j-5","sessionId":"jjjj","timestamp":"2026-10-15T00:02:00Z","message":{"content":[{"type":"tool_use","id":"t-j3","name":"Bash","input":{"command":"ls"}}]}}"#,
            &format!(
                r#"{{"type":"user","uuid":"j-6","sessionId":"jjjj","timestamp":"2026-10-15T00:02:10Z","toolDenialKind":"user-rejected","userFeedback":"One PR, please.","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t-j3","is_error":true,"content":"{said}"}}]}}}}"#
            ),
        ],
    )?;
    Ok(history)
}

/// The `approved` key of each of `records`.
fn approved(records: &[Value]) -> Vec<Option<bool>> {
    records
        .iter()
        .map(|record| record.get("approved").and_then(Value::as_bool))
        .collect()
}

/// A history with the session `oooo` holding `ASKED`.
fn asked() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/oooo.jsonl", fixture_time()?, &ASKED)?;
    Ok(history)
}

/// A history with the session `rrrr` holding `LINES`.
fn history() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/rrrr.jsonl", fixture_time()?, &LINES)?;
    Ok(history)
}

#[test]
fn answers_and_plan_approvals_and_rejections_are_prompts() -> TestResult {
    let history = history()?;
    let prompts = json_lines(history.run(&["records", "--session", "rrrr", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "kind"),
        &vec!["answer", "answer", "plan", "plan", "plan", "text"],
        "kinds",
    )?;
    check_eq(
        &strings(&prompts, "text"),
        &vec![
            r#""Which branch?"="main", "How many commits?"="one""#,
            r#""Which name?"="ccdig""#,
            "The user doesn't want to proceed with this tool use.",
            "User has approved your plan.",
            "User has approved exiting plan mode.",
            "thanks",
        ],
        "texts",
    )?;
    Ok(())
}

#[test]
fn sessions_and_the_digest_count_the_answers_as_prompts() -> TestResult {
    let history = history()?;
    let sessions: Vec<Value> = json_lines(history.run(&["sessions", "--session", "rrrr"]))?;
    check_eq(
        &sessions
            .first()
            .and_then(|session| session.get("prompt_count"))
            .and_then(Value::as_u64),
        &Some(6),
        "prompt count",
    )?;
    let digest = history.run(&["digest", "--session", "rrrr"]).out;
    check_eq(
        &digest.contains("- (answer) `\"Which name?\"=\"ccdig\"`\n"),
        &true,
        &digest,
    )?;
    check_eq(
        &digest.contains("- (plan) `User has approved your plan.`\n"),
        &true,
        &digest,
    )?;
    let md = history
        .run(&[
            "records",
            "--session",
            "rrrr",
            "--type",
            "prompt",
            "--format",
            "md",
        ])
        .out;
    check_eq(&md.matches(" - Answer - `rrrr`\n").count(), &2, &md)?;
    check_eq(&md.matches(" - Plan").count(), &3, &md)?;
    check_eq(&md.matches(" - Rejection").count(), &0, &md)?;
    Ok(())
}

#[test]
fn the_digest_drops_previews_and_folds_pastes_that_the_records_keep() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/pppp.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"p-1","sessionId":"pppp","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"see <pasted_content id=\"a1\">\npasted words\n</pasted_content id=\"a1\"> here"}}"#,
            r#"{"type":"assistant","uuid":"p-2","sessionId":"pppp","timestamp":"2026-10-15T00:01:00Z","message":{"content":[{"type":"tool_use","id":"t-v1","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
            r#"{"type":"user","uuid":"p-3","sessionId":"pppp","timestamp":"2026-10-15T00:01:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-v1","content":"Your questions have been answered: \"Which install?\"=\"cargo\" selected preview:\ncargo install ccdig, then run it, \"Which scope?\"=\"digest\". You can now continue with these answers in mind."}]}}"#,
        ],
    )?;
    let digest = history.run(&["digest", "--session", "pppp"]).out;
    check_eq(
        &digest.contains("- `see [pasted 12 chars: pasted words] here`\n"),
        &true,
        &digest,
    )?;
    check_eq(
        &digest
            .contains("- (answer) `\"Which install?\"=\"cargo\", \"Which scope?\"=\"digest\"`\n"),
        &true,
        &digest,
    )?;
    let prompts = json_lines(history.run(&["records", "--session", "pppp", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "text"),
        &vec![
            "see <pasted_content id=\"a1\">\npasted words\n</pasted_content id=\"a1\"> here",
            "\"Which install?\"=\"cargo\" selected preview:\ncargo install ccdig, then run it, \"Which scope?\"=\"digest\"",
        ],
        "texts",
    )?;
    Ok(())
}

#[test]
fn answers_in_a_text_claude_code_has_not_written_are_kept_whole() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/ssss.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"s-1","sessionId":"ssss","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-s1","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
            r#"{"type":"user","uuid":"s-2","sessionId":"ssss","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-s1","content":"  Picked: main  "}]}}"#,
        ],
    )?;
    let prompts = json_lines(history.run(&["records", "--session", "ssss", "--type", "prompt"]))?;
    check_eq(&strings(&prompts, "text"), &vec!["Picked: main"], "texts")?;
    check_eq(&strings(&prompts, "kind"), &vec!["answer"], "kinds")?;
    Ok(())
}

#[test]
fn an_answer_beside_a_comment_on_another_call_is_a_prompt_too() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/pppp.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"p-1","sessionId":"pppp","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-a","name":"Bash","input":{"command":"rm -r build"}},{"type":"tool_use","id":"t-q","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
            r#"{"type":"user","uuid":"p-2","sessionId":"pppp","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-a","is_error":true,"content":"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). To tell you how to proceed, the user said:\nkeep the build"},{"type":"tool_result","tool_use_id":"t-q","content":"Your questions have been answered: \"Which?\"=\"this\". You can now continue with these answers in mind."}]}}"#,
        ],
    )?;
    let prompts = json_lines(history.run(&["records", "--session", "pppp", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "kind"),
        &vec!["rejection", "answer"],
        "kinds",
    )?;
    check_eq(
        &strings(&prompts, "text"),
        &vec!["keep the build", r#""Which?"="this""#],
        "texts",
    )?;
    Ok(())
}

#[test]
fn kind_picks_the_prompts_by_how_they_were_typed() -> TestResult {
    let history = history()?;
    for (args, want) in [
        (&["--kind", "plan"][..], vec!["plan", "plan", "plan"]),
        (
            &["--kind", "answer", "--kind", "plan"][..],
            vec!["answer", "answer", "plan", "plan", "plan"],
        ),
        (&["--kind", "!plan"][..], vec!["answer", "answer", "text"]),
        // Without --type, --kind picks prompts alone.
        (
            &["--kind", "text", "--type", "prompt,reply"][..],
            vec!["text"],
        ),
    ] {
        let mut full = vec!["records", "--session", "rrrr"];
        full.extend_from_slice(args);
        check_eq(
            &strings(&json_lines(history.run(&full))?, "kind"),
            &want,
            &args.join(" "),
        )?;
    }
    let all = json_lines(history.run(&["records", "--session", "rrrr", "--kind", "text"]))?;
    check_eq(
        &strings(&all, "type"),
        &vec!["prompt"],
        "the type --kind picks",
    )?;
    Ok(())
}

#[test]
fn stats_and_the_digest_take_kind_too() -> TestResult {
    let history = history()?;
    let groups = json_lines(history.run(&[
        "stats",
        "--session",
        "rrrr",
        "--kind",
        "!answer",
        "--by",
        "kind",
    ]))?;
    check_eq(&strings(&groups, "kind"), &vec!["plan", "text"], "stats")?;
    let digest = history.run(&["digest", "--session", "rrrr", "--kind", "plan"]);
    check_eq(&digest.code, &0, &digest.err)?;
    check_eq(
        &(digest.out.contains("(plan)") && !digest.out.contains("thanks")),
        &true,
        &digest.out,
    )?;
    Ok(())
}

#[test]
fn kind_without_prompts_is_an_error() -> TestResult {
    let history = history()?;
    let ran = history.run(&["records", "--type", "reply", "--kind", "text"]);
    check_eq(
        &ran.err.as_str(),
        &"ccdig: --kind needs --type prompt\n",
        "records",
    )?;
    Ok(())
}

#[test]
fn an_approved_plan_shows_once_unless_the_user_edited_it() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let same = "User has approved your plan. You can now start coding.\n\nYour plan has been saved to: /p.md\nYou can refer back to it if needed during implementation.\n\n## Approved Plan:\n(the plan in the call's input)";
    let edited = "User has approved your plan. You can now start coding.\n\n## Approved Plan (edited by user):\n# Plan\n\n- step one, edited\n";
    let results = json_lines(history.run(&["records", "--session", "xxxx", "--type", "result"]))?;
    check_eq(&strings(&results, "text"), &vec![same, edited], "results")?;
    let calls = json_lines(history.run(&["records", "--session", "xxxx", "--type", "call"]))?;
    let carried: Vec<&str> = calls
        .iter()
        .filter_map(|call| call.pointer("/result/text").and_then(Value::as_str))
        .collect();
    check_eq(&carried, &vec![same, edited], "calls")?;
    Ok(())
}

#[test]
fn an_approval_is_a_plan_with_the_plan_the_user_approved() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let prompts = json_lines(history.run(&["records", "--session", "xxxx", "--type", "prompt"]))?;
    check_eq(&strings(&prompts, "kind"), &vec!["plan", "plan"], "kinds")?;
    check_eq(
        &approved(&prompts),
        &vec![Some(true), Some(true)],
        "approved",
    )?;
    check_eq(
        &strings(&prompts, "plan"),
        &vec![
            "# Plan\n\n- step one\n- step two",
            "# Plan\n\n- step one, edited",
        ],
        "plans",
    )?;
    Ok(())
}

#[test]
fn markdown_shows_the_plan_under_an_approval_unless_left_out() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let md = history
        .run(&["records", "--session", "xxxx", "--format", "md"])
        .out;
    check_eq(
        &md.contains(
            "  - [ ] Reject\n\n- Plan\n\n```text\n# Plan\n\n- step one\n- step two\n```\n",
        ),
        &true,
        &md,
    )?;
    let left_out = history
        .run(&[
            "records",
            "--session",
            "xxxx",
            "--format",
            "md",
            "--fields",
            "!plan",
        ])
        .out;
    check_eq(&left_out.contains("\n- Plan\n"), &false, &left_out)?;
    Ok(())
}

#[test]
fn html_folds_the_plan_under_an_approval() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let html = history
        .run(&["records", "--session", "xxxx", "--format", "html"])
        .out;
    check_eq(
        &html.contains(
            "<details class=\"plan\">\n<summary>Plan</summary>\n<pre>\n# Plan\n\n- step one\n- step two</pre>\n</details>",
        ),
        &true,
        &html,
    )?;
    Ok(())
}

#[test]
fn message_chars_cut_the_plan_as_they_cut_the_text() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let cut = json_lines(history.run(&[
        "records",
        "--session",
        "xxxx",
        "--type",
        "prompt",
        "--message-chars",
        "8",
    ]))?;
    check_eq(
        &strings(&cut, "plan"),
        &vec![
            "# Plan\n\n\u{2026} (21 more characters, next: 9-16)",
            "# Plan\n\n\u{2026} (18 more characters, next: 9-16)",
        ],
        "plans",
    )?;
    Ok(())
}

#[test]
fn an_edited_plan_keeps_a_line_that_reads_like_the_heading() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/eeee.jsonl",
        fixture_time()?,
        &[
            r##"{"type":"assistant","uuid":"e-1","sessionId":"eeee","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-e1","name":"ExitPlanMode","input":{"plan":"# Plan"}}]}}"##,
            r#"{"type":"user","uuid":"e-2","sessionId":"eeee","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-e1","content":"User has approved your plan. You can now start coding.\n\n## Approved Plan (edited by user):\n# Plan\n\n## Approved Plan:\nquoted\n"}]}}"#,
        ],
    )?;
    let prompts = json_lines(history.run(&["records", "--session", "eeee", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "plan"),
        &vec!["# Plan\n\n## Approved Plan:\nquoted"],
        "plans",
    )?;
    Ok(())
}

#[test]
fn the_plan_can_be_left_out_and_is_masked() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let left_out = json_lines(history.run(&[
        "records",
        "--session",
        "xxxx",
        "--type",
        "prompt",
        "--fields",
        "!plan",
    ]))?;
    check_eq(
        &left_out.iter().any(|prompt| prompt.get("plan").is_some()),
        &false,
        "plan left out",
    )?;
    let masked = json_lines(history.run(&[
        "records",
        "--session",
        "xxxx",
        "--type",
        "prompt",
        "--mask-values",
        r#"{"step": ["step two"]}"#,
    ]))?;
    check_eq(
        &strings(&masked, "plan").first().copied(),
        &Some("# Plan\n\n- step one\n- \u{FF3B}step1\u{FF3D}"),
        "masked plan",
    )?;
    check_eq(
        &masked
            .first()
            .and_then(|prompt| prompt.get("redacted"))
            .and_then(Value::as_bool),
        &Some(true),
        "redacted",
    )?;
    Ok(())
}

#[test]
fn a_plan_turned_down_is_a_plan_with_or_without_a_comment() -> TestResult {
    let history = history_with_comments()?;
    let prompts = json_lines(history.run(&["records", "--session", "jjjj", "--type", "prompt"]))?;
    check_eq(
        &strings(&prompts, "kind"),
        &vec!["plan", "plan", "rejection"],
        "kinds",
    )?;
    check_eq(
        &strings(&prompts, "text"),
        &vec![
            "One PR, please.",
            "The user doesn't want to proceed with this tool use.",
            "One PR, please.",
        ],
        "texts",
    )?;
    check_eq(
        &approved(&prompts),
        // The last is a prompt typed after the plan, which has no approval.
        &vec![Some(false), Some(false), None],
        "approved",
    )?;
    check_eq(
        &strings(&prompts, "plan"),
        &vec!["# First", "# Second", "<missing>"],
        "plans",
    )?;
    Ok(())
}

#[test]
fn markdown_shows_a_plan_in_a_call_s_input_as_text() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let md = history
        .run(&[
            "records",
            "--session",
            "xxxx",
            "--type",
            "call",
            "--format",
            "md",
        ])
        .out;
    check_eq(
        &md.contains(
            "- Tool: `ExitPlanMode`\n- `input.plan`\n\n```text\n# Plan\n\n- step one\n- step two\n```\n",
        ),
        &true,
        &md,
    )?;
    check_eq(&md.contains("\\n"), &false, &md)?;
    Ok(())
}

#[test]
fn the_digest_shows_the_first_line_of_the_reply_each_prompt_follows() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/dddd.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"d-1","sessionId":"dddd","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"pick some"}}"#,
            r#"{"type":"assistant","uuid":"d-2","sessionId":"dddd","timestamp":"2026-10-15T00:00:01Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Thinking"}]}}"#,
            r#"{"type":"assistant","uuid":"d-3","sessionId":"dddd","timestamp":"2026-10-15T00:00:02Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"\n\nHere are six for AKIAIOSFODNN7EXAMPLE:\n- one\n- two"}]}}"#,
            r#"{"type":"user","uuid":"d-4","sessionId":"dddd","timestamp":"2026-10-15T00:00:03Z","message":{"role":"user","content":"four of them"}}"#,
            r#"{"type":"assistant","uuid":"d-5","sessionId":"dddd","timestamp":"2026-10-15T00:00:04Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Let me ask."},{"type":"tool_use","id":"t-d1","name":"AskUserQuestion","input":{"questions":[]}}]}}"#,
            r#"{"type":"user","uuid":"d-6","sessionId":"dddd","timestamp":"2026-10-15T00:00:05Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-d1","content":"Your questions have been answered: \"Which?\"=\"one\". You can now continue with these answers in mind."}]}}"#,
            r#"{"type":"assistant","uuid":"d-7","sessionId":"dddd","timestamp":"2026-10-15T00:00:06Z","message":{"model":"<synthetic>","content":[{"type":"text","text":"No response requested."}]}}"#,
            r#"{"type":"user","uuid":"d-8","sessionId":"dddd","timestamp":"2026-10-15T00:00:07Z","message":{"role":"user","content":"thanks"}}"#,
        ],
    )?;
    let digest = history.run(&["digest", "--session", "dddd"]);
    check_eq(&digest.code, &0, &digest.err)?;
    let lines: Vec<&str> = digest.out.lines().skip(1).collect();
    check_eq(
        &lines,
        &vec![
            "- `pick some`",
            "- `four of them`",
            "  - previous reply: `Here are six for ***REDACTED***:`",
            "- (answer) `\"Which?\"=\"one\"`",
            "  - previous reply: `Let me ask.`",
            "- `thanks`",
        ],
        &digest.out,
    )?;
    Ok(())
}

#[test]
fn the_reply_a_prompt_follows_is_the_one_on_its_branch_and_not_a_sub_agent_s() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/qqqq.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"q-1","sessionId":"qqqq","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"first"}}"#,
            r#"{"type":"assistant","uuid":"q-2","parentUuid":"q-1","sessionId":"qqqq","timestamp":"2026-10-15T00:00:01Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Reply one"}]}}"#,
            r#"{"type":"user","uuid":"q-3","parentUuid":"q-2","sessionId":"qqqq","timestamp":"2026-10-15T00:00:02Z","message":{"role":"user","content":"second"}}"#,
            r#"{"type":"assistant","uuid":"q-4","parentUuid":"q-3","sessionId":"qqqq","timestamp":"2026-10-15T00:00:03Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"Reply two"}]}}"#,
            r#"{"type":"assistant","uuid":"q-5","parentUuid":"q-4","isSidechain":true,"sessionId":"qqqq","timestamp":"2026-10-15T00:00:04Z","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"A sub-agent's words"}]}}"#,
            r#"{"type":"user","uuid":"q-6","parentUuid":"q-4","sessionId":"qqqq","timestamp":"2026-10-15T00:00:05Z","message":{"role":"user","content":"third"}}"#,
            r#"{"type":"user","uuid":"q-7","parentUuid":"q-2","sessionId":"qqqq","timestamp":"2026-10-15T00:00:06Z","message":{"role":"user","content":"second, again"}}"#,
        ],
    )?;
    // The prompt sent again is kept, to show the reply each follows.
    let digest = history.run(&["digest", "--session", "qqqq", "--superseded", "any"]);
    check_eq(&digest.code, &0, &digest.err)?;
    let lines: Vec<&str> = digest.out.lines().skip(1).collect();
    check_eq(
        &lines,
        &vec![
            "- `first`",
            "- `second`",
            "  - previous reply: `Reply one`",
            "- `third`",
            "  - previous reply: `Reply two`",
            "- `second, again`",
            "  - previous reply: `Reply one`",
        ],
        &digest.out,
    )?;
    Ok(())
}

#[test]
fn an_answer_lists_the_options_offered_and_which_the_user_picked() -> TestResult {
    let history = asked()?;
    let prompts = json_lines(history.run(&["records", "--session", "oooo", "--type", "prompt"]))?;
    let options: Vec<Value> = prompts
        .iter()
        .map(|prompt| prompt.get("questions").cloned().unwrap_or_default())
        .collect();
    check_eq(
        &options,
        &vec![
            serde_json::json!([
                {
                    "question": "Which branch?",
                    "options": [
                        {"label": "main (Recommended)", "description": "The default branch", "preview": "git switch main", "picked": true},
                        {"label": "develop", "description": "The branch for the next release", "preview": "git switch develop", "picked": false},
                    ],
                    "typed": "",
                    "notes": "keep it short",
                },
                {
                    "question": "Which parts?",
                    "options": [
                        {"label": "docs", "description": "README", "preview": "", "picked": true},
                        {"label": "code", "description": "", "preview": "", "picked": false},
                        {"label": "tests", "description": "Unit tests", "preview": "", "picked": true},
                    ],
                    "typed": "",
                    "notes": "",
                },
            ]),
            serde_json::json!([
                {
                    "question": "Which name?",
                    "options": [
                        {"label": "main", "description": "Short", "preview": "", "picked": false},
                        {"label": "dig", "description": "", "preview": "", "picked": false},
                    ],
                    "typed": "main, please",
                    "notes": "",
                },
            ]),
            serde_json::json!([]),
            serde_json::json!([]),
        ],
        "options",
    )?;
    check_eq(
        &strings(&prompts, "kind"),
        &vec!["answer", "answer", "answer", "text"],
        "kinds",
    )?;
    Ok(())
}

#[test]
fn a_plan_shows_as_approve_or_reject_under_a_plan_heading() -> TestResult {
    let history = History::new("root")?;
    history.write("-Users-alice-plan/xxxx.jsonl", fixture_time()?, &PLANS)?;
    let md = history
        .run(&["records", "--session", "xxxx", "--format", "md"])
        .out;
    check_eq(&md.matches(" - Plan - `xxxx`\n").count(), &2, &md)?;
    check_eq(
        &md.matches("- Proceed with this plan?\n  - [x] Approve\n  - [ ] Reject\n")
            .count(),
        &2,
        &md,
    )?;
    check_eq(&md.contains("User has approved your plan."), &false, &md)?;
    let html = history
        .run(&[
            "records",
            "--session",
            "xxxx",
            "--format",
            "html",
            "--lang",
            "ja",
        ])
        .out;
    check_eq(
        &html
            .matches("<strong>\u{627f}\u{8a8d}</strong> <span class=\"badge ok\">\u{9078}\u{629e}</span>")
            .count(),
        &2,
        &html,
    )?;
    let commented = history_with_comments()?
        .run(&["records", "--session", "jjjj", "--format", "md"])
        .out;
    check_eq(
        &(
            commented.matches(" - Plan - `jjjj`\n").count(),
            commented.matches(" - Prompt - `jjjj`\n").count(),
            commented.matches(" - Rejection").count(),
        ),
        &(2, 1, 0),
        &commented,
    )?;
    check_eq(
        &commented.contains("  - [ ] Approve\n  - [x] Reject\n  - [x] Typed: One PR, please.\n"),
        &true,
        &commented,
    )?;
    check_eq(
        &commented.contains("The user doesn't want to proceed"),
        &false,
        &commented,
    )?;
    Ok(())
}

#[test]
fn a_comment_over_several_lines_keeps_its_lines_in_markdown() -> TestResult {
    let said = r"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). To tell you how to proceed, the user said:\nOne PR.\nKeep the tests.";
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/llll.jsonl",
        fixture_time()?,
        &[
            r##"{"type":"assistant","uuid":"l-1","sessionId":"llll","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-l1","name":"ExitPlanMode","input":{"plan":"# Plan"}}]}}"##,
            &format!(
                r#"{{"type":"user","uuid":"l-2","sessionId":"llll","timestamp":"2026-10-15T00:00:10Z","toolDenialKind":"user-rejected","userFeedback":"One PR.\nKeep the tests.","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t-l1","is_error":true,"content":"{said}"}}]}}}}"#
            ),
        ],
    )?;
    let md = history
        .run(&["records", "--session", "llll", "--format", "md"])
        .out;
    check_eq(
        &md.contains("  - [x] Typed:\n\n    ```text\n    One PR.\n    Keep the tests.\n    ```\n"),
        &true,
        &md,
    )?;
    Ok(())
}

#[test]
fn a_comment_stays_out_when_fields_leave_the_text_out() -> TestResult {
    let md = history_with_comments()?
        .run(&[
            "records",
            "--session",
            "jjjj",
            "--format",
            "md",
            "--fields",
            "kind,approved",
        ])
        .out;
    check_eq(
        &(
            md.contains("  - [x] Reject\n"),
            md.contains("One PR, please."),
        ),
        &(true, false),
        &md,
    )?;
    Ok(())
}

#[test]
fn a_question_turned_down_with_a_comment_is_an_answer_with_nothing_picked() -> TestResult {
    let said = r"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). To tell you how to proceed, the user said:\nAsk me later.";
    let history = History::new("root")?;
    history.write(
        "-Users-alice-plan/kkkk.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"k-1","sessionId":"kkkk","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-k1","name":"AskUserQuestion","input":{"questions":[{"question":"Which branch?","header":"Branch","multiSelect":false,"options":[{"label":"main"},{"label":"develop"}]}]}}]}}"#,
            &format!(
                r#"{{"type":"user","uuid":"k-2","sessionId":"kkkk","timestamp":"2026-10-15T00:00:10Z","toolDenialKind":"user-rejected","userFeedback":"Ask me later.","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t-k1","is_error":true,"content":"{said}"}}]}}}}"#
            ),
        ],
    )?;
    let prompts = json_lines(history.run(&["records", "--session", "kkkk", "--type", "prompt"]))?;
    check_eq(&strings(&prompts, "kind"), &vec!["answer"], "kinds")?;
    check_eq(&strings(&prompts, "text"), &vec!["Ask me later."], "texts")?;
    let picked: Vec<Option<&Value>> = prompts
        .iter()
        .map(|prompt| prompt.pointer("/questions/0/options/1/picked"))
        .collect();
    check_eq(&picked, &vec![Some(&Value::Bool(false))], "picked")?;
    let md = history
        .run(&["records", "--session", "kkkk", "--format", "md"])
        .out;
    check_eq(
        &(md.contains(
            "- Which branch?\n  - [ ] main\n  - [ ] develop\n  - [x] Typed: Ask me later.\n",
        ) && !md.contains("```text\nAsk me later.")),
        &true,
        &md,
    )?;
    Ok(())
}

#[test]
fn the_options_can_be_left_out_and_are_masked() -> TestResult {
    let history = asked()?;
    let left_out = json_lines(history.run(&[
        "records",
        "--session",
        "oooo",
        "--type",
        "prompt",
        "--fields",
        "!questions",
    ]))?;
    check_eq(
        &left_out
            .iter()
            .any(|prompt| prompt.get("questions").is_some()),
        &false,
        "options left out",
    )?;
    let masked = json_lines(history.run(&[
        "records",
        "--session",
        "oooo",
        "--kind",
        "answer",
        "--mask-values",
        r#"{"release": ["next release"]}"#,
    ]))?;
    let description = masked
        .first()
        .and_then(|prompt| prompt.pointer("/questions/0/options/1/description"))
        .and_then(Value::as_str);
    check_eq(
        &description,
        &Some("The branch for the \u{FF3B}release1\u{FF3D}"),
        "masked description",
    )?;
    check_eq(
        &masked
            .first()
            .and_then(|prompt| prompt.get("redacted"))
            .and_then(Value::as_bool),
        &Some(true),
        "redacted",
    )?;
    Ok(())
}

#[test]
fn a_search_does_not_match_an_option_the_user_did_not_pick() -> TestResult {
    let history = asked()?;
    let found = json_lines(history.run(&[
        "records",
        "--session",
        "oooo",
        "--type",
        "prompt",
        "--grep",
        "develop",
    ]))?;
    check_eq(&found.len(), &0, "records")?;
    Ok(())
}

#[test]
fn no_preview_keeps_the_labels_of_the_options_chosen_and_drops_their_previews() -> TestResult {
    let history = asked()?;
    let prompts = json_lines(history.run(&[
        "records",
        "--session",
        "oooo",
        "--type",
        "prompt",
        "--kind",
        "answer",
        "--no-preview",
    ]))?;
    let first = prompts.first().ok_or("no answer")?;
    check_eq(
        &first.get("text").and_then(Value::as_str),
        &Some(
            "\"Which branch?\"=\"main (Recommended)\" user notes: keep it short, \"Which parts?\"=\"docs, tests\"",
        ),
        "the text without the preview",
    )?;
    check_eq(
        &first
            .pointer("/questions/0/options")
            .and_then(Value::as_array)
            .map(|choices| {
                choices
                    .iter()
                    .map(|choice| (choice.get("label").cloned(), choice.get("preview").cloned()))
                    .collect::<Vec<_>>()
            }),
        &Some(vec![
            (Some(json!("main (Recommended)")), Some(json!(""))),
            (Some(json!("develop")), Some(json!(""))),
        ]),
        "the labels without the previews",
    )?;
    let page = history
        .run(&[
            "records",
            "--session",
            "oooo",
            "--type",
            "prompt",
            "--kind",
            "answer",
            "--no-preview",
            "--format",
            "md",
        ])
        .out;
    check_eq(&page.contains("git switch"), &false, &page)?;
    check_eq(&page.contains("main (Recommended)"), &true, &page)?;
    Ok(())
}

#[test]
fn no_preview_leaves_the_previews_out_of_the_question_calls_and_results_too() -> TestResult {
    let history = asked()?;
    let records = json_lines(history.run(&[
        "records",
        "--session",
        "oooo",
        "--type",
        "call,result",
        "--tool",
        "AskUserQuestion",
        "--no-preview",
    ]))?;
    let printed = serde_json::to_string(&records)?;
    check_eq(&printed.contains("git switch"), &false, &printed)?;
    check_eq(&printed.contains("selected preview"), &false, &printed)?;
    check_eq(&printed.contains("main (Recommended)"), &true, &printed)?;
    check_eq(&printed.contains("keep it short"), &true, "the notes stay")?;
    Ok(())
}
