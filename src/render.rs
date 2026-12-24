//! Writing records as JSON Lines, JSON, Markdown, HTML, and the digest. Each
//! function returns the whole output; the caller writes it. `view` decides
//! what the records show apart from how a format words and escapes it.

pub mod digest;
pub mod html;
pub mod json;
pub mod lines;
pub mod markdown;
mod table;
mod view;
mod words;

#[cfg(test)]
mod tests;

use crate::record::Turn;
use json::Fields;

/// How many characters of text `turn` shows as `fields` keeps its parts,
/// by the rules the Markdown and the HTML of `records` follow, which
/// `--max-chars` counts.
pub fn chars_shown(turn: &Turn, fields: &Fields) -> usize {
    view::chars_shown(turn, fields)
}
