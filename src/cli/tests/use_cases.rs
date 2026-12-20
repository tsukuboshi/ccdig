//! Tests that the use cases of each README name every flag of the commands
//! that read the history at least once, in a command of some example, so a
//! reader can follow them all from examples.

use core::error::Error;

use super::History;
use crate::cli::args::{format_names, history_flags};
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
    let flags = history_flags();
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

/// The example commands the help of ccdig and of each command that reads
/// the history shows, each with the lines a `\\` at its end goes on to,
/// joined.
fn help_examples() -> Result<String, Box<dyn Error>> {
    let history = History::new("root")?;
    let mut code = String::new();
    for command in ["records", "sessions", "stats", "digest", ""] {
        let args: Vec<&str> = [command, "--help"]
            .into_iter()
            .filter(|arg| !arg.is_empty())
            .collect();
        let mut goes_on = false;
        for line in history.run(&args).out.lines() {
            if goes_on || line.trim_start().starts_with("ccdig ") {
                code.push_str(line);
                code.push('\n');
                goes_on = line.ends_with('\\');
            }
        }
    }
    Ok(code)
}

#[test]
fn the_use_cases_show_every_format_but_the_default_and_the_help_the_new_ones() -> TestResult {
    let formats: Vec<String> = format_names()
        .into_iter()
        .filter(|name| name != "jsonl")
        .collect();
    for (name, readme, heading) in READMES {
        let code = use_case_code(readme, heading)?;
        let missing: Vec<&String> = formats
            .iter()
            .filter(|format| !shows(&code, &format!("--format {format}")))
            .collect();
        check_eq(
            &missing,
            &Vec::new(),
            &format!("formats the use cases of {name} miss"),
        )?;
    }
    // The help shows the values added since the use cases were checked.
    let help = help_examples()?;
    check_eq(&shows(&help, "--format lines"), &true, &help)?;
    Ok(())
}

#[test]
fn the_use_cases_and_the_help_count_the_same_lines_with_uniq() -> TestResult {
    for (name, readme, heading) in READMES {
        let code = use_case_code(readme, heading)?;
        check_eq(
            &code.contains("--format lines --fields type | sort | uniq -c"),
            &true,
            name,
        )?;
    }
    let help = help_examples()?;
    check_eq(
        &help.contains("--format lines --fields type | sort | uniq -c"),
        &true,
        &help,
    )?;
    Ok(())
}

/// Whether `code` gives `flag` a value that `wanted` holds of.
fn gives(code: &str, flag: &str, wanted: fn(&str) -> bool) -> bool {
    code.split(&format!("{flag} "))
        .skip(1)
        .any(|rest| rest.split_whitespace().next().is_some_and(wanted))
}

/// Whether `code` gives `--touched` a glob: a value with `*` or `?`.
fn shows_a_glob(code: &str) -> bool {
    gives(code, "--touched", |value| value.contains(['*', '?']))
}

#[test]
fn the_use_cases_and_the_help_show_a_glob_of_touched() -> TestResult {
    for (name, readme, heading) in READMES {
        let code = use_case_code(readme, heading)?;
        check_eq(&shows_a_glob(&code), &true, name)?;
    }
    let help = help_examples()?;
    check_eq(&shows_a_glob(&help), &true, &help)?;
    check_eq(
        &shows_a_glob("ccdig records --touched src/main.rs"),
        &false,
        "a path",
    )?;
    Ok(())
}

/// Whether `code` gives `--since` a time with its offset, as JSON writes it.
fn shows_an_offset(code: &str) -> bool {
    gives(code, "--since", |value| {
        value
            .split_once('T')
            .is_some_and(|(_, time)| time.ends_with('Z') || time.contains(['+', '-']))
    })
}

#[test]
fn the_use_cases_and_the_help_give_since_a_time_with_its_offset() -> TestResult {
    for (name, readme, heading) in READMES {
        let code = use_case_code(readme, heading)?;
        check_eq(&shows_an_offset(&code), &true, name)?;
    }
    let help = help_examples()?;
    check_eq(&shows_an_offset(&help), &true, &help)?;
    check_eq(
        &shows_an_offset("ccdig records --since 2026-10-15T09:00"),
        &false,
        "no offset",
    )?;
    Ok(())
}
