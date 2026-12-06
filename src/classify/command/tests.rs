//! Tests for the head of a shell command, which `stats --by command`
//! groups Bash calls by.

use super::head;
use crate::testing::{TestResult, check_eq};

#[test]
fn the_head_is_the_program_and_its_subcommand_or_first_flag() -> TestResult {
    for (command, want) in [
        ("git diff --stat", Some("git diff")),
        ("cd /repo && git status", Some("git status")),
        ("cd /repo; cargo test --locked", Some("cargo test")),
        ("cd a && cd b && make", Some("make")),
        ("sed -n 1,20p src/main.rs", Some("sed -n")),
        ("python3 script.py", Some("python3")),
        ("FOO=1 BAR=2 npm run build", Some("npm run")),
        ("grep -rn foo src | head", Some("grep -rn")),
        ("cat <<'EOF'\nhello\nEOF", Some("cat")),
        ("docker compose up -d", Some("docker compose")),
        ("gh pr view 12", Some("gh pr")),
        ("aws s3 ls", Some("aws s3")),
        ("\n  ls\n", Some("ls")),
        ("cd /repo", Some("cd")),
        ("# look first\ngit status", Some("git status")),
        (
            "curl --user=me:secret https://example.com",
            Some("curl --user"),
        ),
        ("mysql --password=hunter2 db", Some("mysql --password")),
        ("", None),
        ("   \n  ", None),
    ] {
        check_eq(&head(command).as_deref(), &want, command)?;
    }
    Ok(())
}
