//! Tests for collecting records from transcripts: the order of masking and
//! filtering, titles for sub-agents, resumed copies, tokens, and the lines
//! `--around-lines` lists.

mod properties;

use core::error::Error;
use std::path::Path;

use jiff::tz::TimeZone;
use serde_json::Value;
use tempfile::TempDir;

use super::excerpt::excerpt;
use super::kinds::{Prompts, Records, Types};
use super::mask::Mask;
use super::{Reading, TurnsNear, collect};
use crate::filter::{Filter, Query, patterns};
use crate::record::{FirstMatch, MatchCounts, Record as _, Turn};
use crate::redact::ExtraMasks;
use crate::testing::{TestResult, check_eq, time, write_transcript};
use crate::text::Lang;
use crate::transcript::entry::Usage;
use crate::when::DayRange;

/// Every kind of record `records` can pick.
const ALL: Types = Types {
    calls: true,
    prompts: true,
    replies: true,
    results: true,
    summaries: true,
    thinking: true,
};

/// A record's kind and sub-agent, marked when it is redacted, and the keys
/// JSON writes for how the sub-agent was started (type, description, parent call), or `None` for
/// a kind without them.
type SpawnKeys = (String, Option<[String; 3]>);

/// A transcript root in a temp dir.
struct Root {
    /// Keeps the root until the test ends.
    dir: TempDir,
}

impl Root {
    /// An empty root.
    fn new() -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            dir: tempfile::tempdir()?,
        })
    }

    /// The root's path.
    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Adds a transcript at `relative` with `lines`, last written at
    /// `mtime`.
    fn write(&self, relative: &str, mtime: &str, lines: &[&str]) -> TestResult {
        write_transcript(&self.path().join(relative), time(mtime)?, lines)
    }
}

/// The masking with the built-in rules and `values`, as `--mask-values`
/// gives them: each value with its replacement and label.
fn masking(values: &[(&str, &str, &str)]) -> Result<Mask, Box<dyn Error>> {
    Ok(Mask::new(
        false,
        ExtraMasks {
            values: values
                .iter()
                .map(|&(value, replacement, label)| {
                    (value.to_owned(), replacement.to_owned(), label.to_owned())
                })
                .collect(),
            ..ExtraMasks::default()
        },
    )?)
}

/// The text of a prompt record, or empty for another kind.
fn text(turn: &Turn) -> &str {
    match *turn {
        Turn::Prompt(ref prompt) => &prompt.text,
        Turn::Call(_) | Turn::Reply(_) | Turn::Result(_) | Turn::Summary(_) | Turn::Thinking(_) => {
            ""
        }
    }
}

/// The tokens a reply or a tool call carries, or `None`.
fn usage(turn: &Turn) -> Option<Usage> {
    match *turn {
        Turn::Reply(ref reply) | Turn::Thinking(ref reply) => reply.usage,
        Turn::Call(ref call) => call.usage,
        Turn::Prompt(_) | Turn::Result(_) | Turn::Summary(_) => None,
    }
}

#[test]
fn grep_sees_the_masked_text_and_project_sees_the_real_path() -> TestResult {
    let root = Root::new()?;
    root.write(
        "-Users-alice-corp-hidden/aaaa.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"user","uuid":"a-1","sessionId":"aaaa","cwd":"/Users/alice/corp-hidden","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"deploy corp-hidden"}}"#,
        ],
    )?;
    let mask = masking(&[("corp-hidden", "\u{FF3B}repo1\u{FF3D}", "repo")])?;
    let run = |grep: &str| {
        let query = Query {
            grep: patterns(&[grep], &[])?,
            projects: Filter::names(vec!["corp-hidden".to_owned()]),
            ..Query::default()
        };
        collect(
            root.path(),
            &TimeZone::UTC,
            Reading::default(),
            &query,
            &mask,
            || Records::new(ALL),
        )
    };
    let masked = run("repo1")?;
    let record = masked
        .records
        .first()
        .ok_or("--grep did not see the masked text")?;
    check_eq(text(record), "deploy \u{FF3B}repo1\u{FF3D}", "text")?;
    check_eq(
        record.head().project.as_str(),
        "-Users-alice-\u{FF3B}repo1\u{FF3D}",
        "project",
    )?;
    check_eq(
        record.head().cwd.as_str(),
        "/Users/alice/\u{FF3B}repo1\u{FF3D}",
        "cwd",
    )?;
    check_eq(&run("corp-hidden")?.records.len(), &0, "the real text")?;
    Ok(())
}

#[test]
fn a_subagent_takes_the_title_of_its_session() -> TestResult {
    let root = Root::new()?;
    root.write(
        "-Users-alice-blog/hhhh.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"h-1","sessionId":"hhhh","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"toolu_h1","name":"Bash","input":{"command":"ls"}}]}}"#,
            r#"{"type":"ai-title","sessionId":"hhhh","aiTitle":"Tidy the notes"}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"h-2","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:01:00Z","message":{"content":[{"type":"tool_use","id":"toolu_h2","name":"Bash","input":{"command":"pwd"}}]}}"#,
        ],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            around: None,
            commits: false,
            elsewhere: None,
            excerpt: None,
            hits: false,
            keep_pastes: false,
            lang: Lang::En,
            mentions: None,
            mentions_all: false,
            spawns: false,
            started: None,
            subagents: true,
            touches: false,
            usage: false,
        },
        &Query::default(),
        &masking(&[])?,
        || Records::new(ALL),
    )?;
    check_eq(&corpus.records.len(), &2, "records")?;
    for record in &corpus.records {
        check_eq(
            record.head().session_title.as_str(),
            "Tidy the notes",
            record.subagent(),
        )?;
    }
    Ok(())
}

/// The `SpawnKeys` of `turn`.
fn spawn_keys(turn: &Turn) -> Result<SpawnKeys, Box<dyn Error>> {
    let value = serde_json::to_value(turn)?;
    let key = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    let keys = match (
        key("subagent_type"),
        key("subagent_description"),
        key("parent_tool_use_id"),
    ) {
        (Some(kind), Some(description), Some(parent)) => Some([kind, description, parent]),
        _ => None,
    };
    let redacted = if value.get("redacted") == Some(&Value::Bool(true)) {
        " (redacted)"
    } else {
        ""
    };
    let name = format!(
        "{} {}{redacted}",
        key("type").unwrap_or_default(),
        turn.subagent()
    );
    Ok((name, keys))
}

#[test]
fn a_subagent_record_names_the_call_that_started_it_with_its_masked_type_and_description()
-> TestResult {
    let root = Root::new()?;
    let key_id = format!("AKIA{}", "Q".repeat(16));
    root.write(
        "-Users-alice-blog/hhhh.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"user","uuid":"h-1","sessionId":"hhhh","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"find the total"}}"#,
            r#"{"type":"assistant","uuid":"h-2","sessionId":"hhhh","timestamp":"2026-10-15T00:00:01Z","message":{"content":[{"type":"tool_use","id":"toolu_p1","name":"Agent","input":{"description":"Find the total","prompt":"Look","subagent_type":"corp-explorer"}}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"user","uuid":"s-1","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:00:02Z","message":{"role":"user","content":"Look"}}"#,
            r#"{"type":"assistant","uuid":"s-2","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:00:03Z","message":{"content":[{"type":"thinking","thinking":"where?"},{"type":"text","text":"Searching."},{"type":"tool_use","id":"toolu_c1","name":"Agent","input":{"description":"Look deeper","prompt":"Deeper"}}]}}"#,
            r#"{"type":"user","uuid":"s-3","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:00:05Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_c1","content":"found it"}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.meta.json",
        "2026-10-15T01:00:00Z",
        &[&format!(
            r#"{{"agentType":"corp-explorer","description":"Find the total with {key_id}","toolUseId":"toolu_p1"}}"#
        )],
    )?;
    // Started by agent-9, not by the session: a nested sub-agent.
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-8.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"n-1","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:00:04Z","message":{"content":[{"type":"text","text":"Deeper."}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-8.meta.json",
        "2026-10-15T01:00:00Z",
        &[r#"{"agentType":"Explore","description":"Look deeper","toolUseId":"toolu_c1"}"#],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            spawns: true,
            subagents: true,
            ..Reading::default()
        },
        &Query::default(),
        &masking(&[("corp", "\u{FF3B}org\u{FF3D}", "org")])?,
        || Records::new(ALL),
    )?;
    let started = |kind: &str, description: &str, parent: &str| {
        Some([kind.to_owned(), description.to_owned(), parent.to_owned()])
    };
    let by_agent_9 = || {
        started(
            "\u{FF3B}org\u{FF3D}-explorer",
            "Find the total with ***REDACTED***",
            "toolu_p1",
        )
    };
    check_eq(
        &corpus
            .records
            .iter()
            .map(spawn_keys)
            .collect::<Result<Vec<_>, _>>()?,
        &vec![
            ("prompt ".to_owned(), None),
            // Its input names the masked type; it was started by no
            // call, so its keys are null.
            ("call  (redacted)".to_owned(), None),
            ("thinking agent-9 (redacted)".to_owned(), by_agent_9()),
            ("reply agent-9 (redacted)".to_owned(), by_agent_9()),
            ("call agent-9 (redacted)".to_owned(), by_agent_9()),
            ("result agent-9 (redacted)".to_owned(), by_agent_9()),
            (
                "reply agent-8".to_owned(),
                started("Explore", "Look deeper", "toolu_c1"),
            ),
        ],
        "records",
    )?;
    let counted = corpus
        .records
        .iter()
        .find(|record| record.subagent() == "agent-9")
        .map(|record| record.masked().ranked());
    check_eq(
        &counted,
        &Some(vec![
            ("aws-key-id".to_owned(), 1),
            ("values/org".to_owned(), 1),
        ]),
        "what masking the type and the description counted",
    )?;
    Ok(())
}

#[test]
fn a_subagent_names_the_call_that_started_it_when_its_session_is_not_read() -> TestResult {
    let root = Root::new()?;
    // Last written before the range: not opened.
    root.write(
        "-Users-alice-blog/hhhh.jsonl",
        "2026-10-10T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"h-1","sessionId":"hhhh","timestamp":"2026-10-10T00:00:00Z","message":{"content":[{"type":"tool_use","id":"toolu_p1","name":"Agent","input":{"description":"Find","prompt":"Look"}}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"s-1","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"text","text":"Found."}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.meta.json",
        "2026-10-15T01:00:00Z",
        &[r#"{"agentType":"Explore","description":"Find","toolUseId":"toolu_p1"}"#],
    )?;
    // Out of the range too: its broken meta file is not read.
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-1.jsonl",
        "2026-10-10T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"o-1","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-10T00:00:00Z","message":{"content":[{"type":"text","text":"Old."}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-1.meta.json",
        "2026-10-10T01:00:00Z",
        &[r#"{"agentType":"#],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            spawns: true,
            subagents: true,
            ..Reading::default()
        },
        &Query {
            range: DayRange::parse("2026-10-14", "", &TimeZone::UTC)?,
            ..Query::default()
        },
        &masking(&[])?,
        || Records::new(ALL),
    )?;
    check_eq(
        &corpus
            .records
            .iter()
            .map(spawn_keys)
            .collect::<Result<Vec<_>, _>>()?,
        &vec![(
            "reply agent-9".to_owned(),
            Some([
                "Explore".to_owned(),
                "Find".to_owned(),
                "toolu_p1".to_owned(),
            ]),
        )],
        "records",
    )?;
    check_eq(&corpus.warnings, &Vec::<String>::new(), "warnings")?;
    Ok(())
}

#[test]
fn a_subagent_is_not_said_how_it_was_started_unless_asked_for() -> TestResult {
    // As stats and sessions read: they write none of the keys, so a broken
    // meta file is not read, nor warned about.
    let root = Root::new()?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"s-1","sessionId":"hhhh","isSidechain":true,"timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"text","text":"Found."}]}}"#,
        ],
    )?;
    root.write(
        "-Users-alice-blog/hhhh/subagents/agent-9.meta.json",
        "2026-10-15T01:00:00Z",
        &[r#"{"agentType":"#],
    )?;
    let mask = masking(&[])?;
    let read = |spawns| {
        collect(
            root.path(),
            &TimeZone::UTC,
            Reading {
                spawns,
                subagents: true,
                ..Reading::default()
            },
            &Query::default(),
            &mask,
            || Records::new(ALL),
        )
    };
    check_eq(
        &read(false)?.warnings,
        &Vec::<String>::new(),
        "not asked for",
    )?;
    check_eq(&read(true)?.warnings.len(), &1, "asked for")?;
    Ok(())
}

#[test]
fn a_record_copied_into_a_resumed_session_is_kept_once_from_the_original() -> TestResult {
    let root = Root::new()?;
    let shared = r#"{"type":"user","uuid":"r-1","timestamp":"2026-10-15T00:00:00Z","cwd":"/Users/alice/r","message":{"role":"user","content":"shared"}}"#;
    root.write(
        "-Users-alice-r/zz-original.jsonl",
        "2026-10-15T01:00:00Z",
        &[shared],
    )?;
    root.write(
        "-Users-alice-r/aa-resumed.jsonl",
        "2026-10-16T01:00:00Z",
        &[
            shared,
            r#"{"type":"user","uuid":"r-2","timestamp":"2026-10-16T00:00:00Z","cwd":"/Users/alice/r","message":{"role":"user","content":"new"}}"#,
        ],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading::default(),
        &Query::default(),
        &masking(&[])?,
        Prompts::default,
    )?;
    let kept: Vec<(&str, bool)> = corpus
        .records
        .iter()
        .map(|prompt| {
            (
                prompt.source.uuid.as_str(),
                prompt.source.file.ends_with("zz-original.jsonl"),
            )
        })
        .collect();
    check_eq(&kept, &vec![("r-1", true), ("r-2", false)], "prompts")?;
    check_eq(&corpus.sessions.len(), &2, "sessions")?;
    Ok(())
}

#[test]
fn each_copy_of_a_resumed_session_ends_at_its_own_last_record() -> TestResult {
    let root = Root::new()?;
    let shared = [
        r#"{"type":"user","uuid":"q-1","sessionId":"qqqq","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"start"}}"#,
        r#"{"type":"assistant","uuid":"q-2","sessionId":"qqqq","timestamp":"2026-10-15T00:10:00Z","message":{"content":[{"type":"text","text":"Started."}]}}"#,
    ];
    root.write(
        "-Users-alice-q/zz-original.jsonl",
        "2026-10-15T01:00:00Z",
        &shared,
    )?;
    let mut resumed = shared.to_vec();
    resumed.extend([
        r#"{"type":"user","uuid":"q-3","sessionId":"qqqr","timestamp":"2026-10-16T00:00:00Z","message":{"role":"user","content":"go on"}}"#,
        r#"{"type":"assistant","uuid":"q-4","sessionId":"qqqr","timestamp":"2026-10-16T00:30:00Z","message":{"content":[{"type":"text","text":"Went on."}]}}"#,
    ]);
    root.write(
        "-Users-alice-q/aa-resumed.jsonl",
        "2026-10-16T01:00:00Z",
        &resumed,
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            usage: true,
            ..Reading::default()
        },
        &Query::default(),
        &masking(&[])?,
        Prompts::default,
    )?;
    let spans: Vec<(String, String, String)> = corpus
        .sessions
        .iter()
        .map(|session| {
            (
                session.id.clone(),
                session.started_at.rfc3339(),
                session.ended_at.rfc3339(),
            )
        })
        .collect();
    check_eq(
        &spans,
        &vec![
            (
                "qqqq".to_owned(),
                "2026-10-15T00:00:00Z".to_owned(),
                "2026-10-15T00:10:00Z".to_owned(),
            ),
            (
                "qqqr".to_owned(),
                "2026-10-16T00:00:00Z".to_owned(),
                "2026-10-16T00:30:00Z".to_owned(),
            ),
        ],
        "spans",
    )?;
    Ok(())
}

#[test]
fn a_resumed_copy_s_first_match_is_one_of_its_own() -> TestResult {
    let root = Root::new()?;
    let shared = r#"{"type":"user","uuid":"f-1","sessionId":"ffff","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"move to the cloud"}}"#;
    root.write(
        "-Users-alice-f/zz-original.jsonl",
        "2026-10-15T01:00:00Z",
        &[shared],
    )?;
    root.write(
        "-Users-alice-f/aa-resumed.jsonl",
        "2026-10-16T01:00:00Z",
        &[
            shared,
            r#"{"type":"user","uuid":"f-2","sessionId":"fffg","timestamp":"2026-10-16T00:00:00Z","message":{"role":"user","content":"the cloud bill"}}"#,
        ],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            mentions: Some(Types::CONVERSATION),
            usage: true,
            ..Reading::default()
        },
        &Query {
            grep: patterns(&["cloud"], &[])?,
            ..Query::default()
        },
        &masking(&[])?,
        Prompts::default,
    )?;
    let firsts: Vec<(String, Option<usize>, Option<String>)> = corpus
        .sessions
        .iter()
        .map(|session| {
            (
                session.id.clone(),
                session.match_counts.as_ref().map(MatchCounts::total),
                session.first_match.as_ref().map(|found| found.text.clone()),
            )
        })
        .collect();
    check_eq(
        &firsts,
        &vec![
            (
                "ffff".to_owned(),
                Some(1),
                Some("move to the cloud".to_owned()),
            ),
            (
                "fffg".to_owned(),
                Some(1),
                Some("the cloud bill".to_owned()),
            ),
        ],
        "first matches",
    )?;
    Ok(())
}

#[test]
fn turns_near_holds_the_turns_at_most_that_far_from_a_match() -> TestResult {
    for (matched, around, want) in [
        (vec![3, 3, 7], 1, vec![2, 3, 4, 6, 7, 8]),
        (vec![0], 2, vec![0, 1, 2]),
        (vec![5], 0, vec![5]),
        (Vec::new(), 3, Vec::new()),
    ] {
        let near = TurnsNear::new(matched.clone(), around);
        let held: Vec<usize> = (0..10).filter(|&turn| near.holds(turn)).collect();
        check_eq(&held, &want, &format!("{matched:?} {around}"))?;
    }
    Ok(())
}

#[test]
fn a_response_s_tokens_go_to_its_first_record_and_count_once_per_session() -> TestResult {
    let root = Root::new()?;
    root.write(
        "-Users-alice-blog/uuuu.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"user","uuid":"t-1","sessionId":"uuuu","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"count the files"}}"#,
            r#"{"type":"assistant","uuid":"t-2","sessionId":"uuuu","timestamp":"2026-10-15T00:00:10Z","message":{"id":"msg_1","content":[{"type":"text","text":"Counting."}],"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":100,"cache_creation_input_tokens":20}}}"#,
            r#"{"type":"assistant","uuid":"t-3","sessionId":"uuuu","timestamp":"2026-10-15T00:00:11Z","message":{"id":"msg_1","content":[{"type":"tool_use","id":"toolu_t1","name":"Bash","input":{"command":"ls | wc -l"}}],"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":100,"cache_creation_input_tokens":20}}}"#,
            r#"{"type":"assistant","uuid":"t-4","sessionId":"uuuu","timestamp":"2026-10-15T00:00:20Z","message":{"id":"msg_2","content":[{"type":"text","text":"Three."}],"usage":{"input_tokens":1,"output_tokens":2,"cache_read_input_tokens":3,"cache_creation_input_tokens":4}}}"#,
        ],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            around: None,
            commits: false,
            elsewhere: None,
            excerpt: None,
            hits: false,
            keep_pastes: false,
            lang: Lang::En,
            mentions: None,
            mentions_all: false,
            spawns: false,
            started: None,
            subagents: false,
            touches: false,
            usage: true,
        },
        &Query::default(),
        &masking(&[])?,
        || Records::new(ALL),
    )?;
    let first = Usage {
        input: 10,
        output: 5,
        cache_read: 100,
        cache_creation: 20,
    };
    let second = Usage {
        input: 1,
        output: 2,
        cache_read: 3,
        cache_creation: 4,
    };
    let tokens: Vec<Option<Usage>> = corpus.records.iter().map(usage).collect();
    check_eq(
        &tokens,
        &vec![None, Some(first), None, Some(second)],
        "per record",
    )?;
    let session = corpus.sessions.first().ok_or("no session")?;
    check_eq(
        &session.usage,
        &Usage {
            input: 11,
            output: 7,
            cache_read: 103,
            cache_creation: 24,
        },
        "per session",
    )?;
    Ok(())
}

#[test]
fn context_joins_the_windows_around_matches_and_stops_at_the_ends() -> TestResult {
    let text = "a\nhit 2\nc\nd\ne\nhit 6\ng";
    let grep = patterns(&["hit"], &[])?;
    for (context, want) in [
        (0, vec![(2, true), (6, true)]),
        (
            1,
            vec![
                (1, false),
                (2, true),
                (3, false),
                (5, false),
                (6, true),
                (7, false),
            ],
        ),
        (
            2,
            vec![
                (1, false),
                (2, true),
                (3, false),
                (4, false),
                (5, false),
                (6, true),
                (7, false),
            ],
        ),
        (
            usize::MAX,
            vec![
                (1, false),
                (2, true),
                (3, false),
                (4, false),
                (5, false),
                (6, true),
                (7, false),
            ],
        ),
    ] {
        let got: Vec<(usize, bool)> = excerpt(&[("text".to_owned(), text.into())], &grep, context)
            .iter()
            .map(|line| (line.line, line.hit))
            .collect();
        check_eq(&got, &want, &context.to_string())?;
    }
    Ok(())
}

/// The first match `grep` finds in a session of one prompt that says
/// `content`.
fn first_match_of(content: &str, grep: &[&str]) -> Result<FirstMatch, Box<dyn Error>> {
    let root = Root::new()?;
    let line = serde_json::json!({
        "type": "user",
        "uuid": "m-1",
        "sessionId": "mmmm",
        "timestamp": "2026-10-15T00:00:00Z",
        "message": {"role": "user", "content": content},
    })
    .to_string();
    root.write("-Users-alice-m/m.jsonl", "2026-10-15T01:00:00Z", &[&line])?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            mentions: Some(Types::CONVERSATION),
            ..Reading::default()
        },
        &Query {
            grep: patterns(grep, &[])?,
            ..Query::default()
        },
        &masking(&[])?,
        Prompts::default,
    )?;
    let found = corpus
        .sessions
        .first()
        .and_then(|session| session.first_match.clone())
        .ok_or("no first match")?;
    Ok(found)
}

#[test]
fn first_match_marks_where_the_patterns_matched_in_the_text_it_shows() -> TestResult {
    let long = format!("{}doc{}", "a".repeat(250), "b");
    let straddling = format!("{}document", "a".repeat(196));
    let spaced = format!("{} document", "a".repeat(199));
    for (name, content, grep, want_text, want_spans) in [
        (
            "the matched line",
            "intro\n  the   document  \nend".to_owned(),
            vec!["(?i)OCU"],
            "the document".to_owned(),
            vec![[5, 8]],
        ),
        (
            "whitespace collapsed inside a span",
            "the  big\tdog".to_owned(),
            vec!["big\\s+dog"],
            "the big dog".to_owned(),
            vec![[4, 11]],
        ),
        (
            "the whole text when no single line matched",
            "one\r\n two\nthree".to_owned(),
            vec!["(?s)one.*two", "(?s)o\\nth"],
            "one two three".to_owned(),
            vec![[0, 10]],
        ),
        (
            "a span past the cut is dropped",
            long,
            vec!["doc"],
            format!("{}\u{2026} (54 more characters)", "a".repeat(200)),
            vec![],
        ),
        (
            "a span across the cut is cut",
            straddling,
            vec!["document"],
            format!("{}docu\u{2026} (4 more characters)", "a".repeat(196)),
            vec![[196, 200]],
        ),
        (
            "a span cut after a space ends before it",
            spaced,
            vec!["a d"],
            format!("{} \u{2026} (8 more characters)", "a".repeat(199)),
            vec![[198, 199]],
        ),
    ] {
        let found = first_match_of(&content, &grep)?;
        check_eq(&(found.text, found.spans), &(want_text, want_spans), name)?;
    }
    Ok(())
}

#[test]
fn context_marks_where_a_hit_line_matched_and_nothing_on_the_lines_around() -> TestResult {
    let fields = [("text".to_owned(), "before\nthe document\r\nafter".into())];
    let got: Vec<(usize, Vec<[usize; 2]>)> = excerpt(&fields, &patterns(&[], &["OCU"])?, 1)
        .into_iter()
        .map(|line| (line.line, line.spans))
        .collect();
    check_eq(
        &got,
        &vec![(1, vec![]), (2, vec![[5, 8]]), (3, vec![])],
        "spans",
    )?;
    Ok(())
}

#[test]
fn context_keeps_each_field_apart_and_lists_nothing_without_a_pattern_to_find() -> TestResult {
    let fields = [
        ("input.old".to_owned(), "x\nhit".into()),
        ("input.new".to_owned(), "hit\r\ny".into()),
    ];
    let got: Vec<(String, usize, String)> = excerpt(&fields, &patterns(&["hit"], &[])?, 1)
        .into_iter()
        .map(|line| (line.field, line.line, line.text))
        .collect();
    check_eq(
        &got,
        &vec![
            ("input.old".to_owned(), 1, "x".to_owned()),
            ("input.old".to_owned(), 2, "hit".to_owned()),
            ("input.new".to_owned(), 1, "hit".to_owned()),
            ("input.new".to_owned(), 2, "y".to_owned()),
        ],
        "fields",
    )?;
    check_eq(
        &excerpt(&fields, &patterns(&["!hit"], &[])?, 1).len(),
        &0,
        "only an excluding pattern",
    )?;
    Ok(())
}

#[test]
fn a_line_without_a_response_id_is_a_response_of_its_own() -> TestResult {
    let root = Root::new()?;
    root.write(
        "-Users-alice-blog/vvvv.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"assistant","uuid":"v-1","sessionId":"vvvv","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"text","text":"Counting."},{"type":"tool_use","id":"toolu_v1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
            r#"{"type":"assistant","uuid":"v-2","sessionId":"vvvv","timestamp":"2026-10-15T00:00:20Z","message":{"content":[{"type":"text","text":"Done."}],"usage":{"input_tokens":2,"output_tokens":2,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
        ],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading::default(),
        &Query::default(),
        &masking(&[])?,
        || Records::new(ALL),
    )?;
    let inputs: Vec<Option<u64>> = corpus
        .records
        .iter()
        .map(|record| usage(record).map(|tokens| tokens.input))
        .collect();
    check_eq(&inputs, &vec![Some(1), None, Some(2)], "tokens")?;
    Ok(())
}

#[test]
fn commits_read_the_calls_and_their_results_without_the_tokens() -> TestResult {
    let root = Root::new()?;
    root.write(
        "-Users-alice-blog/gggg.jsonl",
        "2026-10-15T01:00:00Z",
        &[
            r#"{"type":"user","uuid":"g-1","sessionId":"gggg","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"commit it"}}"#,
            r#"{"type":"assistant","uuid":"g-2","sessionId":"gggg","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"tool_use","id":"toolu_g1","name":"Bash","input":{"command":"git commit -m x"}}]}}"#,
            r#"{"type":"user","uuid":"g-3","sessionId":"gggg","timestamp":"2026-10-15T00:00:20Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_g1","content":"[main 3c4d5e6] x"}]}}"#,
        ],
    )?;
    let corpus = collect(
        root.path(),
        &TimeZone::UTC,
        Reading {
            commits: true,
            ..Reading::default()
        },
        &Query::default(),
        &masking(&[])?,
        Prompts::default,
    )?;
    let hashes: Vec<String> = corpus
        .sessions
        .iter()
        .flat_map(|session| session.commits.iter().map(|made| made.hash.clone()))
        .collect();
    check_eq(&hashes, &vec!["3c4d5e6".to_owned()], "commits")?;
    Ok(())
}
