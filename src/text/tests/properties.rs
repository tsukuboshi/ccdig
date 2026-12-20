//! Properties of the text sanitizers that hold for any input.

use proptest::sample::select;
use proptest::strategy::Strategy as _;

use proptest::arbitrary::any;
use proptest::char::range;
use proptest::collection::vec;
use proptest::prop_oneof;

use pulldown_cmark::{Event, Parser, Tag as PTag, TagEnd};

use crate::testing::{TestResult, check_eq, drives_the_terminal, for_all, hostile_text};
use crate::text::{
    clean_text, code_span, escape_inline, escape_pipes, fenced, marked_parts, one_line,
    one_line_head, one_line_spans, shell_quote,
};

/// The characters `CommonMark` gives meaning in inline text, apart from
/// `&` before a character reference, written out here rather than taken
/// from the code under test.
const SPECIAL: &str = "\\`*_[]<|";

/// Reverses an inline escape, or returns `None` when a special character is
/// left unescaped or a backslash escapes an ordinary one.
fn unescape(text: &str) -> Option<String> {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            let escaped = chars
                .next()
                .filter(|&next| SPECIAL.contains(next) || next == '&')?;
            plain.push(escaped);
        } else if SPECIAL.contains(ch) {
            return None;
        } else {
            plain.push(ch);
        }
    }
    Some(plain)
}

/// What `CommonMark` reads in `markdown`, one paragraph of inline text: its
/// text, or `None` when it reads anything else, as emphasis, a link, an
/// image, code, or raw HTML.
fn read_inline(markdown: &str) -> Option<String> {
    let mut read = String::new();
    for event in Parser::new(markdown) {
        if let Event::Text(ref text) = event {
            read.push_str(text);
        } else if !matches!(
            event,
            Event::Start(PTag::Paragraph) | Event::End(TagEnd::Paragraph)
        ) {
            return None;
        } else {
            // The paragraph around the text.
        }
    }
    Some(read)
}

/// Reads `word` as one word of a POSIX shell, or returns `None` when it is
/// not one plain word: outside single quotes, only ASCII letters, digits,
/// `/._-`, and `\'` for a quote, which the shell leaves as they are.
fn shell_word(word: &str) -> Option<String> {
    let mut read = String::with_capacity(word.len());
    let mut chars = word.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => loop {
                match chars.next()? {
                    '\'' => break,
                    quoted => read.push(quoted),
                }
            },
            '\\' if chars.next()? == '\'' => read.push('\''),
            plain if plain.is_ascii_alphanumeric() || "/._-".contains(plain) => read.push(plain),
            _ => return None,
        }
    }
    Some(read)
}

#[test]
fn shell_quote_reads_back_as_the_text_in_one_word() -> TestResult {
    let ch = prop_oneof![
        2 => select(vec!['\'', '"', ' ', '$', '`', '\\', '\n', ';', '*', '~']),
        2 => range('a', 'z'),
        1 => any::<char>(),
    ];
    let texts = vec(ch, 0..=32).prop_map(String::from_iter);
    for_all(&texts, |text| {
        let quoted = shell_quote(&text);
        check_eq(&shell_word(&quoted), &Some(text), &quoted)?;
        check_eq(&quoted.is_empty(), &false, "an empty word would vanish")?;
        Ok(())
    })?;
    for_all(&hostile_text(), |text| {
        check_eq(&shell_word(&shell_quote(&text)), &Some(text.clone()), &text)?;
        Ok(())
    })
}

#[test]
fn clean_text_is_idempotent_and_leaves_nothing_that_drives_the_terminal() -> TestResult {
    for_all(&hostile_text(), |text| {
        let cleaned = clean_text(&text);
        check_eq(&clean_text(&cleaned), &cleaned, "cleaning twice")?;
        let bad: Vec<char> = cleaned
            .chars()
            .filter(|&ch| drives_the_terminal(ch))
            .collect();
        check_eq(&bad, &Vec::new(), "controls left")?;
        let shorter = cleaned.chars().count() <= text.chars().count();
        check_eq(&shorter, &true, "no longer than the input")?;
        Ok(())
    })
}

#[test]
fn one_line_is_idempotent_and_single_spaced() -> TestResult {
    for_all(&hostile_text(), |text| {
        let line = one_line(&text);
        check_eq(&one_line(&line), &line, "one_line twice")?;
        let other_space = line.chars().any(|ch| ch.is_whitespace() && ch != ' ');
        check_eq(&other_space, &false, "whitespace other than a space")?;
        check_eq(&line.contains("  "), &false, "a run of spaces")?;
        check_eq(&line.trim(), &line.as_str(), "outer spaces")?;
        Ok(())
    })
}

/// The characters of `text` from `start` to `end`, the end left out.
fn chars_between(text: &str, [start, end]: [usize; 2]) -> String {
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

#[test]
fn one_line_spans_keep_what_each_span_held_on_one_line() -> TestResult {
    let any_spans = vec((0_usize..40, 0_usize..40), 0..4).prop_map(|pairs| {
        pairs
            .into_iter()
            .map(|(one, two)| [one.min(two), one.max(two)])
            .collect::<Vec<_>>()
    });
    for_all(&(hostile_text(), any_spans), |(text, spans)| {
        let (line, moved) = one_line_spans(&text, &spans);
        check_eq(&line, &one_line(&text), "the line")?;
        let mut held = spans
            .iter()
            .map(|&span| one_line(&chars_between(&text, span)));
        for &[start, end] in &moved {
            check_eq(&(start < end), &true, "not empty")?;
            check_eq(&(end <= line.chars().count()), &true, "within the line")?;
            let want = held
                .by_ref()
                .find(|part| !part.is_empty())
                .ok_or("more spans than were given")?;
            // A span can split a CRLF, whose CR `clean_text` reads alone in
            // the span but as part of the line break in the text.
            if !text.contains("\r\n") {
                check_eq(
                    &chars_between(&line, [start, end]),
                    &want,
                    "the span's text",
                )?;
            }
        }
        Ok(())
    })
}

#[test]
fn one_line_head_is_the_start_of_the_text_that_makes_the_start_of_its_line() -> TestResult {
    for_all(&(hostile_text(), 0_usize..40), |(text, limit)| {
        let head = one_line_head(&text, limit);
        check_eq(&text.starts_with(head), &true, "a start of the text")?;
        let start: String = one_line(&text).chars().take(limit).collect();
        check_eq(&one_line(head), &one_line(&start), "the start of the line")?;
        Ok(())
    })
}

#[test]
fn marked_parts_join_back_into_the_text_and_mark_what_the_spans_hold() -> TestResult {
    let any_spans = vec((0_usize..40, 0_usize..40), 0..4).prop_map(|pairs| {
        let mut spans: Vec<[usize; 2]> = pairs
            .into_iter()
            .map(|(one, two)| [one.min(two), one.max(two)])
            .collect();
        spans.sort_unstable();
        spans
    });
    for_all(&(hostile_text(), any_spans), |(text, spans)| {
        let parts = marked_parts(&text, &spans);
        let joined: String = parts.iter().map(|&(part, _)| part).collect();
        check_eq(&joined, &text, "the parts joined")?;
        let mut at = 0_usize;
        for &(part, marked) in &parts {
            check_eq(&part.is_empty(), &false, "no empty part")?;
            let held = spans.iter().any(|&[start, end]| start <= at && at < end);
            check_eq(&marked, &held, "marked where a span holds it")?;
            at = at.saturating_add(part.chars().count());
        }
        Ok(())
    })
}

#[test]
fn escape_inline_escapes_every_special_character_and_nothing_else() -> TestResult {
    for_all(&hostile_text(), |text| {
        check_eq(&unescape(&escape_inline(&text)), &Some(text), "unescaped")?;
        Ok(())
    })
}

#[test]
fn markdown_reads_an_inline_escape_back_as_the_text() -> TestResult {
    let ch = prop_oneof![
        3 => select(vec!['!', '>', '&', '#', ';', 'x', '[', ']', '(', ')', '<', '*', '`', ' ', '1']),
        1 => any::<char>(),
    ];
    let texts = prop_oneof![vec(ch, 0..=24).prop_map(String::from_iter), hostile_text(),];
    for_all(&texts, |text| {
        // In a line, so that nothing it starts with can start a block.
        let line = format!("a {} b", one_line(&text));
        let escaped = format!("a {} b", escape_inline(&one_line(&text)));
        check_eq(&read_inline(&escaped), &Some(line), &escaped)?;
        Ok(())
    })
}

#[test]
fn escape_pipes_leaves_no_bare_pipe_and_reverses() -> TestResult {
    for_all(&hostile_text(), |text| {
        let escaped = escape_pipes(&text);
        // Every escaped pipe is removed, so any pipe left was bare.
        let bare = escaped.replace("\\|", "").contains('|');
        check_eq(&bare, &false, "a bare pipe")?;
        check_eq(&escaped.replace("\\|", "|"), &text, "reversed")?;
        Ok(())
    })
}

#[test]
fn code_span_fence_outruns_every_backtick_run_inside() -> TestResult {
    let texts =
        hostile_text().prop_filter("a code span needs text", |text| !one_line(text).is_empty());
    for_all(&texts, |text| {
        let span = code_span(&text);
        let width = span.chars().take_while(|&ch| ch == '`').count();
        let fence = "`".repeat(width);
        let fenced_in = span
            .strip_prefix(&fence)
            .and_then(|rest| rest.strip_suffix(&fence))
            .ok_or("unbalanced fence")?;
        let inner = if width > 1 {
            fenced_in
                .strip_prefix(' ')
                .and_then(|rest| rest.strip_suffix(' '))
                .ok_or("unpadded")?
        } else {
            fenced_in
        };
        check_eq(inner, one_line(&text).as_str(), "span content")?;
        check_eq(
            &inner.contains(&fence),
            &false,
            "a run as long as the fence",
        )?;
        Ok(())
    })
}

#[test]
fn fenced_text_cannot_close_its_own_block() -> TestResult {
    for_all(
        &(select(&["text", "json"][..]), hostile_text()),
        |(info, raw)| {
            let text = clean_text(&raw);
            let block = fenced(info, &text);
            let width = block.chars().take_while(|&ch| ch == '`').count();
            let fence = "`".repeat(width);
            check_eq(&(width >= 3), &true, "fence of at least three")?;
            check_eq(
                &block,
                &format!("{fence}{info}\n{text}\n{fence}\n"),
                "block layout",
            )?;
            check_eq(&text.contains(&fence), &false, "a run as long as the fence")?;
            Ok(())
        },
    )
}
