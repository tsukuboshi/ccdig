//! One line per line a search matched, after some keys of its record, tab
//! by tab, for reading many matches at a glance or with `cut` and `sort`.

use crate::failure::Failure;
use crate::record::{Record as _, Turn};
use crate::text::clean_text;

/// The keys `--format lines` can write before each line, in the order it
/// writes them by default.
pub const LINE_COLUMNS: [&str; 6] = ["timestamp", "session", "project", "type", "turn", "tool"];

/// The keys `--format lines` writes before each line unless `--fields`
/// names others.
pub const DEFAULT_LINE_COLUMNS: [&str; 3] = ["timestamp", "session", "type"];

/// How many characters of a session ID a line writes.
const SESSION_CHARS: usize = 8;

/// Each line `records` lists in `matches`, after the values of `columns`
/// of its record, the time as JSON writes it, the first characters of the
/// session ID, and an empty value for a key the record does not have; tabs
/// in the line are written as spaces, so the columns stay apart.
///
/// # Errors
///
/// When a time cannot be written.
pub fn lines(records: &[Turn], columns: &[&str]) -> Result<String, Failure> {
    let mut out = String::new();
    for record in records {
        let head = record.head();
        let mut values = Vec::with_capacity(columns.len());
        for column in columns {
            values.push(match *column {
                "timestamp" => {
                    let written = serde_json::to_value(head.timestamp).map_err(Failure::Json)?;
                    written
                        .as_str()
                        .map_or_else(|| written.to_string(), str::to_owned)
                }
                "session" => head.session_id.chars().take(SESSION_CHARS).collect(),
                "project" => head.project.clone(),
                "type" => record.type_name().to_owned(),
                "turn" => head.turn.to_string(),
                "tool" => tool(record).to_owned(),
                _ => String::new(),
            });
        }
        for line in &record.search().matches {
            for value in &values {
                out.extend([clean_text(value).replace('\t', " ").as_str(), "\t"]);
            }
            out.extend([clean_text(&line.text).replace('\t', " ").as_str(), "\n"]);
        }
    }
    Ok(out)
}

/// The tool of a call or a result, or empty for the other records.
fn tool(record: &Turn) -> &str {
    match *record {
        Turn::Call(ref call) => &call.tool,
        Turn::Result(ref result) => &result.tool,
        Turn::Prompt(_) | Turn::Reply(_) | Turn::Summary(_) | Turn::Thinking(_) => "",
    }
}
