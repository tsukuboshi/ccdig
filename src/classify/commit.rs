//! The commits a Bash call made, read from the lines `git commit` prints,
//! such as `[main 1a2b3c4] Add the parser`, for the `commits` of
//! `sessions`.

#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use regex::Regex;

/// A command that runs `git commit`, as in `git commit -m x` or
/// `git -C repo commit`.
static COMMITS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\bgit\b[^\n;&|]*\bcommit\b").ok());

/// The line `git commit` prints for a commit it made: the branch, or
/// `detached HEAD`, `(root-commit)` for the first, the short hash, and
/// the subject.
static MADE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\[[^\]\s][^\]]*? (?:\(root-commit\) )?([0-9a-f]{7,40})\] (.*)$").ok()
});

/// The hash and the subject of each commit `output` says a Bash call that
/// ran `command` made, in order: every one of a chain of commands, and an
/// amended commit as one more. Whether the call failed does not matter, as
/// a hook can fail it after the commit was made; a command that runs no
/// `git commit` made none.
pub fn made(command: &str, output: &str) -> Vec<(String, String)> {
    let (Some(commits), Some(line)) = (COMMITS.as_ref(), MADE.as_ref()) else {
        return Vec::new();
    };
    if !commits.is_match(command) {
        return Vec::new();
    }
    output
        .lines()
        .filter_map(|text| line.captures(text))
        .filter_map(|found| {
            let hash = found.get(1)?.as_str().to_owned();
            let subject = found.get(2)?.as_str().to_owned();
            Some((hash, subject))
        })
        .collect()
}
