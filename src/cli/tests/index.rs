//! Tests for the index of flags at the top of the help of `records`,
//! `sessions`, and `stats`: every flag, by the heading the help shows it
//! under.

use super::History;
use crate::cli::args::command_flags;
use crate::testing::{TestResult, check_eq};

/// The heading the index starts with.
const INDEX: &str = "Flags by heading:\n";

#[test]
fn the_help_of_each_command_starts_with_an_index_of_every_flag() -> TestResult {
    let history = History::new("root")?;
    for command in ["records", "sessions", "stats"] {
        let help = history.run(&[command, "--help"]).out;
        let (before, after) = help
            .split_once(INDEX)
            .ok_or_else(|| format!("{command}: no index\n{help}"))?;
        // The index comes before the usage line and the flags.
        check_eq(&before.contains("Usage:"), &false, command)?;
        let index = after.split("\n\n").next().unwrap_or_default();
        let mut listed: Vec<String> = index
            .split(|ch: char| ch.is_whitespace() || ch == ',')
            .filter(|word| word.starts_with("--"))
            .map(str::to_owned)
            .collect();
        listed.sort();
        let mut want = command_flags(command);
        want.retain(|flag| flag != "--help");
        check_eq(&listed, &want, &format!("{command}: {index}"))?;
        // Each line names a heading the help shows, or goes on from the line
        // before.
        for line in index
            .lines()
            .filter(|line| !line.trim_start().starts_with("--"))
        {
            let heading = line.trim_start().split(':').next().unwrap_or_default();
            check_eq(
                &help.contains(&format!("\n{heading}:\n")),
                &true,
                &format!("{command}: {heading}"),
            )?;
        }
    }
    Ok(())
}
