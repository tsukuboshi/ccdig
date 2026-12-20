//! Tests for what an error says to do next: the values a flag takes, and
//! the key a mistyped one stands for.

use super::History;
use crate::testing::{TestResult, check_eq};

#[test]
fn a_value_a_flag_does_not_take_lists_those_it_takes_on_the_same_line() -> TestResult {
    let history = History::new("root")?;
    for (args, want) in [
        (
            &["records", "--type", "tool_call"][..],
            "ccdig: invalid value 'tool_call' for '--type <TYPE>': use call, prompt, reply, result, summary, or thinking\n",
        ),
        (
            &["records", "--format", "text"][..],
            "ccdig: invalid value 'text' for '--format <FORMAT>': use html, json, jsonl, lines, or md\n",
        ),
        (
            &["sessions", "--sort", "newest"][..],
            "ccdig: invalid value 'newest' for '--sort <SORT>': use prompt-matches, reply-matches, time, or total-matches\n",
        ),
        (
            &["records", "--status", "failed"][..],
            "ccdig: invalid value 'failed' for '--status <STATUS>': use error or ok\n",
        ),
        (
            &["records", "--igrep", "x", "--grep-mode", "every"][..],
            "ccdig: invalid value 'every' for '--grep-mode <MODE>': use all or any\n",
        ),
        (
            &["records", "--superseded", "maybe"][..],
            "ccdig: invalid value 'maybe' for '--superseded <true|false|any>': use any, false, or true\n",
        ),
    ] {
        let ran = history.run(args);
        check_eq(&ran.code, &2, &args.join(" "))?;
        check_eq(ran.err.as_str(), want, &args.join(" "))?;
    }
    let by = history.run(&["stats", "--by", "xyz"]);
    check_eq(
        &(
            by.err
                .starts_with("ccdig: invalid value 'xyz' for '--by <KEY>': use branch, "),
            by.err.lines().count(),
        ),
        &(true, 1),
        &by.err,
    )?;
    Ok(())
}

#[test]
fn a_key_named_for_another_names_the_key_it_stands_for() -> TestResult {
    let history = History::new("root")?;
    for args in [
        &["records", "--fields", "time,text"][..],
        &["records", "--fields", "!time"][..],
    ] {
        let ran = history.run(args);
        check_eq(&ran.code, &2, &args.join(" "))?;
        check_eq(
            ran.err.as_str(),
            "ccdig: --fields: \"time\" is not a key; use \"timestamp\"\n",
            &args.join(" "),
        )?;
    }
    let sessions = history.run(&["sessions", "--fields", "time"]);
    check_eq(
        &sessions
            .err
            .starts_with("ccdig: --fields: unknown key \"time\": use "),
        &true,
        &sessions.err,
    )?;
    Ok(())
}
