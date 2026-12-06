//! The head of a shell command a Bash call ran, such as `git diff` or
//! `sed -n`, which `stats --by command` groups the calls by, as a candidate
//! for a permission rule.

#[cfg(test)]
mod tests;

/// The programs whose second word names what they do, a subcommand, so
/// the head keeps it.
const SUBCOMMANDS: [&str; 16] = [
    "aws",
    "brew",
    "cargo",
    "docker",
    "gcloud",
    "gh",
    "git",
    "go",
    "kubectl",
    "npm",
    "npx",
    "pip",
    "pnpm",
    "terraform",
    "uv",
    "yarn",
];

/// The head of `command`: in its first line that is neither blank nor a
/// comment, after the `cd` commands that start it and the variables set
/// before the program, the program, followed by its second word when that
/// is a flag, up to an `=` that gives it a value, which can be a secret, or
/// when the program takes a subcommand; `None` for a blank command.
pub fn head(command: &str) -> Option<String> {
    let line = command.lines().find(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with('#')
    })?;
    let parts: Vec<&str> = line.split("&&").flat_map(|part| part.split(';')).collect();
    let words = |part: &str| -> Vec<String> {
        part.split_whitespace()
            .skip_while(|word| is_assignment(word))
            .map(str::to_owned)
            .collect()
    };
    let chosen = parts
        .iter()
        .map(|part| words(part))
        .find(|found| found.first().is_some_and(|first| first != "cd"))
        .or_else(|| parts.first().map(|part| words(part)))?;
    let program = chosen.first()?;
    let second = chosen
        .get(1)
        .filter(|word| word.starts_with('-') || SUBCOMMANDS.contains(&program.as_str()))
        .filter(|word| !word.starts_with(['|', '>', '<', '&']));
    Some(second.map_or_else(
        || program.clone(),
        |word| {
            let flag = word.split_once('=').map_or(word.as_str(), |(name, _)| name);
            format!("{program} {flag}")
        },
    ))
}

/// Whether `word` sets a variable for the program after it, as `FOO=1`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .chars()
                .all(|character| character == '_' || character.is_ascii_alphanumeric())
    })
}
