//! The shell commands the user typed with `!`, which Claude Code records
//! in tags of their own under the user role, and what they wrote.

use super::human::skip_ascii_space;
use super::slash::between;
use crate::text::unescape_html;

/// The tag Claude Code writes a shell command in.
pub const INPUT: &str = "<bash-input>";

/// The tag Claude Code writes what a shell command wrote out in.
const STDOUT: &str = "<bash-stdout>";

/// The command in `body`, a line Claude Code wrote for a shell command the
/// user typed, as they typed it: the `!` Claude Code leaves out, then the
/// command, trimmed, which Claude Code writes as typed, entities and all;
/// `None` when the body is not one.
pub fn command(body: &str) -> Option<String> {
    let start = skip_ascii_space(body);
    let rest = start.strip_prefix(INPUT)?;
    let inside = between(start, INPUT, "</bash-input>").unwrap_or(rest);
    Some(format!("!{}", inside.trim()))
}

/// What a shell command wrote, from `body`, the line Claude Code wrote
/// after it: its standard output, then its standard error on the lines
/// after, each without its final line breaks and with the entities turned
/// back into characters; `None` when the body is not one.
pub fn output(body: &str) -> Option<String> {
    let start = skip_ascii_space(body);
    if !start.starts_with(STDOUT) {
        return None;
    }
    // Without its closing tag, the output runs to the error or the end.
    let written = between(start, STDOUT, "</bash-stdout>").unwrap_or_else(|| {
        let rest = start.get(STDOUT.len()..).unwrap_or_default();
        rest.split_once("<bash-stderr>")
            .map_or(rest, |(before, _)| before)
    });
    let errors = between(start, "<bash-stderr>", "</bash-stderr>").unwrap_or_default();
    let parts: Vec<&str> = [written.trim_end(), errors.trim_end()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    Some(unescape_html(&parts.join("\n")))
}
