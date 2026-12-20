//! Tests for how Markdown writes the text of the records: escaped only
//! where it would change the Markdown, and without blank lines it does not
//! need.

use core::error::Error;

use super::{History, fixture_time};
use crate::testing::{TestResult, check_eq};

/// A history with session `gpsx`, whose prompt is a shell command typed
/// with `!` as text, with a quote mark and an ampersand.
fn history_with_bangs() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/gpsx.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"g-1","sessionId":"gpsx","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"!gps > out & done"}}"#,
        ],
    )?;
    Ok(history)
}

#[test]
fn the_first_prompt_of_sessions_keeps_a_bang_a_quote_mark_and_an_ampersand() -> TestResult {
    let ran = history_with_bangs()?.run_week(&[
        "sessions",
        "--session",
        "gpsx",
        "--format",
        "md",
        "--fields",
        "session,first_prompt",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        &ran.out.contains("| `gpsx` | !gps > out & done |\n"),
        &true,
        &ran.out,
    )?;
    Ok(())
}

/// The blank lines of `markdown` next to a line that starts with `#` or
/// three backticks, or after another blank line, each with the lines
/// around it. A plain look at the text, apart from how the writer decides,
/// which a fixture with such a line in a fenced block would trip.
fn needless_blank_lines(markdown: &str) -> Vec<String> {
    let lines: Vec<&str> = markdown.lines().collect();
    let marked = |line: &str| line.starts_with('#') || line.starts_with("```");
    lines
        .windows(3)
        .filter(|three| match **three {
            [before, blank, after] => {
                blank.is_empty() && (before.is_empty() || marked(before) || marked(after))
            }
            _ => false,
        })
        .map(|three| three.join("\n"))
        .collect()
}

#[test]
fn markdown_puts_no_blank_line_next_to_a_heading_or_a_fence() -> TestResult {
    for (fixture, args) in [
        (
            "kinds/root",
            &[
                "records",
                "--type",
                "prompt,reply,call,result,thinking,summary",
            ][..],
        ),
        (
            "root",
            &[
                "records",
                "--type",
                "prompt,reply,call,result",
                "--since",
                "2026-10-01",
            ][..],
        ),
        (
            "subagents/root",
            &[
                "records",
                "--type",
                "prompt,reply,call,result",
                "--subagents",
            ][..],
        ),
        ("root", &["sessions", "--since", "2026-10-01"][..]),
        (
            "root",
            &["stats", "--by", "session", "--since", "2026-10-01"][..],
        ),
        ("root", &["digest", "--since", "2026-10-01"][..]),
    ] {
        let mut full = args.to_vec();
        if args.first() != Some(&"digest") {
            full.extend(["--format", "md"]);
        }
        let ran = History::new(fixture)?.run(&full);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(&ran.out.contains("\n\n\n"), &false, &ran.out)?;
        check_eq(
            &needless_blank_lines(&ran.out),
            &Vec::<String>::new(),
            &ran.out,
        )?;
    }
    Ok(())
}

#[test]
fn needless_blank_lines_finds_those_next_to_a_heading_or_a_fence() -> TestResult {
    for (markdown, count) in [
        ("x\n# A\n\n- b\n", 1),
        ("- b\n\n```text\nx\n```\n\nc\n", 2),
        ("a\n\nb\n\n| c |\n", 0),
        ("a\n\n\nb\n", 1),
    ] {
        check_eq(&needless_blank_lines(markdown).len(), &count, markdown)?;
    }
    Ok(())
}
