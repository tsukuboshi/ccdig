//! Tests for `--around-turns`: the turns next to a turn with a record that
//! matches `--grep`, marked as context.

use core::error::Error;

use serde_json::Value;

use super::{History, fixture_time};
use crate::testing::{TestResult, check_eq};

/// A prompt line of session `session`.
fn prompt(uuid: &str, session: &str, at: &str, text: &str) -> String {
    format!(
        r#"{{"type":"user","uuid":"{uuid}","sessionId":"{session}","timestamp":"{at}","message":{{"role":"user","content":"{text}"}}}}"#
    )
}

/// A reply line of session `session`.
fn reply(uuid: &str, session: &str, at: &str, text: &str) -> String {
    format!(
        r#"{{"type":"assistant","uuid":"{uuid}","sessionId":"{session}","timestamp":"{at}","message":{{"content":[{{"type":"text","text":"{text}"}}]}}}}"#
    )
}

/// A history with a session `aaaa` of five turns: the second mentions the
/// deploy in a reply that is not its last, and the fourth in its last
/// reply.
fn history_with_turns() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let lines = [
        prompt("a-1", "aaaa", "2026-10-15T00:00:00Z", "start"),
        reply("a-2", "aaaa", "2026-10-15T00:00:10Z", "ok"),
        prompt("a-3", "aaaa", "2026-10-15T00:01:00Z", "next"),
        reply("a-4", "aaaa", "2026-10-15T00:01:10Z", "the deploy is near"),
        reply("a-5", "aaaa", "2026-10-15T00:01:20Z", "done here"),
        prompt("a-6", "aaaa", "2026-10-15T00:02:00Z", "and then"),
        reply("a-7", "aaaa", "2026-10-15T00:02:10Z", "fine"),
        prompt("a-8", "aaaa", "2026-10-15T00:03:00Z", "last"),
        reply("a-9", "aaaa", "2026-10-15T00:03:10Z", "deploy shipped"),
        prompt("a-10", "aaaa", "2026-10-15T00:04:00Z", "bye"),
        reply("a-11", "aaaa", "2026-10-15T00:04:10Z", "see you"),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/aaaa.jsonl", fixture_time()?, &refs)?;
    Ok(history)
}

/// Each record's line `uuid` and whether it matched, for `args` in the
/// week of the history.
fn listed(history: &History, args: &[&str]) -> Result<Vec<(String, bool)>, Box<dyn Error>> {
    let ran = history.run_week(args);
    if ran.code != 0 {
        return Err(ran.err.into());
    }
    ran.out
        .lines()
        .map(|line| {
            let record: Value = serde_json::from_str(line)?;
            let uuid = record
                .get("source")
                .and_then(|source| source.get("uuid"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let matched = record
                .get("matched")
                .and_then(Value::as_bool)
                .ok_or("no matched key")?;
            Ok((uuid, matched))
        })
        .collect()
}

/// The pairs `listed` returns, from string slices.
fn pairs(want: &[(&str, bool)]) -> Vec<(String, bool)> {
    want.iter()
        .map(|&(uuid, matched)| (uuid.to_owned(), matched))
        .collect()
}

/// The flags that search session `aaaa` for `pattern`, with `extra` after
/// them.
fn search<'flag>(pattern: &'flag str, extra: &[&'flag str]) -> Vec<&'flag str> {
    let mut args = vec![
        "records",
        "--session",
        "aaaa",
        "--type",
        "prompt,reply",
        "--igrep",
        pattern,
    ];
    args.extend_from_slice(extra);
    args
}

#[test]
fn around_turns_lists_the_turns_of_the_matches_and_those_next_to_them() -> TestResult {
    let history = history_with_turns()?;
    for (pattern, turns, want) in [
        (
            "deploy",
            "0",
            pairs(&[
                ("a-3", false),
                ("a-4", true),
                ("a-5", false),
                ("a-8", false),
                ("a-9", true),
            ]),
        ),
        (
            "shipped",
            "1",
            pairs(&[
                ("a-6", false),
                ("a-7", false),
                ("a-8", false),
                ("a-9", true),
                ("a-10", false),
                ("a-11", false),
            ]),
        ),
    ] {
        check_eq(
            &listed(&history, &search(pattern, &["--around-turns", turns]))?,
            &want,
            &format!("{pattern} {turns}"),
        )?;
    }
    Ok(())
}

#[test]
fn a_match_final_leaves_out_brings_no_turn() -> TestResult {
    let history = history_with_turns()?;
    check_eq(
        &listed(
            &history,
            &search("deploy", &["--around-turns", "0", "--final", "true"]),
        )?,
        &pairs(&[("a-8", false), ("a-9", true)]),
        "--final true",
    )?;
    Ok(())
}

#[test]
fn turn_keeps_only_its_turns_of_those_around_turns_adds() -> TestResult {
    let history = history_with_turns()?;
    check_eq(
        &listed(
            &history,
            &search("deploy", &["--around-turns", "1", "--turn", "4"]),
        )?,
        &pairs(&[("a-8", false), ("a-9", true)]),
        "--turn 4",
    )?;
    Ok(())
}

#[test]
fn limit_counts_the_matches_and_keeps_the_rest_of_the_last_turn() -> TestResult {
    let history = history_with_turns()?;
    check_eq(
        &listed(
            &history,
            &search("deploy", &["--around-turns", "0", "--limit", "1"]),
        )?,
        &pairs(&[("a-3", false), ("a-4", true), ("a-5", false)]),
        "--limit 1",
    )?;
    Ok(())
}

#[test]
fn limit_keeps_the_turns_around_the_last_match_past_another_match_in_them() -> TestResult {
    let history = History::new("root")?;
    let lines = [
        prompt("p-1", "pppp", "2026-10-15T00:00:00Z", "talk about apple"),
        reply("p-2", "pppp", "2026-10-15T00:00:10Z", "apple is red"),
        prompt("p-3", "pppp", "2026-10-15T00:01:00Z", "next"),
        reply("p-4", "pppp", "2026-10-15T00:01:10Z", "ok"),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/pppp.jsonl", fixture_time()?, &refs)?;
    check_eq(
        &listed(
            &history,
            &[
                "records",
                "--session",
                "pppp",
                "--grep",
                "apple",
                "--around-turns",
                "1",
                "--limit",
                "1",
            ],
        )?,
        &pairs(&[("p-1", true), ("p-2", true), ("p-3", false), ("p-4", false)]),
        "--limit 1",
    )?;
    Ok(())
}

#[test]
fn around_turns_needs_a_pattern_and_cannot_go_with_around_records() -> TestResult {
    let history = history_with_turns()?;
    for (args, want) in [
        (
            &["records", "--around-turns", "1"][..],
            "ccdig: --around-turns needs --grep or --igrep with a pattern that does not start with !\n",
        ),
        (
            &[
                "records",
                "--igrep",
                "deploy",
                "--around-turns",
                "1",
                "--around-records",
                "1",
            ][..],
            "ccdig: --around-records cannot be used with --around-turns\n",
        ),
    ] {
        let ran = history.run_week(args);
        check_eq(&ran.code, &2, &args.join(" "))?;
        check_eq(ran.err.as_str(), want, &args.join(" "))?;
    }
    Ok(())
}

#[test]
fn a_resumed_copy_lists_no_turn_whose_match_its_original_listed() -> TestResult {
    let history = History::new("root")?;
    let shared = [
        prompt("r-1", "rrrr", "2026-10-15T00:00:00Z", "please ship it"),
        reply("r-2", "rrrr", "2026-10-15T00:00:10Z", "deploy done"),
    ];
    let refs: Vec<&str> = shared.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/rrrr.jsonl", fixture_time()?, &refs)?;
    let mut resumed = shared.to_vec();
    resumed.extend([
        prompt("r-3", "ssss", "2026-10-15T01:00:00Z", "thanks"),
        reply("r-4", "ssss", "2026-10-15T01:00:10Z", "you are welcome"),
    ]);
    let copied: Vec<&str> = resumed.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/ssss.jsonl", fixture_time()?, &copied)?;
    check_eq(
        &listed(
            &history,
            &[
                "records",
                "--project",
                "blog",
                "--type",
                "prompt,reply",
                "--igrep",
                "deploy",
                "--around-turns",
                "1",
            ],
        )?,
        &pairs(&[("r-1", false), ("r-2", true)]),
        "records",
    )?;
    Ok(())
}

#[test]
fn a_match_in_a_subagent_lists_its_whole_transcript() -> TestResult {
    let history = History::new("root")?;
    let line = |uuid: &str, role: &str, at: &str, content: &str| {
        format!(
            r#"{{"type":"{role}","uuid":"{uuid}","sessionId":"kkkk","isSidechain":true,"agentId":"k1","timestamp":"{at}","message":{{"role":"{role}","content":{content}}}}}"#
        )
    };
    history.write(
        "-Users-alice-blog/kkkk.jsonl",
        fixture_time()?,
        &[&prompt(
            "k-1",
            "kkkk",
            "2026-10-15T00:00:00Z",
            "look around",
        )],
    )?;
    let agent = [
        line("k1-1", "user", "2026-10-15T00:00:05Z", r#""find it""#),
        line(
            "k1-2",
            "assistant",
            "2026-10-15T00:00:10Z",
            r#"[{"type":"text","text":"searching"}]"#,
        ),
        line(
            "k1-3",
            "assistant",
            "2026-10-15T00:00:20Z",
            r#"[{"type":"text","text":"deploy found"}]"#,
        ),
        line(
            "k1-4",
            "assistant",
            "2026-10-15T00:00:30Z",
            r#"[{"type":"text","text":"done"}]"#,
        ),
    ];
    let refs: Vec<&str> = agent.iter().map(String::as_str).collect();
    history.write(
        "-Users-alice-blog/kkkk/subagents/agent-k1.jsonl",
        fixture_time()?,
        &refs,
    )?;
    check_eq(
        &listed(
            &history,
            &[
                "records",
                "--session",
                "kkkk",
                "--subagents",
                "--type",
                "reply",
                "--igrep",
                "deploy",
                "--around-turns",
                "0",
            ],
        )?,
        &pairs(&[("k1-2", false), ("k1-3", true), ("k1-4", false)]),
        "sub-agent",
    )?;
    Ok(())
}
