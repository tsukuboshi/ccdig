//! Tests for what the help of each command tells, read as words, as the
//! help wraps its lines where the terminal ends.

use serde_json::json;

use super::{History, as_words, environment, fixture_time};
use crate::cli::environment::Environment;
use crate::testing::{TestResult, check_eq};

/// Checks that the help of each of `commands` holds each of `parts`.
fn check_help(history: &History, commands: &[&str], parts: &[&str]) -> TestResult {
    for command in commands {
        let help = history.run(&[command, "--help"]).out;
        let words = as_words(&help);
        for part in parts {
            check_eq(
                &words.contains(part),
                &true,
                &format!("{command}: {part}\n{help}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn records_help_says_what_around_records_lists_and_shows_a_plan_with_the_next_prompt() -> TestResult
{
    let history = History::new("root")?;
    let example = "ccdig records --type prompt --kind plan,text --grep 'want to proceed' --around-records 1 --format md";
    check_help(
        &history,
        &["records"],
        &[
            "--around-records and --around-turns list only the records the other filters keep, of the types --type picks and the kinds --kind keeps",
            example,
        ],
    )?;
    let rejected = "The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed.";
    let lines = [
        json!({"type": "user", "uuid": "p-1", "sessionId": "pppp", "timestamp": "2026-10-15T00:00:00Z", "message": {"role": "user", "content": "plan the move"}}),
        json!({"type": "assistant", "uuid": "p-2", "parentUuid": "p-1", "sessionId": "pppp", "timestamp": "2026-10-15T00:00:10Z", "message": {"content": [{"type": "tool_use", "id": "t-p", "name": "ExitPlanMode", "input": {"plan": "# Move\n\n- copy the posts"}}]}}),
        json!({"type": "user", "uuid": "p-3", "parentUuid": "p-2", "sessionId": "pppp", "timestamp": "2026-10-15T00:00:20Z", "toolDenialKind": "user-rejected", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t-p", "is_error": true, "content": rejected}]}}),
        json!({"type": "user", "uuid": "p-4", "parentUuid": "p-3", "sessionId": "pppp", "timestamp": "2026-10-15T00:00:30Z", "message": {"role": "user", "content": "keep the old links"}}),
    ]
    .map(|line| line.to_string());
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-Users-alice-blog/pppp.jsonl", fixture_time()?, &refs)?;
    let ran = history.run_week(&[
        "records",
        "--session",
        "pppp",
        "--type",
        "prompt",
        "--kind",
        "plan,text",
        "--grep",
        "want to proceed",
        "--around-records",
        "1",
        "--format",
        "md",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &(
            ran.out.contains("- Records: 1 (prompt 1) + 2 context"),
            ran.out.contains("keep the old links"),
            ran.out.contains("- copy the posts"),
        ),
        &(true, true, true),
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn sessions_say_prompt_count_is_not_the_number_of_turns() -> TestResult {
    check_help(
        &History::new("root")?,
        &["sessions"],
        &[
            "prompt_count also counts plans approved or turned down, answers to questions, and comments on tool calls turned down, which stay in the turn they answer, so it can be more than the turns records numbers in its headings",
        ],
    )
}

#[test]
fn sessions_say_which_flags_the_keys_of_the_prompts_selected_count_from() -> TestResult {
    let history = History::new("root")?;
    check_help(
        &history,
        &["sessions"],
        &[
            "started_at, first_prompt, cwd, and branch are those of the first prompt selected, and prompt_count counts the prompts selected, so --since, --until, and --branch change them",
        ],
    )?;
    let lead = "- Started and Prompts are of the prompts ";
    // (flags, what follows the lead, or none for no line)
    for (flags, want) in [
        (&[][..], None),
        (&["--branch", "main"][..], Some("--branch keeps\n")),
        (
            &["--since", "2026-10-13", "--branch", "main"][..],
            Some("--since and --branch keep\n"),
        ),
        (
            &[
                "--since",
                "2026-10-13",
                "--until",
                "2026-10-19",
                "--branch",
                "!x",
            ][..],
            Some("--since, --until, and --branch keep\n"),
        ),
    ] {
        let mut args = vec!["sessions", "--format", "md"];
        args.extend_from_slice(flags);
        let ran = history.run(&args);
        check_eq(&ran.code, &0, &ran.err)?;
        let line = ran
            .out
            .lines()
            .find(|line| line.starts_with(lead))
            .map(|line| format!("{}\n", line.trim_start_matches(lead)));
        check_eq(&line.as_deref(), &want, &args.join(" "))?;
    }
    let ja = history.run(&[
        "sessions", "--format", "md", "--branch", "main", "--lang", "ja",
    ]);
    check_eq(
        &ja.out
            .contains(" --branch \u{3067}\u{6b8b}\u{3057}\u{305f}"),
        &true,
        &ja.out,
    )?;
    Ok(())
}

#[test]
fn the_help_says_how_to_find_a_session_started_in_a_worktree_or_that_wrote_a_file() -> TestResult {
    let history = History::new("root")?;
    check_help(
        &history,
        &["records", "sessions", "stats"],
        &[
            "Nor is a session started in a worktree of it, as under .claude/worktrees, whose directory is named apart: find both by a part of the name they share, as --project blog",
        ],
    )?;
    check_help(
        &history,
        &["sessions"],
        &[
            "find the session that wrote a file, its sub-agents' calls included, with ccdig sessions --touched src/report.rs --subagents",
        ],
    )?;
    history.write(
        "-Users-alice-blog--claude-worktrees-feat/wwww.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"w-1","sessionId":"wwww","cwd":"/Users/alice/blog/.claude/worktrees/feat","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"in the worktree"}}"#,
        ],
    )?;
    let inside = Environment {
        cwd: Some("/Users/alice/blog".into()),
        ..environment()
    };
    for (project, listed) in [(".", false), ("blog", true)] {
        let ran = history.run_in(
            &inside,
            &["sessions", "--project", project, "--since", "2026-10-13"],
        );
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(&ran.out.contains("\"session\":\"wwww\""), &listed, project)?;
    }
    Ok(())
}

#[test]
fn the_help_of_grep_says_what_a_call_and_a_result_match_by() -> TestResult {
    check_help(
        &History::new("root")?,
        &["records", "sessions", "stats"],
        &[
            "a tool call matches by its input alone, and the text of a tool result only with --type result",
        ],
    )
}

#[test]
fn records_help_shows_how_to_take_out_the_writes_and_edits_of_a_file() -> TestResult {
    let history = History::new("root")?;
    let example = "ccdig records --type call --touched notes/plan.md --tool Write,Edit,MultiEdit --fields timestamp,tool,input";
    check_help(&history, &["records"], &[example])?;
    let plan = "/home/tester/blog/notes/plan.md";
    let call = |uuid: &str, at: &str, tool: &str, input: &serde_json::Value| {
        json!({"type": "assistant", "uuid": uuid, "sessionId": "wrwr", "timestamp": at, "message": {"content": [{"type": "tool_use", "id": format!("t-{uuid}"), "name": tool, "input": input}]}}).to_string()
    };
    let lines = [
        call(
            "w-1",
            "2026-10-15T00:00:00Z",
            "Write",
            &json!({"file_path": plan, "content": "# Plan\n"}),
        ),
        call(
            "w-2",
            "2026-10-15T00:00:10Z",
            "Bash",
            &json!({"command": "cat notes/plan.md"}),
        ),
        call(
            "w-3",
            "2026-10-15T00:00:20Z",
            "Edit",
            &json!({"file_path": plan, "old_string": "Plan", "new_string": "Plan A"}),
        ),
        call(
            "w-4",
            "2026-10-15T00:00:30Z",
            "Write",
            &json!({"file_path": "/home/tester/blog/src/plan.rs", "content": "x"}),
        ),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write("-home-tester-blog/wrwr.jsonl", fixture_time()?, &refs)?;
    let ran = history.run(&[
        "records",
        "--session",
        "wrwr",
        "--type",
        "call",
        "--touched",
        "notes/plan.md",
        "--tool",
        "Write,Edit,MultiEdit",
        "--fields",
        "timestamp,tool,input",
        "--tz",
        "UTC",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    let tools: Vec<String> = ran
        .out
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|record| {
                    record
                        .get("tool")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_default()
        })
        .collect();
    check_eq(
        &tools,
        &vec!["Write".to_owned(), "Edit".to_owned()],
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn the_help_shows_how_to_read_where_a_session_is_and_how_to_resume_it() -> TestResult {
    let history = History::new("root")?;
    let example =
        "ccdig sessions --session <id> --format json --fields session,cwd,file,resume_command";
    let top = history.run(&["--help"]).out;
    for part in [
        "# Where a session is: its full ID, the directory it started in, its transcript, and the command that resumes it",
        example,
    ] {
        check_eq(
            &as_words(&top).contains(part),
            &true,
            &format!("{part}\n{top}"),
        )?;
    }
    check_help(
        &history,
        &["sessions"],
        &[
            "The Session column of md and html is the first 8 characters of its ID; read the full ID, with the directory it started in, its transcript, and the command that resumes it, from json, as in",
            example,
        ],
    )
}

#[test]
fn the_top_help_shows_how_to_search_for_several_words_at_once() -> TestResult {
    let history = History::new("root")?;
    let top = history.run(&["--help"]).out;
    for part in [
        "# Find the sessions that mention any of several words; --igrep given once per word finds the same",
        "ccdig sessions --session '!current' --igrep 'old-name|new-name' --sort prompt-matches --format md",
    ] {
        check_eq(
            &as_words(&top).contains(part),
            &true,
            &format!("{part}\n{top}"),
        )?;
    }
    Ok(())
}

#[test]
fn the_help_says_the_root_can_be_a_zip_and_shows_one() -> TestResult {
    let history = History::new("root")?;
    let top = history.run(&["--help"]).out;
    for part in [
        "# Read a backup zip of the history without extracting it; <zip>#<dir> names the root in it",
        "ccdig sessions --root ~/backup/claude-projects.zip --since 2025-01-01 --format md",
    ] {
        check_eq(
            &as_words(&top).contains(part),
            &true,
            &format!("{part}\n{top}"),
        )?;
    }
    check_help(
        &history,
        &["records", "sessions", "stats", "digest"],
        &[
            "Transcript root, a directory or a zip of one; `<zip>#<dir>` reads from the directory `<dir>` in the zip, split at the last `#`",
        ],
    )
}
