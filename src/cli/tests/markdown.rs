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
