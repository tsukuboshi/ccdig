//! Tests for `records --max-chars`: the records listed until their texts
//! would go over a number of characters.

use core::error::Error;

use serde_json::Value;

use super::{History, fixture_time, json_lines};
use crate::testing::{TestResult, check_eq};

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
        fixture_time()?,
        &[
            &prompt("m-1", "2026-10-15T00:00:00Z", "aaaa"),
            &reply("m-2", "2026-10-15T00:00:10Z", "bbbbbb"),
            &prompt("m-3", "2026-10-15T00:01:00Z", "cc"),
            &reply("m-4", "2026-10-15T00:01:10Z", "dddddddd"),
        ],
    )?;
    history.write(
        "-Users-alice-blog/nnnn.jsonl",
        fixture_time()?,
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

/// `uuids` as owned strings.
fn owned(uuids: &[&str]) -> Vec<String> {
    uuids.iter().map(|&uuid| uuid.to_owned()).collect()
}

#[test]
fn max_chars_lists_the_records_that_fit_and_says_how_many_did_not() -> TestResult {
    let history = history_with_texts()?;
    for (max, want, note) in [
        (
            "10",
            owned(&["m-1", "m-2"]),
            "ccdig: --max-chars 10 left out the next 2 records; raise it, or narrow the records with --turn or --limit\n",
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
fn markdown_and_html_end_with_how_many_records_did_not_fit() -> TestResult {
    let history = history_with_texts()?;
    for (format, lang, line) in [
        (
            "md",
            "en",
            "\n- (2 more records omitted; raise --max-chars)\n",
        ),
        (
            "html",
            "en",
            "<p class=\"note\">(2 more records omitted; raise --max-chars)</p>\n</body>\n",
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
        "ccdig: --max-chars 12 left out the next record; raise it, or narrow the records with --turn or --limit\n",
        "stderr",
    )?;
    check_eq(
        &ran.out
            .ends_with("\n- (1 more record omitted; raise --max-chars)\n"),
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
