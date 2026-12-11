//! Tests for `--fail-on`, which stops a run whose output still holds what
//! it looks for.

use core::error::Error;
use std::fs;

use super::{Environment, History, environment, fixture_time};
use crate::testing::{TestResult, check_eq};

/// The session the tests read.
const SESSION: &str = "ffff";

/// The line that ends a run `--fail-on` stops.
const STOPPED: &str = "ccdig: failing as --fail-on found what it looks for; nothing was written\n";

/// A history with session `SESSION` of two prompts, one naming a client.
fn history_with_a_client() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        &format!("-Users-alice-blog/{SESSION}.jsonl"),
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"f-1","sessionId":"ffff","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"ask Acme about the acme-billing repo"}}"#,
            r#"{"type":"user","uuid":"f-2","sessionId":"ffff","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"then write to bob"}}"#,
        ],
    )?;
    Ok(history)
}

/// Runs `records` on session `SESSION` with `args`, the prompts alone, in
/// `environment`.
fn run(history: &History, environment: &Environment, args: &[&str]) -> super::Ran {
    let mut full = vec!["records", "--session", SESSION, "--type", "prompt"];
    full.extend_from_slice(args);
    history.run_in(environment, &full)
}

#[test]
fn a_match_left_in_the_output_stops_the_run_before_it_writes_anything() -> TestResult {
    let history = history_with_a_client()?;
    for (args, code, err) in [
        (vec!["--fail-on", "nobody"], 0, String::new()),
        (
            vec!["--fail-on", "(?i)acme"],
            1,
            format!(
                "ccdig: --fail-on \"(?i)acme\" matches 2 times, first on line 1: \"Acme\"\n{STOPPED}"
            ),
        ),
        (
            vec![
                "--fail-on",
                "acme-[a-z]+",
                "--fail-on",
                "nobody",
                "--fail-on",
                "bob",
            ],
            1,
            format!(
                "ccdig: --fail-on \"acme-[a-z]+\" matches 1 time, first on line 1: \"acme-billing\"\n\
                 ccdig: --fail-on \"bob\" matches 1 time, first on line 2: \"bob\"\n{STOPPED}"
            ),
        ),
        (
            vec!["--fail-on", "bob", "--format", "md"],
            1,
            format!(
                "ccdig: --fail-on \"bob\" matches 1 time, first on line 19: \"bob\"\n{STOPPED}"
            ),
        ),
        // Masking runs first, so a value it hides is not found.
        (
            vec!["--fail-on", "bob", "--mask-values", r#"{"": ["bob"]}"#],
            0,
            String::new(),
        ),
        // The mask report still says what was masked.
        (
            vec!["--fail-on", "Acme", "--mask-report", "text"],
            1,
            format!(
                "ccdig: masked nothing\nccdig: --fail-on \"Acme\" matches 1 time, first on line 1: \"Acme\"\n{STOPPED}"
            ),
        ),
    ] {
        let ran = run(&history, &environment(), &args);
        let label = args.join(" ");
        check_eq(&ran.code, &code, &format!("{label}: {}", ran.err))?;
        check_eq(&ran.err, &err, &label)?;
        check_eq(&ran.out.is_empty(), &(code == 1), &label)?;
    }
    Ok(())
}

#[test]
fn a_value_the_format_escapes_or_marks_up_still_stops_the_run() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/jjjj.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"j-1","sessionId":"jjjj","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"ask Johnson & Johnson and Acme about it"}}"#,
        ],
    )?;
    // (the flags, the pattern, how often it matches, what it matched)
    for (args, pattern, times, text) in [
        (
            vec!["--format", "html", "--fail-on", "Johnson & Johnson"],
            "Johnson & Johnson",
            "1 time",
            "Johnson & Johnson",
        ),
        (
            vec![
                "--format",
                "html",
                "--igrep",
                "acme",
                "--around-lines",
                "0",
                "--fail-on",
                "Acme about",
            ],
            "Acme about",
            // In the text and in the line `matches` lists.
            "2 times",
            "Acme about",
        ),
    ] {
        let mut full = vec!["records", "--session", "jjjj", "--type", "prompt"];
        full.extend_from_slice(&args);
        let ran = history.run(&full);
        let label = args.join(" ");
        check_eq(&ran.code, &1, &format!("{label}: {}", ran.err))?;
        check_eq(&ran.out.is_empty(), &true, &label)?;
        check_eq(
            &ran.err,
            &format!(
                "ccdig: --fail-on {pattern:?} matches {times} in the text before it is formatted: {text:?}\n{STOPPED}"
            ),
            &label,
        )?;
    }
    // A key --fields leaves out is not looked at.
    let left_out = history.run(&[
        "records",
        "--session",
        "jjjj",
        "--type",
        "prompt",
        "--fields",
        "!text",
        "--fail-on",
        "Johnson",
    ]);
    check_eq(&left_out.code, &0, &left_out.err)?;
    Ok(())
}

#[test]
fn fail_on_reads_patterns_from_a_file_and_from_ccdig_fail_on() -> TestResult {
    let history = history_with_a_client()?;
    let file = history.root.with_file_name("fail-on.txt");
    fs::write(&file, "nobody\n\n(?i)ACME-billing\r\nbob\n")?;
    let from_file = format!("@{}", file.to_string_lossy());
    let ran = run(&history, &environment(), &["--fail-on", &from_file]);
    check_eq(&ran.code, &1, &ran.err)?;
    check_eq(
        &ran.err,
        &format!(
            "ccdig: --fail-on \"(?i)ACME-billing\" matches 1 time, first on line 1: \"acme-billing\"\n\
             ccdig: --fail-on \"bob\" matches 1 time, first on line 2: \"bob\"\n{STOPPED}"
        ),
        "from the file",
    )?;
    let variable = Environment {
        fail_on: Some("bob".into()),
        ..environment()
    };
    let from_variable = run(&history, &variable, &[]);
    check_eq(&from_variable.code, &1, &from_variable.err)?;
    check_eq(&from_variable.out.is_empty(), &true, "from CCDIG_FAIL_ON")?;
    let replaced = run(&history, &variable, &["--fail-on", "nobody"]);
    check_eq(&replaced.code, &0, &replaced.err)?;
    let with_file = Environment {
        fail_on: Some(from_file.into()),
        ..environment()
    };
    check_eq(
        &run(&history, &with_file, &[]).code,
        &1,
        "a file in CCDIG_FAIL_ON",
    )?;
    Ok(())
}

#[test]
fn a_bad_pattern_or_an_unreadable_file_is_an_error() -> TestResult {
    let history = history_with_a_client()?;
    let missing = format!(
        "@{}",
        history.root.with_file_name("missing.txt").to_string_lossy()
    );
    for (args, environment, starts) in [
        (
            vec!["--fail-on", "("],
            environment(),
            "ccdig: --fail-on: parse \"(\": ",
        ),
        // A pattern that an empty string matches would stop every run.
        (
            vec!["--fail-on", "bob", "--fail-on", "a*"],
            environment(),
            "ccdig: --fail-on: \"a*\" matches an empty string, so it would stop every run",
        ),
        (
            vec!["--fail-on", ""],
            environment(),
            "ccdig: --fail-on: \"\" matches an empty string, so it would stop every run",
        ),
        (
            vec!["--fail-on", missing.as_str()],
            environment(),
            "ccdig: --fail-on: read ",
        ),
        (
            vec![],
            Environment {
                fail_on: Some("(".into()),
                ..environment()
            },
            "ccdig: CCDIG_FAIL_ON: parse \"(\": ",
        ),
    ] {
        let ran = run(&history, &environment, &args);
        check_eq(&ran.code, &1, &ran.err)?;
        check_eq(&ran.err.starts_with(starts), &true, &ran.err)?;
        check_eq(&ran.err.lines().count(), &1, &ran.err)?;
        check_eq(&ran.out.is_empty(), &true, "no output")?;
    }
    Ok(())
}
