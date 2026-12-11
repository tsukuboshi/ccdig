//! Tests for searching sessions: `sessions --grep` reads the prompts and
//! the replies, and counts the matches of each session.

use core::error::Error;

use serde_json::{Value, json};

use super::{History, WEEK, environment, fixture_time};
use crate::cli::environment::Environment;
use crate::testing::{TestResult, check_eq};

/// The sessions of the history as `rows` gives them.
const SESSIONS: [&str; 7] = [
    "sessions",
    "--session",
    "kkkk",
    "--session",
    "llll",
    "--session",
    "mmmm",
];

/// A history with a session `kkkk` whose first prompt and one reply
/// mention the cloud, a session `llll` where only a reply does, and a
/// session `mmmm` where nothing does.
fn history_with_mentions() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let prompt = |uuid: &str, session: &str, at: &str, text: &str| {
        format!(
            r#"{{"type":"user","uuid":"{uuid}","sessionId":"{session}","timestamp":"{at}","message":{{"role":"user","content":"{text}"}}}}"#
        )
    };
    let reply = |uuid: &str, session: &str, at: &str, text: &str| {
        format!(
            r#"{{"type":"assistant","uuid":"{uuid}","sessionId":"{session}","timestamp":"{at}","message":{{"content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
    };
    history.write(
        "-Users-alice-blog/kkkk.jsonl",
        fixture_time()?,
        &[
            &prompt(
                "k-1",
                "kkkk",
                "2026-10-15T09:00:00+09:00",
                "move the blog to the cloud",
            ),
            &reply("k-2", "kkkk", "2026-10-15T00:00:10Z", "Moved."),
            &prompt("k-3", "kkkk", "2026-10-15T00:05:00Z", "and the images?"),
            &reply(
                "k-4",
                "kkkk",
                "2026-10-15T09:05:10+09:00",
                "They are in the Cloud bucket.",
            ),
        ],
    )?;
    history.write(
        "-Users-alice-blog/llll.jsonl",
        fixture_time()?,
        &[
            &prompt("l-1", "llll", "2026-10-16T00:00:00Z", "is the site up?"),
            &reply("l-2", "llll", "2026-10-16T00:00:10Z", "The cloud says yes."),
        ],
    )?;
    history.write(
        "-Users-alice-blog/mmmm.jsonl",
        fixture_time()?,
        &[
            &prompt("m-1", "mmmm", "2026-10-16T01:00:00Z", "fix the typo"),
            &reply("m-2", "mmmm", "2026-10-16T01:00:10Z", "Fixed."),
        ],
    )?;
    Ok(history)
}

/// How many matches `match_counts` of `session` adds up to, `null`
/// without a search.
fn total(session: &Value) -> Result<Value, Box<dyn Error>> {
    let counts = session.get("match_counts").ok_or("no match_counts key")?;
    if counts.is_null() {
        return Ok(Value::Null);
    }
    let object = counts.as_object().ok_or("match_counts is no object")?;
    Ok(json!(
        object.values().filter_map(Value::as_u64).sum::<u64>()
    ))
}

/// The sessions `args` list as JSON lines, in the week of the history,
/// each as its ID, prompt count, match count, start, and end.
fn rows(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let ran = history.run_week(args);
    if ran.code != 0 {
        return Err(ran.err.into());
    }
    ran.out
        .lines()
        .map(|line| {
            let session: Value = serde_json::from_str(line)?;
            Ok(json!([
                session.get("session"),
                session.get("prompt_count"),
                total(&session)?,
                session.get("started_at"),
                session.get("ended_at"),
            ]))
        })
        .collect()
}

#[test]
fn sessions_grep_reads_the_prompts_and_the_replies_and_counts_the_matches() -> TestResult {
    let history = history_with_mentions()?;
    let mut args = SESSIONS.to_vec();
    args.extend(["--igrep", "cloud"]);
    check_eq(
        &rows(&history, &args)?,
        &vec![
            json!([
                "llll",
                1_u64,
                1_u64,
                "2026-10-16T09:00:00+09:00",
                "2026-10-16T09:00:10+09:00"
            ]),
            json!([
                "kkkk",
                2_u64,
                2_u64,
                "2026-10-15T09:00:00+09:00",
                "2026-10-15T09:05:10+09:00"
            ]),
        ],
        "rows",
    )?;
    Ok(())
}

#[test]
fn grep_mode_all_keeps_the_sessions_that_match_every_pattern_in_any_records() -> TestResult {
    let history = history_with_mentions()?;
    let ids = |mode: &[&str]| -> Result<Vec<Value>, Box<dyn Error>> {
        let mut args = SESSIONS.to_vec();
        args.extend(["--igrep", "cloud", "--igrep", "images"]);
        args.extend_from_slice(mode);
        Ok(rows(&history, &args)?
            .into_iter()
            .map(|row| json!([row.get(0), row.get(2)]))
            .collect())
    };
    check_eq(
        &ids(&[])?,
        &vec![json!(["llll", 1_u64]), json!(["kkkk", 3_u64])],
        "one of the patterns, by default",
    )?;
    check_eq(
        &ids(&["--grep-mode", "any"])?,
        &vec![json!(["llll", 1_u64]), json!(["kkkk", 3_u64])],
        "one of the patterns",
    )?;
    check_eq(
        &ids(&["--grep-mode", "all"])?,
        &vec![json!(["kkkk", 3_u64])],
        "both patterns, in two prompts",
    )?;
    Ok(())
}

#[test]
fn grep_mode_all_finds_a_resumed_copy_whose_original_matches_one_pattern() -> TestResult {
    let history = History::new("root")?;
    let line = |uuid: &str, session: &str, at: &str, role: &str, content: &Value| {
        let message = if role == "assistant" {
            json!({
                "role": role,
                "content": content,
                "id": format!("m-{uuid}"),
                "usage": {"input_tokens": 10_i32, "output_tokens": 1_i32},
            })
        } else {
            json!({"role": role, "content": content})
        };
        json!({"type": role, "uuid": uuid, "sessionId": session, "timestamp": at, "message": message})
            .to_string()
    };
    let original = [
        line(
            "o-1",
            "oooo",
            "2026-10-15T00:00:00Z",
            "user",
            &json!("deploy please"),
        ),
        line(
            "o-2",
            "oooo",
            "2026-10-15T00:00:10Z",
            "assistant",
            &json!([{"type": "text", "text": "ok"}]),
        ),
    ];
    let copy = [
        line(
            "p-1",
            "pppp",
            "2026-10-15T01:00:00Z",
            "user",
            &json!("now rollback"),
        ),
        line(
            "p-2",
            "pppp",
            "2026-10-15T01:00:10Z",
            "assistant",
            &json!([{"type": "text", "text": "done"}]),
        ),
    ];
    let first: Vec<&str> = original.iter().map(String::as_str).collect();
    let both: Vec<&str> = original.iter().chain(&copy).map(String::as_str).collect();
    history.write("-Users-alice-blog/oooo.jsonl", fixture_time()?, &first)?;
    history.write("-Users-alice-blog/pppp.jsonl", fixture_time()?, &both)?;
    let ran = history.run_week(&[
        "sessions",
        "--session",
        "oooo",
        "--session",
        "pppp",
        "--igrep",
        "deploy",
        "--igrep",
        "rollback",
        "--grep-mode",
        "all",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    let rows: Vec<Value> = ran
        .out
        .lines()
        .map(|out| {
            let session: Value = serde_json::from_str(out)?;
            Ok(json!([
                session
                    .get("file")
                    .and_then(Value::as_str)
                    .is_some_and(|file| file.ends_with("pppp.jsonl")),
                total(&session)?,
                session.pointer("/usage/input"),
            ]))
        })
        .collect::<Result<_, Box<dyn Error>>>()?;
    check_eq(
        &rows,
        &vec![json!([true, 2_u64, 20_u64])],
        "the copy, with the matches and the tokens it shares with the original",
    )?;
    Ok(())
}

#[test]
fn grep_mode_without_a_pattern_is_an_error() -> TestResult {
    let history = history_with_mentions()?;
    for (name, args) in [
        ("sessions", &["sessions", "--grep-mode", "all"][..]),
        (
            "records",
            &["records", "--grep", "!WIP", "--grep-mode", "any"][..],
        ),
    ] {
        let ran = history.run_week(args);
        check_eq(&ran.code, &2, &ran.err)?;
        check_eq(
            ran.err.as_str(),
            "ccdig: --grep-mode needs --grep or --igrep with a pattern that does not start with !\n",
            name,
        )?;
    }
    Ok(())
}

#[test]
fn grep_mode_all_keeps_the_records_that_match_every_pattern() -> TestResult {
    let history = history_with_mentions()?;
    for (second, want) in [
        ("images", Vec::<String>::new()),
        ("bucket", vec!["They are in the Cloud bucket.".to_owned()]),
    ] {
        let ran = history.run_week(&[
            "records",
            "--session",
            "kkkk",
            "--igrep",
            "cloud",
            "--igrep",
            second,
            "--grep-mode",
            "all",
        ]);
        check_eq(&ran.code, &0, &ran.err)?;
        let texts: Vec<String> = ran
            .out
            .lines()
            .map(|line| {
                let record: Value = serde_json::from_str(line)?;
                Ok(record
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned())
            })
            .collect::<Result<_, Box<dyn Error>>>()?;
        check_eq(&texts, &want, second)?;
    }
    Ok(())
}

#[test]
fn a_search_that_finds_the_session_ccdig_runs_in_says_how_to_leave_it_out() -> TestResult {
    let history = history_with_mentions()?;
    let inside = Environment {
        session_id: Some("kkkk".into()),
        ..environment()
    };
    let note =
        "ccdig: the session ccdig runs in matches too; leave it out with --session '!current'\n";
    // (name, environment, flags, whether kkkk is listed, the note)
    for (name, environment, flags, listed, want) in [
        ("found", &inside, &["--igrep", "cloud"][..], true, note),
        (
            "left out",
            &inside,
            &["--igrep", "cloud", "--session", "!current"][..],
            false,
            "",
        ),
        (
            "asked for",
            &inside,
            &["--igrep", "cloud", "--session", "current"][..],
            true,
            "",
        ),
        ("no search", &inside, &[][..], true, ""),
        ("not found", &inside, &["--igrep", "typo"][..], false, ""),
        (
            "outside Claude Code",
            &environment(),
            &["--igrep", "cloud"][..],
            true,
            "",
        ),
    ] {
        let mut args = vec!["sessions"];
        args.extend_from_slice(flags);
        args.extend(WEEK);
        let ran = history.run_in(environment, &args);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(&ran.out.contains(r#""session":"kkkk""#), &listed, name)?;
        check_eq(ran.err.as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn sessions_without_grep_have_no_match_count_and_the_same_rows() -> TestResult {
    let history = history_with_mentions()?;
    let plain = rows(&history, &SESSIONS)?;
    check_eq(
        &plain,
        &vec![
            json!([
                "mmmm",
                1_u64,
                null,
                "2026-10-16T10:00:00+09:00",
                "2026-10-16T10:00:10+09:00"
            ]),
            json!([
                "llll",
                1_u64,
                null,
                "2026-10-16T09:00:00+09:00",
                "2026-10-16T09:00:10+09:00"
            ]),
            json!([
                "kkkk",
                2_u64,
                null,
                "2026-10-15T09:00:00+09:00",
                "2026-10-15T09:05:10+09:00"
            ]),
        ],
        "rows",
    )?;
    let mut excluding = SESSIONS.to_vec();
    excluding.extend(["--grep", "!typo"]);
    check_eq(
        &rows(&history, &excluding)?,
        &plain.get(1..).map_or_default(<[Value]>::to_vec),
        "a pattern with a leading ! still leaves out the prompts it matches",
    )?;
    Ok(())
}

#[test]
fn sessions_in_markdown_have_a_matches_column_only_with_grep() -> TestResult {
    let history = history_with_mentions()?;
    let mut plain = SESSIONS.to_vec();
    plain.extend(["--format", "md"]);
    let without = history.run_week(&plain).out;
    check_eq(
        &without.contains("| Started | Ended | Session | Project | Cwd | Branch | Prompts | Models | First prompt | Title |"),
        &true,
        &without,
    )?;
    let mut grep = plain.clone();
    grep.extend(["--igrep", "cloud"]);
    let with = history.run_week(&grep).out;
    check_eq(
        &with.contains(
            "| Started | Ended | Session | Project | Cwd | Branch | Prompts | Matches | First match | Models | First prompt | Title |",
        ),
        &true,
        &with,
    )?;
    check_eq(
        &with.contains(" | 2 | 2 (prompt 1, reply 1) | "),
        &true,
        &with,
    )?;
    Ok(())
}

#[test]
fn a_session_ends_at_its_last_record_in_the_range() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/nnnn.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"n-1","sessionId":"nnnn","timestamp":"2026-10-17T00:00:00Z","message":{"role":"user","content":"run the tests"}}"#,
            r#"{"type":"assistant","uuid":"n-2","sessionId":"nnnn","timestamp":"2026-10-17T00:01:00Z","message":{"content":[{"type":"tool_use","id":"toolu_n1","name":"Bash","input":{"command":"cargo test"}}]}}"#,
            r#"{"type":"user","uuid":"n-3","sessionId":"nnnn","timestamp":"2026-10-17T00:23:00Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_n1","content":"ok"}]}}"#,
        ],
    )?;
    history.write(
        "-Users-alice-blog/oooo.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"o-1","sessionId":"oooo","timestamp":"2026-10-19T14:59:00Z","message":{"role":"user","content":"last one this week"}}"#,
            r#"{"type":"assistant","uuid":"o-2","sessionId":"oooo","timestamp":"2026-10-19T15:01:00Z","message":{"content":[{"type":"text","text":"Done next week."}]}}"#,
        ],
    )?;
    check_eq(
        &rows(
            &history,
            &["sessions", "--session", "nnnn", "--session", "oooo"],
        )?,
        &vec![
            json!([
                "oooo",
                1_u64,
                null,
                "2026-10-19T23:59:00+09:00",
                "2026-10-19T23:59:00+09:00"
            ]),
            json!([
                "nnnn",
                1_u64,
                null,
                "2026-10-17T09:00:00+09:00",
                "2026-10-17T09:23:00+09:00"
            ]),
        ],
        "a tool result counts, and a reply after --until does not",
    )?;
    Ok(())
}

/// The `first_match` of each session `args` list as JSON lines, in the
/// week of the history, with its session ID.
fn first_matches(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let ran = history.run_week(args);
    if ran.code != 0 {
        return Err(ran.err.into());
    }
    ran.out
        .lines()
        .map(|line| {
            let session: Value = serde_json::from_str(line)?;
            Ok(json!([
                session.get("session"),
                session.get("first_match").ok_or("no first_match key")?,
            ]))
        })
        .collect()
}

#[test]
fn a_search_gives_each_session_the_first_line_it_matched() -> TestResult {
    let history = history_with_mentions()?;
    let mut args = SESSIONS.to_vec();
    args.extend(["--igrep", "cloud"]);
    check_eq(
        &first_matches(&history, &args)?,
        &vec![
            json!([
                "llll",
                {
                    "type": "reply",
                    "timestamp": "2026-10-16T09:00:10+09:00",
                    "turn": 1_u64,
                    "line": 1_u64,
                    "text": "The cloud says yes.",
                    "spans": [[4_u64, 9_u64]]
                }
            ]),
            json!([
                "kkkk",
                {
                    "type": "prompt",
                    "timestamp": "2026-10-15T09:00:00+09:00",
                    "turn": 1_u64,
                    "line": 1_u64,
                    "text": "move the blog to the cloud",
                    "spans": [[21_u64, 26_u64]]
                }
            ]),
        ],
        "first matches",
    )?;
    check_eq(
        &first_matches(&history, &SESSIONS)?,
        &vec![
            json!(["mmmm", null]),
            json!(["llll", null]),
            json!(["kkkk", null]),
        ],
        "without a search",
    )?;
    Ok(())
}

#[test]
fn the_first_match_is_the_matched_line_on_one_line_and_cut() -> TestResult {
    let history = History::new("root")?;
    let long = "cloud ".repeat(50);
    history.write(
        "-Users-alice-blog/pppp.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"p-1","sessionId":"pppp","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"first line\nthe cloud\tbucket"}}"#,
        ],
    )?;
    history.write(
        "-Users-alice-blog/qqqq.jsonl",
        fixture_time()?,
        &[&format!(
            r#"{{"type":"user","uuid":"q-1","sessionId":"qqqq","timestamp":"2026-10-15T00:00:00Z","message":{{"role":"user","content":"{long}"}}}}"#
        )],
    )?;
    let got = first_matches(
        &history,
        &[
            "sessions",
            "--session",
            "pppp",
            "--session",
            "qqqq",
            "--igrep",
            "cloud",
        ],
    )?;
    check_eq(
        &got.last().and_then(|row| row.pointer("/1/line")),
        &Some(&json!(2_u64)),
        "the line in the text",
    )?;
    check_eq(
        &got.last().and_then(|row| row.pointer("/1/text")),
        &Some(&json!("the cloud bucket")),
        "one line",
    )?;
    let cut = got
        .first()
        .and_then(|row| row.pointer("/1/text"))
        .and_then(Value::as_str)
        .ok_or("no newer session")?;
    check_eq(&cut.ends_with("\u{2026} (99 more characters)"), &true, cut)?;
    Ok(())
}

#[test]
fn sessions_in_markdown_show_the_first_match_with_a_search() -> TestResult {
    let history = history_with_mentions()?;
    let mut args = SESSIONS.to_vec();
    args.extend(["--igrep", "cloud", "--format", "md"]);
    let ran = history.run_week(&args);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.out.contains(
            "| Started | Ended | Session | Project | Cwd | Branch | Prompts | Matches | First match | Models | First prompt | Title |",
        ),
        &true,
        &ran.out,
    )?;
    check_eq(
        &ran.out
            .contains(" | 2 | 2 (prompt 1, reply 1) | turn 1: move the blog to the **cloud** | "),
        &true,
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn sort_total_matches_lists_the_sessions_that_mention_it_most_first() -> TestResult {
    let history = history_with_mentions()?;
    history.write(
        "-Users-alice-blog/rrrr.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"r-1","sessionId":"rrrr","timestamp":"2026-10-17T00:00:00Z","message":{"role":"user","content":"cloud costs?"}}"#,
            r#"{"type":"assistant","uuid":"r-2","sessionId":"rrrr","timestamp":"2026-10-17T00:00:10Z","message":{"content":[{"type":"text","text":"The cloud bill went up."}]}}"#,
            r#"{"type":"user","uuid":"r-3","sessionId":"rrrr","timestamp":"2026-10-17T00:01:00Z","message":{"role":"user","content":"cut the cloud spend"}}"#,
        ],
    )?;
    let ids = |extra: &[&str]| -> Result<Vec<Value>, Box<dyn Error>> {
        let mut args = SESSIONS.to_vec();
        args.extend(["--session", "rrrr", "--igrep", "cloud"]);
        args.extend_from_slice(extra);
        Ok(rows(&history, &args)?
            .iter()
            .map(|row| json!([row.get(0), row.get(2)]))
            .collect())
    };
    check_eq(
        &ids(&[])?,
        &vec![
            json!(["rrrr", 3_u64]),
            json!(["llll", 1_u64]),
            json!(["kkkk", 2_u64]),
        ],
        "by time",
    )?;
    check_eq(
        &ids(&["--sort", "time"])?,
        &ids(&[])?,
        "time is the default",
    )?;
    check_eq(
        &ids(&["--sort", "total-matches"])?,
        &vec![
            json!(["rrrr", 3_u64]),
            json!(["kkkk", 2_u64]),
            json!(["llll", 1_u64]),
        ],
        "by matches",
    )?;
    check_eq(
        &ids(&["--sort", "total-matches", "--limit", "1"])?,
        &vec![json!(["rrrr", 3_u64])],
        "--limit after sorting",
    )?;
    // rrrr has 2 prompts and 1 reply, kkkk 1 and 1, and llll 0 and 1.
    check_eq(
        &ids(&["--sort", "prompt-matches"])?,
        &vec![
            json!(["rrrr", 3_u64]),
            json!(["kkkk", 2_u64]),
            json!(["llll", 1_u64]),
        ],
        "by the prompts",
    )?;
    // As many replies each: the most in all first, then by time.
    check_eq(
        &ids(&["--sort", "reply-matches"])?,
        &vec![
            json!(["rrrr", 3_u64]),
            json!(["kkkk", 2_u64]),
            json!(["llll", 1_u64]),
        ],
        "by the replies, then in all",
    )?;
    Ok(())
}

#[test]
fn sort_by_the_matches_of_a_type_puts_the_most_of_that_type_first() -> TestResult {
    let history = history_with_mentions()?;
    history.write(
        "-Users-alice-blog/rrrr.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"r-1","sessionId":"rrrr","timestamp":"2026-10-17T00:00:00Z","message":{"role":"user","content":"costs?"}}"#,
            r#"{"type":"assistant","uuid":"r-2","sessionId":"rrrr","timestamp":"2026-10-17T00:00:10Z","message":{"content":[{"type":"text","text":"The cloud bill went up."}]}}"#,
            r#"{"type":"assistant","uuid":"r-3","sessionId":"rrrr","timestamp":"2026-10-17T00:00:20Z","message":{"content":[{"type":"text","text":"The cloud spend is high."}]}}"#,
        ],
    )?;
    let ids = |sort: &str| -> Result<Vec<Value>, Box<dyn Error>> {
        let mut args = SESSIONS.to_vec();
        args.extend(["--session", "rrrr", "--igrep", "cloud", "--sort", sort]);
        Ok(rows(&history, &args)?
            .iter()
            .map(|row| row.get(0).cloned().unwrap_or_default())
            .collect())
    };
    check_eq(
        &ids("reply-matches")?,
        &vec![json!("rrrr"), json!("kkkk"), json!("llll")],
        "replies: rrrr 2, then kkkk with more in all",
    )?;
    check_eq(
        &ids("prompt-matches")?,
        &vec![json!("kkkk"), json!("rrrr"), json!("llll")],
        "prompts: kkkk 1, then rrrr with more in all",
    )?;
    Ok(())
}

#[test]
fn sort_by_a_type_the_search_does_not_read_is_an_error() -> TestResult {
    let history = history_with_mentions()?;
    for (args, want) in [
        (
            &[
                "--igrep",
                "cloud",
                "--type",
                "reply",
                "--sort",
                "prompt-matches",
            ][..],
            "ccdig: --sort prompt-matches needs --type prompt\n",
        ),
        (
            &[
                "--igrep",
                "cloud",
                "--type",
                "prompt",
                "--sort",
                "reply-matches",
            ][..],
            "ccdig: --sort reply-matches needs --type reply\n",
        ),
    ] {
        let mut full = vec!["sessions"];
        full.extend_from_slice(args);
        let ran = history.run_week(&full);
        check_eq(&ran.code, &2, &full.join(" "))?;
        check_eq(ran.err.as_str(), want, &full.join(" "))?;
    }
    let gone = history.run_week(&["sessions", "--igrep", "cloud", "--sort", "matches"]);
    check_eq(&gone.code, &2, &gone.err)?;
    check_eq(
        &gone
            .err
            .starts_with("ccdig: invalid value 'matches' for '--sort <SORT>'"),
        &true,
        &gone.err,
    )?;
    Ok(())
}

#[test]
fn sort_matches_without_a_pattern_to_find_is_an_error() -> TestResult {
    let history = history_with_mentions()?;
    for extra in [&[][..], &["--grep", "!typo"][..]] {
        let mut args = vec!["sessions", "--sort", "total-matches"];
        args.extend_from_slice(extra);
        let ran = history.run_week(&args);
        let name = args.join(" ");
        check_eq(&ran.code, &2, &name)?;
        check_eq(
            ran.err.as_str(),
            "ccdig: --sort total-matches needs --grep or --igrep with a pattern that does not start with !\n",
            &name,
        )?;
    }
    Ok(())
}

#[test]
fn a_line_the_harness_wrote_does_not_move_the_end_of_a_session() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/ssss.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"s-1","sessionId":"ssss","timestamp":"2026-10-17T00:00:00Z","message":{"role":"user","content":"tidy the posts"}}"#,
            r#"{"type":"assistant","uuid":"s-2","sessionId":"ssss","timestamp":"2026-10-17T00:10:00Z","message":{"content":[{"type":"text","text":"Tidied."}]}}"#,
            r#"{"type":"user","uuid":"s-3","isMeta":true,"sessionId":"ssss","timestamp":"2026-10-17T00:30:00Z","message":{"role":"user","content":"Caveat: the messages below were generated by the user while running local commands."}}"#,
            r#"{"type":"user","uuid":"s-4","sessionId":"ssss","timestamp":"2026-10-17T00:31:00Z","message":{"role":"user","content":"<local-command-stdout>ok</local-command-stdout>"}}"#,
        ],
    )?;
    let got = rows(&history, &["sessions", "--session", "ssss"])?;
    check_eq(
        &got.first().and_then(|row| row.get(4)),
        &Some(&json!("2026-10-17T09:10:00+09:00")),
        "the reply ends it",
    )?;
    Ok(())
}

#[test]
fn the_mask_report_counts_what_was_masked_in_the_first_match() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/tttt.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-17T00:00:00Z","message":{"role":"user","content":"who owns the cloud account?"}}"#,
            r#"{"type":"assistant","uuid":"t-2","sessionId":"tttt","timestamp":"2026-10-17T00:00:10Z","message":{"content":[{"type":"text","text":"bob@example.com owns it."}]}}"#,
        ],
    )?;
    let ran = history.run_week(&[
        "sessions",
        "--session",
        "tttt",
        "--mask",
        "email",
        "--igrep",
        "owns",
        "--mask-report",
        "text",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        ran.err.as_str(),
        "ccdig: masked nothing\n",
        "the prompt has nothing to mask",
    )?;
    let reply = history.run_week(&[
        "sessions",
        "--session",
        "tttt",
        "--mask",
        "email",
        "--igrep",
        "owns it",
        "--mask-report",
        "text",
    ]);
    check_eq(&reply.code, &0, &reply.err)?;
    check_eq(&reply.out.contains("bob@example.com"), &false, &reply.out)?;
    check_eq(
        reply.err.as_str(),
        "ccdig: masked 1 by email\n",
        "the reply's email",
    )?;
    Ok(())
}

#[test]
fn the_digest_still_greps_the_prompts_only() -> TestResult {
    let history = history_with_mentions()?;
    let ran = history.run_week(&["digest", "--session", "llll", "--igrep", "cloud"]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(&ran.out.contains("is the site up?"), &false, &ran.out)?;
    Ok(())
}

#[test]
fn a_session_a_search_skips_leaves_its_tokens_out_of_a_resumed_copy() -> TestResult {
    let history = History::new("root")?;
    let line = |uuid: &str, session: &str, at: &str, role: &str, text: &str, id: &str| {
        if role == "user" {
            format!(
                r#"{{"type":"user","uuid":"{uuid}","sessionId":"{session}","timestamp":"{at}","message":{{"role":"user","content":"{text}"}}}}"#
            )
        } else {
            format!(
                r#"{{"type":"assistant","uuid":"{uuid}","sessionId":"{session}","timestamp":"{at}","message":{{"id":"{id}","content":[{{"type":"text","text":"{text}"}}],"usage":{{"input_tokens":10,"output_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}}}}"#
            )
        }
    };
    let original = [
        line("o-1", "oooo", "2026-10-15T00:00:00Z", "user", "hello", ""),
        line(
            "o-2",
            "oooo",
            "2026-10-15T09:00:10+09:00",
            "assistant",
            "hi",
            "msg_o",
        ),
    ];
    let mut copy = original.to_vec();
    copy.extend([
        line(
            "p-1",
            "pppp",
            "2026-10-15T10:00:00+09:00",
            "user",
            "deploy now",
            "",
        ),
        line(
            "p-2",
            "pppp",
            "2026-10-15T10:00:10+09:00",
            "assistant",
            "ok",
            "msg_p",
        ),
    ]);
    for (file, lines) in [("oooo", original.to_vec()), ("pppp", copy)] {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        history.write(
            &format!("-Users-alice-blog/{file}.jsonl"),
            fixture_time()?,
            &refs,
        )?;
    }
    let input = |args: &[&str]| -> Result<Option<u64>, Box<dyn Error>> {
        let ran = history.run_week(args);
        for row in ran.out.lines() {
            let session: Value = serde_json::from_str(row)?;
            if session.get("session").and_then(Value::as_str) == Some("pppp") {
                return Ok(session
                    .get("usage")
                    .and_then(|usage| usage.get("input"))
                    .and_then(Value::as_u64));
            }
        }
        Ok(None)
    };
    let both = ["sessions", "--session", "oooo", "--session", "pppp"];
    check_eq(&input(&both)?, &Some(10), "without --grep")?;
    let mut search = both.to_vec();
    search.extend(["--igrep", "deploy"]);
    check_eq(&input(&search)?, &Some(10), "with --grep")?;
    Ok(())
}

/// A history with a session `tttt` whose prompt does not mention the cloud
/// but a tool call, its result, and a reply of its sub-agent do.
fn history_with_tool_mentions() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/tttt.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"t-1","sessionId":"tttt","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"deploy it"}}"#,
            r#"{"type":"assistant","uuid":"t-2","sessionId":"tttt","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"tool_use","id":"toolu_t1","name":"Bash","input":{"command":"deploy --cloud"}}]}}"#,
            r#"{"type":"user","uuid":"t-3","sessionId":"tttt","timestamp":"2026-10-15T00:00:20Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_t1","content":"cloud ok"}]}}"#,
        ],
    )?;
    history.write(
        "-Users-alice-blog/tttt/subagents/agent-2.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"ts-1","sessionId":"tttt","isSidechain":true,"timestamp":"2026-10-15T00:00:30Z","message":{"role":"user","content":"check the cloud"}}"#,
            r#"{"type":"assistant","uuid":"ts-2","sessionId":"tttt","isSidechain":true,"timestamp":"2026-10-15T00:00:40Z","message":{"content":[{"type":"text","text":"The cloud is up."}]}}"#,
        ],
    )?;
    Ok(history)
}

#[test]
fn sessions_type_and_subagents_pick_what_grep_counts() -> TestResult {
    let history = history_with_tool_mentions()?;
    let count = |extra: &[&str]| -> Result<Vec<Value>, Box<dyn Error>> {
        let mut args = vec!["sessions", "--session", "tttt", "--igrep", "cloud"];
        args.extend(extra);
        let ran = history.run_week(&args);
        check_eq(&ran.code, &0, &ran.err)?;
        ran.out
            .lines()
            .map(|line| {
                let session: Value = serde_json::from_str(line)?;
                Ok(json!([
                    total(&session)?,
                    session.pointer("/first_match/type")
                ]))
            })
            .collect()
    };
    check_eq(&count(&[])?, &Vec::<Value>::new(), "prompts and replies")?;
    check_eq(
        &count(&["--type", "call,result"])?,
        &vec![json!([2_u64, "call"])],
        "the tool side",
    )?;
    check_eq(
        &count(&["--type", "reply", "--subagents"])?,
        &vec![json!([1_u64, "reply"])],
        "the sub-agent's reply",
    )?;
    check_eq(
        &count(&["--type", "prompt,reply,call,result", "--subagents"])?,
        &vec![json!([3_u64, "call"])],
        "all of them",
    )?;
    let md = history.run_week(&[
        "sessions",
        "--session",
        "tttt",
        "--igrep",
        "cloud",
        "--type",
        "call,result",
        "--format",
        "md",
    ]);
    check_eq(
        &md.out
            .starts_with("# Sessions\n\n- Sessions: 1\n- Matches: 2 (call 1, result 1)\n"),
        &true,
        &md.out,
    )?;
    Ok(())
}

#[test]
fn sessions_type_and_subagents_need_a_pattern_to_count() -> TestResult {
    let history = history_with_tool_mentions()?;
    for (args, flag) in [
        (&["sessions", "--type", "call"][..], "--type"),
        (&["sessions", "--subagents"][..], "--subagents"),
        (
            &["sessions", "--subagents", "--grep", "!cloud"][..],
            "--subagents",
        ),
    ] {
        let ran = history.run(args);
        check_eq(&ran.code, &2, flag)?;
        check_eq(
            ran.err.as_str(),
            format!(
                "ccdig: sessions {flag} needs --grep or --igrep with a pattern that does not start with !\n"
            )
            .as_str(),
            flag,
        )?;
    }
    Ok(())
}

#[test]
fn match_counts_counts_the_matches_of_each_type_searched_zero_included() -> TestResult {
    let history = history_with_mentions()?;
    let mut args = SESSIONS.to_vec();
    args.extend(["--igrep", "cloud"]);
    let ran = history.run_week(&args);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.out
            .lines()
            .map(|line| line.contains(r#""match_counts":{"prompt":"#))
            .collect::<Vec<_>>(),
        &vec![true, true],
        &ran.out,
    )?;
    let counts = ran
        .out
        .lines()
        .map(|line| {
            let session: Value = serde_json::from_str(line)?;
            Ok(session.get("match_counts").cloned().unwrap_or_default())
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    check_eq(
        &counts,
        &vec![
            json!({"prompt": 0_u64, "reply": 1_u64}),
            json!({"prompt": 1_u64, "reply": 1_u64}),
        ],
        "counts",
    )?;
    args.extend(["--format", "md"]);
    let md = history.run_week(&args).out;
    for row in [
        " | 2 | 2 (prompt 1, reply 1) | turn 1: move the blog to the **cloud** | ",
        " | 1 | 1 | turn 1: The **cloud** says yes. | ",
    ] {
        check_eq(&md.contains(row), &true, &format!("{row}\n{md}"))?;
    }
    Ok(())
}

/// The `read_match_command` of each session `args` list, in the week of the
/// history.
fn read_matches(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let ran = history.run_week(args);
    check_eq(&ran.code, &0, &ran.err)?;
    ran.out
        .lines()
        .map(|line| {
            let session: Value = serde_json::from_str(line)?;
            Ok(session
                .get("read_match_command")
                .cloned()
                .ok_or("no read_match_command key")?)
        })
        .collect()
}

#[test]
fn read_match_reads_on_from_the_turn_of_the_first_match() -> TestResult {
    let history = history_with_mentions()?;
    let mut args = SESSIONS.to_vec();
    args.extend(["--igrep", "cloud"]);
    check_eq(
        &read_matches(&history, &args)?,
        &vec![
            json!("ccdig records --session llll --turn 1"),
            json!("ccdig records --session kkkk --turn 1"),
        ],
        "a prompt and a reply",
    )?;
    check_eq(
        &read_matches(&history, &SESSIONS)?,
        &vec![Value::Null, Value::Null, Value::Null],
        "without a search",
    )?;
    // The command lists the record that matched.
    let ran = history.run_week(&["records", "--session", "llll", "--turn", "1"]);
    check_eq(&ran.out.contains("The cloud says yes."), &true, &ran.out)?;
    Ok(())
}

#[test]
fn read_match_adds_the_type_of_a_tool_match_and_the_subagents() -> TestResult {
    let history = history_with_tool_mentions()?;
    for (extra, want) in [
        (
            &["--type", "call,result"][..],
            "ccdig records --session tttt --turn 1 --type prompt,reply,call",
        ),
        (
            &["--type", "reply", "--subagents"][..],
            "ccdig records --session tttt --subagents --turn 0",
        ),
    ] {
        let mut args = vec!["sessions", "--session", "tttt", "--igrep", "cloud"];
        args.extend_from_slice(extra);
        check_eq(
            &read_matches(&history, &args)?,
            &vec![json!(want)],
            &args.join(" "),
        )?;
        let mut run: Vec<&str> = want.split(' ').skip(1).collect();
        run.extend(["--igrep", "cloud"]);
        let found = history.run_week(&run);
        check_eq(&found.code, &0, &found.err)?;
        check_eq(&found.out.is_empty(), &false, &run.join(" "))?;
    }
    Ok(())
}

#[test]
fn the_read_match_column_shows_only_when_fields_names_it() -> TestResult {
    let history = history_with_mentions()?;
    let mut args = SESSIONS.to_vec();
    args.extend(["--igrep", "cloud", "--format", "md"]);
    let all = history.run_week(&args).out;
    check_eq(&all.contains("Read match"), &false, &all)?;
    args.extend(["--fields", "session,read_match_command"]);
    let named = history.run_week(&args).out;
    check_eq(
        &named.contains("| Session | Read match |\n| --- | --- |\n| `llll` | `ccdig records --session llll --turn 1` |\n| `kkkk` | `ccdig records --session kkkk --turn 1` |"),
        &true,
        &named,
    )?;
    Ok(())
}
