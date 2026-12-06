//! What the user answered through a dialog Claude Code showed them: the
//! answers to its questions, and a plan approved or turned down without a
//! comment. These are the user's words as much as a typed prompt is, but
//! they reach the transcript as tool results.

use super::denial::{Answer, USER_REJECTED, denial};
use crate::transcript::entry::PLAN_TOOL;

/// The tool that asks the user questions.
pub const ASK: &str = "AskUserQuestion";

/// The tool that shows the user a plan to approve.
pub const PLAN: &str = PLAN_TOOL;

/// The tools that show the user a dialog, whose answers are prompts.
pub const DIALOGS: [&str; 2] = [ASK, PLAN];

/// How Claude Code starts the text of the answers when the user picked an
/// option for each question.
const PICKED: &str = "Your questions have been answered: ";

/// How Claude Code starts the text of the answers when the user typed one
/// in their own words. Versions before 2.1.220 start every text as
/// `PICKED` does.
const TYPED: &str = "The user answered: ";

/// What Claude Code writes on the line before the plan the user approved
/// as it was. A plan the user edited has `(edited by user)` in the heading,
/// and is not the one in the call's input.
const APPROVED_PLAN: &str = "\n## Approved Plan:\n";

/// What Claude Code writes on the line before the plan the user approved
/// after editing it.
const EDITED_PLAN: &str = "\n## Approved Plan (edited by user):\n";

/// What stands in a result for an approved plan that is the one in the
/// call's input.
const PLAN_IN_INPUT: &str = "(the plan in the call's input)";

/// The tools that start a sub-agent: `Agent`, and `Task` as Claude Code
/// named it before.
const AGENTS: [&str; 2] = ["Agent", "Task"];

/// How the result of a call that starts a sub-agent in the background
/// begins. What follows is for Claude Code alone: the agent's ID, where
/// its transcript goes, and how to wait for it.
const LAUNCHED: &str = "Async agent launched successfully.";

/// Where Claude Code's words after the answers start, in the texts it has
/// written.
const AFTER_ANSWERS: [&str; 2] = [
    ". You can now continue with these answers in mind.",
    ". Read the answers carefully",
];

/// What the user answered.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Response {
    /// The answers to the questions, the options picked or the words the
    /// user typed.
    Answer(String),
    /// A plan approved, or turned down without a comment, with the first
    /// sentence of what Claude Code wrote of it.
    Plan {
        /// Whether the user approved the plan.
        approved: bool,
        /// The first sentence of Claude Code's text.
        text: String,
    },
}

/// What the user answered with the result `answer` of a call to `tool`, or
/// `None` when the result is not an answer of theirs. A plan turned down
/// with a comment is left to `comment_in`, which makes the comment the
/// prompt.
pub fn response(tool: &str, answer: Answer<'_>) -> Option<Response> {
    match tool {
        ASK if !answer.is_error => Some(answers(answer.text)),
        PLAN if !answer.is_error => Some(Response::Plan {
            approved: true,
            text: first_sentence(answer.text),
        }),
        PLAN => {
            let turned_down = denial(answer);
            (turned_down.kind == USER_REJECTED && turned_down.comment.is_none()).then(|| {
                Response::Plan {
                    approved: false,
                    text: first_sentence(answer.text),
                }
            })
        }
        _ => None,
    }
}

/// The result `text` of a call to `tool` with `plan` in its input, with
/// the approved plan in place of a note that it is the plan in the input,
/// or `None` when the result does not repeat that plan, as when the user
/// edited it.
pub fn without_repeated_plan(tool: &str, plan: Option<&str>, text: &str) -> Option<String> {
    let asked = plan.filter(|_| tool == PLAN)?.trim_end();
    let (before, approved) = text.split_once(APPROVED_PLAN)?;
    (!asked.is_empty() && approved.trim_end() == asked)
        .then(|| [before, APPROVED_PLAN, PLAN_IN_INPUT].concat())
}

/// The result `text` of a call to `tool` that started a sub-agent in the
/// background, as its first sentence alone, without the notes after it
/// that Claude Code tells the model not to show; `None` for another tool
/// or another result, such as that of a sub-agent that ran to the end.
pub fn without_launch_notes(tool: &str, text: &str) -> Option<String> {
    (AGENTS.contains(&tool) && text.starts_with(LAUNCHED)).then(|| LAUNCHED.to_owned())
}

/// The plan the user approved, from `text`, the result of the call that
/// showed it: as edited when they edited it, without its final line
/// breaks; `None` when the result does not repeat it, as in the versions
/// of Claude Code before it did.
///
/// The plan is what follows whichever of the two headings comes first in
/// `text`, the one with the longest rest. A plan can hold a line that
/// reads like the other heading, so taking a heading by a fixed order
/// would cut the plan there.
pub fn approved_plan(text: &str) -> Option<&str> {
    [APPROVED_PLAN, EDITED_PLAN]
        .iter()
        .filter_map(|heading| {
            let at = text.find(heading)?;
            text.get(at.saturating_add(heading.len())..)
        })
        // The heading that comes first leaves the longest rest.
        .max_by_key(|plan| plan.len())
        .map(str::trim_end)
}

/// The answers in `text`, without Claude Code's words around them; all of
/// `text` when it is not in a form Claude Code has written.
fn answers(text: &str) -> Response {
    let start = text.trim_start();
    let Some(rest) = start
        .strip_prefix(TYPED)
        .or_else(|| start.strip_prefix(PICKED))
    else {
        return Response::Answer(text.trim().to_owned());
    };
    let end = AFTER_ANSWERS
        .iter()
        .filter_map(|suffix| rest.rfind(suffix))
        .min()
        .unwrap_or(rest.len());
    Response::Answer(rest.get(..end).unwrap_or(rest).trim().to_owned())
}

/// The first sentence of `text`, which says what happened: up to the first
/// period followed by a space or a line break, or the first line.
fn first_sentence(text: &str) -> String {
    let line = text.trim_start().lines().next().unwrap_or_default();
    line.find(". ")
        .and_then(|end| line.get(..=end))
        .unwrap_or(line)
        .trim()
        .to_owned()
}

/// Which of `labels`, the options offered for a question, `answer` says
/// the user picked, in the order of `labels`, and what is left of it that
/// they typed in their own words, or empty.
///
/// `answer` is what Claude Code records for the question: the label
/// picked, or with `several`, the labels picked joined by `, `, with any
/// words the user typed after them. For one option, only an answer that is
/// a label whole picks it, so a typed answer that starts with one is not
/// taken for it; for several, the labels are read from the start, the
/// longest first where one starts another.
pub fn picked(answer: &str, labels: &[&str], several: bool) -> (Vec<bool>, String) {
    let mut found = vec![false; labels.len()];
    if !several {
        if let Some(slot) = labels
            .iter()
            .position(|&label| label == answer)
            .and_then(|at| found.get_mut(at))
        {
            *slot = true;
            return (found, String::new());
        }
        return (found, answer.to_owned());
    }
    let mut rest = answer;
    loop {
        let next = labels
            .iter()
            .enumerate()
            .filter(|&(index, label)| {
                !label.is_empty()
                    && found.get(index) == Some(&false)
                    && rest
                        .strip_prefix(label)
                        .is_some_and(|after| after.is_empty() || after.starts_with(", "))
            })
            .max_by_key(|&(_, label)| label.len());
        let Some((index, label)) = next else {
            break;
        };
        if let Some(slot) = found.get_mut(index) {
            *slot = true;
        }
        let after = rest.get(label.len()..).unwrap_or_default();
        rest = after.strip_prefix(", ").unwrap_or(after);
    }
    (found, rest.to_owned())
}

#[cfg(test)]
mod tests;
