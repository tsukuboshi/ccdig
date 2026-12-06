//! Tests for reading what the user answered through a dialog.

mod properties;

use super::{picked, without_launch_notes};
use crate::testing::{TestResult, check_eq};

/// A case of `picked`: its name, the answer Claude Code recorded, the
/// labels offered, whether several could be picked, which of them the
/// user picked, and what they typed.
type Case = (
    &'static str,
    &'static str,
    &'static [&'static str],
    bool,
    &'static [bool],
    &'static str,
);

#[test]
fn picked_says_which_options_the_answer_names_and_what_was_typed() -> TestResult {
    let cases: [Case; 9] = [
        (
            "one option",
            "main",
            &["main", "develop"],
            false,
            &[true, false],
            "",
        ),
        (
            "an answer typed in the user's own words",
            "ccdig, of course",
            &["ccdig-cli", "dig"],
            false,
            &[false, false],
            "ccdig, of course",
        ),
        (
            "a typed answer that starts with a label and the separator",
            "main, please",
            &["main", "develop"],
            false,
            &[false, false],
            "main, please",
        ),
        (
            "a typed answer that is a label and more",
            "main branch",
            &["main"],
            false,
            &[false],
            "main branch",
        ),
        (
            "several options, out of order",
            "tests, docs",
            &["docs", "code", "tests"],
            true,
            &[true, false, true],
            "",
        ),
        (
            "a label that holds the separator",
            "a, b",
            &["a", "a, b", "b"],
            true,
            &[false, true, false],
            "",
        ),
        (
            "several options and words of the user's own",
            "docs, and the changelog",
            &["docs", "code"],
            true,
            &[true, false],
            "and the changelog",
        ),
        ("an empty answer", "", &["main"], false, &[false], ""),
        ("no options", "main", &[], false, &[], "main"),
    ];
    for (name, answer, labels, several, want, typed) in cases {
        check_eq(
            &picked(answer, labels, several),
            &(want.to_vec(), typed.to_owned()),
            name,
        )?;
    }
    Ok(())
}

#[test]
fn a_launched_agent_keeps_the_first_sentence_of_its_result() -> TestResult {
    let launched = "Async agent launched successfully.";
    let id = "agentId: a0 (internal ID - do not mention to user. Use SendMessage with to: 'a0' to continue this agent.)";
    let full = format!(
        "{launched} (This tool result is internal metadata \u{2014} never quote or paste any part of it, including the agentId below, into a user-facing reply.)\n\
         {id}\n\
         The agent is working in the background. You will be notified automatically when it completes.\n\
         output_file: /tmp/a0.output"
    );
    let plain = format!("{launched}\n{id}");
    for (name, tool, text, want) in [
        ("Agent, every note", "Agent", full.as_str(), Some(launched)),
        ("Task, the ID alone", "Task", plain.as_str(), Some(launched)),
        ("nothing after it", "Agent", launched, Some(launched)),
        ("another tool", "Bash", full.as_str(), None),
        ("a finished agent", "Agent", "In src/cart.rs.", None),
        (
            "the sentence not at the start",
            "Agent",
            "It said: Async agent launched successfully.",
            None,
        ),
    ] {
        check_eq(&without_launch_notes(tool, text).as_deref(), &want, name)?;
    }
    Ok(())
}
