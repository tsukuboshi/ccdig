//! Streaming a session transcript one line at a time.

#![expect(
    clippy::disallowed_methods,
    reason = "opening a transcript is the start of the pipeline"
)]

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};

use memchr::memchr;
use memchr::memmem;
use serde_json::{Map, Value};

use super::entry::{Block, Entry, PLAN_TOOL, Role, decode_line};
use super::walk::{Root, SessionFile};

/// The part of the path of a plan file Claude Code writes, in the
/// directory it keeps the plans in, with `/` between the names.
const PLANS_DIR: &str = "/.claude/plans/";

/// `PLANS_DIR` as a Windows path is written in a JSON line, each `\`
/// escaped.
const PLANS_DIR_ESCAPED: &str = r"\\.claude\\plans\\";

/// The read buffer `open` gives a file. Lines run longer; the buffer only
/// sets how much is read at a time.
const BUFFER_BYTES: usize = 0x0010_0000;

/// The longest line, 64 MiB, that is decoded. Longer lines are skipped and
/// counted in `ReadStats::oversized`.
pub const MAX_LINE_BYTES: usize = 0x0400_0000;

/// What the last line read was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Line {
    /// The line is in the buffer.
    Fits,
    /// The line was longer than the limit and was dropped.
    Oversized,
}

/// Reads the entries of one transcript, in file order, with their 1-based
/// line numbers. Lines of other kinds, lines over the limit, and lines that
/// do not decode are skipped; the last two are counted in `stats`.
pub struct Lines<R> {
    /// The current line, without its newline.
    buf: Vec<u8>,
    /// The transcript.
    inner: R,
    /// The longest line kept, in bytes.
    max: usize,
    /// The number of the current line.
    number: usize,
    /// The plan files written so far in the transcript, for the calls of
    /// `ExitPlanMode` without the plan; `None` when no such call is read.
    plans: Option<PlanFiles>,
    /// Which entries besides `ai-title` are delivered.
    roles: Roles,
    /// What has been skipped so far.
    stats: ReadStats,
}

impl<R: BufRead> Lines<R> {
    /// Reads `inner`, keeping lines of at most `max` bytes.
    pub fn new(inner: R, max: usize, roles: Roles) -> Self {
        Self {
            buf: Vec::new(),
            inner,
            max,
            number: 0,
            plans: (roles.assistant || roles.calls_to.contains(&PLAN_TOOL))
                .then(PlanFiles::default),
            roles,
            stats: ReadStats {
                oversized: 0,
                undecodable: 0,
            },
        }
    }

    /// Reads the next line into `buf`, or drops it when it is over the
    /// limit, holding no more than `max` bytes of it. `None` after the last
    /// line; a last line without a newline still counts.
    fn next_line(&mut self) -> io::Result<Option<Line>> {
        self.buf.clear();
        let mut oversized = false;
        loop {
            let available = match self.inner.fill_buf() {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if available.is_empty() {
                return Ok(if oversized {
                    Some(Line::Oversized)
                } else if self.buf.is_empty() {
                    None
                } else {
                    Some(Line::Fits)
                });
            }
            let (chunk, used, ended) =
                match memchr(b'\n', available).and_then(|at| available.split_at_checked(at)) {
                    Some((chunk, _)) => (chunk, chunk.len().saturating_add(1), true),
                    None => (available, available.len(), false),
                };
            if !oversized {
                if self.buf.len().saturating_add(chunk.len()) > self.max {
                    oversized = true;
                    self.buf.clear();
                } else {
                    self.buf.extend_from_slice(chunk);
                }
            }
            self.inner.consume(used);
            if ended {
                return Ok(Some(if oversized {
                    Line::Oversized
                } else {
                    Line::Fits
                }));
            }
        }
    }

    /// What has been skipped so far.
    #[must_use]
    pub const fn stats(&self) -> ReadStats {
        self.stats
    }

    /// Whether the current line may hold a wanted entry. A substring check
    /// skips most lines without decoding them. It matches values, not
    /// `"key":"value"` pairs, so spacing after the colon does not matter;
    /// the decoded type still decides.
    fn worth_decoding(&self) -> bool {
        let has = |marker: &str| memmem::find(&self.buf, marker.as_bytes()).is_some();
        has(r#""ai-title""#)
            || (self.roles.user && has(r#""user""#))
            || (self.roles.assistant && has(r#""assistant""#))
            || (has(r#""assistant""#) && self.roles.calls_to.iter().any(|name| has(name)))
            || self.plans.as_ref().is_some_and(|plans| {
                (has(r#""assistant""#) && (has(PLANS_DIR) || has(PLANS_DIR_ESCAPED)))
                    || (plans.awaits_results() && has(r#""is_error""#))
            })
    }
}

impl<R: BufRead> Iterator for Lines<R> {
    type Item = io::Result<(usize, Entry)>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let line = match self.next_line().transpose()? {
                Ok(line) => line,
                Err(error) => return Some(Err(error)),
            };
            self.number = self.number.saturating_add(1);
            if line == Line::Oversized {
                self.stats.oversized = self.stats.oversized.saturating_add(1);
                continue;
            }
            if !self.worth_decoding() {
                continue;
            }
            let Some(mut entry) = decode_line(&self.buf) else {
                self.stats.undecodable = self.stats.undecodable.saturating_add(1);
                continue;
            };
            if let Some(ref mut plans) = self.plans {
                plans.see(&mut entry);
            }
            let wanted = match entry.role {
                Role::AiTitle => true,
                Role::Assistant => self.roles.assistant || !self.roles.calls_to.is_empty(),
                Role::User => self.roles.user,
                Role::Other => false,
            };
            if wanted {
                return Some(Ok((self.number, entry)));
            }
        }
    }
}

/// The plan files a transcript wrote so far, with the last one written
/// or edited: Claude Code writes the input of `ExitPlanMode` without the
/// plan when the plan file was not there yet, as when it was written in
/// the same message.
#[derive(Default)]
struct PlanFiles {
    /// What each plan file holds, as its last `Write` wrote it, with the
    /// path as the call wrote it, by the path with `/` between the names.
    /// A file edited since, or whose `Write` failed or was turned down, is
    /// left out, as what it holds is not known.
    files: HashMap<String, (String, String)>,
    /// The plan file written or edited last since the last call of
    /// `ExitPlanMode`, by the path with `/` between the names.
    last: Option<String>,
    /// The plan files whose `Write` has no result yet, by the call's ID,
    /// so a result that is an error leaves the file out.
    writes: HashMap<String, String>,
}

impl PlanFiles {
    /// Whether a `Write` of a plan file still waits for its result, which
    /// the user lines that hold an error are then read for.
    fn awaits_results(&self) -> bool {
        !self.writes.is_empty()
    }

    /// Gives `call`, a call of `ExitPlanMode` without the plan, the plan
    /// file its input names, or else the last one written, or marks the
    /// plan missing when what that file holds is not known.
    fn fill(&self, call: &mut super::entry::ToolUse) {
        let named = call
            .input
            .get("planFilePath")
            .and_then(Value::as_str)
            .map(plan_key);
        let Some(found) = named
            .as_ref()
            .or(self.last.as_ref())
            .and_then(|key| self.files.get(key))
        else {
            call.plan_missing = true;
            return;
        };
        let (file, plan) = (&found.0, &found.1);
        if !call.input.is_object() {
            call.input = Value::Object(Map::new());
        }
        if let Some(input) = call.input.as_object_mut() {
            input.insert("plan".to_owned(), Value::from(plan.as_str()));
            input.insert("planFilePath".to_owned(), Value::from(file.as_str()));
        }
        call.plan_from_file = true;
    }

    /// Notes the plan files the calls on `entry` write or edit, and the
    /// writes its results say failed, and gives a call of `ExitPlanMode`
    /// without the plan the plan file its input names or the last one
    /// written, or marks the plan missing when there is none.
    fn see(&mut self, entry: &mut Entry) {
        for block in &mut entry.content.blocks {
            match *block {
                Block::ToolResult(ref result) => {
                    if let Some(file) = self.writes.remove(&result.tool_use_id)
                        && result.is_error
                    {
                        self.files.remove(&file);
                    }
                }
                Block::ToolUse(ref mut call) => match call.name.as_str() {
                    "Write" | "Edit" | "MultiEdit" => {
                        let Some(file) = call
                            .input
                            .get("file_path")
                            .and_then(Value::as_str)
                            .filter(|file| plan_key(file).contains(PLANS_DIR))
                        else {
                            continue;
                        };
                        let key = plan_key(file);
                        let written = call.input.get("content").and_then(Value::as_str);
                        if let ("Write", Some(content)) = (call.name.as_str(), written) {
                            self.files
                                .insert(key.clone(), (file.to_owned(), content.to_owned()));
                            self.writes.insert(call.id.clone(), key.clone());
                        } else {
                            self.files.remove(&key);
                        }
                        self.last = Some(key);
                    }
                    PLAN_TOOL => {
                        let shown = call
                            .input
                            .get("plan")
                            .and_then(Value::as_str)
                            .is_some_and(|plan| !plan.is_empty());
                        if !shown {
                            self.fill(call);
                        }
                        // A later call shows a plan written after this one.
                        self.last = None;
                    }
                    _ => {}
                },
                Block::Other | Block::Text(_) | Block::Thinking(_) => {}
            }
        }
    }
}

/// What a read skipped.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReadStats {
    /// Lines longer than the limit.
    pub oversized: usize,
    /// Lines that looked like wanted entries but did not decode: a partial
    /// last line of a live session, or a format change ccdig does not
    /// understand yet.
    pub undecodable: usize,
}

/// Which entries a read delivers besides `ai-title`, which is always read
/// for the session title. Leaving a role out also leaves its broken lines
/// out of `ReadStats::undecodable`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Roles {
    /// The assistant's messages.
    pub assistant: bool,
    /// Without `assistant`, the assistant's messages that name one of these
    /// tools, as a call to it does, so a reader that needs only those calls
    /// does not decode every assistant line.
    pub calls_to: &'static [&'static str],
    /// User messages, which hold prompts and tool results.
    pub user: bool,
}

impl Roles {
    /// Assistant messages only, for replies and tool calls.
    pub const ASSISTANT: Self = Self {
        assistant: true,
        calls_to: &[],
        user: false,
    };
    /// Both, for tool results and the calls they answer.
    pub const BOTH: Self = Self {
        assistant: true,
        calls_to: &[],
        user: true,
    };
    /// User messages only, for prompts.
    pub const USER: Self = Self {
        assistant: false,
        calls_to: &[],
        user: true,
    };
}

/// Opens `file`, a transcript `source` found, for reading with `Lines`.
///
/// # Errors
///
/// When the file cannot be opened. Read errors come from the iterator.
pub fn open<'source>(
    source: &'source mut Root,
    file: &SessionFile,
    max: usize,
    roles: Roles,
) -> io::Result<Lines<Box<dyn BufRead + 'source>>> {
    let inner: Box<dyn Read + 'source> = match source.contents(file) {
        Some(contents) => contents?,
        None => Box::new(File::open(&file.path)?),
    };
    Ok(Lines::new(
        Box::new(BufReader::with_capacity(BUFFER_BYTES, inner)),
        max,
        roles,
    ))
}

/// `path` with `/` between the names, as a Windows path has `\\`, to
/// find the plans directory in it and tell two spellings of a file apart
/// from two files.
fn plan_key(path: &str) -> String {
    path.replace('\\', "/")
}

#[cfg(test)]
mod tests;
