//! Tests for `records --max-chars`: the records listed until their texts
//! would go over a number of characters.

use core::error::Error;
use std::time::SystemTime;

use serde_json::Value;

use super::{History, fixture_time, json_lines, owned};
use crate::testing::{TestResult, check_eq, time};

/// When the files of a history were last written: after their last lines,
/// as Claude Code leaves them, so a `--since` within the week reads them.
fn written() -> Result<SystemTime, jiff::Error> {
    time("2026-10-16T00:00:00Z")
}

/// A history with a session `mmmm` of two prompts of 4 and 2 characters,
/// each answered with a reply of 6 and 8, and a session `nnnn` with a Bash
/// call whose input is 16 characters of JSON and whose result is 3.
fn history_with_texts() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let prompt = |uuid: &str, at: &str, text: &str| {
        format!(
            r#"{{"type":"user","uuid":"{uuid}","sessionId":"mmmm","timestamp":"{at}","message":{{"role":"user","content":"{text}"}}}}"#
        )
    };
    let reply = |uuid: &str, at: &str, text: &str| {
        format!(
            r#"{{"type":"assistant","uuid":"{uuid}","sessionId":"mmmm","timestamp":"{at}","message":{{"content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
    };
    history.write(
        "-Users-alice-blog/mmmm.jsonl",
        written()?,
        &[
            &prompt("m-1", "2026-10-15T00:00:00Z", "aaaa"),
            &reply("m-2", "2026-10-15T00:00:10Z", "bbbbbb"),
            &prompt("m-3", "2026-10-15T00:01:00Z", "cc"),
            &reply("m-4", "2026-10-15T00:01:10Z", "dddddddd"),
        ],
    )?;
    history.write(
        "-Users-alice-blog/nnnn.jsonl",
        written()?,
        &[
            r#"{"type":"user","uuid":"n-1","sessionId":"nnnn","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"list"}}"#,
            r#"{"type":"assistant","uuid":"n-2","sessionId":"nnnn","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"tool_use","id":"toolu_n1","name":"Bash","input":{"command":"ls"}}]}}"#,
            r#"{"type":"user","uuid":"n-3","sessionId":"nnnn","timestamp":"2026-10-15T00:00:20Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_n1","content":"a b"}]}}"#,
        ],
    )?;
    Ok(history)
}

/// The `uuid` of each record `args` lists in the week of the history, and
/// what it says on stderr.
fn listed(history: &History, args: &[&str]) -> Result<(Vec<String>, String), Box<dyn Error>> {
    let ran = history.run_week(args);
    let err = ran.err.clone();
    let uuids = json_lines(ran)?
        .iter()
        .map(|record| {
            record
                .get("source")
                .and_then(|source| source.get("uuid"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    Ok((uuids, err))
}

#[test]
fn max_chars_lists_the_records_that_fit_and_says_how_many_did_not() -> TestResult {
    let history = history_with_texts()?;
    for (max, want, note) in [
        (
            "10",
            owned(&["m-1", "m-2"]),
            "ccdig: --max-chars 10 left out the next 2 records; read on with --since 2026-10-15T09:01:00+09:00, raise it, or narrow the records with --turn or --limit\n",
        ),
        (
            "3",
            Vec::new(),
            "ccdig: --max-chars 3 left out the next 4 records; raise it, or narrow the records with --turn or --limit\n",
        ),
        ("20", owned(&["m-1", "m-2", "m-3", "m-4"]), ""),
    ] {
        let got = listed(
            &history,
            &["records", "--session", "mmmm", "--max-chars", max],
        )?;
        check_eq(&got, &(want, note.to_owned()), max)?;
    }
    Ok(())
}

#[test]
fn max_chars_counts_the_texts_after_message_chars_cut_them() -> TestResult {
    let history = history_with_texts()?;
    let first = json_lines(history.run_week(&[
        "records",
        "--session",
        "mmmm",
        "--message-chars",
        "3",
        "--limit",
        "1",
    ]))?;
    let cut = first
        .first()
        .and_then(|record| record.get("text"))
        .and_then(Value::as_str)
        .ok_or("no text")?
        .chars()
        .count()
        .to_string();
    let (uuids, _) = listed(
        &history,
        &[
            "records",
            "--session",
            "mmmm",
            "--message-chars",
            "3",
            "--max-chars",
            &cut,
        ],
    )?;
    check_eq(&uuids, &owned(&["m-1"]), &cut)?;
    Ok(())
}

#[test]
fn max_chars_counts_the_result_a_call_carries() -> TestResult {
    let history = history_with_texts()?;
    for (max, fields, want) in [
        ("16", "", Vec::new()),
        ("19", "", owned(&["n-2"])),
        ("16", "!result", owned(&["n-2"])),
    ] {
        let mut args = vec![
            "records",
            "--session",
            "nnnn",
            "--type",
            "call",
            "--max-chars",
            max,
        ];
        if !fields.is_empty() {
            args.extend(["--fields", fields]);
        }
        let (uuids, _) = listed(&history, &args)?;
        check_eq(&uuids, &want, &format!("{max} {fields}"))?;
    }
    Ok(())
}

#[test]
#[expect(
    clippy::non_ascii_literal,
    reason = "the Japanese line is what --lang ja writes"
)]
fn markdown_and_html_end_with_how_many_records_did_not_fit() -> TestResult {
    let history = history_with_texts()?;
    for (format, lang, line) in [
        (
            "md",
            "en",
            "\n- (2 more records omitted; read on with --since 2026-10-15T09:01:00+09:00, or raise --max-chars)\n",
        ),
        (
            "md",
            "ja",
            "\n- (ほか 2 件のレコードを省略。--since 2026-10-15T09:01:00+09:00 で続きを読むか、--max-chars を上げると表示されます)\n",
        ),
        (
            "html",
            "en",
            "<p class=\"note\">(2 more records omitted; read on with --since 2026-10-15T09:01:00+09:00, or raise --max-chars)</p>\n</body>\n",
        ),
    ] {
        let ran = history.run_week(&[
            "records",
            "--session",
            "mmmm",
            "--max-chars",
            "10",
            "--format",
            format,
            "--lang",
            lang,
        ]);
        check_eq(&ran.code, &0, &ran.err)?;
        check_eq(
            &ran.out.trim_end_matches("</html>\n").ends_with(line),
            &true,
            &ran.out,
        )?;
    }
    Ok(())
}

#[test]
fn one_record_left_out_is_said_in_the_singular() -> TestResult {
    let history = history_with_texts()?;
    let ran = history.run_week(&[
        "records",
        "--session",
        "mmmm",
        "--max-chars",
        "12",
        "--format",
        "md",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(
        ran.err.as_str(),
        "ccdig: --max-chars 12 left out the next record; read on with --since 2026-10-15T09:01:10+09:00, raise it, or narrow the records with --turn or --limit\n",
        "stderr",
    )?;
    check_eq(
        &ran.out
            .ends_with("\n- (1 more record omitted; read on with --since 2026-10-15T09:01:10+09:00, or raise --max-chars)\n"),
        &true,
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn max_chars_lists_no_context_without_its_match() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/zzzz.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"z-1","sessionId":"zzzz","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hello there"}}"#,
            r#"{"type":"assistant","uuid":"z-2","sessionId":"zzzz","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"text","text":"the deploy is done"}]}}"#,
        ],
    )?;
    let got = listed(
        &history,
        &[
            "records",
            "--session",
            "zzzz",
            "--igrep",
            "deploy",
            "--around-records",
            "1",
            "--max-chars",
            "15",
        ],
    )?;
    check_eq(
        &got,
        &(
            Vec::new(),
            "ccdig: --max-chars 15 left out the next 2 records; raise it, or narrow the records with --turn or --limit\n".to_owned(),
        ),
        "context alone",
    )?;
    Ok(())
}

/// A history with a session for each prompt that shows more than its text:
/// `pppp`, a plan approved, `bbbb`, a shell command and what it wrote, and
/// `qqqq`, an answer to a question with the options offered.
fn history_with_more_than_text() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/pppp.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"p-1","sessionId":"pppp","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-p1","name":"ExitPlanMode","input":{"plan":"Plan"}}]}}"#,
            r#"{"type":"user","uuid":"p-2","sessionId":"pppp","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-p1","content":"User has approved your plan. You can now start coding.\n\nApproved Plan:\n# Plan\n\n- step one, then step two, then step three\n"}]}}"#,
        ],
    )?;
    history.write(
        "-Users-alice-blog/bbbb.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"b-1","sessionId":"bbbb","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"<bash-input>ls</bash-input>"}}"#,
            r#"{"type":"user","uuid":"b-2","parentUuid":"b-1","sessionId":"bbbb","timestamp":"2026-10-15T00:00:01Z","message":{"role":"user","content":"<bash-stdout>Cargo.toml Cargo.lock README.md src tests</bash-stdout><bash-stderr></bash-stderr>"}}"#,
        ],
    )?;
    history.write(
        "-Users-alice-blog/qqqq.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"assistant","uuid":"q-1","sessionId":"qqqq","timestamp":"2026-10-15T00:00:00Z","message":{"content":[{"type":"tool_use","id":"t-q1","name":"AskUserQuestion","input":{"questions":[{"question":"Which branch?","header":"Branch","multiSelect":false,"options":[{"label":"main (Recommended)","description":"The default branch, which every release is cut from"},{"label":"develop","description":"The branch for the next release"}]}]}}]}}"#,
            r#"{"type":"user","uuid":"q-2","sessionId":"qqqq","timestamp":"2026-10-15T00:00:10Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t-q1","content":"Your questions have been answered: \"Which branch?\"=\"develop\". You can now continue with these answers in mind."}]},"toolUseResult":{"questions":[],"answers":{"Which branch?":"develop"},"annotations":{}}}"#,
        ],
    )?;
    Ok(history)
}

/// The characters of `keys` of the one prompt of `session`, as JSON
/// writes it: each a string, or for `questions`, the words of every
/// question and option.
fn chars_of(history: &History, session: &str, keys: &[&str]) -> Result<usize, Box<dyn Error>> {
    let records =
        json_lines(history.run_week(&["records", "--session", session, "--type", "prompt"]))?;
    let prompt = records.first().ok_or("no prompt")?;
    let mut texts = Vec::new();
    for &key in keys {
        if key == "questions" {
            for asked in prompt
                .get(key)
                .and_then(Value::as_array)
                .ok_or("no questions")?
            {
                texts.extend(["question", "typed", "notes"].map(|name| asked.get(name)));
                for choice in asked
                    .get("options")
                    .and_then(Value::as_array)
                    .ok_or("no options")?
                {
                    texts.extend(["label", "description", "preview"].map(|name| choice.get(name)));
                }
            }
        } else {
            texts.push(Some(
                prompt
                    .get(key)
                    .ok_or_else(|| format!("{session} has no {key}"))?,
            ));
        }
    }
    Ok(texts.into_iter().fold(0_usize, |total, text| {
        total.saturating_add(
            text.and_then(Value::as_str)
                .map_or(0, |found| found.chars().count()),
        )
    }))
}

#[test]
fn max_chars_counts_what_a_prompt_shows_beyond_its_text() -> TestResult {
    let history = history_with_more_than_text()?;
    // (session, flags, the keys md shows, the prompt's uuid)
    for (session, flags, keys, uuid) in [
        // A plan shows whether it was approved in place of its text.
        ("pppp", &[][..], &["plan"][..], "p-2"),
        ("pppp", &["--fields", "!plan"][..], &[][..], "p-2"),
        // The lines a search matched stand alone.
        ("pppp", &["--igrep", "approved"][..], &["text"][..], "p-2"),
        ("bbbb", &[][..], &["text", "bash_output"][..], "b-1"),
        (
            "bbbb",
            &["--fields", "!bash_output"][..],
            &["text"][..],
            "b-1",
        ),
        // An answer shows the questions and options in place of its text.
        ("qqqq", &[][..], &["questions"][..], "q-2"),
        (
            "qqqq",
            &["--fields", "!questions"][..],
            &["text"][..],
            "q-2",
        ),
    ] {
        let shown = chars_of(&history, session, keys)?;
        let mut caps = vec![(shown, owned(&[uuid]))];
        if let Some(less) = shown.checked_sub(1) {
            caps.push((less, Vec::new()));
        }
        for (cap, want) in caps {
            let max = cap.to_string();
            let mut args = vec![
                "records",
                "--session",
                session,
                "--type",
                "prompt",
                "--max-chars",
                &max,
            ];
            args.extend_from_slice(flags);
            let (uuids, _) = listed(&history, &args)?;
            check_eq(&uuids, &want, &format!("{session} {flags:?} {max}"))?;
        }
    }
    Ok(())
}

#[test]
fn an_answer_counts_the_words_md_shows_in_place_of_its_text() -> TestResult {
    let history = history_with_more_than_text()?;
    let ran = history.run_week(&[
        "records",
        "--session",
        "qqqq",
        "--type",
        "prompt",
        "--format",
        "md",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    for (part, shown) in [
        ("Your questions have been answered", false),
        ("The default branch, which every release is cut from", true),
    ] {
        check_eq(&ran.out.contains(part), &shown, &ran.out)?;
    }
    let words = chars_of(&history, "qqqq", &["questions"])?;
    let max = words.to_string();
    let (uuids, _) = listed(
        &history,
        &[
            "records",
            "--session",
            "qqqq",
            "--type",
            "prompt",
            "--max-chars",
            &max,
        ],
    )?;
    check_eq(&uuids, &owned(&["q-2"]), &max)?;
    Ok(())
}

/// The string at `pointer` of each record `args` lists from `since` to the
/// end of the week of the history, in Tokyo time, and what it says on
/// stderr.
fn listed_since(
    history: &History,
    since: &str,
    args: &[&str],
    pointer: &str,
) -> Result<(Vec<String>, String), Box<dyn Error>> {
    let mut full = args.to_vec();
    full.extend([
        "--since",
        since,
        "--until",
        "2026-10-19",
        "--tz",
        "Asia/Tokyo",
    ]);
    let ran = history.run(&full);
    let err = ran.err.clone();
    let found = json_lines(ran)?
        .iter()
        .map(|record| {
            record
                .pointer(pointer)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    Ok((found, err))
}

/// The note `--max-chars`, given as `max`, writes when it leaves out the
/// next `count` records, with the `--since` of `read_on` when there is one.
fn left_out_note(max: &str, count: &str, read_on: Option<&str>) -> String {
    let since = read_on.map_or_else(String::new, |at| format!("read on with --since {at}, "));
    format!(
        "ccdig: --max-chars {max} left out the next {count}; {since}raise it, or narrow the records with --turn or --limit\n"
    )
}

#[test]
fn max_chars_says_the_since_that_reads_on_from_the_first_record_left_out() -> TestResult {
    let history = history_with_texts()?;
    let base = ["records", "--session", "mmmm"];
    let mut capped = base.to_vec();
    capped.extend(["--max-chars", "10"]);
    let (uuids, err) = listed(&history, &capped)?;
    check_eq(&uuids, &owned(&["m-1", "m-2"]), "capped")?;
    let since = "2026-10-15T09:01:00+09:00";
    check_eq(
        &err,
        &left_out_note("10", "2 records", Some(since)),
        "stderr",
    )?;
    check_eq(
        &listed_since(&history, since, &base, "/source/uuid")?.0,
        &owned(&["m-3", "m-4"]),
        "read on",
    )?;
    Ok(())
}

#[test]
fn max_chars_names_no_since_when_the_records_come_from_several_sessions() -> TestResult {
    let history = history_with_texts()?;
    let (uuids, err) = listed(
        &history,
        &[
            "records",
            "--session",
            "mmmm",
            "--session",
            "nnnn",
            "--type",
            "prompt,reply",
            "--max-chars",
            "10",
        ],
    )?;
    check_eq(&uuids.len(), &2, "capped")?;
    check_eq(&err, &left_out_note("10", "3 records", None), "stderr")?;
    Ok(())
}

#[test]
fn max_chars_names_no_since_when_the_records_are_not_in_time_order() -> TestResult {
    // The session's records come first, then each sub-agent's, which
    // were written in between.
    let history = History::new("subagents/root")?;
    let ran = history.run_week(&[
        "records",
        "--subagents",
        "--type",
        "reply,result",
        "--max-chars",
        "15",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(&ran.err.contains("left out the next"), &true, &ran.err)?;
    check_eq(&ran.err.contains("--since"), &false, &ran.err)?;
    Ok(())
}

#[test]
fn max_chars_names_no_since_when_fields_leaves_the_time_out() -> TestResult {
    let history = history_with_texts()?;
    let ran = history.run_week(&[
        "records",
        "--session",
        "mmmm",
        "--max-chars",
        "10",
        "--fields",
        "!timestamp",
        "--format",
        "md",
    ]);
    check_eq(&ran.code, &0, &ran.err)?;
    check_eq(&ran.err, &left_out_note("10", "2 records", None), "stderr")?;
    check_eq(
        &ran.out
            .ends_with("\n- (2 more records omitted; raise --max-chars)\n"),
        &true,
        &ran.out,
    )?;
    Ok(())
}

#[test]
fn reading_on_with_since_starts_at_the_instant_of_the_first_record_left_out() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/ssss.jsonl",
        written()?,
        &[
            r#"{"type":"user","uuid":"s-1","sessionId":"ssss","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"go"}}"#,
            r#"{"type":"assistant","uuid":"s-2","sessionId":"ssss","timestamp":"2026-10-15T00:00:10.100Z","message":{"content":[{"type":"text","text":"first"}]}}"#,
            r#"{"type":"assistant","uuid":"s-3","sessionId":"ssss","timestamp":"2026-10-15T00:00:10.250Z","message":{"content":[{"type":"text","text":"second"},{"type":"text","text":"third"}]}}"#,
        ],
    )?;
    let base = ["records", "--session", "ssss", "--type", "reply"];
    let at = "2026-10-15T09:00:10.25+09:00";
    // (--max-chars, the records it leaves out)
    for (max, count) in [
        ("5", "2 records"),
        // "second" fit, and comes again, as it shares the instant of "third".
        ("11", "record"),
    ] {
        let mut capped = base.to_vec();
        capped.extend(["--max-chars", max]);
        let ran = history.run_week(&capped);
        check_eq(&ran.err, &left_out_note(max, count, Some(at)), max)?;
    }
    check_eq(
        &listed_since(&history, at, &base, "/text")?.0,
        &owned(&["second", "third"]),
        "read on",
    )?;
    // Every record that fit shares the instant of the first left out, so
    // reading on from it would list them again.
    let mut capped = base.to_vec();
    capped.extend(["--max-chars", "6"]);
    let (texts, err) = listed_since(&history, at, &capped, "/text")?;
    check_eq(&texts, &owned(&["second"]), "same instant")?;
    check_eq(&err, &left_out_note("6", "record", None), "no since")?;
    Ok(())
}
