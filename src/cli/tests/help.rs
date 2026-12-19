//! Tests for what the help of each command tells, read as words, as the
//! help wraps its lines where the terminal ends.

use super::{History, as_words};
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
fn the_help_of_grep_says_what_a_call_and_a_result_match_by() -> TestResult {
    check_help(
        &History::new("root")?,
        &["records", "sessions", "stats"],
        &[
            "a tool call matches by its input alone, and the text of a tool result only with --type result",
        ],
    )
}
