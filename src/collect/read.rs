//! Reading one transcript: the lines a picker wants become records with
//! their text masked, the filters see them, and the records they keep are
//! sealed with the file's title once the whole file is read.

use alloc::borrow::Cow;
use alloc::collections::VecDeque;
use core::mem;
use std::collections::{HashMap, HashSet};

use super::excerpt::excerpt;
use super::kinds::{Records, touch};
use super::mask::{Draft, Mask, Title};
use super::{Around, Pick, Reading, Select, Spot, Started, TurnsNear};
use jiff::Timestamp;
use regex::Regex;
use serde_json::Value;

use crate::classify::commit;
use crate::classify::human::{Reason, classify};
use crate::filter::{Facts, Filter, Query, Verdict};
use crate::record::{Commit, FIRST_MATCH_CHARS, FirstMatch, Record as _, Turn};
use crate::redact::Counts;
use crate::text::{Lang, cut_text, one_line, one_line_head, one_line_spans, shell_quote};
use crate::transcript::entry::{Block, Entry, Role, Usage};
use crate::transcript::reader::{self, MAX_LINE_BYTES, ReadStats, Roles};
use crate::transcript::walk::{Root, SessionFile};
use crate::when::Stamp;

/// What a transcript file yielded.
pub struct Read<T> {
    /// In a session's own transcript, every git branch its lines were on,
    /// unmasked, each once in the order it first appears.
    pub branches: Vec<String>,
    /// With `Reading::commits`, the commits the file's Bash calls made in
    /// the range, in order.
    pub commits: Vec<Made>,
    /// The working directory of the first line that has one, in the range
    /// or not, as written: where the session started, which `resume`
    /// needs, as Claude Code keeps a session under it.
    pub cwd: String,
    /// With `Reading::elsewhere`, the records of those kinds the including
    /// patterns matched, by type, line ID, and block, in file order.
    pub elsewhere: Vec<(&'static str, String, usize)>,
    /// The time of the last prompt, reply, tool call, or tool result read
    /// in the range, whether the filters kept it or not.
    pub last: Option<Stamp>,
    /// With `Reading::mentions`, the prompts and replies the including
    /// patterns matched, in file order.
    pub mentions: Option<Vec<Mention>>,
    /// With `Reading::started`, in a session's own transcript, every
    /// prompt picked, in or out of the range and whether the filters kept
    /// it or not, in file order.
    pub openings: Vec<Opening>,
    /// The selected records, in file order, each with its block's index in
    /// the line.
    pub records: Vec<(usize, T)>,
    /// The lines that were skipped.
    pub skipped: Skipped,
    /// The session title, masked; empty when the file has none.
    pub title: String,
    /// What masking the title counted.
    pub title_masked: Counts,
    /// In a session's own transcript, every title it had, masked, each
    /// once each time it changed, with what masking it counted and its
    /// line.
    pub titles: Vec<(String, Counts, usize)>,
    /// With `Reading::touches`, the calls that touched a `--touched` path.
    pub touches: Option<Touches>,
    /// The tokens of each response in the range, by response ID.
    pub usage: Vec<Spent>,
}

/// A call in the range that changed a path or named it in a shell command,
/// for `sessions --touched`: which side of `--touched` it matched.
#[derive(Clone, Debug)]
pub struct Touching {
    /// Whether it matched a value given with a leading `!`.
    pub excluded: bool,
    /// Whether it matched a value given without one.
    pub included: bool,
    /// Its line ID and block, which a resumed copy repeats.
    pub key: (String, usize),
}

impl Touches {
    /// Notes the call in the block `block` of the line `uuid`, which
    /// matched a value without a leading `!` when `included` and one with it
    /// when `excluded`.
    fn found_call(&mut self, uuid: String, block: usize, included: bool, excluded: bool) {
        self.calls.push(Touching {
            excluded,
            included,
            key: (uuid, block),
        });
    }

    /// No call noted yet, for the `sessions --touched` values of `query`.
    const fn new(query: &Query) -> Self {
        Self {
            calls: Vec::new(),
            needs_one: !query.session_touched.include.is_empty(),
        }
    }
}

/// What `sessions --touched` reads of a file: its calls that touched a
/// `--touched` path, and whether a session needs one that matched a value
/// without a leading `!`.
#[derive(Clone, Debug, Default)]
pub struct Touches {
    /// The calls, in file order.
    pub calls: Vec<Touching>,
    /// Whether a value without a leading `!` was given.
    pub needs_one: bool,
}

/// A commit a Bash call made, read from its result, for `sessions`.
#[derive(Clone, Debug)]
pub struct Made {
    /// The commit, its subject masked.
    pub commit: Commit,
    /// Its result's line ID and block, and its place among the commits of
    /// that result, which a resumed copy repeats.
    pub key: (String, usize, usize),
    /// What masking its subject counted.
    pub masked: Counts,
    /// When its result was written.
    pub timestamp: Stamp,
}

/// The commits a file's Bash calls made so far, the commands of the calls
/// that may make one whose results are still to come, and the results in
/// the range whose calls are still to come, as Claude Code can write a
/// result on a line before its call.
struct Committing {
    /// The commands, by call ID.
    calls: HashMap<String, String>,
    /// The commits.
    made: Vec<Made>,
    /// Whether to note them, for `Reading::commits`.
    on: bool,
    /// The results whose calls are not seen yet, by call ID: their line
    /// ID and block, their output, and when they were written.
    waiting: HashMap<String, ((String, usize), String, Stamp)>,
}

impl Committing {
    /// The commits, in the order their results were written.
    fn made(mut self) -> Vec<Made> {
        self.made.sort_by_key(|found| found.timestamp.instant());
        self.made
    }

    /// Nothing noted yet, noting only when `on`.
    fn new(on: bool) -> Self {
        Self {
            calls: HashMap::new(),
            made: Vec::new(),
            on,
            waiting: HashMap::new(),
        }
    }

    /// Notes the commits that `output`, the result at `key` written at
    /// `timestamp` of a call that ran `command`, says were made, their
    /// subjects masked by `mask`.
    fn note(
        &mut self,
        command: &str,
        (key, output, timestamp): ((String, usize), &str, Stamp),
        mask: &Mask,
    ) {
        for (at, (hash, subject)) in commit::made(command, output).into_iter().enumerate() {
            let mut masked = Counts::default();
            let (shown, _) = mask.text(&subject, &mut masked);
            self.made.push(Made {
                commit: Commit {
                    hash,
                    subject: shown,
                },
                key: (key.0.clone(), key.1, at),
                masked,
                timestamp,
            });
        }
    }

    /// Notes the Bash calls of `entry` that may commit, and the commits the
    /// results on it say were made, when written in the range of `query`,
    /// their subjects masked by `mask`.
    fn see(&mut self, entry: &Entry, query: &Query, mask: &Mask) {
        if !self.on {
            return;
        }
        for (block, content) in entry.content.blocks.iter().enumerate() {
            match *content {
                Block::ToolUse(ref call) if call.name == "Bash" => {
                    let Some(command) = call.input.get("command").and_then(Value::as_str) else {
                        continue;
                    };
                    if let Some((key, output, timestamp)) = self.waiting.remove(&call.id) {
                        self.note(command, (key, &output, timestamp), mask);
                    } else if command.contains("commit") {
                        self.calls.insert(call.id.clone(), command.to_owned());
                    } else {
                        // It commits nothing, or its result was seen.
                    }
                }
                Block::ToolResult(ref result) => {
                    let Some(timestamp) = entry.timestamp else {
                        continue;
                    };
                    if !query.range.contains(timestamp.instant()) {
                        continue;
                    }
                    let key = (entry.uuid.clone(), block);
                    if let Some(command) = self.calls.remove(&result.tool_use_id) {
                        self.note(&command, (key, &result.text, timestamp), mask);
                    } else if result.text.contains('[') {
                        self.waiting.insert(
                            result.tool_use_id.clone(),
                            (key, result.text.clone(), timestamp),
                        );
                    } else {
                        // Its output holds no commit line.
                    }
                }
                Block::Text(_) | Block::Thinking(_) | Block::ToolUse(_) | Block::Other => {}
            }
        }
    }
}

/// A prompt picked, whatever the range and the other filters: its line
/// ID, its block's index in the line, and its time.
pub type Opening = (String, usize, Stamp);

/// What one response in the range spent: its ID, which a resumed copy
/// repeats, the model that wrote it, and its tokens.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Spent {
    /// The response's ID, or empty for a line without one.
    pub id: String,
    /// The model that wrote it, or empty when the line does not say.
    pub model: String,
    /// Its tokens.
    pub tokens: Usage,
}

/// A record the including patterns matched, for `sessions`. Only
/// the first one a session counts is shown, so the line it matched is
/// found when `first_match` asks for it, not for every match.
pub struct Mention {
    /// The texts a search reads, masked, each named for its field.
    fields: Vec<(String, String)>,
    /// The indices of the including patterns it matched, when
    /// `--grep-mode all` asks which.
    hits: Vec<usize>,
    /// Its line ID and block, which a resumed copy repeats.
    key: (String, usize),
    /// Its type, as `--type` names it.
    kind: &'static str,
    /// What masking its text counted.
    masked: Counts,
    /// Whether it is in a sub-agent's transcript.
    subagent: bool,
    /// When it was written.
    timestamp: Stamp,
    /// The turn of its transcript file it is in.
    turn: usize,
}

impl Mention {
    /// What it shows of the match: the first line a pattern of `grep`
    /// matched, or the start of its text when no single line did, on one
    /// line and cut to `FIRST_MATCH_CHARS` characters, the note of the cut
    /// in `lang`, with where the patterns matched in what it shows.
    pub fn first_match(&self, grep: &Filter<Regex>, lang: Lang) -> FirstMatch {
        let fields: Vec<(String, Cow<'_, str>)> = self
            .fields
            .iter()
            .map(|named| (named.0.clone(), Cow::Borrowed(named.1.as_str())))
            .collect();
        // The matched line comes with where it matched; the whole text, when
        // no single line did, is searched for that here.
        let (line, text, found) = excerpt(&fields, grep, 0)
            .into_iter()
            .find(|listed| listed.hit)
            .map_or_else(
                || {
                    let whole = self.fields.first().map_or("", |named| named.1.as_str());
                    (None, Cow::Borrowed(whole), None)
                },
                |listed| {
                    (
                        Some(listed.line),
                        Cow::Owned(listed.text),
                        Some(listed.spans),
                    )
                },
            );
        // Only the start of the text is shown, so no span is looked for, or
        // moved onto the line, past it: a whole field can be 64 MiB.
        let head = one_line_head(&text, FIRST_MATCH_CHARS);
        let matched = found.unwrap_or_else(|| grep.spans_before(&text, head.len()));
        let (_, spans) = one_line_spans(head, &matched);
        FirstMatch {
            kind: self.kind,
            timestamp: self.timestamp,
            turn: self.turn,
            line,
            text: cut_text(&one_line(&text), FIRST_MATCH_CHARS, lang),
            spans,
        }
    }

    /// The indices of the including patterns it matched, when
    /// `--grep-mode all` asked which; empty otherwise.
    pub fn hits(&self) -> &[usize] {
        &self.hits
    }

    /// When it was written, to order the matches of a session and its
    /// sub-agents.
    pub const fn instant(&self) -> Timestamp {
        self.timestamp.instant()
    }

    /// Its line ID and block, which a resumed copy repeats.
    pub const fn key(&self) -> &(String, usize) {
        &self.key
    }

    /// Its type, as `--type` names it.
    pub const fn kind(&self) -> &'static str {
        self.kind
    }

    /// What masking its text counted.
    pub const fn masked(&self) -> &Counts {
        &self.masked
    }

    /// The mention of `record`, its block `block`, with its masked text.
    fn of<T>(record: &T, block: usize, hits: Vec<usize>) -> Self
    where
        T: Select,
    {
        Self {
            fields: record
                .grep_fields()
                .into_iter()
                .map(|(field, text)| (field, text.into_owned()))
                .collect(),
            hits,
            key: (record.source().uuid.clone(), block),
            kind: record.kind(),
            masked: record.masked(),
            subagent: !record.subagent().is_empty(),
            timestamp: record.head().timestamp,
            turn: record.head().turn,
        }
    }

    /// The command that lists the records of its turn, of session `id`:
    /// with `--subagents --turn 0` in a sub-agent's transcript, whose
    /// records are all of turn 0, and with `--type` naming its type when
    /// `records` does not list it by default.
    pub fn read_match(&self, id: &str) -> String {
        let mut command = format!("ccdig records --session {}", shell_quote(id));
        if self.subagent {
            command.push_str(" --subagents --turn 0");
        } else {
            command.extend([" --turn ", &self.turn.to_string()]);
        }
        if !matches!(self.kind, "prompt" | "reply") {
            command.extend([" --type prompt,reply,", self.kind]);
        }
        command
    }
}

/// The records kept from a file so far, in file order, and the responses
/// whose tokens one of them carries.
struct Kept<T> {
    /// The records, each with its block's index in the line.
    drafts: Vec<(usize, Draft<T>)>,
    /// The keys of the responses whose tokens a kept record carries.
    priced: HashSet<String>,
    /// For each of `drafts`, the key of the response its line is part of,
    /// `None` for a line without tokens.
    responses: Vec<Option<String>>,
}

/// The tokens of the response a line is part of, and what tells that
/// response from the others in the file.
#[derive(Clone)]
struct Response {
    /// The response's ID, or for a line without one, which is a response
    /// of its own, the line's number after a NUL, which no ID has.
    key: String,
    /// The tokens.
    tokens: Usage,
}

impl Response {
    /// The response the line `entry`, at `line`, is part of, or `None`
    /// when the line has no tokens.
    fn of(entry: &Entry, line: usize) -> Option<Self> {
        entry.usage.map(|tokens| Self {
            key: if entry.message_id.is_empty() {
                format!("\0{line}")
            } else {
                entry.message_id.clone()
            },
            tokens,
        })
    }
}

/// With `--around-records`, the records waiting to be kept as context before the
/// next match, and how many more to keep after the last one.
struct Window<T> {
    /// How many more records to keep after the last match.
    after: usize,
    /// How many records to keep on each side of a match.
    around: usize,
    /// Up to `around` records since the last one kept, the latest last.
    before: VecDeque<(usize, Draft<T>, Option<Response>)>,
}

/// How a file's records are kept once the filters have seen them.
enum Keeper<T> {
    /// For `sessions --grep`: every record the other filters let through,
    /// and each the including patterns matched.
    Tally(Vec<Mention>),
    /// With `--around-turns`, every record the other filters let through,
    /// each match marked, for `seal_all` to keep the turns near a match
    /// once `--final` and `--superseded` are known.
    Turns,
    /// Each match, and with `--around-records`, the records next to it.
    Window(Window<T>),
}

/// Lines skipped across files, for the summary warning.
#[derive(Clone, Copy, Debug, Default)]
pub struct Skipped {
    /// Lines over the limit.
    pub oversized: usize,
    /// Lines that did not decode.
    pub undecodable: usize,
    /// Wanted entries without a timestamp, which cannot be placed in a
    /// range or ordered.
    pub untimed: usize,
}

impl Skipped {
    /// Adds `other` to these counts.
    pub const fn add(&mut self, other: Self) {
        self.oversized = self.oversized.saturating_add(other.oversized);
        self.untimed = self.untimed.saturating_add(other.untimed);
        self.undecodable = self.undecodable.saturating_add(other.undecodable);
    }

    /// Whether nothing was skipped.
    pub const fn is_empty(&self) -> bool {
        self.oversized == 0 && self.untimed == 0 && self.undecodable == 0
    }

    /// What the reader said it skipped, `stats`, and the `untimed` lines.
    const fn of(stats: ReadStats, untimed: usize) -> Self {
        Self {
            oversized: stats.oversized,
            undecodable: stats.undecodable,
            untimed,
        }
    }
}

/// The session title as a file is read: the last one seen, and the same
/// masked for the records of the lines after it.
#[derive(Default)]
struct Titles {
    /// The last title seen, as written.
    last: String,
    /// In the session's own transcript, each title as `then` held it,
    /// with what masking it counted and its line, in the order seen.
    seen: Vec<(String, Counts, usize)>,
    /// `last` masked, or empty in a sub-agent's transcript, whose records
    /// take their session's title.
    then: String,
    /// What masking `then` counted.
    then_masked: Counts,
}

impl Titles {
    /// Notes the title of an `ai-title` line. The title is regenerated as a
    /// session goes on and the last wins; Claude Code writes the same title
    /// again and again, so it is masked only when it changes, and only in
    /// the session's `own` transcript, where it is noted with its `line`.
    fn see(&mut self, title: String, (own, line): (bool, usize), mask: &Mask) {
        if title.is_empty() || title == self.last {
            return;
        }
        self.last = title;
        if own {
            self.then_masked = Counts::default();
            self.then = mask.text(&self.last, &mut self.then_masked).0;
            self.seen
                .push((self.then.clone(), self.then_masked.clone(), line));
        }
    }

    /// Where line `line` of `file` is, written at `timestamp`, with the
    /// title then and how the file's sub-agent was `started`.
    fn spot<'file>(
        &'file self,
        file: &'file SessionFile,
        line: usize,
        mask: &'file Mask,
        started: &'file Started,
        timestamp: Stamp,
    ) -> Spot<'file> {
        Spot {
            file,
            line,
            mask,
            started,
            timestamp,
            title: &self.then,
            title_masked: &self.then_masked,
        }
    }
}

impl<T> Kept<T>
where
    T: Select,
{
    /// Keeps `draft` at `at` in file order, the end when `None`. A
    /// response's lines repeat its tokens, so only the first record kept
    /// from it that carries tokens gets them; a match is kept before the
    /// context `--around-records` puts ahead of it, so it gets them first.
    fn keep(
        &mut self,
        at: Option<usize>,
        (block, mut draft): (usize, Draft<T>),
        response: Option<&Response>,
    ) {
        if let Some(of) = response
            && let Some(slot) = draft.usage_mut()
            && self.priced.insert(of.key.clone())
        {
            *slot = Some(of.tokens);
        }
        let key = response.map(|of| of.key.clone());
        if let Some(index) = at {
            self.drafts.insert(index, (block, draft));
            self.responses.insert(index, key);
        } else {
            self.drafts.push((block, draft));
            self.responses.push(key);
        }
    }

    /// Nothing kept yet.
    fn new() -> Self {
        Self {
            drafts: Vec::new(),
            priced: HashSet::new(),
            responses: Vec::new(),
        }
    }
}

impl<T> Keeper<T>
where
    T: Select,
{
    /// What tallied the matches, or `None` for a window.
    fn mentions(self) -> Option<Vec<Mention>> {
        match self {
            Self::Tally(found) => Some(found),
            Self::Window(_) | Self::Turns => None,
        }
    }

    /// The keeper `reading` asks for.
    const fn new(reading: Reading) -> Self {
        if reading.mentions.is_some() {
            return Self::Tally(Vec::new());
        }
        let around = match reading.around {
            Some(Around::Turns(_)) => return Self::Turns,
            Some(Around::Records(records)) => records,
            None => 0,
        };
        Self::Window(Window {
            after: 0,
            around,
            before: VecDeque::new(),
        })
    }

    /// Keeps `drafted`, of `verdict`, in `kept` or for later, as the
    /// keeper does.
    fn offer(
        &mut self,
        kept: &mut Kept<T>,
        drafted: (usize, Draft<T>),
        verdict: Verdict,
        response: Option<&Response>,
        (query, lines): (&Query, Option<usize>),
    ) {
        match *self {
            // The matches are counted apart, over the kinds asked for.
            Self::Tally(_) => {
                if verdict != Verdict::Out {
                    kept.keep(None, drafted, response);
                }
            }
            Self::Window(ref mut window) => {
                window.offer(kept, drafted, verdict, response, query, lines);
            }
            Self::Turns => {
                let (block, mut draft) = drafted;
                match verdict {
                    Verdict::Hit => {
                        list_lines(&mut draft, query, lines);
                        kept.keep(None, (block, draft), response);
                    }
                    Verdict::Near => {
                        draft.mark_context();
                        kept.keep(None, (block, draft), response);
                    }
                    Verdict::Out => {}
                }
            }
        }
    }
}

impl<T> Window<T>
where
    T: Select,
{
    /// Keeps `draft`, of `verdict`, in `kept` or for later. A match takes
    /// the records waiting before it, its lines `--grep` matched when
    /// `lines` asks for them, and opens the window after it. Another record
    /// in the window is kept as context; one before the window waits.
    fn offer(
        &mut self,
        kept: &mut Kept<T>,
        (block, mut draft): (usize, Draft<T>),
        verdict: Verdict,
        response: Option<&Response>,
        query: &Query,
        lines: Option<usize>,
    ) {
        match verdict {
            Verdict::Hit => {
                list_lines(&mut draft, query, lines);
                let at = kept.drafts.len();
                kept.keep(None, (block, draft), response);
                for (offset, (earlier, context, of)) in
                    mem::take(&mut self.before).into_iter().enumerate()
                {
                    kept.keep(
                        Some(at.saturating_add(offset)),
                        (earlier, context),
                        of.as_ref(),
                    );
                }
                self.after = self.around;
            }
            Verdict::Near if self.after > 0 => {
                self.after = self.after.saturating_sub(1);
                draft.mark_context();
                kept.keep(None, (block, draft), response);
            }
            Verdict::Near if self.around > 0 => {
                draft.mark_context();
                self.before.push_back((block, draft, response.cloned()));
                if self.before.len() > self.around {
                    self.before.pop_front();
                }
            }
            Verdict::Near | Verdict::Out => {}
        }
    }
}

/// Lists in `draft` the lines `--grep` in `query` matched, with `lines`
/// around each, when `lines` asks for them.
fn list_lines<T>(draft: &mut Draft<T>, query: &Query, lines: Option<usize>)
where
    T: Select,
{
    if let Some(context) = lines {
        let found = excerpt(&draft.record().grep_fields(), &query.grep, context);
        *draft.matches_mut() = found;
    }
}

/// The records `counter`, when there is one, picks of `entry` that the
/// including patterns of `query` match and the other filters let through,
/// each with its block, with `spot` saying where a line written at a time
/// is. `counter` sees every line, so it pairs results with their calls.
/// The records are counted, not kept, and a line out of the range is not
/// masked only to be dropped.
fn matches_on<'file>(
    counter: Option<&mut Records>,
    entry: &Entry,
    spot: impl Fn(Stamp) -> Spot<'file>,
    query: &Query,
    hits: bool,
) -> Vec<(usize, Draft<Turn>)> {
    let Some(picker) = counter else {
        return Vec::new();
    };
    if !picker.wants(entry) {
        return Vec::new();
    }
    let Some(timestamp) = entry.timestamp else {
        return Vec::new();
    };
    if !query.range.contains(timestamp.instant()) {
        return Vec::new();
    }
    picker
        .pick(&spot(timestamp), entry)
        .into_iter()
        .filter_map(|(block, mut draft)| {
            (verdict(query, &mut draft, hits) == Verdict::Hit).then_some((block, draft))
        })
        .collect()
}

/// Notes where `entry` was written: its working directory in `cwd` when
/// none is noted yet, and its git branch in `branches` when it is new and
/// `file` is a session's own transcript.
fn note_place((cwd, branches): (&mut String, &mut Vec<String>), file: &SessionFile, entry: &Entry) {
    if cwd.is_empty() {
        entry.cwd.clone_into(cwd);
    }
    if file.parent.is_none()
        && !entry.git_branch.is_empty()
        && !branches.contains(&entry.git_branch)
    {
        branches.push(entry.git_branch.clone());
    }
}

/// The type, line ID, and block of each of `drafts`, copied, as only
/// `Mask::seal` gives a record out.
fn keys_of(
    drafts: Vec<(usize, Draft<Turn>)>,
) -> impl Iterator<Item = (&'static str, String, usize)> {
    drafts.into_iter().map(|(block, draft)| {
        let record = draft.record();
        (record.kind(), record.source().uuid.clone(), block)
    })
}

/// Notes in `found`, when there is one, the calls of `entry` that changed
/// a path or named one in a shell command, from their input before masking,
/// and that the filters but `--grep` let through, each with the sides of
/// `sessions --touched` it matched, with `spot` saying where a line written
/// at a time is.
fn touches_on<'file>(
    found: Option<&mut Touches>,
    entry: &Entry,
    spot: impl Fn(Stamp) -> Spot<'file>,
    query: &Query,
) {
    let Some(noting) = found else {
        return;
    };
    if entry.role != Role::Assistant {
        return;
    }
    let Some(timestamp) = entry.timestamp else {
        return;
    };
    let head = spot(timestamp).head(entry);
    for (block, content) in entry.content.blocks.iter().enumerate() {
        let Block::ToolUse(ref call) = *content else {
            continue;
        };
        let (included, excluded) = query.touch_sides(&call.name, &touch(&call.name, &call.input));
        let facts = Facts {
            branch: &head.git_branch,
            cwd: &head.cwd,
            denial: None,
            is_error: None,
            kind: None,
            project: &head.project,
            session_id: &head.session_id,
            skill: Some(&entry.skill),
            text: "",
            timestamp: timestamp.instant(),
            tool: Some(&call.name),
            touched: None,
            turn: head.turn,
        };
        if (included || excluded) && query.admits(&facts) {
            noting.found_call(entry.uuid.clone(), block, included, excluded);
        }
    }
}

/// The lines the reader delivers: those the picker `wanted`, the assistant
/// lines `reading` needs for the tokens and the matches it counts, the
/// calls and results it reads the commits from, and those `others`,
/// picking the kinds a search leaves out, counts.
fn reader_roles(wanted: Roles, reading: Reading, others: Option<&Records>) -> Roles {
    let left_out = others.map(Pick::roles);
    Roles {
        assistant: wanted.assistant
            || reading.usage
            || reading.mentions.is_some()
            || reading.touches
            || reading.commits
            || left_out.is_some_and(|roles| roles.assistant),
        calls_to: wanted.calls_to,
        // The results of the calls that may commit are on user lines.
        user: wanted.user || reading.commits || left_out.is_some_and(|roles| roles.user),
    }
}

/// Adds the tokens of the assistant line `entry` to `used` when it is in
/// the range of `query` and the first line of its response, by
/// `responses`; a line without a response ID is a response of its own.
fn tally(entry: &Entry, query: &Query, responses: &mut HashSet<String>, used: &mut Vec<Spent>) {
    if entry.role == Role::Assistant
        && let (Some(tokens), Some(timestamp)) = (entry.usage, entry.timestamp)
        && query.range.contains(timestamp.instant())
        && (entry.message_id.is_empty() || responses.insert(entry.message_id.clone()))
    {
        used.push(Spent {
            id: entry.message_id.clone(),
            model: entry.model.clone(),
            tokens,
        });
    }
}

/// The later of `last` and the time of `entry` when that is in the range
/// of `query` and the line holds a record: a reply or tool call, a prompt,
/// a tool result, or a summary, not a line the harness wrote.
fn later(last: Option<Stamp>, entry: &Entry, query: &Query) -> Option<Stamp> {
    let holds_a_record = entry.role == Role::Assistant || entry.content.has_tool_result || {
        let reason = classify(entry);
        reason.is_typed() || reason == Reason::CompactSummary
    };
    match entry.timestamp {
        Some(timestamp)
            if holds_a_record
                && query.range.contains(timestamp.instant())
                && last.is_none_or(|seen| seen.instant() < timestamp.instant()) =>
        {
            Some(timestamp)
        }
        Some(_) | None => last,
    }
}

/// The records of `drafts`, given what their calls came to and marked
/// superseded where `picker`, which has now seen the whole file, says so,
/// then masked and given the title. A prompt `--superseded` in `query`
/// leaves out is dropped here, as only now is it known, and so is a reply
/// `--final` leaves out. With `--around-turns` in `around`, only the
/// records of the turns at most that many away from a match left after
/// them stay.
fn seal_all<P>(
    kept: Kept<P::Record>,
    picker: &P,
    query: &Query,
    mask: &Mask,
    (title, around): (&Title<'_>, Option<Around>),
) -> Vec<(usize, P::Record)>
where
    P: Pick,
{
    // The tokens of a reply `--final` drops, for the next record of its
    // response that stays, as `Kept::keep` would have given them.
    let mut carried: HashMap<String, Usage> = HashMap::new();
    let mut sealed = Vec::with_capacity(kept.drafts.len());
    for ((block, mut draft), response) in kept.drafts.into_iter().zip(kept.responses) {
        draft.answer(mask, |id| picker.outcome(id));
        draft.time_answer(|id| picker.answered_at(id));
        draft.write_output(mask, |line| picker.output(line));
        if picker.unanswered(draft.record()) {
            draft.mark_unanswered();
        }
        let superseded = picker.superseded(draft.record());
        if superseded {
            draft.mark_superseded();
        }
        let is_final = picker.is_final(draft.record(), block);
        if is_final {
            draft.mark_final();
        }
        if draft.finalizable() && query.final_reply.is_some_and(|want| want != is_final) {
            if let Some(key) = response
                && let Some(tokens) = draft.usage_mut().and_then(Option::take)
            {
                carried.insert(key, tokens);
            }
            continue;
        }
        if let Some(ref key) = response
            && let Some(slot) = draft.usage_mut()
            && slot.is_none()
            && let Some(tokens) = carried.remove(key)
        {
            *slot = Some(tokens);
        }
        if draft.supersedable() && query.superseded.is_some_and(|want| want != superseded) {
            continue;
        }
        sealed.push((block, mask.seal(draft, title)));
    }
    if let Some(Around::Turns(turns)) = around {
        let near = TurnsNear::new(
            sealed
                .iter()
                .filter(|pair| pair.1.matched())
                .map(|pair| pair.1.head().turn),
            turns,
        );
        sealed.retain(|pair| near.holds(pair.1.head().turn));
    }
    sealed
}

/// What the filters read of `record`, with `text` for `--grep`.
fn facts_of<'record, T>(record: &'record T, text: &'record str) -> Facts<'record>
where
    T: Select,
{
    let head = record.head();
    let extra = record.extra();
    Facts {
        branch: &head.git_branch,
        cwd: &head.cwd,
        denial: extra.denial,
        is_error: extra.is_error,
        kind: extra.kind,
        project: &head.project,
        session_id: &head.session_id,
        skill: extra.skill,
        text,
        timestamp: head.timestamp.instant(),
        tool: extra.tool,
        touched: extra.touched,
        turn: head.turn,
    }
}

/// What the filters in `query` make of `draft`, noting in it which
/// including patterns matched it when `hits` asks and it is a match, each
/// tested once. Without `hits`, the patterns stop at the first that
/// matches.
fn verdict<T>(query: &Query, draft: &mut Draft<T>, hits: bool) -> Verdict
where
    T: Select,
{
    let record = draft.record();
    let text = if query.grep.is_empty() {
        Cow::Borrowed("")
    } else {
        record.grep_text()
    };
    let facts = facts_of(record, &text);
    if !hits {
        return query.verdict(&facts);
    }
    let (found, matched) = query.verdict_hits(&facts);
    if found == Verdict::Hit {
        *draft.hits_mut() = matched;
    }
    found
}

/// Reads one transcript `source` found, whose sub-agent was `started` so, and returns its
/// selected records in file order, with the lines `--grep` matched when
/// `reading` asks for an excerpt, and when it asks for usage, the tokens of
/// each response in the range, once.
///
/// # Errors
///
/// When the file cannot be opened or read, as a message for the warning.
pub fn read_file<P>(
    source: &mut Root,
    file: &SessionFile,
    started: &Started,
    query: &Query,
    mask: &Mask,
    mut picker: P,
    reading: Reading,
) -> Result<Read<P::Record>, String>
where
    P: Pick,
{
    let wanted = picker.roles();
    let mut others = reading.elsewhere.map(Records::new);
    let roles = reader_roles(wanted, reading, others.as_ref());
    let mut lines = reader::open(source, file, MAX_LINE_BYTES, roles)
        .map_err(|error| format!("open transcript: {error}"))?;
    let mut titles = Titles::default();
    let mut kept = Kept::new();
    let mut keeper = Keeper::new(reading);
    let mut counter = reading.mentions.map(Records::numbering);
    let mut touching = reading.touches.then(|| Touches::new(query));
    let mut committing = Committing::new(reading.commits);
    let mut elsewhere = Vec::new();
    let mut untimed = 0_usize;
    let mut used = Vec::new();
    let mut responses = HashSet::new();
    let mut last: Option<Stamp> = None;
    let mut cwd = String::new();
    let mut branches = Vec::new();
    let opens = reading.started.is_some() && file.parent.is_none();
    let mut openings = Vec::new();
    for item in &mut lines {
        let (line, entry) = item.map_err(|error| format!("read transcript: {error}"))?;
        if entry.role == Role::AiTitle {
            titles.see(entry.title, (file.parent.is_none(), line), mask);
            continue;
        }
        note_place((&mut cwd, &mut branches), file, &entry);
        last = later(last, &entry, query);
        if reading.usage {
            tally(&entry, query, &mut responses, &mut used);
        }
        let seen = &titles;
        let at = move |timestamp| seen.spot(file, line, mask, started, timestamp);
        let tallied = matches_on(counter.as_mut(), &entry, at, query, reading.mentions_all);
        if let Keeper::Tally(ref mut found) = keeper {
            found.extend(tallied.into_iter().map(|(block, mut draft)| {
                let hits = mem::take(draft.hits_mut());
                Mention::of(draft.record(), block, hits)
            }));
        }
        touches_on(touching.as_mut(), &entry, at, query);
        committing.see(&entry, query, mask);
        elsewhere.extend(keys_of(matches_on(
            others.as_mut(),
            &entry,
            at,
            query,
            false,
        )));
        if !wanted.assistant && wanted.calls_to.is_empty() && entry.role == Role::Assistant {
            continue;
        }
        if !picker.wants(&entry) {
            continue;
        }
        let Some(timestamp) = entry.timestamp else {
            untimed = untimed.saturating_add(1);
            continue;
        };
        let spot = titles.spot(file, line, mask, started, timestamp);
        let response = Response::of(&entry, line);
        for mut drafted in picker.pick(&spot, &entry) {
            if opens {
                let uuid = drafted.1.record().source().uuid.clone();
                openings.push((uuid, drafted.0, timestamp));
            }
            let found = verdict(query, &mut drafted.1, reading.hits);
            keeper.offer(
                &mut kept,
                drafted,
                found,
                response.as_ref(),
                (query, reading.excerpt),
            );
        }
    }
    // Titles are generated from the conversation, so a pasted secret can
    // end up in one.
    let mut title_masked = Counts::default();
    let (masked_title, _) = mask.text(&titles.last, &mut title_masked);
    let sealing = Title {
        masked: file.parent.is_none().then_some(&title_masked),
        text: &masked_title,
    };
    let records = seal_all(kept, &picker, query, mask, (&sealing, reading.around));
    let skipped = Skipped::of(lines.stats(), untimed);
    Ok(Read {
        branches,
        commits: committing.made(),
        cwd,
        elsewhere,
        last,
        mentions: keeper.mentions(),
        openings,
        records,
        skipped,
        title: masked_title,
        title_masked,
        titles: mem::take(&mut titles.seen),
        touches: touching,
        usage: used,
    })
}
