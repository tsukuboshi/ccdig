//! Tests for `records --format lines`: one line per line a search matched,
//! after the columns `--fields` picks.

use core::error::Error;

use super::{History, fixture_time};
use crate::testing::{TestResult, check_eq};

/// A history with session `cccccccc-0000`, whose prompt says deploy on
/// its second line, and whose Bash call runs a deploy.
fn history_with_deploy() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/cccccccc-0000.jsonl",
        fixture_time()?,
        &[
            r#"{"type":"user","uuid":"c-1","sessionId":"cccccccc-0000","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hello\nplease deploy\tit"}}"#,
            r#"{"type":"assistant","uuid":"c-2","sessionId":"cccccccc-0000","timestamp":"2026-10-15T00:00:10Z","message":{"content":[{"type":"tool_use","id":"t-1","name":"Bash","input":{"command":"make deploy"}}]}}"#,
        ],
    )?;
    Ok(history)
}

/// Runs `records` with `args` on the session of the history, in Tokyo.
fn lines(history: &History, args: &[&str]) -> (u8, String, String) {
    let mut full = vec![
        "records",
        "--session",
        "cccccccc-0000",
        "--tz",
        "Asia/Tokyo",
        "--format",
        "lines",
    ];
    full.extend_from_slice(args);
    let ran = history.run(&full);
    (ran.code, ran.out, ran.err)
}

#[test]
fn lines_write_each_matched_line_after_its_time_session_and_type() -> TestResult {
    let history = history_with_deploy()?;
    let (code, out, err) = lines(&history, &["--type", "prompt,call", "--igrep", "deploy"]);
    check_eq(&code, &0, &err)?;
    check_eq(
        out.as_str(),
        "2026-10-15T09:00:00+09:00\tcccccccc\tprompt\tplease deploy it\n\
         2026-10-15T09:00:10+09:00\tcccccccc\tcall\tmake deploy\n",
        "lines",
    )?;
    Ok(())
}

#[test]
fn fields_pick_the_columns_before_each_line() -> TestResult {
    let history = history_with_deploy()?;
    for (fields, want) in [
        ("tool,turn", "\t1\tplease deploy it\nBash\t1\tmake deploy\n"),
        (
            "!timestamp",
            "cccccccc\tprompt\tplease deploy it\ncccccccc\tcall\tmake deploy\n",
        ),
        (
            "project",
            "-Users-alice-blog\tplease deploy it\n-Users-alice-blog\tmake deploy\n",
        ),
    ] {
        let (code, out, err) = lines(
            &history,
            &[
                "--type",
                "prompt,call",
                "--igrep",
                "deploy",
                "--fields",
                fields,
            ],
        );
        check_eq(&code, &0, &err)?;
        check_eq(out.as_str(), want, fields)?;
    }
    Ok(())
}

#[test]
fn records_help_shows_the_lines() -> TestResult {
    let help = History::new("root")?.run(&["records", "--help"]).out;
    check_eq(
        &super::as_words(&help).contains("a record matched only across lines writes none"),
        &true,
        &help,
    )?;
    check_eq(
        &help.contains("  ccdig records --type prompt,reply,call --igrep deploy --format lines\n"),
        &true,
        &help,
    )?;
    Ok(())
}

#[test]
fn lines_need_a_search_and_records() -> TestResult {
    let history = history_with_deploy()?;
    let (code, _, err) = lines(&history, &[]);
    check_eq(
        &(code, err.as_str()),
        &(
            2,
            "ccdig: --format lines needs --grep or --igrep with a pattern that does not start with !\n",
        ),
        "no search",
    )?;
    let (field_code, _, field_err) = lines(&history, &["--igrep", "deploy", "--fields", "text"]);
    check_eq(
        &(field_code, field_err.as_str()),
        &(
            2,
            "ccdig: --format lines writes only timestamp, session, project, type, turn, or tool before each line, not \"text\"\n",
        ),
        "a key it does not write",
    )?;
    for command in ["sessions", "stats"] {
        let ran = history.run(&[command, "--igrep", "deploy", "--format", "lines"]);
        check_eq(
            &(ran.code, ran.err.as_str()),
            &(
                2,
                "ccdig: --format lines is for records; use jsonl, json, md, or html\n",
            ),
            command,
        )?;
    }
    Ok(())
}
