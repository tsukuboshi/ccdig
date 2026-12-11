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
