//! Tests for the times `--since`, `--until`, `--started-since`, and
//! `--started-until` take: a day, a time in `--tz`, or a time with its
//! offset, as JSON and Markdown write them.

use core::error::Error;

use serde_json::Value;

use super::{History, json_lines, owned, record_headings, strings};
use crate::testing::{TestResult, check_eq, time};

/// A history with session `tmtm`, whose prompts are a minute apart, the
/// second with a fraction of a second.
fn history_with_times() -> Result<History, Box<dyn Error>> {
    let history = History::new("root")?;
    let prompt = |uuid: &str, at: &str| {
        format!(
            r#"{{"type":"user","uuid":"{uuid}","sessionId":"tmtm","timestamp":"{at}","message":{{"role":"user","content":"{uuid}"}}}}"#
        )
    };
    // Written after the prompts, so no --since leaves the file unread.
    history.write(
        "-Users-alice-blog/tmtm.jsonl",
        time("2026-10-16T00:00:00Z")?,
        &[
            &prompt("t-1", "2026-10-15T00:00:00Z"),
            &prompt("t-2", "2026-10-15T00:01:00.538Z"),
            &prompt("t-3", "2026-10-15T00:02:00Z"),
        ],
    )?;
    Ok(history)
}

/// The texts of the prompts of `tmtm` that `flags` keep, in `zone`.
fn texts(history: &History, zone: &str, flags: &[&str]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut args = vec![
        "records",
        "--session",
        "tmtm",
        "--type",
        "prompt",
        "--tz",
        zone,
    ];
    args.extend_from_slice(flags);
    Ok(strings(&json_lines(history.run(&args))?, "text")
        .into_iter()
        .map(str::to_owned)
        .collect())
}

#[test]
fn since_takes_the_timestamp_json_writes_as_it_is() -> TestResult {
    let history = history_with_times()?;
    let records = json_lines(history.run(&[
        "records",
        "--session",
        "tmtm",
        "--type",
        "prompt",
        "--tz",
        "Asia/Tokyo",
    ]))?;
    let second = records
        .get(1)
        .and_then(|record| record.get("timestamp"))
        .and_then(Value::as_str)
        .ok_or("no second timestamp")?
        .to_owned();
    check_eq(
        second.as_str(),
        "2026-10-15T09:01:00.538+09:00",
        "as JSON writes it",
    )?;
    // Whatever --tz says, the offset names the instant.
    for zone in ["Asia/Tokyo", "UTC", "America/Los_Angeles"] {
        check_eq(
            &texts(&history, zone, &["--since", &second])?,
            &owned(&["t-2", "t-3"]),
            zone,
        )?;
        check_eq(
            &texts(&history, zone, &["--until", &second])?,
            &owned(&["t-1", "t-2"]),
            zone,
        )?;
    }
    for (since, want) in [
        ("2026-10-15T00:01:00Z", owned(&["t-2", "t-3"])),
        ("2026-10-15T00:01:00.539Z", owned(&["t-3"])),
        ("2026-10-15T09:02:00+09:00", owned(&["t-3"])),
        ("2026-10-14T20:02:00-04:00", owned(&["t-3"])),
    ] {
        check_eq(&texts(&history, "UTC", &["--since", since])?, &want, since)?;
    }
    // A whole second given with its offset reads to its end.
    check_eq(
        &texts(&history, "UTC", &["--until", "2026-10-15T00:01:00Z"])?,
        &owned(&["t-1", "t-2"]),
        "until a whole second",
    )?;
    let sessions = json_lines(history.run(&[
        "sessions",
        "--session",
        "tmtm",
        "--started-since",
        "2026-10-15T09:00:00+09:00",
        "--started-until",
        "2026-10-15T00:00:00Z",
    ]))?;
    check_eq(&sessions.len(), &1, "started")?;
    Ok(())
}

#[test]
fn a_fraction_of_zeros_names_the_instant_and_not_the_whole_second() -> TestResult {
    let history = history_with_times()?;
    check_eq(
        &texts(&history, "UTC", &["--until", "2026-10-15T00:01:00.000Z"])?,
        &owned(&["t-1"]),
        "until .000",
    )?;
    check_eq(
        &texts(&history, "UTC", &["--until", "2026-10-15T00:01:00Z"])?,
        &owned(&["t-1", "t-2"]),
        "until the whole second",
    )?;
    Ok(())
}

#[test]
fn a_time_with_its_offset_takes_a_space_and_lowercase_t_and_z() -> TestResult {
    let history = history_with_times()?;
    for since in [
        "2026-10-15 09:01:00+09:00",
        "2026-10-15t09:01:00+09:00",
        "2026-10-15T00:01:00z",
        "2026-10-15 00:01:00.5z",
    ] {
        check_eq(
            &texts(&history, "America/Los_Angeles", &["--since", since])?,
            &owned(&["t-2", "t-3"]),
            since,
        )?;
    }
    Ok(())
}

#[test]
fn a_time_past_what_ccdig_handles_says_so() -> TestResult {
    let history = History::new("root")?;
    for (flag, value) in [
        ("--until", "9999-12-31T23:59:59Z"),
        ("--until", "9999-12-31"),
        ("--since", "9999-12-31T23:59:59+09:00"),
        ("--started-until", "9999-12-31T23:59:59Z"),
    ] {
        let command = if flag.starts_with("--started") {
            "sessions"
        } else {
            "records"
        };
        let ran = history.run(&[command, flag, value]);
        let name = flag.trim_start_matches("--");
        check_eq(
            &ran.err,
            &format!("ccdig: parse {name}: \"{value}\" is outside the times ccdig can handle\n"),
            value,
        )?;
    }
    Ok(())
}

#[test]
fn a_time_that_is_none_of_the_forms_says_what_they_are() -> TestResult {
    let ran = History::new("root")?.run(&["records", "--since", "2026-10-15T09:00+9"]);
    check_eq(
        ran.err.as_str(),
        "ccdig: parse since: \"2026-10-15T09:00+9\" is not a YYYY-MM-DD day, a YYYY-MM-DDTHH:MM[:SS] time, or an RFC 3339 time with its offset, such as 2026-10-15T09:00:00+09:00\n",
        "the message",
    )?;
    Ok(())
}

#[test]
fn markdown_writes_each_time_as_since_takes_it() -> TestResult {
    let history = history_with_times()?;
    let md = history.run(&[
        "records",
        "--session",
        "tmtm",
        "--type",
        "prompt",
        "--tz",
        "Asia/Tokyo",
        "--format",
        "md",
    ]);
    check_eq(&md.code, &0, &md.err)?;
    let headings = record_headings(&md.out);
    check_eq(
        &headings.get(1).copied(),
        &Some("2026-10-15T09:01:00+09:00 - turn 2 - Prompt - `tmtm`"),
        &md.out,
    )?;
    let second = headings
        .get(1)
        .and_then(|heading| heading.split(' ').next())
        .ok_or("no time in the heading")?;
    for zone in ["Asia/Tokyo", "UTC"] {
        check_eq(
            &texts(&history, zone, &["--since", second])?,
            &owned(&["t-2", "t-3"]),
            zone,
        )?;
    }
    let sessions = history.run(&[
        "sessions",
        "--session",
        "tmtm",
        "--tz",
        "UTC",
        "--format",
        "md",
        "--fields",
        "started_at",
    ]);
    check_eq(
        &sessions.out.contains("| 2026-10-15T00:00:00+00:00 |\n"),
        &true,
        &sessions.out,
    )?;
    Ok(())
}
