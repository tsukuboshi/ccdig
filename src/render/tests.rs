//! Tests for the writers, against snapshots.

mod html;
mod properties;
mod view;

use core::error::Error;
use core::slice::from_ref;

use jiff::tz::TimeZone;
use pulldown_cmark::html::push_html;
use pulldown_cmark::{Options, Parser};
use serde::Serialize;
use serde_json::json;

use super::Omitted;
use super::digest::{Limits, digest};
use super::json::{Fields, Run, document, lines};
use super::markdown;
use super::view::Fact;
use super::words;
use crate::record::{
    AGENT, Asked, Choice, FirstMatch, Group, GroupDurations, GroupUsage, Head, Kind, MatchCounts,
    MatchLine, Outcome, Prompt, RECORD_KEYS, Reply, SESSION_KEYS, STATS_KEYS, Search, Session,
    Source, Spawned, Summary, ToolCall, ToolResult, Touch, Turn,
};
use crate::redact::Counts;
use crate::stats::{By, Grouping, columns, tally};
use crate::testing::{TestResult, check_eq, snapshot, zone};
use crate::text::{Lang, Span};
use crate::transcript::entry::Usage;
use crate::when::Stamp;

/// A sub-agent's transcript file in the blog session.
const AGENT_FILE: &str =
    "/home/alice/.claude/projects/-Users-alice-blog/1111/subagents/agent-7.jsonl";

/// The blog session's transcript file.
const BLOG_FILE: &str = "/home/alice/.claude/projects/-Users-alice-blog/1111.jsonl";

/// The blog session's ID.
const BLOG_SESSION: &str = "11111111-1111-4111-8111-111111111111";

/// A time from an RFC 3339 string.
fn at(text: &str) -> Result<Stamp, String> {
    Stamp::parse_rfc3339(text).ok_or_else(|| format!("not RFC 3339: {text}"))
}

/// The shared keys of a record in the blog session at `time`.
fn blog_head(time: &str) -> Result<Head, String> {
    Ok(Head {
        masked: Counts::default(),
        agent: AGENT,
        agent_version: String::new(),
        session_id: BLOG_SESSION.to_owned(),
        session_title: "Weekly report draft".to_owned(),
        session_title_then: "Weekly report draft".to_owned(),
        project: "-Users-alice-blog".to_owned(),
        project_name: "blog".to_owned(),
        cwd: "/Users/alice/blog".to_owned(),
        git_branch: "main".to_owned(),
        timestamp: at(time)?,
        turn: 0,
        meta_masked: Counts::default(),
    })
}

/// A plain prompt with only the fields the digest and grouping look at.
fn bare_prompt(head: Head, file: &str, text: &str) -> Prompt {
    Prompt {
        permission_mode: String::new(),
        superseded: false,
        parent_uuid: String::new(),
        after: String::new(),
        masked: Counts::default(),
        head,
        text: text.to_owned(),
        kind: Kind::Text,
        command: String::new(),
        options: Vec::new(),
        plan: String::new(),
        approved: None,
        output: String::new(),
        commented: false,
        unanswered: false,
        redacted: false,
        source: source(file, 0, ""),
        search: Search::default(),
    }
}

/// A record's location.
fn source(file: &str, line: usize, uuid: &str) -> Source {
    Source {
        block: 0,
        file: file.to_owned(),
        line,
        uuid: uuid.to_owned(),
    }
}

/// Two sample prompts.
fn sample_prompts() -> Result<Vec<Prompt>, String> {
    Ok(vec![
        Prompt {
            permission_mode: String::new(),
            superseded: false,
            parent_uuid: String::new(),
        after: String::new(),
            masked: Counts::default(),
            head: blog_head("2026-10-13T01:23:45.678Z")?,
            text: "/weekly-report last week".to_owned(),
            kind: Kind::Slash,
            command: "/weekly-report".to_owned(),
            options: Vec::new(),
            plan: String::new(),
            approved: None,
            output: String::new(),
            commented: false,
            unanswered: false,
            redacted: false,
            source: source(BLOG_FILE, 4, "u-1"),
            search: Search::default(),
        },
        Prompt {
            permission_mode: String::new(),
            superseded: false,
            parent_uuid: String::new(),
        after: String::new(),
            masked: Counts::default(),
            head: blog_head("2026-10-13T01:30:00Z")?,
            text: "keep <b> tags & \u{65e5}\u{672c}\u{8a9e} as is\nexport AWS_SECRET_ACCESS_KEY=***REDACTED***".to_owned(),
            kind: Kind::Text,
            command: String::new(),
            options: Vec::new(),
            plan: String::new(),
            approved: None,
            output: String::new(),
            commented: false,
            unanswered: false,
            redacted: true,
            source: source(BLOG_FILE, 9, "u-2"),
            search: Search::default(),
        },
    ])
}

/// A sample session.
fn sample_session() -> Result<Session, String> {
    Ok(Session {
        usage: Usage::default(),
        masked: Counts::default(),
        agent: AGENT,
        id: BLOG_SESSION.to_owned(),
        last_title: "Weekly report | draft".to_owned(),
        titles: vec!["Weekly report | draft".to_owned()],
        project: "-Users-alice-blog".to_owned(),
        project_name: "blog".to_owned(),
        cwd: "/Users/alice/blog".to_owned(),
        git_branch: "main".to_owned(),
        branches: vec!["main".to_owned()],
        file: BLOG_FILE.to_owned(),
        mtime: at("2026-10-13T02:00:00Z")?,
        started_at: at("2026-10-13T01:23:45.678Z")?,
        ended_at: at("2026-10-13T01:30:00Z")?,
        prompt_count: 2,
        first_prompt: "Draft the weekly report from these notes".to_owned(),
        match_counts: None,
        first_match: None,
        read_match: None,
        models: vec!["claude-fable-5-2".to_owned(), "claude-haiku-5-5".to_owned()],
        commits: Vec::new(),
        resume: Some("cd /Users/alice/blog && claude --resume aaaa".to_owned()),
        resume_unavailable: None,
    })
}

/// Two lines of `ccdig stats --by session`: one with tokens, and one
/// without a title or any.
fn sample_groups() -> Result<Vec<Group>, Box<dyn Error>> {
    let keys = |session: &str, title: Option<&str>| {
        serde_json::from_value(json!({
            "session": session,
            "session_title": title,
            "project": "-Users-alice-blog",
            "file": format!("/home/alice/.claude/projects/-Users-alice-blog/{session}.jsonl"),
        }))
    };
    Ok(vec![
        Group {
            keys: keys(BLOG_SESSION, Some("Weekly report | draft"))?,
            count: 12,
            empty: None,
            chars: 3_456,
            sessions: Some(1),
            weeks: Some(1),
            first: Some(at("2026-10-13T01:23:45.678Z")?),
            last: Some(at("2026-10-13T02:00:00Z")?),
            usage: GroupUsage::Tokens(Usage {
                input: 10,
                output: 2_000,
                cache_read: 30_000,
                cache_creation: 400,
            }),
            duration_ms: GroupDurations::Omitted,
        },
        Group {
            keys: keys("22222222-2222-4222-8222-222222222222", None)?,
            count: 1,
            empty: None,
            chars: 0,
            sessions: Some(1),
            weeks: Some(1),
            first: Some(at("2026-10-14T00:05:00Z")?),
            last: Some(at("2026-10-14T00:05:00Z")?),
            usage: GroupUsage::Null,
            duration_ms: GroupDurations::Omitted,
        },
    ])
}

/// `prompts` as the records `ccdig records --type prompt` writes.
fn prompt_turns(prompts: Vec<Prompt>) -> Vec<Turn> {
    prompts.into_iter().map(Turn::Prompt).collect()
}

/// Asia/Tokyo, where the Markdown samples show their times.
fn tokyo() -> Result<TimeZone, jiff::Error> {
    zone("Asia/Tokyo")
}

#[test]
fn prompts_as_json_lines() -> TestResult {
    snapshot(
        "render/prompts.jsonl",
        &lines(&prompt_turns(sample_prompts()?), &Fields::default())?,
    )
}

#[test]
fn prompts_as_a_json_document() -> TestResult {
    let prompts = prompt_turns(sample_prompts()?);
    snapshot(
        "render/prompts.json",
        &document(
            "strict-v3",
            "0.1.0",
            &Run::default(),
            prompts.get(..1).ok_or("no prompts")?,
            &Fields::default(),
        )?,
    )
}

#[test]
fn an_empty_json_document_has_an_empty_list() -> TestResult {
    snapshot(
        "render/empty.json",
        &document::<Prompt>(
            "strict-v3",
            "0.1.0",
            &Run::default(),
            &[],
            &Fields::default(),
        )?,
    )
}

#[test]
fn prompts_as_markdown() -> TestResult {
    let mut prompts = sample_prompts()?;
    prompts.push(Prompt {
        head: Head {
            session_id: "22222222-2222-4222-8222-222222222222".to_owned(),
            session_title: String::new(),
            project: "-Users-alice-notes".to_owned(),
            cwd: String::new(),
            git_branch: String::new(),
            ..blog_head("2026-10-14T00:05:00Z")?
        },
        ..bare_prompt(
            blog_head("2026-10-14T00:05:00Z")?,
            "",
            "# not a heading\nfix this:\n```go\nfmt.Println(1)\n```",
        )
    });
    snapshot(
        "render/prompts.md",
        &markdown::records(
            &prompt_turns(prompts),
            &tokyo()?,
            &Fields::default(),
            Lang::En,
            &Omitted::default(),
        )?,
    )
}

#[test]
fn sessions_as_json_lines() -> TestResult {
    snapshot(
        "render/sessions.jsonl",
        &lines(&[sample_session()?], &Fields::default())?,
    )
}

#[test]
fn sessions_as_a_markdown_table() -> TestResult {
    snapshot(
        "render/sessions.md",
        &markdown::sessions(
            &[sample_session()?],
            &tokyo()?,
            (false, &[]),
            &Fields::default(),
            Lang::En,
        )?,
    )
}

#[test]
fn the_sessions_table_shows_when_each_ended_its_branch_models_and_first_prompt_when_named()
-> TestResult {
    let table = markdown::sessions(
        &[sample_session()?],
        &tokyo()?,
        (false, &[]),
        &fields(
            &[
                "started_at",
                "ended_at",
                "session",
                "project",
                "cwd",
                "branch",
                "prompt_count",
                "match_counts",
                "first_match",
                "models",
                "first_prompt",
                "session_titles",
            ],
            &[],
        ),
        Lang::En,
    )?;
    let header = "| Started | Ended | Session | Project | Cwd | Branch | Prompts | Models | First prompt | Title |";
    check_eq(&table.contains(header), &true, &table)?;
    let row = "| 2026-10-13T10:23:45+09:00 | 2026-10-13T10:30:00+09:00 | `11111111` | `blog` | `/Users/alice/blog` | `main` | 2 | `claude-fable-5-2`, `claude-haiku-5-5` | Draft the weekly report from these notes | Weekly report \\| draft |";
    check_eq(&table.contains(row), &true, &table)?;
    let mut bare = sample_session()?;
    bare.models.clear();
    bare.git_branch.clear();
    bare.cwd.clear();
    let narrow = markdown::sessions(
        &[bare],
        &tokyo()?,
        (false, &[]),
        &fields(
            &[
                "started_at",
                "session",
                "project",
                "cwd",
                "branch",
                "prompt_count",
                "models",
                "session_titles",
            ],
            &[],
        ),
        Lang::En,
    )?;
    check_eq(
        &narrow
            .contains("| Started | Session | Project | Cwd | Branch | Prompts | Models | Title |"),
        &true,
        &format!("--fields leaves the columns out: {narrow}"),
    )?;
    check_eq(
        &narrow.contains("| `blog` |  |  | 2 |  | Weekly report"),
        &true,
        &format!("no cwd, branch, or models leaves the cells empty: {narrow}"),
    )?;
    Ok(())
}

#[test]
fn stats_as_json_lines_and_a_markdown_table() -> TestResult {
    let groups = sample_groups()?;
    snapshot("render/stats.jsonl", &lines(&groups, &Fields::default())?)?;
    snapshot(
        "render/stats.md",
        &markdown::stats(
            &groups,
            &columns(&[By::Session]),
            &tokyo()?,
            &Fields::default(),
            Lang::En,
        )?,
    )
}

#[test]
fn sessions_and_stats_tables_in_japanese() -> TestResult {
    snapshot(
        "render/sessions-ja.md",
        &markdown::sessions(
            &[sample_session()?],
            &tokyo()?,
            (true, &[]),
            &Fields::default(),
            Lang::Ja,
        )?,
    )?;
    snapshot(
        "render/stats-ja.md",
        &markdown::stats(
            &sample_groups()?,
            &columns(&[By::Session]),
            &tokyo()?,
            &Fields::default(),
            Lang::Ja,
        )?,
    )
}

#[test]
fn stats_by_a_key_without_a_value_leaves_the_cell_empty_and_counts_sessions() -> TestResult {
    let group = Group {
        keys: serde_json::from_value(json!({"tool": null}))?,
        sessions: Some(2),
        ..sample_groups()?.swap_remove(1)
    };
    snapshot(
        "render/stats-tool.md",
        &markdown::stats(
            &[group],
            &columns(&[By::Tool]),
            &TimeZone::UTC,
            &Fields::default(),
            Lang::En,
        )?,
    )
}

#[test]
fn stats_by_week_without_usage_have_its_days_and_no_token_columns() -> TestResult {
    let group = Group {
        keys: serde_json::from_value(json!({
            "week": "2026-W53",
            "week_start": "2026-12-28",
            "week_end": "2027-01-03",
        }))?,
        sessions: Some(1),
        weeks: None,
        usage: GroupUsage::Omitted,
        ..sample_groups()?.swap_remove(1)
    };
    let out = markdown::stats(
        &[group],
        &columns(&[By::Week]),
        &TimeZone::UTC,
        &Fields::default(),
        Lang::En,
    )?;
    check_eq(
        &out.lines().nth(4),
        &Some(
            "| Week | Week start | Week end | Count | Chars | Session count | First at | Last at |",
        ),
        &out,
    )?;
    check_eq(
        &out.lines().nth(6),
        &Some(
            "| `2026-W53` | `2026-12-28` | `2027-01-03` | 1 | 0 | 1 | 2026-10-14T00:05:00+00:00 | 2026-10-14T00:05:00+00:00 |",
        ),
        &out,
    )?;
    Ok(())
}

#[test]
fn markdown_groups_by_file_not_by_session_id() -> TestResult {
    let head = blog_head("2026-10-13T01:00:00Z")?;
    let out = markdown::records(
        &prompt_turns(vec![
            bare_prompt(head.clone(), "/a.jsonl", "one"),
            bare_prompt(head, "/b.jsonl", "two"),
        ]),
        &TimeZone::UTC,
        &Fields::default(),
        Lang::En,
        &Omitted::default(),
    )?;
    check_eq(&out.matches("\n## ").count(), &2, "session headings")?;
    Ok(())
}

#[test]
fn markdown_record_headings_tell_apart_records_within_a_minute() -> TestResult {
    let out = markdown::records(
        &prompt_turns(vec![
            bare_prompt(blog_head("2026-10-13T01:00:05Z")?, BLOG_FILE, "one"),
            bare_prompt(blog_head("2026-10-13T01:00:40Z")?, BLOG_FILE, "two"),
        ]),
        &tokyo()?,
        &Fields::default(),
        Lang::En,
        &Omitted::default(),
    )?;
    for heading in [
        "### 2026-10-13T10:00:05+09:00 - Prompt - `11111111`\n",
        "### 2026-10-13T10:00:40+09:00 - Prompt - `11111111`\n",
    ] {
        check_eq(&out.contains(heading), &true, heading)?;
    }
    Ok(())
}

#[test]
fn line_separators_are_escaped_in_json() -> TestResult {
    let prompt = bare_prompt(
        blog_head("2026-10-13T01:00:00Z")?,
        "/a.jsonl",
        "a\u{2028}b\u{2029}c",
    );
    let out = lines(&[prompt], &Fields::default())?;
    check_eq(
        &out.contains("\"text\":\"a\\u2028b\\u2029c\""),
        &true,
        "escaped",
    )?;
    Ok(())
}

#[test]
fn the_digest_cuts_prompts_and_sessions_to_the_limits() -> TestResult {
    let blog = |time: &str, text: &str| -> Result<Prompt, String> {
        Ok(bare_prompt(
            Head {
                masked: Counts::default(),
                session_title: "Weekly report".to_owned(),
                ..blog_head(time)?
            },
            "/a.jsonl",
            text,
        ))
    };
    let other = bare_prompt(
        Head {
            masked: Counts::default(),
            session_title: String::new(),
            project: "-Users-alice-notes".to_owned(),
            cwd: String::new(),
            ..blog_head("2026-10-14T00:00:00Z")?
        },
        "/b.jsonl",
        "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{3068}\u{3066}\u{3082}\u{9577}\u{3044}\u{4f9d}\u{983c}\u{6587}\u{3067}\u{3059}",
    );
    let prompts = vec![
        blog("2026-10-13T01:00:00Z", "short one")?,
        blog("2026-10-13T02:00:00Z", "this   is\n a long prompt")?,
        blog("2026-10-13T03:00:00Z", "third")?,
        blog("2026-10-13T04:00:00Z", "fourth")?,
        blog("2026-10-13T05:00:00Z", "fifth")?,
        other,
    ];
    let limits = Limits {
        prompt: Span { skip: 0, take: 10 },
        session_chars: 25,
    };
    snapshot(
        "render/digest.md",
        &digest(&prompts, &tokyo()?, limits, Lang::En)?,
    )
}

#[test]
fn the_digest_in_japanese() -> TestResult {
    let at = |time: &str, kind: Kind, text: &str, after: &str| -> Result<Prompt, String> {
        Ok(Prompt {
            kind,
            after: after.to_owned(),
            ..bare_prompt(
                Head {
                    session_title: String::new(),
                    ..blog_head(time)?
                },
                "/a.jsonl",
                text,
            )
        })
    };
    let prompts = vec![
        at(
            "2026-10-13T01:00:00Z",
            Kind::Text,
            "see <pasted_content id=\"1\">xyz</pasted_content id=\"1\">",
            "Which one?",
        )?,
        at("2026-10-13T01:01:00Z", Kind::Answer, "\"A?\"=\"a\"", "")?,
        at("2026-10-13T01:02:00Z", Kind::Answer, "\"B?\"=\"b\"", "")?,
        at("2026-10-13T01:03:00Z", Kind::Plan, "the plan", "")?,
        at("2026-10-13T01:04:00Z", Kind::Rejection, "not that", "")?,
        at("2026-10-13T01:05:00Z", Kind::Text, "one more", "")?,
        at("2026-10-13T01:06:00Z", Kind::Text, "and another", "")?,
    ];
    let limits = Limits {
        prompt: Span { skip: 0, take: 300 },
        session_chars: 70,
    };
    snapshot(
        "render/digest-ja.md",
        &digest(&prompts, &tokyo()?, limits, Lang::Ja)?,
    )
}

#[test]
fn every_stats_column_has_a_japanese_heading() -> TestResult {
    let keys = STATS_KEYS
        .into_iter()
        .filter(|&key| key != "usage" && key != "call_durations_ms")
        .chain([
            "input",
            "output",
            "cache_read",
            "cache_creation",
            "median_ms",
            "p90_ms",
            "p95_ms",
            "max_ms",
        ]);
    for key in keys {
        check_eq(&words::stats_column_ja(key).is_some(), &true, key)?;
    }
    Ok(())
}

#[test]
fn a_title_is_one_escaped_line_or_named_untitled() -> TestResult {
    let title = concat!(
        "title | with pipe\n## fake section <img src=x onerror=alert(1)> ",
        "[x](javascript:alert(1)) \u{202E}evil",
    );
    let want = concat!(
        "title \\| with pipe ## fake section \\<img src=x onerror=alert(1)> ",
        "\\[x\\](javascript:alert(1)) \u{FFFD}evil",
    );
    check_eq(
        words::title(Lang::En, title).as_str(),
        want,
        "hostile title",
    )?;
    for blank in ["", " \n\t "] {
        check_eq(
            words::title(Lang::En, blank).as_str(),
            "(untitled)",
            "blank title",
        )?;
    }
    Ok(())
}

#[test]
fn the_words_no_snapshot_shows_are_in_japanese() -> TestResult {
    // (name, what it gave, what it should give)
    for (name, got, want) in [
        (
            "the prompts the digest left out",
            words::omitted(Lang::Ja, 2),
            // - (ほか 2 件のプロンプトを省略。--max-session-chars を上げるか、--kind で絞ると表示されます)
            "- (\u{307b}\u{304b} 2 \u{4ef6}\u{306e}\u{30d7}\u{30ed}\u{30f3}\u{30d7}\u{30c8}\u{3092}\u{7701}\u{7565}\u{3002}--max-session-chars \u{3092}\u{4e0a}\u{3052}\u{308b}\u{304b}\u{3001}--kind \u{3067}\u{7d5e}\u{308b}\u{3068}\u{8868}\u{793a}\u{3055}\u{308c}\u{307e}\u{3059})\n",
        ),
        (
            "an unknown tool",
            words::unknown_tool(Lang::Ja).to_owned(),
            "(\u{4e0d}\u{660e})",
        ),
        (
            "an untitled session, blank",
            words::title(Lang::Ja, " \n "),
            "(\u{7121}\u{984c})",
        ),
        (
            "a description",
            words::fact(Lang::Ja, &Fact::Description("")).to_owned(),
            "\u{8aac}\u{660e}",
        ),
        (
            "one line of a field",
            words::lines(Lang::Ja, Some("`input.command`"), 3, 3, &[], &[]),
            // `input.command` 3 行目
            "`input.command` 3 \u{884c}\u{76ee}",
        ),
        (
            "lines with several matched",
            words::lines(Lang::Ja, None, 3, 6, &["4".to_owned(), "5".to_owned()], &[]),
            // 3-6 行目、一致 4、5
            "3-6 \u{884c}\u{76ee}\u{3001}\u{4e00}\u{81f4} 4\u{3001}5",
        ),
        (
            "the masks counted",
            words::masked(Lang::Ja, &[("email".to_owned(), 2)]),
            // マスク: email 2 件
            "\u{30de}\u{30b9}\u{30af}: email 2 \u{4ef6}",
        ),
        (
            "nothing masked",
            words::masked(Lang::Ja, &[]),
            // マスクしたものはありません
            "\u{30de}\u{30b9}\u{30af}\u{3057}\u{305f}\u{3082}\u{306e}\u{306f}\u{3042}\u{308a}\u{307e}\u{305b}\u{3093}",
        ),
        (
            "one line of a field in English",
            words::lines(Lang::En, Some("`input.command`"), 3, 3, &[], &[]),
            "`input.command` line 3",
        ),
    ] {
        check_eq(got.as_str(), want, name)?;
    }
    Ok(())
}

/// The line the digest writes for a lone prompt of `kind` with `text`.
fn digest_line(kind: Kind, text: &str) -> Result<String, Box<dyn Error>> {
    let prompt = Prompt {
        kind,
        ..bare_prompt(blog_head("2026-10-13T01:00:00Z")?, "/a.jsonl", text)
    };
    let out = digest(&[prompt], &tokyo()?, Limits::default(), Lang::En)?;
    Ok(out.lines().last().unwrap_or_default().to_owned())
}

#[test]
fn the_digest_folds_each_paste_into_its_length() -> TestResult {
    for (name, text, want) in [
        (
            "a paste between typed words",
            "review this```\n\n<pasted_content id=\"e002\">\nline one\nline two\n</pasted_content id=\"e002\">\n\n``` please",
            "- ```` review this``` [pasted 17 chars: line one\u{2026}] ``` please ````",
        ),
        (
            "two pastes",
            "a <pasted_content id=\"1\">xyz</pasted_content id=\"1\"> b <pasted_content id=\"2\">\nhello\n</pasted_content id=\"2\"> c",
            "- `a [pasted 3 chars: xyz] b [pasted 5 chars: hello] c`",
        ),
        (
            "a paste without its closing tag",
            "a <pasted_content id=\"1\">xyz",
            "- `a <pasted_content id=\"1\">xyz`",
        ),
        (
            "a closing tag of another id",
            "a <pasted_content id=\"1\">xyz</pasted_content id=\"2\"> b",
            "- `a <pasted_content id=\"1\">xyz</pasted_content id=\"2\"> b`",
        ),
    ] {
        check_eq(&digest_line(Kind::Text, text)?, &want.to_owned(), name)?;
    }
    Ok(())
}

#[test]
fn the_digest_drops_the_previews_of_the_chosen_options() -> TestResult {
    for (name, kind, text, want) in [
        (
            "one answer with a preview",
            Kind::Answer,
            "\"Which name?\"=\"ccdig\" selected preview:\ncargo install ccdig\n--locked",
            "- (answer) `\"Which name?\"=\"ccdig\"`",
        ),
        (
            "a preview between answers",
            Kind::Answer,
            "\"A?\"=\"a\" selected preview:\nx, y = 1\nz, \"B?\"=\"b\", \"C?\"=\"c\" selected preview:\nw",
            "- (answer) `\"A?\"=\"a\", \"B?\"=\"b\", \"C?\"=\"c\"`",
        ),
        (
            "an answer without a preview",
            Kind::Answer,
            "\"A?\"=\"a\", \"B?\"=\"b\"",
            "- (answer) `\"A?\"=\"a\", \"B?\"=\"b\"`",
        ),
        (
            "a preview holding a quoted equals sign",
            Kind::Answer,
            "\"A?\"=\"a\" selected preview:\nsep=\"=\"\nfoo, \"B?\"=\"b\"",
            "- (answer) `\"A?\"=\"a\", \"B?\"=\"b\"`",
        ),
        (
            "a next question holding a comma and a quote",
            Kind::Answer,
            "\"A?\"=\"a\" selected preview:\nx, \"Use A, \"B\" or C?\"=\"b\"",
            "- (answer) `\"A?\"=\"a\", \"Use A, \"B\" or C?\"=\"b\"`",
        ),
        (
            "the notes after a preview stay",
            Kind::Answer,
            "\"A?\"=\"a\" selected preview:\ncode user notes: please also do X",
            "- (answer) `\"A?\"=\"a\" user notes: please also do X`",
        ),
        (
            "a typed prompt keeps the words",
            Kind::Text,
            "\"A?\"=\"a\" selected preview:\nx",
            "- `\"A?\"=\"a\" selected preview: x`",
        ),
    ] {
        check_eq(&digest_line(kind, text)?, &want.to_owned(), name)?;
    }
    Ok(())
}

#[test]
fn the_new_kinds_as_json_lines_and_markdown() -> TestResult {
    let reply = Reply {
        usage: None,
        masked: Counts::default(),
        head: blog_head("2026-10-13T01:24:00Z")?,
        text: "Drafted the report.".to_owned(),
        is_final: Some(false),
        answers: None,
        response: 0,
        model: "claude-opus-5-5".to_owned(),
        skill: "weekly-report".to_owned(),
        subagent: String::new(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(BLOG_FILE, 5, "a-1"),
        search: Search::default(),
    };
    let call = ToolCall {
        model: String::new(),
        plan_missing: None,
        plan_source: None,
        usage: None,
        masked: Counts::default(),
        head: blog_head("2026-10-13T01:25:00Z")?,
        tool: "Bash".to_owned(),
        input: json!({"command": "git log --oneline", "description": "List commits"}),
        tool_use_id: "toolu_1".to_owned(),
        touched: Touch::Nothing,
        result: Some(Outcome {
            is_error: true,
            denial: String::new(),
            text: "fatal: not a git repository".to_owned(),
        }),
        result_timestamp: None,
        duration_ms: None,
        skill: "weekly-report".to_owned(),
        subagent: "agent-1".to_owned(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(
            "/home/alice/.claude/projects/-Users-alice-blog/1111/subagents/agent-1.jsonl",
            2,
            "a-2",
        ),
        search: Search::default(),
    };
    let result = ToolResult {
        masked: Counts::default(),
        head: blog_head("2026-10-13T01:25:01Z")?,
        tool: "Bash".to_owned(),
        input: json!({"command": "git log --oneline", "description": "List commits"}),
        tool_use_id: "toolu_1".to_owned(),
        touched: Touch::Nothing,
        is_error: true,
        denial: String::new(),
        text: "fatal: not a git repository".to_owned(),
        subagent: "agent-1".to_owned(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(
            "/home/alice/.claude/projects/-Users-alice-blog/1111/subagents/agent-1.jsonl",
            3,
            "u-3",
        ),
        search: Search::default(),
        skill: "weekly-report".to_owned(),
    };
    let orphan = ToolResult {
        masked: Counts::default(),
        tool: String::new(),
        input: serde_json::Value::Null,
        tool_use_id: "toolu_9".to_owned(),
        touched: Touch::Nothing,
        is_error: false,
        text: "ok".to_owned(),
        subagent: String::new(),
        source: source(BLOG_FILE, 7, "u-4"),
        search: Search::default(),
        ..result.clone()
    };
    let zone = tokyo()?;
    let none = Omitted::default();
    let replies = [Turn::Reply(reply)];
    snapshot("kinds/replies.jsonl", &lines(&replies, &Fields::default())?)?;
    snapshot(
        "kinds/replies.md",
        &markdown::records(&replies, &zone, &Fields::default(), Lang::En, &none)?,
    )?;
    let calls = [Turn::Call(call)];
    snapshot("kinds/tools.jsonl", &lines(&calls, &Fields::default())?)?;
    snapshot(
        "kinds/tools.md",
        &markdown::records(&calls, &zone, &Fields::default(), Lang::En, &none)?,
    )?;
    let results = [Turn::Result(result), Turn::Result(orphan)];
    snapshot("kinds/results.jsonl", &lines(&results, &Fields::default())?)?;
    snapshot(
        "kinds/results.md",
        &markdown::records(&results, &zone, &Fields::default(), Lang::En, &none)?,
    )
}

/// A record the search matched, listing `lines` as `(field, line, text,
/// spans)`: a line with spans is one the search matched, and one without
/// is around it.
fn found(lines: &[(&str, usize, &str, &[[usize; 2]])]) -> Search {
    Search {
        hits: Vec::new(),
        matched: true,
        matches: lines
            .iter()
            .map(|&(field, line, text, spans)| MatchLine {
                field: field.to_owned(),
                line,
                text: text.to_owned(),
                hit: !spans.is_empty(),
                spans: spans.to_vec(),
            })
            .collect(),
    }
}

/// A record `--around-records` added as context.
fn context() -> Search {
    Search {
        hits: Vec::new(),
        matched: false,
        matches: Vec::new(),
    }
}

/// A reply in the blog session at `time`, at line `line` of `file`.
fn reply_at(time: &str, file: &str, line: usize, text: &str) -> Result<Reply, String> {
    Ok(Reply {
        usage: None,
        masked: Counts::default(),
        head: blog_head(time)?,
        text: text.to_owned(),
        is_final: Some(false),
        answers: None,
        response: 0,
        model: String::new(),
        skill: String::new(),
        subagent: String::new(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(file, line, ""),
        search: Search::default(),
    })
}

/// A call of `tool` with `input` and ID `id` in the blog file, at line
/// `line`, that came to `result`.
fn call_at(
    line: usize,
    tool: &str,
    input: serde_json::Value,
    id: &str,
    result: Option<Outcome>,
) -> Result<ToolCall, String> {
    Ok(ToolCall {
        model: String::new(),
        plan_missing: None,
        plan_source: None,
        usage: None,
        masked: Counts::default(),
        head: Head {
            turn: 2,
            ..blog_head("2026-10-13T01:25:00Z")?
        },
        tool: tool.to_owned(),
        input,
        tool_use_id: id.to_owned(),
        touched: Touch::Nothing,
        result,
        result_timestamp: None,
        duration_ms: None,
        skill: String::new(),
        subagent: String::new(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(BLOG_FILE, line, ""),
        search: Search::default(),
    })
}

/// The result of the call `id` of `tool` in the blog file, at line `line`,
/// as `outcome` says.
fn result_at(line: usize, tool: &str, id: &str, outcome: &Outcome) -> Result<ToolResult, String> {
    Ok(ToolResult {
        masked: Counts::default(),
        head: Head {
            turn: 2,
            ..blog_head("2026-10-13T01:25:01Z")?
        },
        tool: tool.to_owned(),
        input: json!({}),
        tool_use_id: id.to_owned(),
        touched: Touch::Nothing,
        is_error: outcome.is_error,
        denial: outcome.denial.clone(),
        text: outcome.text.clone(),
        subagent: String::new(),
        spawned: Spawned::default(),
        redacted: false,
        source: source(BLOG_FILE, line, ""),
        search: Search::default(),
        skill: String::new(),
    })
}

/// What a call came to.
fn outcome(is_error: bool, denial: &str, text: &str) -> Outcome {
    Outcome {
        is_error,
        denial: denial.to_owned(),
        text: text.to_owned(),
    }
}

/// The questions the answer in `every_part` was to: the first starts
/// with a Markdown heading and has a note, one option picked whose
/// description holds Markdown and a tag, and one not picked whose label
/// is a link, each with a preview; the second was answered in the user's own words.
fn answered_options() -> Vec<Asked> {
    vec![
        Asked {
            question: "# A?".to_owned(),
            choices: vec![
                Choice {
                    label: "a".to_owned(),
                    description: "The *first* <b>one</b>".to_owned(),
                    preview: "fn a() {\n    b();\n}".to_owned(),
                    picked: true,
                },
                Choice {
                    label: "[b](javascript:x)".to_owned(),
                    description: String::new(),
                    preview: "<b>not</b> picked".to_owned(),
                    picked: false,
                },
            ],
            typed: String::new(),
            notes: "1. keep <it> short".to_owned(),
            several: false,
        },
        Asked {
            question: "B?".to_owned(),
            choices: vec![Choice {
                label: "c".to_owned(),
                description: "> quoted".to_owned(),
                preview: String::new(),
                picked: false,
            }],
            typed: "- my own\nwords".to_owned(),
            notes: String::new(),
            several: true,
        },
    ]
}

/// A plan approved, with the plan, as `every_part` lists it.
fn plan_approved() -> Result<Turn, String> {
    Ok(Turn::Prompt(Prompt {
        kind: Kind::Plan,
        plan: "# Plan\n\n- step one\n- keep <b> as is".to_owned(),
        approved: Some(true),
        head: Head {
            turn: 1,
            ..blog_head("2026-10-13T01:23:00Z")?
        },
        ..bare_prompt(blog_head("2026-10-13T01:23:00Z")?, BLOG_FILE, "the plan")
    }))
}

/// Records with every part the Markdown of `records` can show: each label,
/// context, matched lines, the inputs a call can have, and the results that
/// show under their call or on their own; then a sub-agent's file whose
/// description is blank.
fn every_part() -> Result<Vec<Turn>, String> {
    let prompt = |kind: Kind, text: &str| -> Result<Turn, String> {
        Ok(Turn::Prompt(Prompt {
            kind,
            head: Head {
                turn: 1,
                ..blog_head("2026-10-13T01:23:00Z")?
            },
            ..bare_prompt(blog_head("2026-10-13T01:23:00Z")?, BLOG_FILE, text)
        }))
    };
    let Turn::Prompt(answer) = prompt(Kind::Answer, "\"A?\"=\"a\"")? else {
        return Err("not a prompt".to_owned());
    };
    let ran = outcome(false, "", "a.txt\nb.txt");
    let denied = outcome(true, "user-rejected", "The user said no.");
    let failed = outcome(true, "", "exit 1");
    Ok(vec![
        prompt(Kind::Text, "plain")?,
        Turn::Prompt(Prompt {
            options: answered_options(),
            ..answer
        }),
        plan_approved()?,
        prompt(Kind::Rejection, "not that")?,
        prompt(Kind::Answer, "\"B?\"=\"my own\"")?,
        Turn::Thinking(reply_at(
            "2026-10-13T01:24:00Z",
            BLOG_FILE,
            2,
            "Let me think.",
        )?),
        Turn::Reply(Reply {
            search: context(),
            ..reply_at("2026-10-13T01:24:01Z", BLOG_FILE, 3, "Nearby.")?
        }),
        Turn::Reply(Reply {
            search: found(&[
                ("text", 1, "first hit", &[[6, 9]]),
                ("text", 3, "before", &[]),
                ("text", 4, "second hit", &[[7, 10]]),
            ]),
            ..reply_at("2026-10-13T01:24:02Z", BLOG_FILE, 4, "ignored")?
        }),
        // The result shows under its call.
        Turn::Call(call_at(
            5,
            "Bash",
            json!({"command": "ls", "plan": "step 1\nstep 2\n"}),
            "toolu_a",
            Some(ran.clone()),
        )?),
        Turn::Result(result_at(6, "Bash", "toolu_a", &ran)?),
        // The result lists matched lines, so it shows on its own.
        Turn::Call(call_at(
            7,
            "ExitPlanMode",
            json!({"plan": "one\ntwo"}),
            "toolu_b",
            Some(denied.clone()),
        )?),
        Turn::Result(ToolResult {
            search: found(&[("text", 1, "The user said no.", &[[14, 16]])]),
            ..result_at(8, "ExitPlanMode", "toolu_b", &denied)?
        }),
        // A search matched the result and not its call.
        Turn::Call(ToolCall {
            search: context(),
            ..call_at(
                9,
                "Bash",
                json!({"command": "false"}),
                "toolu_c",
                Some(failed.clone()),
            )?
        }),
        Turn::Result(result_at(10, "Bash", "toolu_c", &failed)?),
        // Matched lines of the input stand for it.
        Turn::Call(ToolCall {
            search: found(&[
                ("input.command", 1, "git add .", &[[0, 3]]),
                ("input.command", 2, "git commit", &[[0, 3]]),
            ]),
            ..call_at(11, "Bash", json!({}), "toolu_d", None)?
        }),
        Turn::Summary(Summary {
            head: blog_head("2026-10-13T01:26:00Z")?,
            text: "Compacted.".to_owned(),
            redacted: false,
            source: source(BLOG_FILE, 12, ""),
            search: Search::default(),
            masked: Counts::default(),
        }),
        Turn::Reply(Reply {
            subagent: "agent-7".to_owned(),
            spawned: Spawned {
                subagent_type: "Explore".to_owned(),
                subagent_description: " \n ".to_owned(),
                parent_tool_use_id: "toolu_a".to_owned(),
            },
            ..reply_at("2026-10-13T01:25:30Z", AGENT_FILE, 1, "Looked.")?
        }),
    ])
}

/// The `--fields` of `include` and `exclude`.
fn fields(include: &[&str], exclude: &[&str]) -> Fields {
    Fields {
        include: include.iter().map(|key| (*key).to_owned()).collect(),
        exclude: exclude.iter().map(|key| (*key).to_owned()).collect(),
    }
}

#[test]
fn record_markdown_shows_each_part_fields_keeps() -> TestResult {
    let turns = every_part()?;
    let zone = tokyo()?;
    for (name, kept) in [
        ("parts", Fields::default()),
        ("parts-no-tool-input", fields(&[], &["tool", "input"])),
        (
            "parts-no-result",
            fields(&[], &["result", "status", "denial"]),
        ),
        ("parts-no-text", fields(&[], &["text"])),
        ("parts-no-matches", fields(&[], &["matches"])),
        ("parts-no-options", fields(&[], &["questions"])),
        (
            "parts-no-heading-facts",
            fields(
                &[],
                &[
                    "timestamp",
                    "turn",
                    "project",
                    "session",
                    "subagent",
                    "subagent_type",
                    "subagent_description",
                ],
            ),
        ),
        ("parts-only-type", fields(&["type"], &[])),
    ] {
        snapshot(
            &format!("render/{name}.md"),
            &markdown::records(&turns, &zone, &kept, Lang::En, &Omitted::default())?,
        )?;
    }
    Ok(())
}

#[test]
fn record_markdown_in_japanese() -> TestResult {
    snapshot(
        "render/parts-ja.md",
        &markdown::records(
            &every_part()?,
            &tokyo()?,
            &Fields::default(),
            Lang::Ja,
            &Omitted::default(),
        )?,
    )
}

/// The keys of `item` as JSON, in the order it writes them.
fn json_keys<T>(item: &T) -> Result<Vec<String>, Box<dyn Error>>
where
    T: Serialize,
{
    Ok(serde_json::to_value(item)?
        .as_object()
        .ok_or("not an object")?
        .keys()
        .cloned()
        .collect())
}

#[test]
fn the_keys_fields_takes_are_the_keys_the_records_write_in_order() -> TestResult {
    let head = blog_head("2026-10-13T01:00:00Z")?;
    let prompt = bare_prompt(head.clone(), BLOG_FILE, "hi");
    let reply = reply_at("2026-10-13T01:00:00Z", BLOG_FILE, 2, "hello")?;
    // A call of ExitPlanMode without its plan writes plan_missing too.
    let call = ToolCall {
        plan_missing: Some(true),
        ..call_at(3, "ExitPlanMode", json!({}), "", None)?
    };
    let result = result_at(4, "Bash", "", &outcome(false, "", ""))?;
    let summary = Summary {
        head,
        text: String::new(),
        redacted: false,
        source: source(BLOG_FILE, 5, "u-2"),
        search: Search::default(),
        masked: Counts::default(),
    };
    let mut seen: Vec<String> = Vec::new();
    for turn in [
        Turn::Prompt(prompt),
        Turn::Reply(reply),
        Turn::Call(call),
        Turn::Result(result),
        Turn::Summary(summary),
    ] {
        let keys = json_keys(&turn)?;
        let positions: Vec<Option<usize>> = keys
            .iter()
            .map(|key| RECORD_KEYS.iter().position(|known| known == key))
            .collect();
        check_eq(&positions.contains(&None), &false, &format!("{keys:?}"))?;
        check_eq(
            &positions.is_sorted(),
            &true,
            &format!("{keys:?} in the order of RECORD_KEYS"),
        )?;
        for key in keys {
            if !seen.contains(&key) {
                seen.push(key);
            }
        }
    }
    check_eq(&seen.len(), &RECORD_KEYS.len(), "every key is written")?;
    check_eq(
        &json_keys(&sample_session()?)?,
        &SESSION_KEYS.map(str::to_owned).to_vec(),
        "session keys",
    )?;
    Ok(())
}

#[test]
fn the_keys_fields_takes_are_the_keys_stats_writes() -> TestResult {
    let records = prompt_turns(sample_prompts()?);
    let every = [
        By::Session,
        By::Project,
        By::Branch,
        By::Type,
        By::Tool,
        By::Command,
        By::Skill,
        By::Subagent,
        By::SubagentType,
        By::Model,
        By::Kind,
        By::Denial,
        By::Status,
        By::Grep,
        By::Day,
        By::Week,
        By::Month,
    ];
    // With every `--by` key and `--type thinking`, and with neither.
    for (keys, empty, want) in [
        (&every[..], true, STATS_KEYS.to_vec()),
        (
            &[][..],
            false,
            vec![
                "count",
                "empty_thinking_count",
                "chars",
                "session_count",
                "week_count",
                "first_at",
                "last_at",
                "usage",
                "call_durations_ms",
            ],
        ),
    ] {
        let grouping = Grouping {
            by: keys.to_vec(),
            durations: true,
            empty,
            usage: true,
            weeks: true,
            ..Grouping::default()
        };
        let groups = tally(&records, &grouping, &TimeZone::UTC)?;
        let got = json_keys(groups.first().ok_or("no group")?)?;
        check_eq(
            &got,
            &want.iter().map(|key| (*key).to_owned()).collect(),
            &format!("{} keys", keys.len()),
        )?;
        check_eq(
            &columns(keys),
            &want.get(..columns(keys).len()).unwrap_or_default().to_vec(),
            "columns names the keys before count",
        )?;
    }
    Ok(())
}

#[test]
fn markdown_counts_the_records_by_type_with_the_context_apart() -> TestResult {
    let zone = TimeZone::UTC;
    check_eq(
        &markdown::records(
            &[],
            &zone,
            &Fields::default(),
            Lang::En,
            &Omitted::default(),
        )?,
        &"# Records\n- Records: 0\n".to_owned(),
        "no records",
    )?;
    let head = blog_head("2026-10-13T01:00:00Z")?;
    let summary = Summary {
        head: head.clone(),
        text: "compacted".to_owned(),
        redacted: false,
        source: source(BLOG_FILE, 1, "s-1"),
        search: Search::default(),
        masked: Counts::default(),
    };
    let mut near = bare_prompt(head.clone(), BLOG_FILE, "near");
    near.search.matched = false;
    let turns = [
        Turn::Summary(summary),
        Turn::Prompt(bare_prompt(head.clone(), BLOG_FILE, "one")),
        Turn::Prompt(near),
        Turn::Prompt(bare_prompt(head, BLOG_FILE, "two")),
    ];
    let out = markdown::records(
        &turns,
        &zone,
        &Fields::default(),
        Lang::En,
        &Omitted::default(),
    )?;
    check_eq(
        &out.starts_with("# Records\n- Records: 3 (prompt 2, summary 1) + 1 context\n## "),
        &true,
        &out,
    )?;
    Ok(())
}

#[test]
fn the_first_match_marks_the_matched_text_in_bold_outside_its_spaces() -> TestResult {
    for (name, text, spans, want) in [
        (
            "inside a word",
            "the document",
            vec![[5, 8]],
            "the d**ocu**ment",
        ),
        (
            "a star in the line stays escaped",
            "2 * 3 = docs",
            vec![[8, 12]],
            "2 \\* 3 = **docs**",
        ),
        (
            "the spaces at a span's ends stay outside",
            "say hello world",
            vec![[3, 10]],
            "say **hello** world",
        ),
        (
            "several spans",
            "doc and doc",
            vec![[0, 3], [8, 11]],
            "**doc** and **doc**",
        ),
        ("no span", "plain", vec![], "plain"),
    ] {
        let session = Session {
            match_counts: Some(MatchCounts(vec![("prompt", 1)])),
            first_match: Some(FirstMatch {
                kind: "prompt",
                timestamp: at("2026-10-13T01:24:00Z")?,
                turn: 0,
                line: Some(1),
                text: text.to_owned(),
                spans,
            }),
            ..sample_session()?
        };
        let table = markdown::sessions(
            &[session],
            &tokyo()?,
            (true, &[]),
            &fields(&["first_match"], &[]),
            Lang::En,
        )?;
        check_eq(
            &table.contains(&format!("| {want} |")),
            &true,
            &format!("{name}: {table}"),
        )?;
    }
    Ok(())
}

#[test]
fn a_match_bold_would_not_hold_is_a_code_span_as_commonmark_reads_it() -> TestResult {
    for (name, text, spans, cell, html) in [
        (
            "inside a word",
            "document",
            vec![[1, 4]],
            "d**ocu**ment",
            "d<strong>ocu</strong>ment",
        ),
        (
            "punctuation inside, letters outside",
            "foo(bar)baz",
            vec![[3, 8]],
            "foo`(bar)`baz",
            "foo<code>(bar)</code>baz",
        ),
        (
            // は「foo」です
            "Japanese brackets inside, letters outside",
            "\u{306f}\u{300c}foo\u{300d}\u{3067}\u{3059}",
            vec![[1, 6]],
            "\u{306f}`\u{300c}foo\u{300d}`\u{3067}\u{3059}",
            "\u{306f}<code>\u{300c}foo\u{300d}</code>\u{3067}\u{3059}",
        ),
        (
            // 日本語です
            "a Japanese word inside a sentence",
            "\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{3059}",
            vec![[2, 3]],
            "\u{65e5}\u{672c}**\u{8a9e}**\u{3067}\u{3059}",
            "\u{65e5}\u{672c}<strong>\u{8a9e}</strong>\u{3067}\u{3059}",
        ),
        (
            "punctuation inside, spaces outside",
            "say (bar) now",
            vec![[4, 9]],
            "say **(bar)** now",
            "say <strong>(bar)</strong> now",
        ),
        (
            "an escaped star inside, a letter outside",
            "a*b",
            vec![[1, 3]],
            "a`*b`",
            "a<code>*b</code>",
        ),
        (
            "a pipe in the code span",
            "x(a|b)y",
            vec![[1, 6]],
            "x`(a\\|b)`y",
            "x<code>(a|b)</code>y",
        ),
    ] {
        let session = Session {
            match_counts: Some(MatchCounts(vec![("prompt", 1)])),
            first_match: Some(FirstMatch {
                kind: "prompt",
                timestamp: at("2026-10-13T01:24:00Z")?,
                turn: 0,
                line: Some(1),
                text: text.to_owned(),
                spans,
            }),
            ..sample_session()?
        };
        let table = markdown::sessions(
            &[session],
            &tokyo()?,
            (true, &[]),
            &fields(&["first_match"], &[]),
            Lang::En,
        )?;
        check_eq(
            &table.contains(&format!("| {cell} |")),
            &true,
            &format!("{name}: {table}"),
        )?;
        let mut rendered = String::new();
        push_html(
            &mut rendered,
            Parser::new_ext(&table, Options::ENABLE_TABLES),
        );
        check_eq(
            &rendered.contains(&format!("<td>{html}</td>")),
            &true,
            &format!("{name}: {rendered}"),
        )?;
    }
    Ok(())
}

#[test]
fn the_heading_of_matched_lines_names_what_matched_in_markdown() -> TestResult {
    let reply = Turn::Reply(Reply {
        search: found(&[
            ("text", 1, "the focus", &[[5, 8]]),
            ("text", 2, "before", &[]),
            ("text", 3, "OCU and ocu", &[[0, 3], [8, 11]]),
        ]),
        ..reply_at("2026-10-13T01:24:02Z", BLOG_FILE, 4, "ignored")?
    });
    for (lang, want) in [
        (Lang::En, "- Lines 1-3, matched 1, 3 (`ocu`, `OCU`)\n"),
        // 1-3 行目、一致 1、3（`ocu`、`OCU`）
        (
            Lang::Ja,
            "- 1-3 \u{884c}\u{76ee}\u{3001}\u{4e00}\u{81f4} 1\u{3001}3\u{ff08}`ocu`\u{3001}`OCU`\u{ff09}\n",
        ),
    ] {
        let out = markdown::records(
            from_ref(&reply),
            &tokyo()?,
            &Fields::default(),
            lang,
            &Omitted::default(),
        )?;
        check_eq(&out.contains(want), &true, &out)?;
        check_eq(
            &out.contains("OCU and ocu\n```"),
            &true,
            "the block as it was",
        )?;
    }
    Ok(())
}

#[test]
fn the_heading_of_matched_lines_lists_a_few_short_strings() -> TestResult {
    let long = format!("{}z", "y".repeat(45));
    let text = format!("a b a c d e {long} f");
    let span = |start: usize| [start, if start == 12 { 58 } else { start + 1 }];
    for (name, starts, want) in [
        (
            "five strings and a mark for the rest",
            vec![0, 2, 4, 6, 8, 10, 12, 59],
            "- Line 1 (`a`, `b`, `c`, `d`, `e`, \u{2026})\n".to_owned(),
        ),
        (
            "a long string cut",
            vec![6, 8, 10, 12],
            format!("- Line 1 (`c`, `d`, `e`, `{}\u{2026}`)\n", "y".repeat(40)),
        ),
        (
            "whitespace alone left out",
            vec![1, 3, 0],
            "- Line 1 (`a`)\n".to_owned(),
        ),
    ] {
        let mut spans: Vec<[usize; 2]> = starts.into_iter().map(span).collect();
        spans.sort_unstable();
        let reply = Turn::Reply(Reply {
            search: found(&[("text", 1, &text, &spans)]),
            ..reply_at("2026-10-13T01:24:02Z", BLOG_FILE, 4, "ignored")?
        });
        let out = markdown::records(
            from_ref(&reply),
            &tokyo()?,
            &Fields::default(),
            Lang::En,
            &Omitted::default(),
        )?;
        check_eq(&out.contains(&want), &true, &format!("{name}: {out}"))?;
    }
    Ok(())
}

#[test]
fn markdown_counts_the_sessions_the_matches_and_the_groups() -> TestResult {
    let zone = tokyo()?;
    let session = Session {
        match_counts: Some(MatchCounts(vec![("prompt", 3)])),
        ..sample_session()?
    };
    let plain = markdown::sessions(
        from_ref(&session),
        &zone,
        (false, &[]),
        &Fields::default(),
        Lang::En,
    )?;
    check_eq(
        &plain.starts_with("# Sessions\n- Sessions: 1\n\n| Started |"),
        &true,
        &plain,
    )?;
    let searched = markdown::sessions(
        &[session.clone(), session],
        &zone,
        (true, &[]),
        &Fields::default(),
        Lang::En,
    )?;
    check_eq(
        &searched.starts_with("# Sessions\n- Sessions: 2\n- Matches: 6 (prompt 6)\n\n| Started |"),
        &true,
        &searched,
    )?;
    let none = markdown::sessions(&[], &zone, (true, &[]), &Fields::default(), Lang::En)?;
    check_eq(
        &none.starts_with("# Sessions\n- Sessions: 0\n- Matches: 0\n\n| Started |"),
        &true,
        &none,
    )?;
    let stats = markdown::stats(&sample_groups()?, &[], &zone, &Fields::default(), Lang::En)?;
    check_eq(
        &stats.starts_with("# Stats\n- Groups: 2\n- Chars: "),
        &true,
        &stats,
    )?;
    Ok(())
}

#[test]
fn markdown_lists_the_models_modes_and_versions_under_the_session() -> TestResult {
    let turns = [
        Turn::Prompt(Prompt {
            permission_mode: "auto".to_owned(),
            ..bare_prompt(
                Head {
                    agent_version: "2.1.326".to_owned(),
                    ..blog_head("2026-10-13T01:23:00Z")?
                },
                BLOG_FILE,
                "first",
            )
        }),
        Turn::Reply(Reply {
            model: "claude-opus-5-5".to_owned(),
            ..reply_at("2026-10-13T01:24:00Z", BLOG_FILE, 2, "later")?
        }),
        Turn::Reply(Reply {
            model: "claude-haiku-5-5".to_owned(),
            ..reply_at("2026-10-13T01:25:00Z", BLOG_FILE, 3, "done")?
        }),
    ];
    let out = markdown::records(
        &turns,
        &tokyo()?,
        &Fields::default(),
        Lang::Ja,
        &Omitted::default(),
    )?;
    let want = concat!(
        "- \u{30bb}\u{30c3}\u{30b7}\u{30e7}\u{30f3}: `11111111-1111-4111-8111-111111111111`\n",
        "- \u{30e2}\u{30c7}\u{30eb}: `claude-opus-5-5`, `claude-haiku-5-5`\n",
        "- \u{6a29}\u{9650}\u{30e2}\u{30fc}\u{30c9}: `auto`\n",
        "- Claude Code: `2.1.326`\n",
    );
    check_eq(&out.contains(want), &true, &out)?;
    Ok(())
}

#[test]
fn markdown_shows_an_edit_as_one_diff_block() -> TestResult {
    let turns = [Turn::Call(call_at(
        1,
        "Edit",
        json!({
            "file_path": "src/a.rs",
            "old_string": "let total = 0;",
            "new_string": "let mut total = 0;\ntotal += 1;",
        }),
        "toolu_1",
        None,
    )?)];
    let out = markdown::records(
        &turns,
        &tokyo()?,
        &Fields::default(),
        Lang::En,
        &Omitted::default(),
    )?;
    let want = concat!(
        "- `input.old_string` \u{2192} `input.new_string`\n",
        "```diff\n-let total = 0;\n+let mut total = 0;\n+total += 1;\n```\n",
    );
    check_eq(&out.contains(want), &true, &out)?;
    check_eq(&out.contains("\"old_string\""), &false, &out)?;
    Ok(())
}

#[test]
fn a_call_counts_the_characters_of_its_result_when_it_shows_it() -> TestResult {
    let call = Turn::Call(call_at(
        1,
        "Bash",
        json!({"command": "ls"}),
        "toolu_1",
        Some(outcome(false, "", "a b")),
    )?);
    let bare = Turn::Call(call_at(
        1,
        "Bash",
        json!({"command": "ls"}),
        "toolu_1",
        None,
    )?);
    for (turn, results, want) in [(&call, true, 19), (&call, false, 16), (&bare, true, 16)] {
        check_eq(&turn.chars_shown(results), &want, &results.to_string())?;
    }
    Ok(())
}

#[test]
fn a_typed_answer_with_lone_carriage_returns_starts_no_block() -> TestResult {
    let answer = Turn::Prompt(Prompt {
        kind: Kind::Answer,
        options: vec![Asked {
            question: "Q?".to_owned(),
            choices: Vec::new(),
            typed: "One PR\r> quoted\r# Heading".to_owned(),
            notes: String::new(),
            several: false,
        }],
        ..bare_prompt(blog_head("2026-10-13T01:23:00Z")?, BLOG_FILE, "One PR")
    });
    let out = markdown::records(
        &[answer],
        &tokyo()?,
        &Fields::default(),
        Lang::En,
        &Omitted::default(),
    )?;
    let mut page = String::new();
    push_html(&mut page, Parser::new_ext(&out, Options::empty()));
    check_eq(
        &(page.contains("<blockquote>"), page.matches("<h1>").count()),
        &(false, 1),
        &format!("{out}\n{page}"),
    )?;
    Ok(())
}

#[test]
fn tight_leaves_the_blank_lines_a_paragraph_or_a_fence_it_does_not_know_needs() -> TestResult {
    for (name, markdown, want) in [
        (
            "a word after a #, which is no heading",
            "para one\n\n#tag\n\npara two\n",
            "para one\n\n#tag\n\npara two\n",
        ),
        (
            "a heading of six #",
            "para\n\n###### six\n\nnext\n",
            "para\n###### six\nnext\n",
        ),
        (
            "seven # make no heading",
            "para\n\n####### seven\n\nnext\n",
            "para\n\n####### seven\n\nnext\n",
        ),
        (
            "a fence of tildes, with a blank line in it",
            "- a\n\n~~~text\nx\n\ny\n~~~\n\nz\n",
            "- a\n~~~text\nx\n\ny\n~~~\nz\n",
        ),
        (
            "backticks in the info string open no fence",
            "para\n\n``` a`b\n\nnext\n",
            "para\n\n``` a`b\n\nnext\n",
        ),
        (
            "a fence indented by three spaces, which could join a list item",
            "para\n\n   ```\n   x\n   ```\n\nnext\n",
            "para\n\n   ```\n   x\n   ```\n\nnext\n",
        ),
        (
            "a fence indented by four, in a list item",
            "- a\n\n    ```text\n    x\n\n    y\n    ```\n\n- b\n",
            "- a\n\n    ```text\n    x\n\n    y\n    ```\n\n- b\n",
        ),
        (
            "a heading as text in a fence",
            "```text\nx\n\n# not a heading\n\ny\n```\n",
            "```text\nx\n\n# not a heading\n\ny\n```\n",
        ),
    ] {
        check_eq(markdown::tight(markdown).as_str(), want, name)?;
    }
    Ok(())
}
