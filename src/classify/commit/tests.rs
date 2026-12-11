//! Tests for the commits a Bash call made, read from what `git commit`
//! printed.

use super::made;
use crate::testing::{TestResult, check_eq};

/// `pairs` as owned hashes and subjects.
fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|&(hash, subject)| (hash.to_owned(), subject.to_owned()))
        .collect()
}

#[test]
fn a_commit_line_gives_the_hash_and_the_subject() -> TestResult {
    for (name, command, output, want) in [
        (
            "one commit",
            "git commit -m 'Add the parser'",
            "[main 1a2b3c4] Add the parser\n 1 file changed, 2 insertions(+)",
            owned(&[("1a2b3c4", "Add the parser")]),
        ),
        (
            "every commit of a chain",
            "git add . && git commit -m a && git commit --amend -m b",
            "[main 1a2b3c4] a\n 1 file changed\n[main 5d6e7f8] b\n 1 file changed",
            owned(&[("1a2b3c4", "a"), ("5d6e7f8", "b")]),
        ),
        (
            "the first commit of a repository",
            "git commit -m First",
            "[main (root-commit) 0f0f0f0] First",
            owned(&[("0f0f0f0", "First")]),
        ),
        (
            "a detached head and a branch with a slash",
            "cd repo && git -C . commit -m x",
            "[detached HEAD abcdef1] x\n[feat/parser 1234567] y",
            owned(&[("abcdef1", "x"), ("1234567", "y")]),
        ),
        (
            "nothing to commit",
            "git commit -m x",
            "On branch main\nnothing to commit, working tree clean",
            Vec::new(),
        ),
        (
            "a line that looks like a commit from another command",
            "cat notes.txt",
            "[main 1a2b3c4] not a commit",
            Vec::new(),
        ),
        (
            "a line that is no commit",
            "git commit -m x",
            "[main] x\n[main zzzzzzz] y\n  [main 1a2b3c4] indented",
            Vec::new(),
        ),
    ] {
        check_eq(&made(command, output), &want, name)?;
    }
    Ok(())
}
