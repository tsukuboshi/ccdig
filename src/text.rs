//! Sanitizers for transcript text shown on a terminal, in Markdown, or in
//! HTML.
//!
//! Fields in a transcript are untrusted text: someone may render a shared
//! archive they did not write. These helpers keep such text from driving the
//! terminal or restructuring the Markdown or the HTML.

use alloc::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// The characters that can start emphasis, code, links, raw HTML, or a
/// table cell in inline Markdown. An image needs the `[` after its `!`, and
/// raw HTML and an autolink the `<` before a `>`, so `!` and `>` need no
/// escape in a line; `&` needs one only before a character reference, which
/// `escape_inline` tells.
const INLINE_SPECIAL: &str = "\\`*_[]<|";

/// Where Claude Code starts the tag it puts around pasted text, up to the
/// paste's id.
const PASTE_OPEN: &str = "<pasted_content id=\"";

/// Where the tag that ends a paste starts, up to the paste's id.
const PASTE_CLOSE: &str = "</pasted_content id=\"";

/// How many characters of the first line of a paste its fold shows.
const PASTE_LEAD_CHARS: usize = 40;

/// The language of the words ccdig writes around the records in Markdown,
/// HTML, and the digest. The records' own text and the JSON stay as they are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Lang {
    /// English.
    #[default]
    En,
    /// Japanese.
    Ja,
}

/// Which characters of a text to keep: `take` of them after the first
/// `skip`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    /// How many characters to leave out before.
    pub skip: usize,
    /// How many characters to keep.
    pub take: usize,
}

/// Shows the C0 control characters other than newline and tab, and DEL,
/// as their Control Pictures, such as `␛` for ESC, and replaces the C1
/// controls and the format characters other than the zero-width joiners
/// with U+FFFD.
///
/// ESC, BEL, and C1 controls would otherwise reach the terminal as escape
/// sequences (window titles, colors, OSC 52 clipboard writes); their
/// pictures are printable and say what was there. Bidi overrides such as
/// U+202E would make the text read differently from what it is (Trojan
/// Source). ZWJ and ZWNJ stay because emoji sequences and some scripts
/// need them. A lone CR could overwrite a line on screen, so CRLF becomes
/// LF and any other CR shows as `␍`.
pub fn clean_text(text: &str) -> String {
    text.replace("\r\n", "\n").chars().map(safe).collect()
}

/// `ch`, or what `clean_text` shows in its place: the Control Picture of
/// a C0 control or DEL, or U+FFFD for another unsafe character.
fn safe(ch: char) -> char {
    if !is_unsafe(ch) {
        return ch;
    }
    match ch {
        '\u{0}'..='\u{1F}' => {
            char::from_u32(u32::from(ch).saturating_add(0x2400)).unwrap_or('\u{FFFD}')
        }
        '\u{7F}' => '\u{2421}',
        _ => '\u{FFFD}',
    }
}

/// The characters of `text` that `span` keeps. When it leaves some out
/// before, they are counted before an ellipsis; when it leaves some out
/// after, an ellipsis follows, with how many there are and the range that
/// comes next, counted from 1 as `cut -c` counts. The notes are in `lang`.
#[expect(
    clippy::non_ascii_literal,
    reason = "the Japanese notes are written as they read"
)]
pub fn cut_span(text: &str, span: Span, lang: Lang) -> String {
    let length = text.chars().count();
    let skipped = span.skip.min(length);
    let mut out = String::new();
    if skipped > 0 {
        let count = skipped.to_string();
        out.extend(match lang {
            Lang::En => ["(", &count, " characters before) \u{2026}"],
            Lang::Ja => ["(手前に ", &count, " 文字) \u{2026}"],
        });
    }
    out.extend(text.chars().skip(skipped).take(span.take));
    let rest = length.saturating_sub(skipped).saturating_sub(span.take);
    if rest > 0 {
        let from = length.saturating_sub(rest).saturating_add(1);
        let to = from.saturating_add(span.take).saturating_sub(1).min(length);
        let (count, next) = (rest.to_string(), format!("{from}-{to}"));
        out.extend(match lang {
            Lang::En => ["\u{2026} (", &count, " more characters, next: ", &next, ")"],
            Lang::Ja => ["\u{2026} (残り ", &count, " 文字、次: ", &next, ")"],
        });
    }
    out
}

/// `text`, cut to `limit` characters and followed by an ellipsis and how
/// many characters were cut when it is longer, in `lang`.
pub fn cut_text(text: &str, limit: usize, lang: Lang) -> String {
    let length = text.chars().count();
    if length <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit).collect();
    let rest = length.saturating_sub(limit);
    match lang {
        Lang::En => format!("{kept}\u{2026} ({rest} more characters)"),
        Lang::Ja => format!("{kept}\u{2026} (残り {rest} 文字)"),
    }
}

/// `text` with each paste and its tags in place of a count of what was
/// pasted, in `lang`, so that the words the user typed show, and with
/// `lead`, the first line of the paste that is not blank, cut to 40
/// characters, so that what was pasted shows too. A paste without a
/// closing tag of its id stays as it is.
#[expect(
    clippy::non_ascii_literal,
    reason = "the Japanese words are written as they read"
)]
pub fn fold_pastes(text: &str, lang: Lang, lead: bool) -> Cow<'_, str> {
    if !text.contains(PASTE_OPEN) {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, tag)) = rest.split_once(PASTE_OPEN) {
        out.push_str(before);
        let paste = tag.split_once("\">").and_then(|(id, body)| {
            body.match_indices(PASTE_CLOSE).find_map(|(at, _)| {
                let after = body
                    .get(at.saturating_add(PASTE_CLOSE.len())..)?
                    .strip_prefix(id)?
                    .strip_prefix("\">")?;
                Some((body.get(..at)?, after))
            })
        });
        if let Some((pasted, after)) = paste {
            let whole = pasted.trim();
            let chars = whole.chars().count().to_string();
            out.extend(match lang {
                Lang::En => ["[pasted ", &chars, " chars"],
                Lang::Ja => ["[貼り付け ", &chars, " 文字"],
            });
            if lead && let Some(line) = whole.lines().map(str::trim).find(|line| !line.is_empty()) {
                let shown: String = line.chars().take(PASTE_LEAD_CHARS).collect();
                out.extend([": ", &shown]);
                if shown.len() < whole.len() {
                    out.push('\u{2026}');
                }
            }
            out.push(']');
            rest = after;
        } else {
            out.push_str(PASTE_OPEN);
            rest = tag;
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// `spans`, `[start, end]` code points with the end left out, of a text
/// that `cut_text` cuts to `limit` characters: those that start past the
/// cut are dropped and the others end at it at the latest. The note of the
/// cut follows the kept characters, so no span reaches it.
pub fn cut_spans(spans: &[[usize; 2]], limit: usize) -> Vec<[usize; 2]> {
    spans
        .iter()
        .filter(|&&[start, _]| start < limit)
        .map(|&[start, end]| [start, end.min(limit)])
        .collect()
}

/// `text` cut to `limit` characters, the cut marked with an ellipsis
/// alone, for a line that must stay short, as in the digest.
pub fn cut_short(text: &str, limit: usize) -> String {
    let mut chars = text.chars();
    let mut kept: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        kept.push('\u{2026}');
    }
    kept
}

/// Cleans `text` and collapses all whitespace, newlines included, to single
/// spaces, so a field cannot start a new Markdown block.
pub fn one_line(text: &str) -> String {
    clean_text(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `one_line` of `text`, with `spans`, `[start, end]` code points of
/// `text` with the end left out, moved to where their characters land in
/// the line. The whitespace at either end of a span is left out of it, and
/// a span of whitespace alone, or past the end of `text`, is dropped.
pub fn one_line_spans(text: &str, spans: &[[usize; 2]]) -> (String, Vec<[usize; 2]>) {
    let mut line = String::with_capacity(text.len());
    // Where each character of `text` lands in the line, `None` for the
    // whitespace that collapses.
    let mut landed: Vec<Option<usize>> = Vec::new();
    let (mut length, mut space) = (0_usize, false);
    let mut chars = text.chars().peekable();
    while let Some(original) = chars.next() {
        // `clean_text` turns CRLF into LF and shows any other control
        // before the whitespace collapses.
        let ch = if original == '\r' && chars.peek() == Some(&'\n') {
            '\n'
        } else {
            safe(original)
        };
        if ch.is_whitespace() {
            space = true;
            landed.push(None);
            continue;
        }
        if space && length > 0 {
            line.push(' ');
            length = length.saturating_add(1);
        }
        space = false;
        landed.push(Some(length));
        line.push(ch);
        length = length.saturating_add(1);
    }
    let moved = spans
        .iter()
        .filter_map(|&[start, end]| {
            let inside = landed.get(start..end.min(landed.len()))?;
            let first = inside.iter().flatten().next()?;
            let last = inside.iter().flatten().next_back()?;
            Some([*first, last.saturating_add(1)])
        })
        .collect();
    (line, moved)
}

/// The start of `text` up to the character that would land at `limit` in
/// `one_line` of it, that character left out, or the whole text when none
/// does: the part whose line is the first `limit` characters of the line,
/// so a span past it need not be looked for.
pub fn one_line_head(text: &str, limit: usize) -> &str {
    let (mut length, mut space) = (0_usize, false);
    let mut chars = text.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        // A CR before LF is part of the line break; any other shows as `␍`.
        let crlf = ch == '\r' && chars.peek().is_some_and(|&(_, next)| next == '\n');
        if crlf || (ch.is_whitespace() && !is_unsafe(ch)) {
            space = true;
            continue;
        }
        if space && length > 0 {
            length = length.saturating_add(1);
        }
        space = false;
        if length >= limit {
            return text.get(..at).unwrap_or(text);
        }
        length = length.saturating_add(1);
    }
    text
}

/// `text` cut at `spans`, `[start, end]` code points with the end left
/// out, in order: each part with whether a span holds it. A span that
/// overlaps the one before it starts where that one ends, and one past the
/// end of `text` is cut there.
pub fn marked_parts<'text>(text: &'text str, spans: &[[usize; 2]]) -> Vec<(&'text str, bool)> {
    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let byte = |point: usize| starts.get(point).copied().unwrap_or(text.len());
    let mut parts = Vec::new();
    let mut done = 0_usize;
    for &[start, end] in spans {
        let (from, to) = (byte(start).max(done), byte(end));
        if from >= to {
            continue;
        }
        if let Some(before) = text.get(done..from).filter(|part| !part.is_empty()) {
            parts.push((before, false));
        }
        if let Some(inside) = text.get(from..to) {
            parts.push((inside, true));
        }
        done = to;
    }
    if let Some(rest) = text.get(done..).filter(|part| !part.is_empty()) {
        parts.push((rest, false));
    }
    parts
}

/// Whether `**` around `part`, between the characters `before` and `after`
/// it has in its text (`None` at either end), would read as strong
/// emphasis. `CommonMark` opens it only as a left-flanking delimiter run:
/// the character after it is not whitespace, and is not punctuation unless
/// the one before it is whitespace, punctuation, or the start. It closes
/// it only as a right-flanking run, the same the other way round. The
/// backslash `escape_inline` writes before a character is punctuation, as
/// is the character, so `part` is read unescaped.
pub fn holds_emphasis(before: Option<char>, part: &str, after: Option<char>) -> bool {
    let (Some(first), Some(last)) = (part.chars().next(), part.chars().next_back()) else {
        return false;
    };
    // Whether a run with `inner` on its side of the part and `outer` on the
    // other flanks the part.
    let flanks = |inner: char, outer: Option<char>| {
        !inner.is_whitespace()
            && (!is_punctuation(inner)
                || outer.is_none_or(|ch| ch.is_whitespace() || is_punctuation(ch)))
    };
    flanks(first, before) && flanks(last, after)
}

/// Whether `CommonMark` counts `ch` as punctuation: a character of the
/// Unicode categories P (punctuation) or S (symbols).
fn is_punctuation(ch: char) -> bool {
    /// One character of those categories.
    static PUNCTUATION: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^[\p{P}\p{S}]$").ok());
    let mut buffer = [0_u8; 4];
    PUNCTUATION
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(ch.encode_utf8(&mut buffer)))
}

/// Backslash-escapes the inline Markdown characters so that text from a
/// transcript renders literally: no `<img onerror>`, no `[x](javascript:)`,
/// no `![](url)` fetched by a previewer. `CommonMark` allows a backslash before
/// any ASCII punctuation.
pub fn escape_inline(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for (at, ch) in text.char_indices() {
        let reference = ch == '&'
            && text
                .get(at.saturating_add(1)..)
                .is_some_and(starts_a_reference);
        if INLINE_SPECIAL.contains(ch) || reference {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

/// Whether `rest`, what follows a `&`, makes it a character reference in
/// Markdown: a name of letters and digits, `#` and decimal digits, or `#x`
/// and hexadecimal digits, then `;`.
fn starts_a_reference(rest: &str) -> bool {
    let hex = rest.strip_prefix("#x").or_else(|| rest.strip_prefix("#X"));
    let decimal = rest.strip_prefix('#');
    let (body, digits): (&str, fn(char) -> bool) = match (hex, decimal) {
        (Some(after), _) => (after, |ch| ch.is_ascii_hexdigit()),
        (None, Some(after)) => (after, |ch| ch.is_ascii_digit()),
        (None, None) => (rest, |ch| ch.is_ascii_alphanumeric()),
    };
    let count = body.chars().take_while(|&ch| digits(ch)).count();
    count > 0 && body.chars().nth(count) == Some(';')
}

/// Backslash-escapes the marker that would make `text`, a line that
/// starts a paragraph, start another block in Markdown instead: a heading,
/// a quote, a bullet, a setext underline, a fence of tildes, or an ordered
/// list item, whose period or parenthesis after up to nine digits is
/// escaped. The other block markers are inline characters, which
/// `escape_inline` escapes.
pub fn escape_block_start(text: &str) -> String {
    if text.starts_with(['#', '>', '-', '+', '=', '~']) {
        return format!("\\{text}");
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && let Some((number, rest)) = text.split_at_checked(digits)
        && rest.starts_with(['.', ')'])
    {
        return format!("{number}\\{rest}");
    }
    text.to_owned()
}

/// Escapes the characters that start a tag or an entity, or end an
/// attribute value in either quote, so that `text` reads as written in an
/// element's content or in a quoted attribute value. `text` should be
/// cleaned first.
pub fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Turns the entities `escape_html` writes back into the characters, as
/// Claude Code writes the output of a shell command with them. `&amp;`
/// goes last, so that an entity it spells out stays one.
pub fn unescape_html(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Wraps `text`, on one line, in a backtick run longer than any inside it,
/// padded with spaces when the run is longer than one. `CommonMark` ends a
/// code span only at a run of the same length.
pub fn code_span(text: &str) -> String {
    let line = one_line(text);
    let fence = "`".repeat(longest_backtick_run(&line).saturating_add(1));
    if fence.len() > 1 {
        return format!("{fence} {line} {fence}");
    }
    format!("{fence}{line}{fence}")
}

/// `text` in a fenced code block with `info` as its info string, fenced by a
/// backtick run longer than any inside it. `text` should be cleaned first.
pub fn fenced(info: &str, text: &str) -> String {
    let fence = "`".repeat(longest_backtick_run(text).saturating_add(1).max(3));
    format!("{fence}{info}\n{text}\n{fence}\n")
}

/// Keeps `|` from splitting a GFM table cell or the `date | project | title`
/// digest heading. GFM needs the escape even inside code spans.
pub fn escape_pipes(text: &str) -> String {
    text.replace('|', "\\|")
}

/// `text` as one word of a POSIX shell command: as it is when it is made
/// only of ASCII letters, digits, and `/._-`, and otherwise in single
/// quotes, with each `'` in it written `'\''`.
pub fn shell_quote(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '.' | '_' | '-'));
    if plain {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The length of the longest run of backticks in `text`.
fn longest_backtick_run(text: &str) -> usize {
    let (longest, _) = text.chars().fold((0_usize, 0_usize), |(longest, run), ch| {
        if ch == '`' {
            let next = run.saturating_add(1);
            (longest.max(next), next)
        } else {
            (longest, 0)
        }
    });
    longest
}

/// Whether `ch` is a control or format character that `clean_text` replaces.
const fn is_unsafe(ch: char) -> bool {
    match ch {
        '\n' | '\t' | '\u{200C}' | '\u{200D}' => false,
        _ => ch.is_control() || is_format(ch),
    }
}

/// Whether `ch` is in the Unicode general category Cf (format).
///
/// The table covers Unicode 15.0.0 and was generated by testing every code
/// point.
const fn is_format(ch: char) -> bool {
    matches!(
        ch,
        '\u{AD}'
            | '\u{600}'..='\u{605}'
            | '\u{61C}'
            | '\u{6DD}'
            | '\u{70F}'
            | '\u{890}'..='\u{891}'
            | '\u{8E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

#[cfg(test)]
mod tests;
