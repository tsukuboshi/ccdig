//! Tests for `stats`: the records `records` would list, grouped by the
//! `--by` keys and counted.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, fixture_time, json_lines};
use crate::testing::{TestResult, check_eq};

/// The first session: a plan the user turns down, then one they take.
const FIRST: &str = "pppp1111-1111-4111-8111-111111111111";

/// The second session: a plan taken at once, then a command, a day later.
const SECOND: &str = "pppp2222-2222-4222-8222-222222222222";

/// The history with the two plan sessions added.
fn plans() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        &format!("-Users-alice-plans/{FIRST}.jsonl"),
        fixture_time()?,
        &[
            &format!(
                r#"{{"type":"user","uuid":"p-1","sessionId":"{FIRST}","timestamp":"2026-10-15T00:00:00Z","gitBranch":"main","message":{{"role":"user","content":"plan the cart"}}}}"#
            ),
            &format!(
                r#"{{"type":"assistant","uuid":"p-2","sessionId":"{FIRST}","timestamp":"2026-10-15T00:00:10Z","gitBranch":"main","attributionSkill":"acme-plan","message":{{"id":"msg_p1","model":"opus","content":[{{"type":"text","text":"Here is the plan."}},{{"type":"tool_use","id":"x-1","name":"ExitPlanMode","input":{{"plan":"A"}}}}],"usage":{{"input_tokens":10,"output_tokens":100,"cache_read_input_tokens":1000,"cache_creation_input_tokens":0}}}}}}"#
            ),
            &format!(
                r#"{{"type":"user","uuid":"p-3","sessionId":"{FIRST}","timestamp":"2026-10-15T00:01:00Z","gitBranch":"main","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"x-1","is_error":true,"content":"rejected"}}]}}}}"#
            ),
            &format!(
                r#"{{"type":"assistant","uuid":"p-4","sessionId":"{FIRST}","timestamp":"2026-10-15T00:02:00Z","gitBranch":"main","message":{{"id":"msg_p2","model":"opus","content":[{{"type":"tool_use","id":"x-2","name":"ExitPlanMode","input":{{"plan":"B"}}}}],"usage":{{"input_tokens":1,"output_tokens":50,"cache_read_input_tokens":500,"cache_creation_input_tokens":0}}}}}}"#
            ),
            &format!(
                r#"{{"type":"user","uuid":"p-5","sessionId":"{FIRST}","timestamp":"2026-10-15T00:03:00Z","gitBranch":"main","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"x-2","content":"approved"}}]}}}}"#
            ),
        ],
    )?;
    history.write(
        &format!("-Users-alice-plans/{SECOND}.jsonl"),
        fixture_time()?,
        &[
            &format!(
                r#"{{"type":"user","uuid":"q-1","sessionId":"{SECOND}","timestamp":"2026-10-16T00:00:00Z","gitBranch":"dev","message":{{"role":"user","content":"ship it"}}}}"#
            ),
            &format!(
                r#"{{"type":"assistant","uuid":"q-2","sessionId":"{SECOND}","timestamp":"2026-10-16T00:00:10Z","gitBranch":"dev","message":{{"id":"msg_p3","model":"haiku","content":[{{"type":"tool_use","id":"x-3","name":"ExitPlanMode","input":{{"plan":"C"}}}}],"usage":{{"input_tokens":1,"output_tokens":30,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}}}}"#
            ),
            &format!(
                r#"{{"type":"user","uuid":"q-3","sessionId":"{SECOND}","timestamp":"2026-10-16T00:01:00Z","gitBranch":"dev","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"x-3","content":"approved"}}]}}}}"#
            ),
            &format!(
                r#"{{"type":"assistant","uuid":"q-4","sessionId":"{SECOND}","timestamp":"2026-10-16T00:02:00Z","gitBranch":"dev","message":{{"id":"msg_p4","model":"haiku","content":[{{"type":"tool_use","id":"x-4","name":"Bash","input":{{"command":"ls"}}}}],"usage":{{"input_tokens":1,"output_tokens":7,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}}}}"#
            ),
            &format!(
                r#"{{"type":"user","uuid":"q-5","sessionId":"{SECOND}","timestamp":"2026-10-16T00:03:00Z","gitBranch":"dev","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"x-4","content":"a b"}}]}}}}"#
            ),
        ],
    )?;
    Ok(history)
}

/// The lines `stats` prints for the two plan sessions with `args`.
fn stats(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut full = vec!["stats", "--session", FIRST, "--session", SECOND];
    full.extend_from_slice(args);
    json_lines(history.run_week(&full))
}

/// The values of `keys` of each line, to compare a few keys of every line.
fn pick(lines: &[Value], keys: &[&str]) -> Vec<Value> {
    lines
        .iter()
        .map(|line| {
            Value::Array(
                keys.iter()
                    .map(|key| line.get(*key).cloned().unwrap_or_default())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn by_session_finds_the_sessions_with_two_plans_or_more() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--by",
            "session",
            "--type",
            "call",
            "--tool",
            "ExitPlanMode",
            "--min-count",
            "2",
        ],
    )?;
    check_eq(
        &got,
        &vec![json!({
            "session": FIRST,
            "session_title": null,
            "project": "-Users-alice-plans",
            "file": format!("$ROOT/-Users-alice-plans/{FIRST}.jsonl"),
            "count": 2_u64,
            "chars": 24_u64,
            "session_count": 1_u64,
            "week_count": 1_u64,
            "first_at": "2026-10-15T09:00:10+09:00",
            "last_at": "2026-10-15T09:02:00+09:00",
            "empty_thinking_count": null,
            "usage": {"input": 11_u64, "output": 150_u64, "cache_read": 1500_u64, "cache_creation": 0_u64},
            "call_durations_ms": {"count": 2_u64, "median": 50_000_u64, "p90": 60_000_u64, "p95": 60_000_u64, "max": 60_000_u64},
        })],
        "the calls carry the tokens once the replies are left out",
    )?;
    Ok(())
}

#[test]
fn by_tool_counts_the_calls_and_their_size_without_usage() -> TestResult {
    let history = plans()?;
    let got = stats(&history, &["--by", "tool", "--type", "call"])?;
    check_eq(
        &pick(&got, &["tool", "count", "chars", "session_count", "usage"]),
        &vec![
            json!(["ExitPlanMode", 3_u64, 36_u64, 2_u64, null]),
            json!(["Bash", 1_u64, 16_u64, 1_u64, null]),
        ],
        "input as compact JSON",
    )?;
    Ok(())
}

#[test]
fn by_type_counts_every_kind_given() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &["--by", "type", "--type", "prompt,reply,call,result"],
    )?;
    check_eq(
        &pick(&got, &["type", "count", "chars"]),
        &vec![
            json!(["call", 4_u64, 52_u64]),
            // The two plans approved are prompts too.
            json!(["prompt", 4_u64, 36_u64]),
            json!(["result", 4_u64, 27_u64]),
            json!(["reply", 1_u64, 17_u64]),
        ],
        "the most first, then by name",
    )?;
    Ok(())
}

#[test]
fn by_model_adds_up_each_response_once() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--by",
            "model",
            "--type",
            "reply,call",
            "--sort",
            "output-tokens",
        ],
    )?;
    check_eq(
        &pick(&got, &["model", "count", "usage"]),
        &vec![
            json!(["opus", 3_u64, {"input": 11_u64, "output": 150_u64, "cache_read": 1500_u64, "cache_creation": 0_u64}]),
            json!(["haiku", 2_u64, {"input": 2_u64, "output": 37_u64, "cache_read": 0_u64, "cache_creation": 0_u64}]),
        ],
        "a reply and a call of one response count its tokens once",
    )?;
    Ok(())
}

#[test]
fn by_grep_counts_each_pattern_in_one_read() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--type",
            "prompt",
            "--kind",
            "text",
            "--igrep",
            "PLAN",
            "--grep",
            "ship|cart",
            "--grep",
            "!nothing",
            "--by",
            "grep",
        ],
    )?;
    check_eq(
        &got,
        &vec![
            json!({
                "grep": "ship|cart",
                "count": 2_u64,
                "chars": 20_u64,
                "session_count": 2_u64,
                "week_count": 1_u64,
                "first_at": "2026-10-15T09:00:00+09:00",
                "last_at": "2026-10-16T09:00:00+09:00",
                "empty_thinking_count": null,
                "usage": null,
                "call_durations_ms": null,
            }),
            json!({
                "grep": "PLAN",
                "count": 1_u64,
                "chars": 13_u64,
                "session_count": 1_u64,
                "week_count": 1_u64,
                "first_at": "2026-10-15T09:00:00+09:00",
                "last_at": "2026-10-15T09:00:00+09:00",
                "empty_thinking_count": null,
                "usage": null,
                "call_durations_ms": null,
            }),
        ],
        "a prompt both patterns match is in both lines, and prompts carry no usage",
    )?;
    Ok(())
}

#[test]
fn by_grep_counts_a_pattern_given_twice_to_one_flag_once() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--type",
            "prompt",
            "--kind",
            "text",
            "--grep",
            "cart",
            "--grep",
            "cart",
            "--grep",
            "!nothing",
            "--by",
            "grep",
            "--fields",
            "grep,count",
        ],
    )?;
    check_eq(
        &got,
        &vec![json!({"grep": "cart", "count": 1_u64})],
        "one group, the prompt counted once",
    )?;
    Ok(())
}

#[test]
fn stats_keeps_what_needs_no_tokens_without_a_type_that_carries_them() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--type", "prompt", "--kind", "text", "--fields", "!usage", "--sort", "chars", "--by",
            "session",
        ],
    )?;
    check_eq(&got.len(), &2, "--fields !usage and --sort chars are fine")?;
    Ok(())
}

#[test]
fn by_week_writes_its_monday_and_sunday() -> TestResult {
    let history = plans()?;
    let got = stats(&history, &["--by", "week", "--type", "prompt"])?;
    check_eq(
        &got.first()
            .and_then(Value::as_object)
            .map(|keys| keys.keys().cloned().collect::<Vec<_>>()),
        &Some(
            [
                "week",
                "week_start",
                "week_end",
                "count",
                "empty_thinking_count",
                "chars",
                "session_count",
                "week_count",
                "first_at",
                "last_at",
                "usage",
                "call_durations_ms",
            ]
            .map(str::to_owned)
            .to_vec(),
        ),
        "no weeks, no usage",
    )?;
    check_eq(
        &pick(&got, &["week", "week_start", "week_end"]),
        &vec![json!(["2026-W42", "2026-10-12", "2026-10-18"])],
        "Monday to Sunday",
    )?;
    Ok(())
}

#[test]
fn by_week_counts_the_plans_turned_down() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--by",
            "week",
            "--type",
            "result",
            "--tool",
            "ExitPlanMode",
            "--status",
            "error",
        ],
    )?;
    check_eq(
        &pick(&got, &["week", "count"]),
        &vec![json!(["2026-W42", 1_u64])],
        "one plan turned down in the week",
    )?;
    Ok(())
}

#[test]
fn without_by_the_default_types_are_one_line() -> TestResult {
    let history = plans()?;
    let got = stats(&history, &[])?;
    check_eq(
        &pick(&got, &["count", "session_count", "first_at", "last_at"]),
        &vec![json!([
            5_u64,
            2_u64,
            "2026-10-15T09:00:00+09:00",
            "2026-10-16T09:01:00+09:00"
        ])],
        "prompts, the approvals among them, and replies, as records lists them",
    )?;
    Ok(())
}

#[test]
fn by_takes_keys_separated_by_commas_or_repeated_and_limit_cuts_groups() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &[
            "--by",
            "branch,day",
            "--by",
            "branch",
            "--type",
            "call",
            "--sort",
            "key",
            "--limit",
            "1",
        ],
    )?;
    check_eq(
        &pick(&got, &["branch", "day", "count"]),
        &vec![json!(["dev", "2026-10-16", 2_u64])],
        "each key once, the first group by key",
    )?;
    check_eq(
        &got.first()
            .and_then(Value::as_object)
            .map(|keys| keys.keys().take(2).cloned().collect::<Vec<_>>()),
        &Some(vec!["branch".to_owned(), "day".to_owned()]),
        "the keys first, in the order given",
    )?;
    Ok(())
}

#[test]
fn fields_picks_the_keys_of_a_line() -> TestResult {
    let history = plans()?;
    let got = stats(
        &history,
        &["--by", "tool", "--type", "call", "--fields", "tool,count"],
    )?;
    check_eq(
        &got,
        &vec![
            json!({"tool": "ExitPlanMode", "count": 3_u64}),
            json!({"tool": "Bash", "count": 1_u64}),
        ],
        "only the keys named",
    )?;
    Ok(())
}

#[test]
fn markdown_is_a_table() -> TestResult {
    let history = plans()?;
    let ran = history.run_week(&[
        "stats",
        "--session",
        FIRST,
        "--by",
        "tool",
        "--type",
        "call",
        "--format",
        "md",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.out.lines().collect::<Vec<_>>(),
        &vec![
            "# Stats",
            "",
            "- Groups: 1",
            "- Chars: the characters of the text, and of a call's input as compact JSON, after masking",
            "",
            "| Tool | Count | Chars | Session count | Week count | First at | Last at | Median ms | P90 ms | P95 ms | Max ms |",
            "| --- | ---: | ---: | ---: | ---: | --- | --- | ---: | ---: | ---: | ---: |",
            "| `ExitPlanMode` | 2 | 24 | 1 | 1 | 2026-10-15 09:00 JST | 2026-10-15 09:02 JST | 50000 | 60000 | 60000 | 60000 |",
        ],
        "the usage columns, null on every line, are left out",
    )?;
    let page = history
        .run_week(&[
            "stats",
            "--session",
            FIRST,
            "--by",
            "tool",
            "--type",
            "call",
            "--format",
            "html",
        ])
        .out;
    check_eq(
        &page.contains("Cache read"),
        &false,
        "no usage columns on the page",
    )?;
    check_eq(
        &page.contains("input as compact JSON, after masking"),
        &true,
        "the page says what Chars counts",
    )?;
    Ok(())
}

#[test]
fn stats_rejects_what_would_change_what_it_counts() -> TestResult {
    let history = plans()?;
    for (args, message) in [
        (
            &["--by", "tool", "--sort", "output-tokens"][..],
            "ccdig: --sort output-tokens cannot be used with --by tool, which leaves usage null",
        ),
        (
            &["--by", "week,type", "--sort", "cache-read-tokens"][..],
            "ccdig: --sort cache-read-tokens cannot be used with --by type, which leaves usage null",
        ),
        (
            &["--by", "subagent", "--type", "call"][..],
            "ccdig: --by subagent needs --subagents",
        ),
        (
            &["--by", "grep"][..],
            "ccdig: --by grep needs --grep or --igrep with a pattern that does not start with !",
        ),
        (
            &["--by", "grep", "--grep", "!plan"][..],
            "ccdig: --by grep needs --grep or --igrep with a pattern that does not start with !",
        ),
        (
            &["--by", "grep", "--igrep", "plan", "--sort", "output-tokens"][..],
            "ccdig: --sort output-tokens cannot be used with --by grep, which leaves usage null",
        ),
        (
            &["--by", "grep", "--grep", "plan", "--igrep", "plan"][..],
            "ccdig: --grep and --igrep are both given plan, which --by grep would write as one group; give it to one of them",
        ),
        (
            &["--type", "prompt", "--final", "true"][..],
            "ccdig: --final needs --type reply",
        ),
        (
            &["--type", "prompt,result", "--sort", "output-tokens"][..],
            "ccdig: --sort output-tokens needs --type reply, call, or thinking",
        ),
        (
            &["--type", "prompt", "--sort", "cache-read-tokens"][..],
            "ccdig: --sort cache-read-tokens needs --type reply, call, or thinking",
        ),
        (
            &["--fields", "text"][..],
            "ccdig: --fields: unknown key \"text\": use ",
        ),
        (
            &["--type", "prompt", "--tool", "Bash"][..],
            "ccdig: --tool needs --type call or result",
        ),
        (
            &["--around-records", "1"][..],
            "ccdig: unexpected argument '--around-records'",
        ),
        (
            &["--around-lines", "1"][..],
            "ccdig: unexpected argument '--around-lines'",
        ),
        (
            &["--message-chars", "1"][..],
            "ccdig: unexpected argument '--message-chars'",
        ),
        (
            &["--tool-chars", "1"][..],
            "ccdig: unexpected argument '--tool-chars'",
        ),
    ] {
        let mut full = vec!["stats"];
        full.extend_from_slice(args);
        let ran = history.run_week(&full);
        check_eq(&ran.code, &2, &format!("{args:?}"))?;
        check_eq(
            &ran.err.starts_with(message),
            &true,
            &format!("{args:?}: {}", ran.err),
        )?;
        check_eq(&ran.out, &String::new(), "nothing on stdout")?;
    }
    Ok(())
}

#[test]
fn mask_values_mask_the_skill_that_skill_still_matches_unmasked() -> TestResult {
    let history = plans()?;
    for command in ["stats", "records"] {
        let mut args = vec![command, "--session", FIRST, "--type", "reply,call"];
        args.extend([
            "--skill",
            "acme-plan",
            "--mask-values",
            r#"{"org": ["acme-plan"]}"#,
        ]);
        if command == "stats" {
            args.extend(["--by", "skill"]);
        }
        let lines = json_lines(history.run_week(&args))?;
        check_eq(
            &pick(&lines, &["skill"]),
            &vec![json!(["\u{FF3B}org1\u{FF3D}"]); if command == "stats" { 1 } else { 2 }],
            command,
        )?;
    }
    Ok(())
}

#[test]
fn by_subagent_with_subagents_names_each_sub_agent() -> TestResult {
    let history = plans()?;
    history.write(
        &format!("-Users-alice-plans/{FIRST}/subagents/agent-x.jsonl"),
        fixture_time()?,
        &[&format!(
            r#"{{"type":"assistant","uuid":"r-1","sessionId":"{FIRST}","timestamp":"2026-10-15T00:05:00Z","message":{{"id":"msg_r1","content":[{{"type":"tool_use","id":"x-9","name":"Read","input":{{}}}}]}}}}"#
        )],
    )?;
    let got = stats(
        &history,
        &[
            "--by",
            "subagent",
            "--type",
            "call",
            "--subagents",
            "--sort",
            "key",
        ],
    )?;
    check_eq(
        &pick(&got, &["subagent", "count"]),
        &vec![json!(["agent-x", 1_u64]), json!([null, 4_u64])],
        "the session's own calls have no sub-agent",
    )?;
    Ok(())
}

#[test]
fn by_subagent_type_counts_each_kind_of_sub_agent() -> TestResult {
    let history = plans()?;
    let call = |id: &str| {
        format!(
            r#"{{"type":"assistant","uuid":"{id}-1","sessionId":"{FIRST}","timestamp":"2026-10-15T00:05:00Z","message":{{"id":"msg_{id}","content":[{{"type":"tool_use","id":"{id}-9","name":"Read","input":{{}}}}]}}}}"#
        )
    };
    let dir = format!("-Users-alice-plans/{FIRST}/subagents");
    for agent in ["agent-x", "agent-y", "agent-z"] {
        history.write(
            &format!("{dir}/{agent}.jsonl"),
            fixture_time()?,
            &[&call(agent)],
        )?;
    }
    // agent-z has no meta file, so its kind is not known.
    for (agent, kind) in [("agent-x", "Explore"), ("agent-y", "Explore")] {
        history.write(
            &format!("{dir}/{agent}.meta.json"),
            fixture_time()?,
            &[&format!(
                r#"{{"agentType":"{kind}","description":"Look around","toolUseId":"toolu_{agent}"}}"#
            )],
        )?;
    }
    let args = |by: &'static str| ["--by", by, "--type", "call", "--subagents", "--sort", "key"];
    check_eq(
        &pick(
            &stats(&history, &args("subagent_type"))?,
            &["subagent_type", "count"],
        ),
        &vec![json!(["Explore", 2_u64]), json!([null, 5_u64])],
        "--by subagent_type",
    )?;
    check_eq(
        &pick(
            &stats(&history, &args("subagent_type,subagent"))?,
            &["subagent_type", "subagent", "count"],
        ),
        &vec![
            json!(["Explore", "agent-x", 1_u64]),
            json!(["Explore", "agent-y", 1_u64]),
            json!([null, "agent-z", 1_u64]),
            json!([null, null, 4_u64]),
        ],
        "a sub-agent of no known kind and the session's own calls apart",
    )?;
    let without = history.run_week(&["stats", "--by", "subagent_type"]);
    check_eq(&without.code, &2, "without --subagents")?;
    check_eq(
        without.err.as_str(),
        "ccdig: --by subagent_type needs --subagents\n",
        "without --subagents",
    )?;
    Ok(())
}

#[test]
fn by_tool_spreads_the_time_each_call_took_to_its_result() -> TestResult {
    let history = plans()?;
    let got = stats(&history, &["--by", "tool", "--type", "call"])?;
    check_eq(
        &pick(&got, &["tool", "call_durations_ms"]),
        &vec![
            json!([
                "ExitPlanMode",
                {"count": 3_u64, "median": 50_000_u64, "p90": 60_000_u64, "p95": 60_000_u64, "max": 60_000_u64}
            ]),
            json!([
                "Bash",
                {"count": 1_u64, "median": 60_000_u64, "p90": 60_000_u64, "p95": 60_000_u64, "max": 60_000_u64}
            ]),
        ],
        "nearest-rank percentiles of 50 s, 50 s, and 60 s",
    )?;
    let prompts = stats(&history, &["--by", "session", "--type", "prompt"])?;
    check_eq(
        &prompts
            .iter()
            .all(|line| line.get("call_durations_ms") == Some(&Value::Null)),
        &true,
        "no duration without calls",
    )?;
    Ok(())
}

#[test]
fn by_command_groups_the_bash_calls_by_the_head_of_their_command() -> TestResult {
    let history = plans()?;
    let got = stats(&history, &["--by", "command", "--type", "call"])?;
    check_eq(
        &pick(&got, &["command", "count", "usage"]),
        &vec![json!([null, 3_u64, null]), json!(["ls", 1_u64, null])],
        "the calls of other tools have no command",
    )?;
    check_eq(
        &history
            .run_week(&["stats", "--by", "command", "--type", "prompt"])
            .err
            .as_str(),
        &"ccdig: --by command needs --type call\n",
        "only calls have a command",
    )?;
    Ok(())
}

/// A history with a session `tttt` of two turns: the first has a reply
/// before its last, the second only its last.
fn turns() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let prompt = |uuid: &str, at: &str, text: &str| {
        format!(
            r#"{{"type":"user","uuid":"{uuid}","sessionId":"tttt","timestamp":"{at}","message":{{"role":"user","content":"{text}"}}}}"#
        )
    };
    let reply = |uuid: &str, at: &str, text: &str| {
        format!(
            r#"{{"type":"assistant","uuid":"{uuid}","sessionId":"tttt","timestamp":"{at}","message":{{"content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
    };
    history.write(
        "-Users-alice-blog/tttt.jsonl",
        fixture_time()?,
        &[
            &prompt("t-1", "2026-10-15T00:00:00Z", "first"),
            &reply("t-2", "2026-10-15T00:00:10Z", "a"),
            &reply("t-3", "2026-10-15T00:00:20Z", "bb"),
            &prompt("t-4", "2026-10-15T00:01:00Z", "second"),
            &reply("t-5", "2026-10-15T00:01:10Z", "ccc"),
        ],
    )?;
    Ok(history)
}

#[test]
fn final_and_turn_count_what_records_lists_with_them() -> TestResult {
    let history = turns()?;
    for (args, want) in [
        (
            &["--type", "reply", "--final", "true"][..],
            json!([2_u64, 5_u64]),
        ),
        (
            &["--type", "reply", "--final", "false"][..],
            json!([1_u64, 1_u64]),
        ),
        (
            &["--type", "prompt,reply", "--turn", "2"][..],
            json!([2_u64, 9_u64]),
        ),
        (
            &["--type", "prompt,reply", "--turn", "!1", "--final", "true"][..],
            json!([2_u64, 9_u64]),
        ),
    ] {
        let mut full = vec!["stats", "--session", "tttt", "--fields", "count,chars"];
        full.extend_from_slice(args);
        let lines = json_lines(history.run_week(&full))?;
        let got = pick(&lines, &["count", "chars"]);
        check_eq(&got, &vec![want], &format!("{args:?}"))?;
        let mut listed = vec!["records", "--session", "tttt"];
        listed.extend_from_slice(args);
        let records = json_lines(history.run_week(&listed))?;
        check_eq(
            &json!(records.len()),
            got.first()
                .and_then(|pair| pair.get(0))
                .unwrap_or(&Value::Null),
            &format!("records {args:?}"),
        )?;
    }
    Ok(())
}
