//! Tests for grouping records into the lines of `ccdig stats`.

mod properties;

use core::slice;

use jiff::tz::TimeZone;
use serde_json::{Value, json};

use super::{By, Grouping, Sort, spread, tally};
use crate::failure::Failure;
use crate::record::{
    AGENT, Durations, Group, Head, Kind, Prompt, Reply, Search, Source, Spawned, ToolCall,
    ToolResult, Touch, Turn,
};
use crate::redact::Counts;
use crate::testing::{TestResult, check_eq, zone};
use crate::transcript::entry::Usage;
use crate::when::Stamp;

/// The shared keys of a record in `session` at `time`.
fn head(session: &str, time: &str) -> Result<Head, String> {
    Ok(Head {
        agent: AGENT,
        agent_version: String::new(),
        session_id: session.to_owned(),
        session_title: format!("title of {session}"),
        session_title_then: String::new(),
        project: format!("project-{session}"),
        project_name: format!("project-{session}"),
        cwd: String::new(),
        git_branch: "main".to_owned(),
        timestamp: Stamp::parse_rfc3339(time).ok_or_else(|| format!("not RFC 3339: {time}"))?,
        turn: 0,
        masked: Counts::default(),
        meta_masked: Counts::default(),
    })
}

/// Where a record of `session` is: its own file, or a sub-agent's.
fn source(session: &str, subagent: &str) -> Source {
    let file = if subagent.is_empty() {
        format!("/p/{session}.jsonl")
    } else {
        format!("/p/{session}/subagents/{subagent}.jsonl")
    };
    Source {
        block: 0,
        file,
        line: 1,
        uuid: String::new(),
    }
}

/// A plain prompt.
fn prompt(session: &str, time: &str, text: &str) -> Result<Turn, String> {
    Ok(Turn::Prompt(Prompt {
        head: head(session, time)?,
        text: text.to_owned(),
        kind: Kind::Text,
        command: String::new(),
        options: Vec::new(),
        plan: String::new(),
        approved: None,
        output: String::new(),
        commented: false,
        unanswered: false,
        permission_mode: String::new(),
        superseded: false,
        redacted: false,
        source: source(session, ""),
        search: Search::default(),
        masked: Counts::default(),
        parent_uuid: String::new(),
        after: String::new(),
    }))
}

/// A reply by `model`, carrying `usage`.
fn reply(
    session: &str,
    time: &str,
    text: &str,
    model: &str,
    usage: Option<Usage>,
) -> Result<Turn, String> {
    Ok(Turn::Reply(Reply {
        head: head(session, time)?,
        text: text.to_owned(),
        is_final: Some(false),
        answers: None,
        response: 0,
        model: model.to_owned(),
        skill: String::new(),
        subagent: String::new(),
        spawned: Spawned::default(),
        usage,
        redacted: false,
        source: source(session, ""),
        search: Search::default(),
        masked: Counts::default(),
    }))
}

/// A call to `tool` with `input`, carrying `usage`.
fn call(
    session: &str,
    time: &str,
    tool: &str,
    input: Value,
    usage: Option<Usage>,
) -> Result<Turn, String> {
    Ok(Turn::Call(ToolCall {
        head: head(session, time)?,
        plan_missing: None,
        plan_source: None,
        tool: tool.to_owned(),
        input,
        tool_use_id: String::new(),
        touched: Touch::Nothing,
        result: None,
        result_timestamp: None,
        duration_ms: None,
        skill: String::new(),
        subagent: String::new(),
        spawned: Spawned::default(),
        usage,
        redacted: false,
        source: source(session, ""),
        search: Search::default(),
        model: "opus".to_owned(),
        masked: Counts::default(),
    }))
}

/// The result of a call to `tool`.
fn result(session: &str, time: &str, tool: &str, text: &str) -> Result<Turn, String> {
    Ok(Turn::Result(ToolResult {
        head: head(session, time)?,
        tool: tool.to_owned(),
        input: Value::Null,
        tool_use_id: String::new(),
        touched: Touch::Nothing,
        is_error: false,
        denial: String::new(),
        text: text.to_owned(),
        subagent: String::new(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(session, ""),
        search: Search::default(),
        skill: String::new(),
        masked: Counts::default(),
    }))
}

/// Tokens with `output` output tokens and `cache_read` read from the cache.
const fn tokens(output: u64, cache_read: u64) -> Usage {
    Usage {
        input: 1,
        output,
        cache_read,
        cache_creation: 0,
    }
}

/// Grouping by `by`, every group kept, the most records first.
fn by(by: &[By]) -> Grouping {
    Grouping {
        by: by.to_vec(),
        durations: false,
        empty: false,
        min_count: 0,
        patterns: Vec::new(),
        sort: Sort::Count,
        limit: None,
        usage: true,
        weeks: true,
    }
}

/// `turn` as one the including patterns at `hits` matched.
fn matched(mut turn: Turn, hits: &[usize]) -> Turn {
    let search = match turn {
        Turn::Prompt(ref mut inner) => &mut inner.search,
        Turn::Reply(ref mut inner) | Turn::Thinking(ref mut inner) => &mut inner.search,
        Turn::Call(ref mut inner) => &mut inner.search,
        Turn::Result(ref mut inner) => &mut inner.search,
        Turn::Summary(ref mut inner) => &mut inner.search,
    };
    search.hits = hits.to_vec();
    turn
}

/// Grouping by `--by grep` and `others`, with the including `patterns`.
fn by_grep(patterns: &[&str], others: &[By]) -> Grouping {
    let mut keys = vec![By::Grep];
    keys.extend_from_slice(others);
    Grouping {
        patterns: patterns.iter().map(|&pattern| pattern.to_owned()).collect(),
        sort: Sort::Key,
        ..by(&keys)
    }
}

#[test]
fn by_grep_counts_a_record_in_each_group_a_pattern_of_which_matched_it() -> TestResult {
    let records = [
        matched(
            prompt("s1", "2026-11-24T01:00:00Z", "commit and push")?,
            &[0, 1],
        ),
        matched(prompt("s2", "2026-11-25T01:00:00Z", "commit")?, &[0]),
        matched(prompt("s2", "2026-11-25T02:00:00Z", "push")?, &[1]),
    ];
    let groups = tally(
        &records,
        &by_grep(&["commit", "^push"], &[]),
        &TimeZone::UTC,
    )?;
    check_eq(
        &as_json(&groups)?,
        &json!([
            {
                "grep": "commit",
                "count": 2_u64,
                "chars": 21_u64,
                "session_count": 2_u64,
                "week_count": 1_u64,
                "first_at": "2026-11-24T01:00:00Z",
                "last_at": "2026-11-25T01:00:00Z",
                "empty_thinking_count": null,
                "call_durations_ms": null,
                "usage": null,
            },
            {
                "grep": "^push",
                "count": 2_u64,
                "chars": 19_u64,
                "session_count": 2_u64,
                "week_count": 1_u64,
                "first_at": "2026-11-24T01:00:00Z",
                "last_at": "2026-11-25T02:00:00Z",
                "empty_thinking_count": null,
                "call_durations_ms": null,
                "usage": null,
            },
        ]),
        "a line per pattern, by its text as typed, in the order typed",
    )?;
    Ok(())
}

#[test]
fn by_grep_sorted_by_key_follows_the_order_the_patterns_were_typed() -> TestResult {
    let records = [
        matched(prompt("s1", "2026-11-24T01:00:00Z", "alpha")?, &[1]),
        prompt("s1", "2026-11-24T01:00:01Z", "neither")?,
        matched(prompt("s2", "2026-11-24T01:00:02Z", "zeta")?, &[0]),
        matched(prompt("s1", "2026-11-24T01:00:03Z", "alpha")?, &[1]),
    ];
    let groups = tally(
        &records,
        &by_grep(&["zeta", "alpha"], &[By::Session]),
        &TimeZone::UTC,
    )?;
    let summary: Vec<(Value, Value)> = groups
        .iter()
        .map(|group| {
            (
                group.keys.get("grep").cloned().unwrap_or_default(),
                group.keys.get("session").cloned().unwrap_or_default(),
            )
        })
        .collect();
    check_eq(
        &summary,
        &vec![
            (json!("zeta"), json!("s2")),
            (json!("alpha"), json!("s1")),
            (Value::Null, json!("s1")),
        ],
        "zeta first as typed first, then alpha, then no pattern",
    )?;
    Ok(())
}

#[test]
fn by_grep_counts_a_pattern_given_twice_once() -> TestResult {
    let records = [
        matched(prompt("s1", "2026-11-24T01:00:00Z", "hi")?, &[0, 1]),
        matched(prompt("s1", "2026-11-24T01:00:01Z", "hi")?, &[1]),
    ];
    let groups = tally(&records, &by_grep(&["hi", "hi"], &[]), &TimeZone::UTC)?;
    let summary: Vec<(Value, usize)> = groups
        .iter()
        .map(|group| {
            (
                group.keys.get("grep").cloned().unwrap_or_default(),
                group.count,
            )
        })
        .collect();
    check_eq(
        &summary,
        &vec![(json!("hi"), 2)],
        "one line, each record once",
    )?;
    Ok(())
}

#[test]
fn by_grep_with_other_keys_makes_a_group_of_each_pair() -> TestResult {
    let records = [
        matched(prompt("s1", "2026-11-24T01:00:00Z", "a b")?, &[0, 1]),
        matched(prompt("s2", "2026-11-24T01:00:00Z", "a")?, &[0]),
    ];
    let groups = tally(
        &records,
        &by_grep(&["a", "b"], &[By::Session]),
        &TimeZone::UTC,
    )?;
    let summary: Vec<(Value, Value, usize)> = groups
        .iter()
        .map(|group| {
            (
                group.keys.get("grep").cloned().unwrap_or_default(),
                group.keys.get("session").cloned().unwrap_or_default(),
                group.count,
            )
        })
        .collect();
    check_eq(
        &summary,
        &vec![
            (json!("a"), json!("s1"), 1),
            (json!("a"), json!("s2"), 1),
            (json!("b"), json!("s1"), 1),
        ],
        "each pattern a record matched with each of its other keys",
    )?;
    Ok(())
}

#[test]
fn weeks_is_not_counted_when_fields_drops_it() -> TestResult {
    let records = [
        prompt("s1", "2026-11-24T01:00:00Z", "a")?,
        prompt("s1", "2026-12-24T01:00:00Z", "b")?,
    ];
    let grouping = Grouping {
        weeks: false,
        ..by(&[By::Session])
    };
    check_eq(
        &tally(&records, &grouping, &TimeZone::UTC)?
            .iter()
            .map(|group| group.weeks)
            .collect::<Vec<_>>(),
        &vec![None],
        "no weeks",
    )?;
    Ok(())
}

#[test]
fn weeks_counts_the_iso_weeks_of_the_records_but_not_by_week_or_day() -> TestResult {
    let records = [
        // Sunday and Monday in Tokyo: two weeks.
        prompt("s1", "2026-11-29T14:00:00Z", "a")?,
        prompt("s1", "2026-11-29T16:00:00Z", "b")?,
        prompt("s1", "2026-11-30T01:00:00Z", "c")?,
    ];
    let zone = zone("Asia/Tokyo")?;
    let weeks = |keys: &[By]| -> Result<Vec<Option<usize>>, Failure> {
        Ok(tally(&records, &by(keys), &zone)?
            .iter()
            .map(|group| group.weeks)
            .collect())
    };
    check_eq(&weeks(&[])?, &vec![Some(2)], "two weeks in all")?;
    check_eq(&weeks(&[By::Month])?, &vec![Some(2)], "by month")?;
    check_eq(&weeks(&[By::Week])?, &vec![Some(1), Some(1)], "1 by week")?;
    check_eq(&weeks(&[By::Day])?, &vec![Some(1); 2], "1 by day")?;
    Ok(())
}

#[test]
fn by_week_writes_its_monday_and_sunday_after_it() -> TestResult {
    let records = [
        prompt("s1", "2027-01-01T03:00:00Z", "new year")?,
        prompt("s1", "2027-01-04T03:00:00Z", "back")?,
    ];
    let grouping = Grouping {
        sort: Sort::Key,
        ..by(&[By::Week, By::Type])
    };
    let groups = tally(&records, &grouping, &TimeZone::UTC)?;
    let keys: Vec<Value> = groups
        .iter()
        .map(|group| Value::Object(group.keys.clone()))
        .collect();
    check_eq(
        &serde_json::to_string(&keys)?,
        &serde_json::to_string(&json!([
            {"week": "2026-W53", "week_start": "2026-12-28", "week_end": "2027-01-03", "type": "prompt"},
            {"week": "2027-W01", "week_start": "2027-01-04", "week_end": "2027-01-10", "type": "prompt"},
        ]))?,
        "the week's days, in the order written",
    )?;
    Ok(())
}

#[test]
fn usage_is_null_when_no_record_type_picked_carries_it() -> TestResult {
    let records = [prompt("s1", "2026-11-24T01:00:00Z", "hi")?];
    let grouping = Grouping {
        usage: false,
        ..by(&[])
    };
    let groups = tally(&records, &grouping, &TimeZone::UTC)?;
    let line = as_json(&groups)?;
    check_eq(
        &line
            .get(0)
            .and_then(Value::as_object)
            .and_then(|keys| keys.get("usage")),
        &Some(&Value::Null),
        "a null usage",
    )?;
    check_eq(
        &as_json(&tally(&records, &by(&[]), &TimeZone::UTC)?)?
            .get(0)
            .and_then(|keys| keys.get("usage"))
            .cloned(),
        &Some(Value::Null),
        "null when a type that carries it is picked",
    )?;
    Ok(())
}

/// The groups as JSON, to compare whole lines.
fn as_json(groups: &[Group]) -> Result<Value, serde_json::Error> {
    serde_json::to_value(groups)
}

#[test]
fn without_by_every_record_is_one_group() -> TestResult {
    let records = [
        prompt("s1", "2026-11-24T01:00:00Z", "hi")?,
        reply(
            "s1",
            "2026-11-24T01:00:05Z",
            "hello",
            "opus",
            Some(tokens(10, 100)),
        )?,
        call(
            "s2",
            "2026-11-25T02:00:00Z",
            "Bash",
            json!({"command": "ls"}),
            Some(tokens(20, 200)),
        )?,
    ];
    let groups = tally(&records, &by(&[]), &TimeZone::UTC)?;
    check_eq(
        &as_json(&groups)?,
        &json!([{
            "count": 3_u64,
            "chars": 23_u64,
            "session_count": 2_u64,
            "week_count": 1_u64,
            "first_at": "2026-11-24T01:00:00Z",
            "last_at": "2026-11-25T02:00:00Z",
            "empty_thinking_count": null,
            "call_durations_ms": null,
            "usage": {"input": 2_u64, "output": 30_u64, "cache_read": 300_u64, "cache_creation": 0_u64},
        }]),
        "one total line",
    )?;
    Ok(())
}

#[test]
fn no_records_make_one_line_of_none_without_by_and_no_groups_with_it() -> TestResult {
    let none = tally(&[], &by(&[]), &TimeZone::UTC)?;
    check_eq(
        &none.iter().map(|group| group.count).collect::<Vec<_>>(),
        &vec![0],
        "a line of 0",
    )?;
    check_eq(
        &tally(&[], &by(&[By::Tool]), &TimeZone::UTC)?.len(),
        &0,
        "no lines with --by",
    )?;
    Ok(())
}

#[test]
fn by_tool_puts_records_without_a_tool_last_and_writes_no_usage() -> TestResult {
    let records = [
        prompt("s1", "2026-11-24T01:00:00Z", "hi")?,
        call(
            "s1",
            "2026-11-24T01:00:01Z",
            "Read",
            json!({}),
            Some(tokens(5, 0)),
        )?,
        call("s1", "2026-11-24T01:00:02Z", "Bash", json!({}), None)?,
        result("s1", "2026-11-24T01:00:03Z", "Bash", "ok")?,
    ];
    let groups = tally(&records, &by(&[By::Tool]), &TimeZone::UTC)?;
    let summary: Vec<(Value, usize, Option<Usage>)> = groups
        .iter()
        .map(|group| {
            (
                group.keys.get("tool").cloned().unwrap_or_default(),
                group.count,
                group.usage.tokens(),
            )
        })
        .collect();
    check_eq(
        &summary,
        &vec![
            (json!("Bash"), 2, None),
            (json!("Read"), 1, None),
            (Value::Null, 1, None),
        ],
        "most first, then by key, null last",
    )?;
    Ok(())
}

#[test]
fn by_session_adds_what_records_session_needs_and_drops_sessions() -> TestResult {
    let mut subagent_reply = reply("s1", "2026-11-24T01:00:00Z", "from the agent", "", None)?;
    if let Turn::Reply(ref mut inner) = subagent_reply {
        inner.subagent = "agent-a".to_owned();
        inner.source = source("s1", "agent-a");
    }
    let records = [
        subagent_reply,
        prompt("s1", "2026-11-24T01:00:01Z", "hi")?,
        prompt("s2", "2026-11-24T02:00:00Z", "yo")?,
    ];
    let groups = tally(&records, &by(&[By::Session]), &TimeZone::UTC)?;
    let first = groups.first().ok_or("no groups")?;
    check_eq(
        &as_json(slice::from_ref(first))?,
        &json!([{
            "session": "s1",
            "session_title": "title of s1",
            "project": "project-s1",
            "file": "/p/s1.jsonl",
            "count": 2_u64,
            "chars": 16_u64,
            "session_count": 1_u64,
            "week_count": 1_u64,
            "first_at": "2026-11-24T01:00:00Z",
            "last_at": "2026-11-24T01:00:01Z",
            "empty_thinking_count": null,
            "call_durations_ms": null,
            "usage": null,
        }]),
        "the session's own file, not the sub-agent's",
    )?;
    check_eq(&groups.len(), &2, "one line per session")?;
    Ok(())
}

#[test]
fn by_model_counts_the_tokens_a_tool_call_carries_for_its_response() -> TestResult {
    let records = [
        // The reply was left out, so the call carries the response's tokens.
        call(
            "s1",
            "2026-11-24T01:00:00Z",
            "Bash",
            json!({}),
            Some(tokens(7, 70)),
        )?,
        reply(
            "s1",
            "2026-11-24T01:00:05Z",
            "a",
            "haiku",
            Some(tokens(3, 30)),
        )?,
        prompt("s1", "2026-11-24T01:00:06Z", "hi")?,
    ];
    let groups = tally(&records, &by(&[By::Model]), &TimeZone::UTC)?;
    let summary: Vec<(Value, Option<u64>)> = groups
        .iter()
        .map(|group| {
            (
                group.keys.get("model").cloned().unwrap_or_default(),
                group.usage.tokens().map(|tokens| tokens.output),
            )
        })
        .collect();
    check_eq(
        &summary,
        &vec![
            (json!("haiku"), Some(3)),
            (json!("opus"), Some(7)),
            (Value::Null, None),
        ],
        "per model, a prompt carrying none",
    )?;
    Ok(())
}

/// Three sessions: `a` with one long reply, `b` with three short ones and
/// the most cache reads, and `c` with two and the most output.
fn three_sessions() -> Result<Vec<Turn>, String> {
    Ok(vec![
        reply(
            "a",
            "2026-11-24T01:00:00Z",
            "a long reply",
            "",
            Some(tokens(1, 1)),
        )?,
        reply("b", "2026-11-24T01:00:00Z", "b", "", Some(tokens(1, 50)))?,
        reply("b", "2026-11-24T01:00:01Z", "b", "", None)?,
        reply("b", "2026-11-24T01:00:02Z", "b", "", None)?,
        reply("c", "2026-11-24T01:00:00Z", "c", "", Some(tokens(9, 0)))?,
        reply("c", "2026-11-24T01:00:01Z", "c", "", None)?,
    ])
}

/// The sessions of the groups, in order.
fn sessions_of(groups: &[Group]) -> Vec<Value> {
    groups
        .iter()
        .map(|group| group.keys.get("session").cloned().unwrap_or_default())
        .collect()
}

#[test]
fn sort_orders_the_most_first_or_by_key() -> TestResult {
    let records = three_sessions()?;
    for (sort, want) in [
        (Sort::Count, ["b", "c", "a"]),
        (Sort::Chars, ["a", "b", "c"]),
        (Sort::Output, ["c", "a", "b"]),
        (Sort::CacheRead, ["b", "a", "c"]),
        (Sort::Key, ["a", "b", "c"]),
    ] {
        let grouping = Grouping {
            sort,
            ..by(&[By::Session])
        };
        check_eq(
            &sessions_of(&tally(&records, &grouping, &TimeZone::UTC)?),
            &want.map(Value::from).to_vec(),
            &format!("{sort:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn min_count_drops_small_groups_and_limit_keeps_the_first_after_sorting() -> TestResult {
    let records = three_sessions()?;
    for (min_count, limit, want) in [
        (2, None, vec!["b", "c"]),
        (0, Some(1), vec!["b"]),
        (3, Some(5), vec!["b"]),
        (4, None, vec![]),
    ] {
        let grouping = Grouping {
            limit,
            min_count,
            ..by(&[By::Session])
        };
        check_eq(
            &sessions_of(&tally(&records, &grouping, &TimeZone::UTC)?),
            &want.into_iter().map(Value::from).collect::<Vec<_>>(),
            &format!("--min-count {min_count} --limit {limit:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn the_time_keys_follow_the_zone_and_combine_with_others() -> TestResult {
    let records = [
        prompt("s1", "2026-11-29T14:00:00Z", "sunday in utc")?,
        prompt("s1", "2026-11-29T16:00:00Z", "monday in tokyo")?,
    ];
    let zone = zone("Asia/Tokyo")?;
    let groups = tally(
        &records,
        &Grouping {
            sort: Sort::Key,
            ..by(&[By::Week, By::Day, By::Month, By::Type])
        },
        &zone,
    )?;
    let keys: Vec<Value> = groups
        .iter()
        .map(|group| Value::Object(group.keys.clone()))
        .collect();
    check_eq(
        &keys,
        &vec![
            json!({"week": "2026-W48", "week_start": "2026-11-23", "week_end": "2026-11-29", "day": "2026-11-29", "month": "2026-11", "type": "prompt"}),
            json!({"week": "2026-W49", "week_start": "2026-11-30", "week_end": "2026-12-06", "day": "2026-11-30", "month": "2026-11", "type": "prompt"}),
        ],
        "the keys in the order --by names them",
    )?;
    Ok(())
}

#[test]
fn by_session_writes_an_empty_project_as_null_as_by_project_does() -> TestResult {
    let mut turn = prompt("s1", "2026-11-24T01:00:00Z", "hi")?;
    if let Turn::Prompt(ref mut inner) = turn {
        inner.head.project = String::new();
    }
    for keys in [&[By::Session][..], &[By::Session, By::Project][..]] {
        let groups = tally(slice::from_ref(&turn), &by(keys), &TimeZone::UTC)?;
        check_eq(
            &groups
                .first()
                .and_then(|group| group.keys.get("project"))
                .cloned(),
            &Some(Value::Null),
            &format!("{keys:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn the_type_and_kind_keys_hold_the_names_records_writes() -> TestResult {
    let mut slash = prompt("s1", "2026-11-24T01:00:00Z", "/x")?;
    if let Turn::Prompt(ref mut inner) = slash {
        inner.kind = Kind::Slash;
    }
    let records = [
        slash,
        reply("s1", "2026-11-24T01:00:01Z", "a", "", None)?,
        call("s1", "2026-11-24T01:00:02Z", "Bash", json!({}), None)?,
        result("s1", "2026-11-24T01:00:03Z", "Bash", "")?,
    ];
    for turn in &records {
        let written = serde_json::to_value(turn)?;
        let groups = tally(
            slice::from_ref(turn),
            &by(&[By::Type, By::Kind]),
            &TimeZone::UTC,
        )?;
        let keys = &groups.first().ok_or("no group")?.keys;
        check_eq(&keys.get("type"), &written.get("type"), "type")?;
        let kind = written.get("kind").cloned().unwrap_or(Value::Null);
        check_eq(&keys.get("kind"), &Some(&kind), "kind")?;
    }
    Ok(())
}

/// A thinking block of `model` with `text`, empty when it kept none.
fn thought(session: &str, time: &str, text: &str, model: &str) -> Result<Turn, String> {
    let Turn::Reply(block) = reply(session, time, text, model, None)? else {
        return Err("reply makes a reply".to_owned());
    };
    Ok(Turn::Thinking(block))
}

#[test]
fn thinking_without_text_counts_as_empty_but_still_places_the_group() -> TestResult {
    let records = vec![
        thought("s1", "2026-10-13T01:00:00Z", "", "opus")?,
        thought("s1", "2026-10-13T01:01:00Z", "plan", "opus")?,
        thought("s2", "2026-10-13T01:05:00Z", "", "sonnet")?,
    ];
    let grouping = Grouping {
        empty: true,
        ..by(&[By::Model])
    };
    check_eq(
        &as_json(&tally(&records, &grouping, &TimeZone::UTC)?)?,
        &json!([
            {
                "model": "opus",
                "count": 1_i32,
                "empty_thinking_count": 1_i32,
                "chars": 4_i32,
                "session_count": 1_i32,
                "week_count": 1_i32,
                "first_at": "2026-10-13T01:00:00Z",
                "last_at": "2026-10-13T01:01:00Z",
                "call_durations_ms": null,
                "usage": null,
            },
            {
                "model": "sonnet",
                "count": 0_i32,
                "empty_thinking_count": 1_i32,
                "chars": 0_i32,
                "session_count": 1_i32,
                "week_count": 1_i32,
                "first_at": "2026-10-13T01:05:00Z",
                "last_at": "2026-10-13T01:05:00Z",
                "call_durations_ms": null,
                "usage": null,
            },
        ]),
        "groups",
    )?;
    let at_least_one = Grouping {
        min_count: 1,
        ..grouping
    };
    check_eq(
        &tally(&records, &at_least_one, &TimeZone::UTC)?
            .iter()
            .map(|group| group.keys.get("model").cloned())
            .collect::<Vec<_>>(),
        &vec![Some(json!("opus")), Some(json!("sonnet"))],
        "--min-count counts the blocks without text too",
    )?;
    let plain = tally(&records, &by(&[By::Model]), &TimeZone::UTC)?;
    check_eq(
        &plain.iter().map(|group| group.empty).collect::<Vec<_>>(),
        &vec![None, None],
        "not written without --type thinking",
    )?;
    Ok(())
}

#[test]
fn spread_takes_nearest_rank_percentiles() -> TestResult {
    for (values, want) in [
        (vec![], None),
        (
            vec![300, 100, 1_000, 200, 500, 400, 700, 600, 900, 800],
            Some(Durations {
                count: 10,
                median: 500,
                p90: 900,
                p95: 1_000,
                max: 1_000,
            }),
        ),
        (
            vec![7],
            Some(Durations {
                count: 1,
                median: 7,
                p90: 7,
                p95: 7,
                max: 7,
            }),
        ),
    ] {
        check_eq(&spread(values.clone()), &want, &format!("{values:?}"))?;
    }
    Ok(())
}
