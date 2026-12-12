//! Tests for the exit status, which tells a script why a run ended.

use super::{History, environment, fixture_time};
use crate::testing::{TestResult, check_eq};

#[test]
fn the_exit_status_tells_why_a_run_ended() -> TestResult {
    let history = History::new("root")?;
    history.write(
        "-Users-alice-blog/eeee.jsonl",
        fixture_time()?,
        &[r#"{"type":"user", not json"#],
    )?;
    // (the flags, the status, whether anything was written)
    for (args, code, wrote) in [
        (&["records", "--limit", "1"][..], 0_u8, true),
        // An unknown flag and a value a flag does not take are usage errors.
        (&["records", "--nope"][..], 2, false),
        (&["records", "--format", "xml"][..], 2, false),
        (&["records", "--grep", "("][..], 2, false),
        (&["digest", "--message-chars", "0"][..], 2, false),
        (
            &["records", "--type", "prompt", "--tool", "Bash"][..],
            2,
            false,
        ),
        // A file a flag names that cannot be read is not.
        (&["records", "--mask-values", "@no-such-file"][..], 1, false),
        // What --forbid finds stops the run before it writes anything.
        (&["records", "--forbid", "."][..], 3, false),
        // A line --on-skip fail skipped ends the run after the output.
        (
            &["records", "--on-skip", "fail", "--limit", "1"][..],
            4,
            true,
        ),
    ] {
        let ran = history.run_in(&environment(), args);
        let label = args.join(" ");
        check_eq(&ran.code, &code, &format!("{label}: {}", ran.err))?;
        check_eq(&!ran.out.is_empty(), &wrote, &label)?;
    }
    Ok(())
}

#[test]
fn a_session_prefix_that_names_two_sessions_is_a_usage_error() -> TestResult {
    let history = History::new("root")?;
    for id in ["ab12aaaa", "ab12bbbb"] {
        let line = format!(
            r#"{{"type":"user","uuid":"{id}-1","sessionId":"{id}","timestamp":"2026-10-15T00:00:00Z","message":{{"role":"user","content":"hello from {id}"}}}}"#
        );
        history.write(
            &format!("-Users-alice-blog/{id}.jsonl"),
            fixture_time()?,
            &[&line],
        )?;
    }
    let both = history.run(&["records", "--session", "ab12"]);
    check_eq(&both.code, &2, &both.err)?;
    check_eq(
        &both.err,
        &"ccdig: --session ab12 names more than one session: ab12aaaa or ab12bbbb; give more of the ID\n"
            .to_owned(),
        "the candidates",
    )?;
    check_eq(&both.out, &String::new(), "nothing written")?;
    let one = history.run(&["records", "--session", "ab12a"]);
    check_eq(&one.code, &0, &one.err)?;
    // An ID given whole names that session, though it starts another.
    let line = r#"{"type":"user","uuid":"ab-1","sessionId":"ab12","timestamp":"2026-10-15T00:00:00Z","message":{"role":"user","content":"hello from ab12"}}"#;
    history.write("-Users-alice-blog/ab12.jsonl", fixture_time()?, &[line])?;
    let whole = history.run(&["records", "--session", "ab12", "--fields", "text"]);
    check_eq(&whole.code, &0, &whole.err)?;
    check_eq(
        &whole.out,
        &"{\"text\":\"hello from ab12\"}\n".to_owned(),
        "the session named whole alone",
    )?;
    let neither = history.run(&["records", "--session", "!ab12", "--grep", "hello from"]);
    check_eq(&neither.code, &0, &neither.err)?;
    check_eq(&neither.out, &String::new(), "! leaves both out")?;
    Ok(())
}

#[test]
fn a_session_prefix_is_judged_among_the_sessions_the_other_filters_keep() -> TestResult {
    let history = History::new("root")?;
    for (project, id) in [
        ("-Users-alice-blog", "cd34aaaa"),
        ("-Users-alice-api", "cd34bbbb"),
    ] {
        let line = format!(
            r#"{{"type":"user","uuid":"{id}-1","sessionId":"{id}","timestamp":"2026-10-15T00:00:00Z","message":{{"role":"user","content":"hello from {id}"}}}}"#
        );
        history.write(&format!("{project}/{id}.jsonl"), fixture_time()?, &[&line])?;
    }
    let blog = history.run(&[
        "records",
        "--project",
        "blog",
        "--session",
        "cd34",
        "--fields",
        "text",
    ]);
    check_eq(&blog.code, &0, &blog.err)?;
    check_eq(
        &blog.out,
        &"{\"text\":\"hello from cd34aaaa\"}\n".to_owned(),
        "the blog session",
    )?;
    let both = history.run(&["records", "--session", "cd34"]);
    check_eq(&both.code, &2, &both.err)?;
    Ok(())
}
