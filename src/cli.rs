//! The shell around the pipeline: parse the command line, read the
//! environment, resolve them into a `Config`, run it, and write what it
//! printed, its warnings, and its exit status.

mod args;
mod environment;
mod resolve;
mod values;

use std::ffi::OsString;
use std::io::{ErrorKind, Write};

use self::args::{Parsed, parse};
use self::environment::Environment;
use self::resolve::resolve;
use crate::config::OnSkip;
use crate::pipeline::execute;
use crate::text::one_line;

/// The exit status of a run that failed: 1, it could not finish, as
/// when a file cannot be read or the output cannot be written.
const RUN_FAILED: u8 = 1;

/// The exit status of a command line ccdig does not take: an unknown
/// flag, a value a flag does not take, or flags that do not go together.
const USAGE: u8 = 2;

/// The exit status of a run `--forbid` stopped, having written nothing.
const FORBIDDEN: u8 = 3;

/// The exit status of a run that wrote its output and skipped input, with
/// `--on-skip fail`.
const SKIPPED: u8 = 4;

/// Writes `message` as one `ccdig: ` line on stderr and returns `code`.
/// A failed write is ignored: there is nowhere left to report it.
fn fail(stderr: &mut dyn Write, message: &str, code: u8) -> u8 {
    drop(writeln!(stderr, "ccdig: {}", one_line(message)));
    code
}

/// Runs ccdig with `args`; see `crate::run`.
pub fn run<I, T>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    run_in(args, &Environment::read(), stdout, stderr)
}

/// Runs ccdig with `args` in `environment`.
fn run_in<I, T>(
    args: I,
    environment: &Environment,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let (earlier, command) = match parse(args) {
        Parsed::Print(text) => return write_out(stdout, stderr, &text),
        Parsed::Run { command, earlier } => (*earlier, *command),
        Parsed::Usage(line) => return fail(stderr, &line, USAGE),
    };
    match resolve(earlier, command, environment).and_then(execute) {
        Ok(printed) => {
            for warning in &printed.warnings {
                drop(writeln!(stderr, "{warning}"));
            }
            if !printed.found.is_empty() {
                if let Some(ref report) = printed.report {
                    drop(writeln!(stderr, "{report}"));
                }
                for line in &printed.found {
                    drop(writeln!(stderr, "{line}"));
                }
                return fail(
                    stderr,
                    "failing as --forbid found what it looks for; nothing was written",
                    FORBIDDEN,
                );
            }
            let code = write_out(stdout, stderr, &printed.out);
            if let Some(ref report) = printed.report {
                drop(writeln!(stderr, "{report}"));
            }
            // A note tells about the output, so none follows a failed write.
            if code == 0 {
                for note in &printed.notes {
                    drop(writeln!(stderr, "{note}"));
                }
            }
            if code == 0 && printed.on_skip == OnSkip::Fail && !printed.warnings.is_empty() {
                return fail(
                    stderr,
                    "failing as --on-skip is fail: input was skipped",
                    SKIPPED,
                );
            }
            code
        }
        Err(failure) => fail(
            stderr,
            &failure.to_string(),
            if failure.is_usage() {
                USAGE
            } else {
                RUN_FAILED
            },
        ),
    }
}

/// Writes `out` to `stdout`. A closed pipe, as under `| head`, ends the run
/// quietly with status 0.
fn write_out(stdout: &mut dyn Write, stderr: &mut dyn Write, out: &str) -> u8 {
    match stdout
        .write_all(out.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => 0,
        Err(error) if error.kind() == ErrorKind::BrokenPipe => 0,
        Err(error) => fail(stderr, &format!("write output: {error}"), RUN_FAILED),
    }
}

#[cfg(test)]
mod tests;
