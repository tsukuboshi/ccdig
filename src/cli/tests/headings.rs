//! Tests for what the heading of each record of Markdown says beyond its
//! type: the session it is of, and how a call ended.

use super::History;
use crate::testing::{TestResult, check_eq};

/// The `###` headings of `out`.
fn headings(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|line| line.starts_with("### "))
        .collect()
}

#[test]
fn the_heading_of_a_call_says_its_tool_and_how_it_ended() -> TestResult {
    let history = History::new("kinds/root")?;
    for (lang, want) in [
        (
            "en",
            [
                "### 2026-10-13T11:00:05+09:00 - turn 1 - Tool call - `Bash` (error) - `dddddddd`",
                "### 2026-10-13T11:01:00+09:00 - turn 1 - Tool call - `Read` (ok) - `dddddddd`",
            ],
        ),
        (
            "ja",
            [
                "### 2026-10-13T11:00:05+09:00 - \u{30bf}\u{30fc}\u{30f3} 1 - \u{30c4}\u{30fc}\u{30eb}\u{547c}\u{3073}\u{51fa}\u{3057} - `Bash` (\u{30a8}\u{30e9}\u{30fc}) - `dddddddd`",
                "### 2026-10-13T11:01:00+09:00 - \u{30bf}\u{30fc}\u{30f3} 1 - \u{30c4}\u{30fc}\u{30eb}\u{547c}\u{3073}\u{51fa}\u{3057} - `Read` (\u{6210}\u{529f}) - `dddddddd`",
            ],
        ),
    ] {
        let ran = history.run(&[
            "records",
            "--type",
            "call",
            "--format",
            "md",
            "--tz",
            "Asia/Tokyo",
            "--lang",
            lang,
        ]);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(&headings(&ran.out), &want.to_vec(), lang)?;
    }
    // Without the result, or the tool, the heading says neither.
    let bare = history.run(&[
        "records",
        "--type",
        "call",
        "--format",
        "md",
        "--tz",
        "Asia/Tokyo",
        "--fields",
        "!result,!tool,!session",
    ]);
    check_eq(
        &headings(&bare.out),
        &vec![
            "### 2026-10-13T11:00:05+09:00 - turn 1 - Tool call",
            "### 2026-10-13T11:01:00+09:00 - turn 1 - Tool call",
        ],
        &bare.out,
    )?;
    Ok(())
}

#[test]
fn each_heading_of_markdown_ends_with_the_start_of_the_session_id() -> TestResult {
    let history = History::new("root")?;
    let md = history.run_week(&["records", "--type", "prompt", "--format", "md"]);
    check_eq(&md.code, &0, &md.err)?;
    let shown = headings(&md.out);
    check_eq(&shown.is_empty(), &false, &md.out)?;
    for heading in &shown {
        check_eq(
            &(heading.ends_with(" - `aaaaaaaa`") || heading.ends_with(" - `bbbbbbbb`")),
            &true,
            heading,
        )?;
    }
    let without = history.run_week(&[
        "records", "--type", "prompt", "--format", "md", "--fields", "!session",
    ]);
    for heading in headings(&without.out) {
        check_eq(&heading.contains('`'), &false, heading)?;
    }
    Ok(())
}
