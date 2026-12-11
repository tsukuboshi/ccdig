//! Tests for `--forbid`, which stops a run whose output still holds what
//! it looks for.

use core::error::Error;
use std::fs;

use super::{Environment, History, environment, fixture_time};
use crate::testing::{TestResult, check_eq};

/// The session the tests read.
const SESSION: &str = "ffff";

/// The line that ends a run `--forbid` stops.
const STOPPED: &str = "ccdig: failing as --forbid found what it looks for; nothing was written\n";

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
        (vec!["--forbid", "nobody"], 0, String::new()),
        (
            vec!["--forbid", "(?i)acme"],
            3,
            format!(
                "ccdig: --forbid \"(?i)acme\" matches 2 times, first on line 1: \"Acme\"\n{STOPPED}"
            ),
        ),
        (
            vec![
                "--forbid",
                "acme-[a-z]+",
                "--forbid",
                "nobody",
                "--forbid",
                "bob",
            ],
            3,
            format!(
                "ccdig: --forbid \"acme-[a-z]+\" matches 1 time, first on line 1: \"acme-billing\"\n\
                 ccdig: --forbid \"bob\" matches 1 time, first on line 2: \"bob\"\n{STOPPED}"
            ),
        ),
        (
            vec!["--forbid", "bob", "--format", "md"],
            3,
            format!("ccdig: --forbid \"bob\" matches 1 time, first on line 19: \"bob\"\n{STOPPED}"),
        ),
        // Masking runs first, so a value it hides is not found.
        (
            vec!["--forbid", "bob", "--mask-values", r#"{"": ["bob"]}"#],
            0,
            String::new(),
        ),
        // The mask report still says what was masked.
        (
            vec!["--forbid", "Acme", "--mask-report", "text"],
            3,
            format!(
                "ccdig: masked nothing\nccdig: --forbid \"Acme\" matches 1 time, first on line 1: \"Acme\"\n{STOPPED}"
            ),
        ),
    ] {
        let ran = run(&history, &environment(), &args);
        let label = args.join(" ");
        check_eq(&ran.code, &code, &format!("{label}: {}", ran.err))?;
        check_eq(&ran.err, &err, &label)?;
        check_eq(&ran.out.is_empty(), &(code == 3), &label)?;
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
            vec!["--format", "html", "--forbid", "Johnson & Johnson"],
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
                "--forbid",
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
        check_eq(&ran.code, &3, &format!("{label}: {}", ran.err))?;
        check_eq(&ran.out.is_empty(), &true, &label)?;
        check_eq(
            &ran.err,
            &format!(
                "ccdig: --forbid {pattern:?} matches {times} in the text before it is formatted: {text:?}\n{STOPPED}"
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
        "--forbid",
        "Johnson",
    ]);
    check_eq(&left_out.code, &0, &left_out.err)?;
    Ok(())
}

#[test]
fn forbid_reads_patterns_from_a_file_and_from_ccdig_forbid() -> TestResult {
    let history = history_with_a_client()?;
    let file = history.root.with_file_name("fail-on.txt");
    fs::write(&file, "nobody\n\n(?i)ACME-billing\r\nbob\n")?;
    let from_file = format!("@{}", file.to_string_lossy());
    let ran = run(&history, &environment(), &["--forbid", &from_file]);
    check_eq(&ran.code, &3, &ran.err)?;
    check_eq(
        &ran.err,
        &format!(
            "ccdig: --forbid \"(?i)ACME-billing\" matches 1 time, first on line 1: \"acme-billing\"\n\
             ccdig: --forbid \"bob\" matches 1 time, first on line 2: \"bob\"\n{STOPPED}"
        ),
        "from the file",
    )?;
    let variable = Environment {
        forbid: Some("bob".into()),
        ..environment()
    };
    let from_variable = run(&history, &variable, &[]);
    check_eq(&from_variable.code, &3, &from_variable.err)?;
    check_eq(&from_variable.out.is_empty(), &true, "from CCDIG_FORBID")?;
    // The flag adds to the variable: either stops the run.
    let added = run(&history, &variable, &["--forbid", "nobody"]);
    check_eq(&added.code, &3, &added.err)?;
    let both = run(&history, &variable, &["--forbid", "(?i)acme"]);
    check_eq(
        &both
            .err
            .lines()
            .filter(|line| line.contains(" matches "))
            .count(),
        &2,
        &both.err,
    )?;
    let with_file = Environment {
        forbid: Some(from_file.into()),
        ..environment()
    };
    check_eq(
        &run(&history, &with_file, &[]).code,
        &3,
        "a file in CCDIG_FORBID",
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
    // (the flags, the variables, the status, how stderr starts)
    for (args, environment, code, starts) in [
        (
            vec!["--forbid", "("],
            environment(),
            2,
            "ccdig: --forbid: parse \"(\": ",
        ),
        // A pattern that an empty string matches would stop every run.
        (
            vec!["--forbid", "bob", "--forbid", "a*"],
            environment(),
            2,
            "ccdig: --forbid: \"a*\" matches an empty string, so it would stop every run",
        ),
        (
            vec!["--forbid", ""],
            environment(),
            2,
            "ccdig: --forbid: \"\" matches an empty string, so it would stop every run",
        ),
        (
            vec!["--forbid", missing.as_str()],
            environment(),
            1,
            "ccdig: --forbid: read ",
        ),
        (
            vec![],
            Environment {
                forbid: Some("(".into()),
                ..environment()
            },
            2,
            "ccdig: CCDIG_FORBID: parse \"(\": ",
        ),
    ] {
        let ran = run(&history, &environment, &args);
        check_eq(&ran.code, &code, &ran.err)?;
        check_eq(&ran.err.starts_with(starts), &true, &ran.err)?;
        check_eq(&ran.err.lines().count(), &1, &ran.err)?;
        check_eq(&ran.out.is_empty(), &true, "no output")?;
    }
    Ok(())
}
