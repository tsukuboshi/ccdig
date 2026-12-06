//! Tests that the use cases of each README name every flag of the commands
//! that read the history at least once, in a command of some example, so a
//! reader can follow them all from examples.

use clap::CommandFactory as _;

use crate::cli::args::Cli;
use crate::testing::{TestResult, check_eq};

/// Each README and the heading of its use cases, kept in the binary so no
/// file is opened.
const READMES: [(&str, &str, &str); 2] = [
    ("README.md", include_str!("../../../README.md"), "Use cases"),
    (
        "README.ja.md",
        include_str!("../../../README.ja.md"),
        "\u{30e6}\u{30fc}\u{30b9}\u{30b1}\u{30fc}\u{30b9}",
    ),
];

/// The lines of the shell blocks under the `## heading` section of `readme`,
/// joined, without their comments.
fn use_case_code(readme: &str, heading: &str) -> Result<String, String> {
    let (_, rest) = readme
        .split_once(&format!("\n## {heading}\n"))
        .ok_or_else(|| format!("no {heading} section"))?;
    let section = rest
        .split_once("\n## ")
        .map_or(rest, |(section, _)| section);
    let mut code = String::new();
    let mut inside = false;
    for line in section.lines() {
        match (inside, line.starts_with("```")) {
            (true, true) => inside = false,
            (true, false) => {
                if !line.trim_start().starts_with('#') {
                    code.push_str(line);
                    code.push('\n');
                }
            }
            (false, _) => inside = line.starts_with("```sh"),
        }
    }
    Ok(code)
}

/// Whether a character beside a flag ends it: none, or not one a flag holds.
fn bounds(beside: Option<char>) -> bool {
    beside.is_none_or(|next| !(next.is_ascii_alphanumeric() || next == '-'))
}

/// Whether `code` writes `flag` whole, not as a part of a longer flag.
fn shows(code: &str, flag: &str) -> bool {
    code.match_indices(flag).any(|(at, _)| {
        code.split_at_checked(at).is_some_and(|(before, rest)| {
            bounds(before.chars().next_back())
                && bounds(
                    rest.strip_prefix(flag)
                        .and_then(|after| after.chars().next()),
                )
        })
    })
}

#[test]
fn the_use_cases_name_every_flag_of_the_commands_that_read_the_history() -> TestResult {
    let mut flags = Vec::new();
    for command in Cli::command().get_subcommands() {
        if command.get_name() == "version" {
            continue;
        }
        for arg in command.get_arguments() {
            if let Some(long) = arg.get_long().filter(|_| !arg.is_hide_set()) {
                flags.push(format!("--{long}"));
            }
        }
    }
    flags.sort();
    flags.dedup();
    for (name, readme, heading) in READMES {
        let code = use_case_code(readme, heading)?;
        let missing: Vec<&String> = flags.iter().filter(|flag| !shows(&code, flag)).collect();
        check_eq(
            &missing,
            &Vec::new(),
            &format!("flags the use cases of {name} miss"),
        )?;
    }
    Ok(())
}

#[test]
fn shows_tells_a_flag_from_a_longer_one() -> TestResult {
    let code = "ccdig records --type-x 1 --since 2026-10-05 x--tz --mask\n";
    for (flag, expected) in [
        ("--type", false),
        ("--since", true),
        ("--tz", false),
        ("--mask", true),
    ] {
        check_eq(&shows(code, flag), &expected, flag)?;
    }
    Ok(())
}

#[test]
fn the_use_case_code_leaves_the_comments_out() -> TestResult {
    let readme = "# x\n\n## Use cases\n\n```sh\n# needs no --fields\nccdig records --since 1\n```\n\n## Commands\n\n```sh\nccdig --tz\n```\n";
    check_eq(
        &use_case_code(readme, "Use cases")?,
        &"ccdig records --since 1\n".to_owned(),
        "code",
    )?;
    Ok(())
}
