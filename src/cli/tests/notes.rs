//! Tests for the notes `records` writes on stderr after the output: what a
//! search found that the output leaves out, and how to list it.

use core::error::Error;

use super::{History, environment, fixture_time};
use crate::cli::environment::Environment;
use crate::testing::{TestResult, check_eq};

/// A history with session `cccc`, whose prompt and reply say deploy.
fn history_with_deploy() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/cccc.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"c-1","sessionId":"cccc","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"deploy it"}}"#,
            r#"{"type":"assistant","uuid":"c-2","sessionId":"cccc","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"text","text":"the deploy is done"}]}}"#,
        ],
    )?;
    Ok(history)
}

#[test]
fn a_records_search_that_finds_the_session_ccdig_runs_in_says_how_to_leave_it_out() -> TestResult {
    let history = history_with_deploy()?;
    let inside = Environment {
        session_id: Some("cccc".into()),
        ..environment()
    };
    let note =
        "ccdig: the session ccdig runs in matches too; leave it out with --session '!current'\n";
    // (name, environment, flags, the note)
    for (name, environment, flags, want) in [
        ("found", &inside, &["--igrep", "deploy"][..], note),
        (
            "left out",
            &inside,
            &["--igrep", "deploy", "--session", "!current"][..],
            "",
        ),
        (
            "asked for",
            &inside,
            &["--igrep", "deploy", "--session", "current"][..],
            "",
        ),
        ("no search", &inside, &["--session", "cccc"][..], ""),
        ("not found", &inside, &["--igrep", "typo"][..], ""),
        (
            "outside Claude Code",
            &environment(),
            &["--igrep", "deploy"][..],
            "",
        ),
    ] {
        let mut args = vec!["records"];
        args.extend_from_slice(flags);
        args.extend(["--since", "2026-10-13", "--until", "2026-10-19"]);
        let ran = history.run_in(environment, &args);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(ran.err.as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn limit_says_how_many_records_and_sessions_it_left_out() -> TestResult {
    let history = History::new("root")?;
    let total = history
        .run_week(&["records", "--type", "prompt"])
        .out
        .lines()
        .count();
    let sessions = history.run_week(&["sessions"]).out.lines().count();
    let all_but_one = total.saturating_sub(1).to_string();
    // (command, --limit, the note)
    for (command, limit, want) in [
        (
            "records",
            "1",
            format!(
                "ccdig: --limit 1 left out the next {} records; raise it to list them\n",
                total.saturating_sub(1)
            ),
        ),
        (
            "records",
            all_but_one.as_str(),
            format!("ccdig: --limit {all_but_one} left out the next record; raise it to list it\n"),
        ),
        ("records", "1000", String::new()),
        (
            "sessions",
            "0",
            format!(
                "ccdig: --limit 0 left out the next {sessions} sessions; raise it to list them\n"
            ),
        ),
    ] {
        let mut args = vec![command, "--limit", limit];
        if command == "records" {
            args.extend(["--type", "prompt"]);
        }
        let ran = history.run_week(&args);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(&ran.err, &want, &args.join(" "))?;
    }
    Ok(())
}
