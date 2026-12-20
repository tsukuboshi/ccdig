//! Tests for the text sanitizers, with hostile inputs.

mod properties;

use super::{
    Lang, Span, clean_text, code_span, cut_span, cut_text, escape_block_start, escape_inline,
    escape_pipes, fold_pastes, one_line, one_line_head, one_line_spans, shell_quote,
};
use crate::testing::{TestResult, check_eq};

#[test]
fn clean_text_shows_terminal_controls_and_replaces_bidi_overrides() -> TestResult {
    let input = concat!(
        "retitle \u{1B}]0;pwned\u{7} and color \u{1B}[31mred\u{1B}[0m\u{9B}\n",
        "next\tline \u{202E} family \u{1F468}\u{200D}\u{1F469}",
    );
    let want = concat!(
        "retitle \u{241B}]0;pwned\u{2407} and color \u{241B}[31mred\u{241B}[0m\u{FFFD}\n",
        "next\tline \u{FFFD} family \u{1F468}\u{200D}\u{1F469}",
    );
    check_eq(clean_text(input).as_str(), want, "hostile prompt text")?;
    Ok(())
}

#[test]
fn clean_text_turns_crlf_into_lf_and_a_lone_cr_into_its_picture() -> TestResult {
    check_eq(
        clean_text("one\r\ntwo\rthree").as_str(),
        "one\ntwo\u{240D}three",
        "carriage returns",
    )?;
    Ok(())
}

#[test]
fn clean_text_shows_c0_controls_and_del_as_control_pictures_and_c1_as_a_replacement() -> TestResult
{
    for (input, want) in [
        ("\u{0}", "\u{2400}"),
        ("\u{1}", "\u{2401}"),
        ("\u{B}\u{C}", "\u{240B}\u{240C}"),
        ("\u{1F}", "\u{241F}"),
        ("\u{7F}", "\u{2421}"),
        ("\u{80}\u{85}\u{9F}", "\u{FFFD}\u{FFFD}\u{FFFD}"),
        ("a\tb\nc", "a\tb\nc"),
    ] {
        check_eq(clean_text(input).as_str(), want, input)?;
    }
    Ok(())
}

#[test]
fn clean_text_keeps_zero_width_joiners_and_replaces_other_format_characters() -> TestResult {
    check_eq(
        clean_text("a\u{200C}b\u{200D}c\u{200B}d\u{FEFF}e\u{E0041}f\u{AD}g").as_str(),
        "a\u{200C}b\u{200D}c\u{FFFD}d\u{FFFD}e\u{FFFD}f\u{FFFD}g",
        "format characters",
    )?;
    Ok(())
}

#[test]
fn one_line_collapses_every_kind_of_whitespace() -> TestResult {
    check_eq(
        one_line("  a \n\n b\t c\u{3000}d\u{A0}e  ").as_str(),
        "a b c d e",
        "whitespace runs",
    )?;
    Ok(())
}

#[test]
fn one_line_spans_follow_the_text_as_its_whitespace_collapses() -> TestResult {
    for (name, text, spans, want) in [
        (
            "leading space trimmed",
            "  ab cd",
            vec![[2, 4]],
            ("ab cd", vec![[0, 2]]),
        ),
        (
            "a run becomes one space",
            "a  \n b",
            vec![[0, 6]],
            ("a b", vec![[0, 3]]),
        ),
        (
            "whitespace at a span's ends left out",
            "x  y  z",
            vec![[1, 5]],
            ("x y z", vec![[2, 3]]),
        ),
        (
            "a span of whitespace only dropped",
            "a   b",
            vec![[1, 3]],
            ("a b", vec![]),
        ),
        (
            "CRLF is whitespace",
            "a\r\nb",
            vec![[3, 4]],
            ("a b", vec![[2, 3]]),
        ),
        (
            "a lone CR is shown, not collapsed",
            "a\rb",
            vec![[1, 2]],
            ("a\u{240D}b", vec![[1, 2]]),
        ),
        (
            "a span past the end dropped",
            "ab",
            vec![[5, 7]],
            ("ab", vec![]),
        ),
    ] {
        let (line, mapped) = one_line_spans(text, &spans);
        check_eq(&(line.as_str(), mapped), &want, name)?;
    }
    Ok(())
}

#[test]
fn escape_inline_escapes_each_inline_markdown_character_but_not_hash() -> TestResult {
    for (name, text, want) in [
        (
            "special characters",
            "\\`*_[]<|#",
            "\\\\\\`\\*\\_\\[\\]\\<\\|#",
        ),
        (
            "a bang, a quote mark, and an ampersand alone",
            "!gps > a & b",
            "!gps > a & b",
        ),
        ("an image", "![x](y)", "!\\[x\\](y)"),
        ("a named reference", "&amp; &copy;", "\\&amp; \\&copy;"),
        ("a number reference", "&#60; &#x3C;", "\\&#60; \\&#x3C;"),
        (
            "no reference",
            "&; &# &#x; &a b; a&b",
            "&; &# &#x; &a b; a&b",
        ),
    ] {
        check_eq(escape_inline(text).as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn escape_block_start_keeps_a_line_from_starting_a_block() -> TestResult {
    for (name, text, want) in [
        ("a heading", "# A?", "\\# A?"),
        ("a quote", "> quoted", "\\> quoted"),
        ("a bullet", "- item", "\\- item"),
        ("a plus bullet", "+ item", "\\+ item"),
        ("a setext underline", "===", "\\==="),
        ("a fence of tildes", "~~~", "\\~~~"),
        ("an ordered item", "1. keep", "1\\. keep"),
        ("an ordered item with a paren", "12) keep", "12\\) keep"),
        ("a number that starts no item", "2026 plans", "2026 plans"),
        (
            "too many digits for an item",
            "1234567890. x",
            "1234567890. x",
        ),
        ("plain text", "plain", "plain"),
        ("empty", "", ""),
    ] {
        check_eq(escape_block_start(text).as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn code_span_uses_a_single_backtick_when_the_text_has_none() -> TestResult {
    check_eq(code_span("short one").as_str(), "`short one`", "plain text")?;
    Ok(())
}

#[test]
fn code_span_outruns_backticks_inside_and_pads_the_longer_fence() -> TestResult {
    check_eq(
        code_span("s`1\n# injected heading").as_str(),
        "`` s`1 # injected heading ``",
        "one backtick inside",
    )?;
    check_eq(
        code_span("a``b").as_str(),
        "``` a``b ```",
        "two backticks inside",
    )?;
    Ok(())
}

#[test]
fn escape_pipes_keeps_a_code_span_inside_one_table_cell() -> TestResult {
    check_eq(
        escape_pipes(&code_span("p|`x`\nrow")).as_str(),
        "`` p\\|`x` row ``",
        "project cell",
    )?;
    Ok(())
}

#[test]
fn cut_span_keeps_a_range_and_says_what_is_before_and_after() -> TestResult {
    let text = "0123456789abcdefghij";
    for (skip, take, want) in [
        (0, 30, "0123456789abcdefghij"),
        (0, 20, "0123456789abcdefghij"),
        (0, 5, "01234\u{2026} (15 more characters, next: 6-10)"),
        (
            5,
            5,
            "(5 characters before) \u{2026}56789\u{2026} (10 more characters, next: 11-15)",
        ),
        (15, 10, "(15 characters before) \u{2026}fghij"),
        (
            12,
            5,
            "(12 characters before) \u{2026}cdefg\u{2026} (3 more characters, next: 18-20)",
        ),
        (20, 5, "(20 characters before) \u{2026}"),
        (40, 5, "(20 characters before) \u{2026}"),
    ] {
        check_eq(
            &cut_span(text, Span { skip, take }, Lang::En),
            &want.to_owned(),
            &format!("{skip} {take}"),
        )?;
    }
    check_eq(
        &cut_span(
            "\u{65e5}\u{672c}\u{8a9e}",
            Span { skip: 1, take: 1 },
            Lang::En,
        ),
        &"(1 characters before) \u{2026}\u{672c}\u{2026} (1 more characters, next: 3-3)".to_owned(),
        "characters, not bytes",
    )?;
    Ok(())
}

#[test]
fn the_notes_of_a_cut_are_in_the_language_asked_for() -> TestResult {
    let text = "0123456789abcdefghij";
    // (name, what it gave, what it should give)
    for (name, got, want) in [
        (
            "a span with text before and after",
            cut_span(text, Span { skip: 5, take: 5 }, Lang::Ja),
            // (手前に 5 文字) …56789… (残り 10 文字、次: 11-15)
            "(\u{624b}\u{524d}\u{306b} 5 \u{6587}\u{5b57}) \u{2026}56789\u{2026} (\u{6b8b}\u{308a} 10 \u{6587}\u{5b57}\u{3001}\u{6b21}: 11-15)",
        ),
        (
            "a span in English",
            cut_span(text, Span { skip: 5, take: 5 }, Lang::En),
            "(5 characters before) \u{2026}56789\u{2026} (10 more characters, next: 11-15)",
        ),
        (
            "a cut text",
            cut_text(text, 15, Lang::Ja),
            // 0123456789abcde… (残り 5 文字)
            "0123456789abcde\u{2026} (\u{6b8b}\u{308a} 5 \u{6587}\u{5b57})",
        ),
        (
            "a cut text in English",
            cut_text(text, 15, Lang::En),
            "0123456789abcde\u{2026} (5 more characters)",
        ),
    ] {
        check_eq(got.as_str(), want, name)?;
    }
    Ok(())
}

#[test]
fn shell_quote_leaves_plain_words_and_single_quotes_the_rest() -> TestResult {
    for (text, want) in [
        ("b951b9fe-0c1d-4e2f", "b951b9fe-0c1d-4e2f"),
        (
            "/Users/alice/work/ccdig_v2.1",
            "/Users/alice/work/ccdig_v2.1",
        ),
        ("", "''"),
        ("/Users/alice/my work", "'/Users/alice/my work'"),
        ("it's", r"'it'\''s'"),
        ("$(rm -rf ~)", "'$(rm -rf ~)'"),
        ("a;b|c&d", "'a;b|c&d'"),
        (
            "/Users/\u{30A2}\u{30EA}\u{30B9}",
            "'/Users/\u{30A2}\u{30EA}\u{30B9}'",
        ),
        ("line\nbreak", "'line\nbreak'"),
    ] {
        check_eq(shell_quote(text).as_str(), want, text)?;
    }
    Ok(())
}

#[test]
fn one_line_head_ends_before_the_character_past_the_limit() -> TestResult {
    for (name, text, limit, want) in [
        ("short enough", "  ab  cd ", 10, "  ab  cd "),
        ("cut inside a word", "  ab  cd ef", 4, "  ab  c"),
        ("cut at a space", "  ab  cd ef", 3, "  ab  "),
        ("nothing kept", "  ab", 0, "  "),
        ("CRLF is whitespace", "a\r\nbc", 2, "a\r\n"),
    ] {
        check_eq(one_line_head(text, limit), want, name)?;
    }
    Ok(())
}

#[test]
fn fold_pastes_leads_with_the_first_line_of_a_paste_when_asked() -> TestResult {
    let paste =
        |body: &str| format!("a <pasted_content id=\"1\">{body}</pasted_content id=\"1\"> b");
    let long = "y".repeat(50);
    for (name, body, lead, want) in [
        (
            "the first line that is not blank",
            "\n\n  first line  \nsecond\n".to_owned(),
            true,
            "a [pasted 19 chars: first line\u{2026}] b".to_owned(),
        ),
        (
            "a line cut to 40 characters",
            long.clone(),
            true,
            format!("a [pasted 50 chars: {}\u{2026}] b", "y".repeat(40)),
        ),
        (
            "a paste of one short line whole",
            "xyz".to_owned(),
            true,
            "a [pasted 3 chars: xyz] b".to_owned(),
        ),
        (
            "a blank paste with no line",
            " \n ".to_owned(),
            true,
            "a [pasted 0 chars] b".to_owned(),
        ),
        (
            "the count alone when not asked",
            long,
            false,
            "a [pasted 50 chars] b".to_owned(),
        ),
    ] {
        check_eq(
            fold_pastes(&paste(&body), Lang::En, lead).as_ref(),
            want.as_str(),
            name,
        )?;
    }
    Ok(())
}

#[test]
fn fold_pastes_marks_a_cut_by_characters_in_any_script() -> TestResult {
    let paste = |body: &str| format!("<pasted_content id=\"1\">{body}</pasted_content id=\"1\">");
    let kana = |count: usize| "\u{3042}".repeat(count);
    for (name, body, want) in [
        (
            "one line of 40 characters whole",
            kana(40),
            format!("[pasted 40 chars: {}]", kana(40)),
        ),
        (
            "one line of 41 characters cut",
            kana(41),
            format!("[pasted 41 chars: {}\u{2026}]", kana(40)),
        ),
        (
            "a short first line of more",
            format!("{}\n{}", kana(3), kana(2)),
            format!("[pasted 6 chars: {}\u{2026}]", kana(3)),
        ),
    ] {
        check_eq(
            fold_pastes(&paste(&body), Lang::En, true).as_ref(),
            want.as_str(),
            name,
        )?;
    }
    Ok(())
}
