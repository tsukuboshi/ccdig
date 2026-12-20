//! Tests for `--touched`: the tool calls that changed a path, or a shell
//! command that names it, against synthetic history.

use core::error::Error;
use core::time::Duration;

use serde_json::Value;

use super::{History, fixture_time, json_lines, strings};
use crate::testing::{TestResult, check_eq};

/// The session's ID.
const SESSION: &str = "tttt";

/// A history where the session edits a file, writes the README, edits a
/// notebook, moves the README in a shell, reads the README, and edits
/// another file whose old text names the README, under the home directory
/// the runs see.
fn history() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let calls = [
        (
            "t-edit",
            "Edit",
            r#"{"file_path":"/home/tester/blog/src/cli/args.rs","old_string":"a","new_string":"b"}"#,
        ),
        (
            "t-write",
            "Write",
            r#"{"file_path":"/home/tester/blog/README.md","content":"hi"}"#,
        ),
        (
            "t-notebook",
            "NotebookEdit",
            r#"{"notebook_path":"/home/tester/blog/nb.ipynb","new_source":"x"}"#,
        ),
        (
            "t-bash",
            "Bash",
            r#"{"command":"mv README.md docs/README.md"}"#,
        ),
        (
            "t-read",
            "Read",
            r#"{"file_path":"/home/tester/blog/README.md"}"#,
        ),
        (
            "t-other",
            "Edit",
            r#"{"file_path":"/home/tester/blog/src/main.rs","old_string":"see README.md","new_string":"x"}"#,
        ),
    ];
    let mut lines = Vec::new();
    for (index, &(id, tool, input)) in calls.iter().enumerate() {
        lines.push(format!(
            r#"{{"type":"assistant","uuid":"c-{index}","sessionId":"{SESSION}","cwd":"/home/tester/blog","timestamp":"2026-10-15T00:0{index}:00Z","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"{tool}","input":{input}}}]}}}}"#
        ));
        lines.push(format!(
            r#"{{"type":"user","uuid":"r-{index}","sessionId":"{SESSION}","cwd":"/home/tester/blog","timestamp":"2026-10-15T00:0{index}:10Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}]}}}}"#
        ));
    }
    let borrowed: Vec<&str> = lines.iter().map(String::as_str).collect();
    history.write(
        &format!("-home-tester-blog/{SESSION}.jsonl"),
        fixture_time()?,
        &borrowed,
    )?;
    Ok(history)
}

/// The records `args` print for the session, parsed.
fn records(history: &History, args: &[&str]) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut full = vec!["records", "--session", SESSION];
    full.extend_from_slice(args);
    json_lines(history.run(&full))
}

#[test]
fn touched_takes_a_glob_whose_stars_match_within_a_part_or_across_parts() -> TestResult {
    let history = history()?;
    for (value, want) in [
        ("*.md", vec!["t-write", "t-bash"]),
        ("src/*.rs", vec!["t-other"]),
        ("src/**/*.rs", vec!["t-edit", "t-other"]),
        ("/home/tester/**/args.rs", vec!["t-edit"]),
        ("src/c?i", vec!["t-edit"]),
        ("!*.md", vec!["t-edit", "t-notebook", "t-other"]),
    ] {
        check_eq(
            &strings(&records(&history, &["--touched", value])?, "tool_use_id"),
            &want,
            value,
        )?;
    }
    let stats = json_lines(history.run(&[
        "stats",
        "--session",
        SESSION,
        "--type",
        "call",
        "--touched",
        "**/*.rs",
    ]))?;
    check_eq(
        &stats.first().and_then(|line| line.get("count")).cloned(),
        &Some(Value::from(2_u64)),
        "stats",
    )?;
    check_eq(
        &listed(&sessions_history()?, &["--touched", "lint/rules/*.rs"])?,
        &vec!["sa01".to_owned()],
        "sessions",
    )?;
    Ok(())
}

#[test]
fn touched_picks_the_calls_that_changed_a_path_or_name_it_in_a_shell() -> TestResult {
    let history = history()?;
    for (args, want) in [
        (&["--touched", "README.md"][..], vec!["t-write", "t-bash"]),
        (
            &["--touched", "README.md", "--tool", "!Bash"][..],
            vec!["t-write"],
        ),
        (&["--touched", "src/cli"][..], vec!["t-edit"]),
        (&["--touched", "nb.ipynb"][..], vec!["t-notebook"]),
        (
            &["--touched", "src/cli/args.rs", "--touched", "nb.ipynb"][..],
            vec!["t-edit", "t-notebook"],
        ),
        // The shell's relative path is not joined to the cwd.
        (
            &["--touched", "/home/tester/blog/README.md"][..],
            vec!["t-write"],
        ),
        // A read changes nothing, so a leading ! leaves out a path among
        // the calls that change one; a path in the old text is not where
        // the edit went.
        (
            &[
                "--touched",
                "!README.md",
                "--tool",
                "Edit",
                "--tool",
                "Read",
            ][..],
            vec!["t-edit", "t-other"],
        ),
    ] {
        check_eq(
            &strings(&records(&history, args)?, "tool_use_id"),
            &want,
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn touched_lists_the_calls_unless_type_asks_for_the_results() -> TestResult {
    let history = history()?;
    let calls = records(&history, &["--touched", "README.md"])?;
    check_eq(&strings(&calls, "type"), &vec!["call", "call"], "calls")?;
    let results = records(&history, &["--touched", "README.md", "--type", "result"])?;
    check_eq(
        &strings(&results, "tool_use_id"),
        &vec!["t-write", "t-bash"],
        "results",
    )?;
    Ok(())
}

#[test]
fn touched_matches_the_path_before_masking() -> TestResult {
    let history = history()?;
    let masked = records(
        &history,
        &["--touched", "/home/tester/blog/README.md", "--mask", "user"],
    )?;
    check_eq(&strings(&masked, "tool_use_id"), &vec!["t-write"], "ids")?;
    check_eq(
        &masked
            .first()
            .and_then(|call| call.pointer("/input/file_path"))
            .and_then(Value::as_str),
        &Some("/home/***REDACTED***/blog/README.md"),
        "the input is still masked",
    )?;
    Ok(())
}

#[test]
fn stats_counts_the_sessions_that_touched_a_path() -> TestResult {
    let history = history()?;
    let groups = json_lines(history.run(&[
        "stats",
        "--session",
        SESSION,
        "--by",
        "session",
        "--touched",
        "README.md",
    ]))?;
    check_eq(
        &groups
            .iter()
            .map(|group| group.get("count").and_then(Value::as_u64))
            .collect::<Vec<_>>(),
        &vec![Some(2)],
        "count",
    )?;
    Ok(())
}

#[test]
fn touched_without_calls_or_results_or_a_path_is_an_error() -> TestResult {
    let history = history()?;
    for (args, want) in [
        (
            &["records", "--type", "prompt", "--touched", "README.md"][..],
            "ccdig: --touched needs --type call or result\n",
        ),
        (
            &["records", "--touched", "."][..],
            "ccdig: --touched needs a path with a part other than / and ., not \".\"\n",
        ),
        (
            &["records", "--touched", "!/"][..],
            "ccdig: --touched needs a path with a part other than / and ., not \"!/\"\n",
        ),
    ] {
        check_eq(&history.run(args).err.as_str(), &want, &args.join(" "))?;
    }
    Ok(())
}

/// The lines of a session `id` in `cwd` that starts with a prompt at
/// minute `minute` and then makes `calls`, each a call ID, a tool, and its
/// input, with its result; the line IDs start with `uuid`, so a resumed
/// copy can repeat them.
fn session_lines(id: &str, uuid: &str, minute: u8, calls: &[(&str, &str, &str)]) -> Vec<String> {
    let cwd = "/home/tester/lint";
    let mut lines = vec![format!(
        r#"{{"type":"user","uuid":"{uuid}-p","sessionId":"{id}","cwd":"{cwd}","timestamp":"2026-10-15T00:{minute:02}:00Z","message":{{"role":"user","content":"fix the rules"}}}}"#
    )];
    for (index, &(call, tool, input)) in calls.iter().enumerate() {
        lines.push(format!(
            r#"{{"type":"assistant","uuid":"{uuid}-c{index}","sessionId":"{id}","cwd":"{cwd}","timestamp":"2026-10-15T00:{minute:02}:1{index}Z","message":{{"content":[{{"type":"tool_use","id":"{call}","name":"{tool}","input":{input}}}]}}}}"#
        ));
        lines.push(format!(
            r#"{{"type":"user","uuid":"{uuid}-r{index}","sessionId":"{id}","cwd":"{cwd}","timestamp":"2026-10-15T00:{minute:02}:2{index}Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{call}","content":"ok"}}]}}}}"#
        ));
    }
    lines
}

/// A history of four sessions under `/home/tester/lint`: `sa01` edits a
/// file under `lint/rules`, `sb02` edits another file and reads one under
/// `lint/rules`, `sc03` names `lint/rules` in a shell command, and `sd04`
/// resumes `sa01`, starting with a copy of its lines, IDs kept, and asks
/// one more thing.
fn sessions_history() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let edit = r#"{"file_path":"/home/tester/lint/lint/rules/no_foo.rs","old_string":"a","new_string":"b"}"#;
    let original = session_lines("sa01", "a", 0, &[("a-edit", "Edit", edit)]);
    let copy = session_lines("sd04", "a", 0, &[("a-edit", "Edit", edit)]);
    let mut resumed: Vec<String> = copy;
    resumed.extend(session_lines("sd04", "d", 30, &[]));
    for (name, lines, minutes) in [
        ("sa01", original, 1),
        (
            "sb02",
            session_lines(
                "sb02",
                "b",
                10,
                &[
                    (
                        "b-edit",
                        "Edit",
                        r#"{"file_path":"/home/tester/lint/src/main.rs","old_string":"a","new_string":"b"}"#,
                    ),
                    (
                        "b-read",
                        "Read",
                        r#"{"file_path":"/home/tester/lint/lint/rules/no_foo.rs"}"#,
                    ),
                ],
            ),
            2,
        ),
        (
            "sc03",
            session_lines(
                "sc03",
                "c",
                20,
                &[("c-bash", "Bash", r#"{"command":"ls lint/rules"}"#)],
            ),
            3,
        ),
        ("sd04", resumed, 4),
    ] {
        let borrowed: Vec<&str> = lines.iter().map(String::as_str).collect();
        let mtime = fixture_time()?
            .checked_add(Duration::from_secs(minutes))
            .ok_or("mtime out of range")?;
        history.write(&format!("-home-tester-lint/{name}.jsonl"), mtime, &borrowed)?;
    }
    Ok(history)
}

/// The IDs of the sessions `ccdig sessions` lists for `args` in the
/// project of `sessions_history`, in order.
fn listed(history: &History, args: &[&str]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut full = vec!["sessions", "--project", "tester-lint"];
    full.extend_from_slice(args);
    Ok(strings(&json_lines(history.run(&full))?, "session")
        .into_iter()
        .map(str::to_owned)
        .collect())
}

#[test]
fn sessions_keeps_those_that_touched_a_path_or_never_did() -> TestResult {
    let history = sessions_history()?;
    for (args, want) in [
        // A resumed copy lists by the first prompt it copied.
        (&[][..], vec!["sc03", "sb02", "sd04", "sa01"]),
        (&["--touched", "lint/rules"][..], vec!["sc03", "sa01"]),
        (
            &[
                "--touched",
                "lint/rules",
                "--touched-tool",
                "Edit",
                "--touched-tool",
                "Write",
            ][..],
            vec!["sa01"],
        ),
        // A resumed copy repeats the edit, which counts once, for the
        // session it was made in.
        (
            &[
                "--touched",
                "!lint/rules",
                "--touched-tool",
                "Edit",
                "--touched-tool",
                "Write",
            ][..],
            vec!["sc03", "sb02", "sd04"],
        ),
        (&["--touched", "!lint/rules"][..], vec!["sb02", "sd04"]),
        (
            &["--touched", "src", "--touched", "!lint/rules"][..],
            vec!["sb02"],
        ),
    ] {
        check_eq(
            &listed(&history, args)?,
            &want.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            &args.join(" "),
        )?;
    }
    Ok(())
}

#[test]
fn sessions_touched_lists_the_sessions_records_touched_lists_calls_of() -> TestResult {
    let history = sessions_history()?;
    for touched in ["lint/rules", "src/main.rs", "lint"] {
        let full = [
            "records",
            "--project",
            "tester-lint",
            "--touched",
            touched,
            "--tool",
            "Edit,Write",
        ];
        let calls = json_lines(history.run(&full))?;
        let session_args = [
            "--touched",
            touched,
            "--touched-tool",
            "Edit",
            "--touched-tool",
            "Write",
        ];
        let mut from_records: Vec<String> = strings(&calls, "session")
            .into_iter()
            .map(str::to_owned)
            .collect();
        from_records.dedup();
        // The sessions list newest first.
        from_records.reverse();
        check_eq(&listed(&history, &session_args)?, &from_records, touched)?;
    }
    Ok(())
}

#[test]
fn sessions_tool_without_touched_is_an_error() -> TestResult {
    let history = sessions_history()?;
    for (args, want) in [
        (
            &["sessions", "--touched-tool", "Edit"][..],
            "ccdig: --touched-tool needs --touched\n",
        ),
        (
            &["sessions", "--touched", "."][..],
            "ccdig: --touched needs a path with a part other than / and ., not \".\"\n",
        ),
    ] {
        check_eq(&history.run(args).err.as_str(), &want, &args.join(" "))?;
    }
    Ok(())
}

#[test]
fn sessions_touched_and_tool_leave_the_matches_a_search_counts_alone() -> TestResult {
    let history = sessions_history()?;
    for (args, want) in [
        (
            &["--grep", "no_foo", "--type", "call", "--touched", "src"][..],
            vec![("sb02", 1_u64)],
        ),
        (
            &[
                "--grep",
                "no_foo|main",
                "--type",
                "call",
                "--touched",
                "src",
                "--touched-tool",
                "Edit",
            ][..],
            vec![("sb02", 2_u64)],
        ),
    ] {
        let mut full = vec!["sessions", "--project", "tester-lint"];
        full.extend_from_slice(args);
        let got: Vec<(String, u64)> = json_lines(history.run(&full))?
            .iter()
            .map(|session| {
                (
                    session
                        .get("session")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    session
                        .get("match_counts")
                        .and_then(Value::as_object)
                        .map_or(0, |counts| {
                            counts.values().filter_map(Value::as_u64).sum::<u64>()
                        }),
                )
            })
            .collect();
        check_eq(
            &got,
            &want
                .into_iter()
                .map(|(id, count)| (id.to_owned(), count))
                .collect::<Vec<_>>(),
            &args.join(" "),
        )?;
    }
    Ok(())
}
