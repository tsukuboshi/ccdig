//! The records that flow between the stages: `collect` builds them, and
//! `render` writes them. Every key is written, in declaration order, unless
//! `--fields` leaves it out, so consumers can rely on the keys.

use alloc::borrow::Cow;
use std::io;

use serde::ser::SerializeMap as _;
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};

use crate::classify::human::HARNESS_MODEL;
use crate::redact::Counts;
use crate::text::{Lang, Span, cut_span, cut_spans, cut_text};
use crate::transcript::entry::Usage;
use crate::when::Stamp;

/// The tool that asks the user questions with options to choose.
const ASK: &str = "AskUserQuestion";

/// What Claude Code writes after an answer, from its closing quote, before
/// the preview of the option the user chose.
const PREVIEW: &str = "\" selected preview:\n";

/// What Claude Code writes between one answer and the next question.
const NEXT_ANSWER: &str = ", \"";

/// What Claude Code writes before the notes the user added to an answer.
const NOTES: &str = " user notes: ";

/// The `agent` of every record.
pub const AGENT: &str = "claude-code";

/// How many characters `first_match` keeps of the line, and
/// `first_prompt` of the prompt.
pub const FIRST_MATCH_CHARS: usize = 200;

/// The keys a line of `records` can have, in the order the kinds write
/// them, for `--fields`.
pub const RECORD_KEYS: [&str; 44] = [
    "type",
    "agent",
    "agent_version",
    "session",
    "session_title",
    "session_title_then",
    "project",
    "project_name",
    "cwd",
    "branch",
    "timestamp",
    "turn",
    "tool",
    "input",
    "plan_missing",
    "plan_source",
    "tool_use_id",
    "result",
    "result_at",
    "duration_ms",
    "status",
    "denial",
    "text",
    "kind",
    "slash_command",
    "questions",
    "plan",
    "approved",
    "bash_output",
    "permission_mode",
    "superseded",
    "final",
    "reply_to",
    "model",
    "skill",
    "subagent",
    "subagent_type",
    "subagent_description",
    "parent_tool_use_id",
    "usage",
    "redacted",
    "source",
    "matched",
    "matches",
];

/// The keys of a line of `sessions`, in order, for `--fields`.
pub const SESSION_KEYS: [&str; 23] = [
    "agent",
    "session",
    "session_title",
    "session_titles",
    "project",
    "project_name",
    "cwd",
    "branch",
    "branches",
    "file",
    "modified_at",
    "started_at",
    "ended_at",
    "prompt_count",
    "first_prompt",
    "match_counts",
    "first_match",
    "read_match_command",
    "usage",
    "models",
    "commits",
    "resume_command",
    "resume_unavailable",
];

/// The keys a line of `stats` can have, for `--fields`: the `--by` keys,
/// in the order `--by` names them, then the rest in this order.
pub const STATS_KEYS: [&str; 30] = [
    "session",
    "project",
    "branch",
    "type",
    "tool",
    "command",
    "skill",
    "subagent",
    "subagent_type",
    "model",
    "kind",
    "denial",
    "status",
    "grep",
    "day",
    "week",
    "week_start",
    "week_end",
    "month",
    "session_title",
    "file",
    "count",
    "empty_thinking_count",
    "chars",
    "session_count",
    "week_count",
    "first_at",
    "last_at",
    "usage",
    "call_durations_ms",
];

/// Which characters `--message-chars` and `--tool-chars` keep of each
/// string, `None` for all of them.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Cuts {
    /// The text of a prompt, a reply, or a summary.
    pub message: Option<Span>,
    /// Each string in a tool's input, and a tool result's text.
    pub tool: Option<Span>,
    /// Whether to leave out the previews of the options a question offered,
    /// keeping their labels: from the answers and their options, and from
    /// the input and the result of the question's call.
    pub without_previews: bool,
}

/// The keys every kind of record starts with.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Head {
    /// Always `AGENT`.
    pub agent: &'static str,
    /// The version of Claude Code that wrote the line, or empty when the
    /// line does not say, as in transcripts older than the field.
    #[serde(serialize_with = "null_if_empty")]
    pub agent_version: String,
    /// The session ID, written as `session`, the name `--session` and
    /// `--by session` use; a sub-agent's records carry the parent's.
    #[serde(rename = "session")]
    pub session_id: String,
    /// The session's last title, or empty.
    #[serde(serialize_with = "null_if_empty")]
    pub session_title: String,
    /// The title the session had when the line was written: the last one
    /// Claude Code wrote before it, or empty before the first. Claude Code
    /// writes a title after the prompt it comes from, so the prompt that
    /// changes the title carries the one before. A sub-agent's records
    /// carry the session's last title.
    #[serde(serialize_with = "null_if_empty")]
    pub session_title_then: String,
    /// The project directory's name.
    pub project: String,
    /// The project directory's name without the home directory Claude Code
    /// wrote at its start, as `blog` for `-Users-alice-blog`; `~` for the
    /// home directory itself, and the name whole for a project elsewhere.
    pub project_name: String,
    /// The working directory.
    #[serde(serialize_with = "null_if_empty")]
    pub cwd: String,
    /// The git branch checked out at the time, written as `branch`, the
    /// name `--branch` and `--by branch` use.
    #[serde(rename = "branch", serialize_with = "null_if_empty")]
    pub git_branch: String,
    /// When the line was written.
    pub timestamp: Stamp,
    /// How many prompts of kind `text`, `slash`, or `bash` the transcript
    /// file has up to the line, in the order written, those sent again in
    /// place of another included, so a record shares the number of the
    /// prompt it follows, and an answer to a dialog or a comment on a call
    /// turned down that of the prompt before it: 0 before the first, and in
    /// a sub-agent's transcript, which has none. Only `records` counts
    /// them, and `--turn` keeps the records of the turns it names.
    pub turn: usize,
    /// What masking these keys counted, for `--mask-report`; not written.
    #[serde(skip)]
    pub masked: Counts,
    /// What masking `project`, `cwd`, and `branch` counted, without
    /// the titles, for `sessions`, which writes every title of a session
    /// once; not written.
    #[serde(skip)]
    pub meta_masked: Counts,
}

/// How a prompt was typed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// What the user answered when Claude Code asked them questions: the
    /// options picked or the words typed, or the comment they turned the
    /// questions down with.
    Answer,
    /// A shell command the user typed with `!`.
    Bash,
    /// What the user answered when Claude Code showed them a plan: the
    /// plan approved, or turned down with a comment or without.
    Plan,
    /// What the user typed when they turned a tool call down.
    Rejection,
    /// A slash command, folded back into what was typed.
    Slash,
    /// Plain text.
    Text,
}

/// A question Claude Code asked the user, with the options it offered.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Asked {
    /// The question.
    pub question: String,
    /// The options, in the order offered, written as `options`, as
    /// `AskUserQuestion` names them.
    #[serde(rename = "options")]
    pub choices: Vec<Choice>,
    /// What the user typed in their own words in place of an option, or
    /// after the options picked; empty when they typed nothing.
    pub typed: String,
    /// The notes the user added to the answer, or empty.
    pub notes: String,
    /// Whether the user could pick several options; not written.
    #[serde(skip)]
    pub several: bool,
}

/// An option Claude Code offered for a question.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Choice {
    /// The option's name, which the answer repeats when it is picked.
    pub label: String,
    /// What the option means, or empty when Claude Code gave nothing.
    pub description: String,
    /// What the option would look like, such as a mockup or a snippet,
    /// or empty when Claude Code gave nothing.
    pub preview: String,
    /// Whether the user picked it.
    pub picked: bool,
}

/// A line of a record that `--grep` matched, or one around it, for
/// `--around-lines`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct MatchLine {
    /// The text the line is in: `text`, or for a tool call, where the
    /// string is in the input, such as `input.command`.
    pub field: String,
    /// The 1-based number of the line in that text.
    pub line: usize,
    /// The line, masked, without its line break.
    pub text: String,
    /// Whether `--grep` matched the line, rather than it being one around
    /// a matched line, as `matched` says of a record.
    #[serde(rename = "matched")]
    pub hit: bool,
    /// Where in `text` the patterns without a leading `!` matched, as
    /// `[start, end]` in code points from 0, the end left out, in order and
    /// apart; empty on a line around a matched line.
    pub spans: Vec<[usize; 2]>,
}

/// What the search made of a record, the last keys of every kind.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Search {
    /// The indices of the patterns without a leading `!` that matched the
    /// record, in the order `--grep` then `--igrep` gives them, for `stats
    /// --by grep`; empty otherwise. Not written.
    #[serde(skip)]
    pub hits: Vec<usize>,
    /// Whether `--grep` matched the record: `false` for one
    /// `--around-records` or `--around-turns` adds next to a match, `true`
    /// otherwise.
    pub matched: bool,
    /// The lines `--grep` matched and, with `--around-lines`, those around
    /// them, in order: in JSON and JSON Lines whenever a pattern without a
    /// leading `!` is given, in Markdown only with `--around-lines`. Empty
    /// otherwise, or when no single line matched.
    pub matches: Vec<MatchLine>,
}

/// A prompt a person typed: a `prompt` of `ccdig records`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing of the prompt, apart from the others"
)]
pub struct Prompt {
    /// The shared keys.
    #[serde(flatten)]
    pub head: Head,
    /// The prompt, trimmed and masked.
    pub text: String,
    /// Plain text, a slash command, or a comment on a tool call the user
    /// turned down.
    pub kind: Kind,
    /// The slash command's name, or empty for plain text; written as
    /// `slash_command`, apart from the command of a Bash call.
    #[serde(rename = "slash_command", serialize_with = "null_if_empty")]
    pub command: String,
    /// For an answer, the questions Claude Code asked and the options it
    /// offered for each, masked, saying which the user picked and what
    /// else they wrote; empty for the other kinds, and for an answer whose
    /// line does not record the answers apart from its text. Written as
    /// `questions`, as `AskUserQuestion` names them.
    #[serde(rename = "questions")]
    pub options: Vec<Asked>,
    /// For a plan approved or turned down, the plan, masked: the one the
    /// user approved, as edited when they edited it, or the one they
    /// turned down; empty, written as `null`, for the other kinds.
    #[serde(serialize_with = "null_if_empty")]
    pub plan: String,
    /// For a plan, whether the user approved it; `None`, written as
    /// `null`, for the other kinds.
    pub approved: Option<bool>,
    /// For a shell command, what it wrote, masked: its standard output,
    /// then its standard error; empty for the other kinds, and when Claude
    /// Code recorded nothing it wrote. Written as `bash_output`, apart from
    /// the `output` tokens of `usage`.
    #[serde(rename = "bash_output", serialize_with = "null_if_empty")]
    pub output: String,
    /// The permission mode the line was written in, such as `plan` or
    /// `auto`, or empty, written as `null`, when the line does not say, as
    /// for slash commands.
    #[serde(serialize_with = "null_if_empty")]
    pub permission_mode: String,
    /// Whether the user sent another prompt in its place later in the
    /// file: one that follows the same line, as when they press Esc and
    /// edit the prompt, or interrupt the reply and send it again.
    pub superseded: bool,
    /// Whether masking changed the text, the options or the plan.
    pub redacted: bool,
    /// Where the line is.
    pub source: Source,
    /// What the search made of the record.
    #[serde(flatten)]
    pub search: Search,
    /// What masking the kind's own fields counted, for `--mask-report`;
    /// not written.
    #[serde(skip)]
    pub masked: Counts,
    /// The ID of the line the prompt follows, for `superseded`; empty for
    /// a comment on a turned-down call, which no prompt replaces; not
    /// written.
    #[serde(skip)]
    pub parent_uuid: String,
    /// The first line of the last reply before the prompt, masked, which
    /// the digest shows so a short prompt reads in context; empty when no
    /// reply came between it and the prompt before, and for what does not
    /// read the replies; not written.
    #[serde(skip)]
    pub after: String,
    /// Whether the text is what the user typed when they turned down the
    /// call the prompt answers, rather than what Claude Code wrote of
    /// their answer; not written.
    #[serde(skip)]
    pub commented: bool,
    /// Whether the prompt is plain text whose turn has no reply in the
    /// whole file, whatever the filters keep, as when it was interrupted;
    /// not written.
    #[serde(skip)]
    pub unanswered: bool,
}

/// What the Markdown writers need of every kind of record.
pub trait Record {
    /// The shared keys.
    fn head(&self) -> &Head;
    /// What masking the record counted, its shared keys included.
    fn masked(&self) -> Counts {
        let mut all = self.head().masked.clone();
        all.merge(self.own_masked());
        all
    }
    /// Whether `--grep` matched the record, rather than `--around-records`
    /// or `--around-turns` adding it as context.
    fn matched(&self) -> bool {
        self.search().matched
    }
    /// What masking the record's own fields counted.
    fn own_masked(&self) -> &Counts;
    /// What the search made of the record.
    fn search(&self) -> &Search;
    /// Where the line is.
    fn source(&self) -> &Source;
    /// How the sub-agent was started, for a kind that says.
    fn spawned(&self) -> Option<&Spawned>;
    /// The sub-agent file name, or empty for the session itself.
    fn subagent(&self) -> &str;
}

/// The assistant's text: a `reply` of `ccdig records`; or its thinking, a
/// `thinking`, whose keys are the same.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Reply {
    /// The shared keys.
    #[serde(flatten)]
    pub head: Head,
    /// The text or thinking block, masked.
    pub text: String,
    /// Whether it is the last reply of its turn in the file, which only
    /// the whole file tells, whatever the filters keep: what a turn came
    /// to, after the replies on the way. `None`, written as `null`, for a
    /// thinking block, which is never the last reply.
    #[serde(rename = "final")]
    pub is_final: Option<bool>,
    /// What the response it is part of answers: `prompt`, what the user
    /// typed, or `notification`, what Claude Code told the model, as when
    /// a task in the background ended; `None`, written as `null`, before
    /// either, as in a sub-agent's transcript.
    #[serde(rename = "reply_to")]
    pub answers: Option<&'static str>,
    /// The model that wrote it.
    pub model: String,
    /// The skill running at the time, or empty, written as `null`.
    #[serde(serialize_with = "null_if_empty")]
    pub skill: String,
    /// The sub-agent file name, or empty, written as `null`, for the
    /// session itself.
    #[serde(serialize_with = "null_if_empty")]
    pub subagent: String,
    /// How the sub-agent was started.
    #[serde(flatten)]
    pub spawned: Spawned,
    /// The tokens of the response, on the first record of the response in
    /// the file; `null` on the others and when the line has none.
    pub usage: Option<Usage>,
    /// Whether masking changed the text or the sub-agent's description.
    pub redacted: bool,
    /// Where the line is.
    pub source: Source,
    /// What the search made of the record.
    #[serde(flatten)]
    pub search: Search,
    /// What masking the kind's own fields counted, for `--mask-report`;
    /// not written.
    #[serde(skip)]
    pub masked: Counts,
    /// How many prompts and notifications the transcript file has up to
    /// the line, which tells the responses apart for `final`; not written.
    #[serde(skip)]
    pub response: usize,
}

/// One session with at least one selected prompt: a line of
/// `ccdig sessions`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Session {
    /// Always `AGENT`.
    pub agent: &'static str,
    /// The session ID, written as `session`, the name `--session` uses.
    #[serde(rename = "session")]
    pub id: String,
    /// The session's last title, masked, as its records' `session_title`
    /// says it, or empty, written as `null`.
    #[serde(rename = "session_title", serialize_with = "null_if_empty")]
    pub last_title: String,
    /// Every title the session had, masked, each once each time it
    /// changed, in order; empty when it had none.
    #[serde(rename = "session_titles")]
    pub titles: Vec<String>,
    /// The project directory's name.
    pub project: String,
    /// The name without the home directory, as a record's
    /// `project_name`.
    pub project_name: String,
    /// The working directory of the first prompt, or empty, written as
    /// `null`.
    #[serde(serialize_with = "null_if_empty")]
    pub cwd: String,
    /// The git branch of the first prompt, written as `branch`, the name
    /// `--branch` uses, or empty, written as `null`.
    #[serde(rename = "branch", serialize_with = "null_if_empty")]
    pub git_branch: String,
    /// Every git branch the session's lines were on, masked as `branch`
    /// is, each once in the order it first appears; empty when they say
    /// none.
    pub branches: Vec<String>,
    /// The transcript file.
    pub file: String,
    /// The file's modification time, for tools that assign sessions to
    /// weeks by it.
    #[serde(rename = "modified_at")]
    pub mtime: Stamp,
    /// The first prompt's time.
    pub started_at: Stamp,
    /// The time of the session's last prompt, reply, tool call, or tool
    /// result in the range, whether the filters kept it or not.
    pub ended_at: Stamp,
    /// How many prompts were selected.
    pub prompt_count: usize,
    /// The first selected prompt, masked, on one line, each paste folded
    /// into a count of what was pasted unless `--keep-pastes`, and cut to
    /// `FIRST_MATCH_CHARS` characters, so a session without a title can be
    /// told apart.
    pub first_prompt: String,
    /// With `--grep` or `--igrep`, how many of the session's records of
    /// each type `--type` picks they matched, 0 included; `null`
    /// otherwise.
    pub match_counts: Option<MatchCounts>,
    /// With `--grep` or `--igrep`, the first of those records in the
    /// session; `null` otherwise.
    pub first_match: Option<FirstMatch>,
    /// With `--grep` or `--igrep`, the `ccdig records` command that lists
    /// the records of the turn of `first_match`; `null` otherwise.
    #[serde(rename = "read_match_command")]
    pub read_match: Option<String>,
    /// The tokens of the session's responses in the range, each response
    /// once.
    pub usage: Usage,
    /// The models that wrote the responses `usage` counts, masked as a
    /// record's `model` is, each once in the order it first wrote one,
    /// without the replies Claude Code wrote itself.
    pub models: Vec<String>,
    /// The commits its Bash calls, and with `--subagents` its sub-agents'
    /// calls, made in the range, in the order they were made, each as the
    /// call's result says it.
    pub commits: Vec<Commit>,
    /// The shell command that resumes the session in the directory its
    /// transcript starts in, or `null` when it cannot be built;
    /// `resume_unavailable` says why.
    #[serde(rename = "resume_command")]
    pub resume: Option<String>,
    /// Why `resume_command` is `null`, or `null` when it is not.
    pub resume_unavailable: Option<&'static str>,
    /// What masking these keys counted, for `--mask-report`; not written.
    #[serde(skip)]
    pub masked: Counts,
}

/// A commit a session made, as `git commit` printed it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Commit {
    /// The short hash.
    pub hash: String,
    /// The subject, masked.
    pub subject: String,
}

/// How many records of each type a search matched in a session, each type
/// it read in the order the count of `records` lists them, as a JSON
/// object such as `{"prompt": 4, "reply": 8}`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MatchCounts(pub Vec<(&'static str, usize)>);

impl MatchCounts {
    /// How many there are of each type that has some, when more than one
    /// does; empty otherwise, as the total says it all.
    pub fn breakdown(&self) -> Vec<(&'static str, usize)> {
        let some: Vec<(&'static str, usize)> = self
            .0
            .iter()
            .copied()
            .filter(|&(_, count)| count > 0)
            .collect();
        if some.len() > 1 { some } else { Vec::new() }
    }

    /// The count of each of `types`, 0 when none of `kinds` is of it, in
    /// their order, then of each type in `kinds` that `types` does not
    /// name.
    pub fn of<I>(types: &[&'static str], kinds: I) -> Self
    where
        I: IntoIterator<Item = &'static str>,
    {
        let mut counts: Vec<(&'static str, usize)> = types.iter().map(|&kind| (kind, 0)).collect();
        for kind in kinds {
            if let Some(slot) = counts.iter_mut().find(|slot| slot.0 == kind) {
                slot.1 = slot.1.saturating_add(1);
            } else {
                counts.push((kind, 1));
            }
        }
        Self(counts)
    }

    /// How many matches there are of `kind`, 0 when none.
    pub fn of_kind(&self, kind: &str) -> usize {
        self.0
            .iter()
            .find(|&&(name, _)| name == kind)
            .map_or(0, |&(_, count)| count)
    }

    /// How many matches there are, of every type.
    pub fn total(&self) -> usize {
        self.0.iter().map(|&(_, count)| count).sum()
    }
}

impl Serialize for MatchCounts {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for &(kind, count) in &self.0 {
            map.serialize_entry(kind, &count)?;
        }
        map.end()
    }
}

/// The first record a search matched in a session, so a session can be
/// judged without reading its records.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct FirstMatch {
    /// Its type, as `--type` names it.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// When it was written.
    pub timestamp: Stamp,
    /// The turn of its transcript file it is in, as `records --turn`
    /// takes it: 0 in a sub-agent's transcript.
    pub turn: usize,
    /// The 1-based number of the line a pattern matched in its text, or
    /// `null` when the match spans lines.
    pub line: Option<usize>,
    /// That line, or the whole text when no single line matched, masked,
    /// on one line and cut to `FIRST_MATCH_CHARS` characters.
    pub text: String,
    /// Where in `text` the patterns without a leading `!` matched, as
    /// `[start, end]` in code points from 0, the end left out, in order and
    /// apart, none past the cut.
    pub spans: Vec<[usize; 2]>,
}

/// The records that share the values of the `--by` keys: a line of
/// `ccdig stats`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Group {
    /// The `--by` keys and their values, in the order `--by` names them,
    /// `null` for records without the key; with `--by session`, then the
    /// session's `session_title`, `project`, and `file`.
    #[serde(flatten)]
    pub keys: Map<String, Value>,
    /// How many records: with `--type thinking`, the thinking blocks with
    /// text alone.
    pub count: usize,
    /// With `--type thinking`, how many thinking blocks kept no text, which
    /// neither `count` nor `chars` counts; `null` otherwise.
    #[serde(rename = "empty_thinking_count")]
    pub empty: Option<usize>,
    /// How many characters of text the records have, masked: a tool call's
    /// input as compact JSON, and the text of the other kinds.
    pub chars: usize,
    /// How many sessions the records are in: 1 with `--by session`.
    #[serde(rename = "session_count")]
    pub sessions: Option<usize>,
    /// How many ISO 8601 weeks the records are in, in the output's zone:
    /// 1 with `--by week` or `--by day`; `None` only when `--fields` leaves
    /// it out, so the weeks are not counted.
    #[serde(rename = "week_count")]
    pub weeks: Option<usize>,
    /// The time of the first record, or `None`, written as `null`, without
    /// records.
    #[serde(rename = "first_at")]
    pub first: Option<Stamp>,
    /// The time of the last record, or `None`, written as `null`, without
    /// records.
    #[serde(rename = "last_at")]
    pub last: Option<Stamp>,
    /// The tokens of the responses the records carry, each response once;
    /// `null` when none carries any, and with a `--by` key that splits a
    /// response, such as `tool`, and when no type picked carries tokens:
    /// none of reply, call, and thinking.
    pub usage: GroupUsage,
    /// How long the calls took to their results, in milliseconds; `null`
    /// when no call got one, and when calls are not picked.
    #[serde(rename = "call_durations_ms")]
    pub duration_ms: GroupDurations,
}

/// How long some calls took to their results, in milliseconds, with
/// nearest-rank percentiles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Durations {
    /// How many calls got a result.
    pub count: usize,
    /// The median.
    pub median: u64,
    /// The 90th percentile.
    pub p90: u64,
    /// The 95th percentile.
    pub p95: u64,
    /// The longest.
    pub max: u64,
}

/// What a line of `stats` writes under `call_durations_ms`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum GroupDurations {
    /// `null`: no call of the group got a result.
    Null,
    /// `null` too: calls are not picked.
    #[default]
    Omitted,
    /// How long the calls took.
    Spread(Durations),
}

/// The tokens a line of `stats` writes under `usage`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum GroupUsage {
    /// `null`: no record carries tokens, or a `--by` key splits a
    /// response.
    Null,
    /// `null` too: no type picked carries tokens.
    #[default]
    Omitted,
    /// The tokens, each response once.
    Tokens(Usage),
}

/// The summary Claude Code writes when it compacts the context: a
/// `summary` of `ccdig records`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Summary {
    /// The shared keys.
    #[serde(flatten)]
    pub head: Head,
    /// The summary, trimmed and masked.
    pub text: String,
    /// Whether masking changed the text.
    pub redacted: bool,
    /// Where the line is.
    pub source: Source,
    /// What the search made of the record.
    #[serde(flatten)]
    pub search: Search,
    /// What masking the kind's own fields counted, for `--mask-report`;
    /// not written.
    #[serde(skip)]
    pub masked: Counts,
}

/// Where a record's line is.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Source {
    /// The block's index in the line, as one line can hold several records;
    /// left out of the JSON, which tells the records of a line apart by
    /// their type and text.
    #[serde(skip)]
    pub block: usize,
    /// The transcript file.
    pub file: String,
    /// The 1-based line number.
    pub line: usize,
    /// The line's ID, or empty, written as `null`.
    #[serde(serialize_with = "null_if_empty")]
    pub uuid: String,
}

/// How the sub-agent a record comes from was started, from the
/// `.meta.json` next to its transcript; empty for the session itself, and
/// when that file is missing or does not say.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Spawned {
    /// The kind of sub-agent, such as `Explore`.
    #[serde(serialize_with = "null_if_empty")]
    pub subagent_type: String,
    /// What the caller wrote the sub-agent was for, masked.
    #[serde(serialize_with = "null_if_empty")]
    pub subagent_description: String,
    /// The `tool_use_id` of the call that started the sub-agent, in its
    /// session's transcript or in another sub-agent's.
    #[serde(serialize_with = "null_if_empty")]
    pub parent_tool_use_id: String,
}

/// A tool call: a `call` of `ccdig records`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct ToolCall {
    /// The shared keys.
    #[serde(flatten)]
    pub head: Head,
    /// The tool's name.
    pub tool: String,
    /// The arguments, with every string in them masked.
    pub input: Value,
    /// For `ExitPlanMode`: `true` when Claude Code wrote the input without
    /// the plan, and no plan file written before the call in the
    /// transcript holds it, and `false` when the input has the plan;
    /// `None`, written as `null`, for the other tools.
    pub plan_missing: Option<bool>,
    /// For `ExitPlanMode`: where the plan in `input` comes from, `input`
    /// when Claude Code wrote it there, or `file` when it was taken from
    /// the plan file written before the call; `None`, written as `null`,
    /// when the plan is missing, and for the other tools.
    pub plan_source: Option<&'static str>,
    /// The call's ID, which its result refers to.
    pub tool_use_id: String,
    /// What the call came to, as its result in the same file says, masked;
    /// `null` when the file has no result for it, as when it was
    /// interrupted.
    pub result: Option<Outcome>,
    /// When the result was written, in the output's zone; `null` without
    /// one.
    #[serde(rename = "result_at")]
    pub result_timestamp: Option<Stamp>,
    /// How many milliseconds after the call its result was written: for a
    /// question, how long the user took to answer; `null` without one, or
    /// when its time is before the call's.
    pub duration_ms: Option<u64>,
    /// The skill running at the time, or empty, written as `null`.
    #[serde(serialize_with = "null_if_empty")]
    pub skill: String,
    /// The sub-agent file name, or empty, written as `null`, for the
    /// session itself.
    #[serde(serialize_with = "null_if_empty")]
    pub subagent: String,
    /// How the sub-agent was started.
    #[serde(flatten)]
    pub spawned: Spawned,
    /// The tokens of the response, as for a reply.
    pub usage: Option<Usage>,
    /// Whether masking changed the input, the result's text, or the
    /// sub-agent's description.
    pub redacted: bool,
    /// Where the line is.
    pub source: Source,
    /// What the search made of the record.
    #[serde(flatten)]
    pub search: Search,
    /// The model that made the call, for `stats --by model`; not written.
    #[serde(skip)]
    pub model: String,
    /// What the call changed, from its input before masking, for
    /// `--touched`; not written.
    #[serde(skip)]
    pub touched: Touch,
    /// What masking the kind's own fields counted, for `--mask-report`;
    /// not written.
    #[serde(skip)]
    pub masked: Counts,
}

/// What a tool call changed, or the shell command that may have, for
/// `--touched`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Touch {
    /// A shell command, whose words may name the paths it changed.
    Command(String),
    /// The call changed nothing `--touched` can tell, as a read.
    #[default]
    Nothing,
    /// The file an edit or a write changed.
    Path(String),
}

/// What a tool call came to: the `result` of a `call`, so a call can be
/// read without asking for the results too.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct Outcome {
    /// Whether the tool reported a failure, written as `status`, `error`
    /// or `ok`, the values `--status` takes.
    #[serde(rename = "status", serialize_with = "status")]
    pub is_error: bool,
    /// Why the call did not run, as for a result; empty, written as
    /// `null`, when it ran.
    #[serde(serialize_with = "null_if_empty")]
    pub denial: String,
    /// The output text.
    pub text: String,
}

/// A tool's output, with the call it answers: a `result` of
/// `ccdig records`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "the JSON keys follow the declaration order"
)]
pub struct ToolResult {
    /// The shared keys.
    #[serde(flatten)]
    pub head: Head,
    /// The calling tool's name, or empty, written as `null`, when the call
    /// was not found.
    #[serde(serialize_with = "null_if_empty")]
    pub tool: String,
    /// The call's arguments, masked, or `null` when the call was not found.
    pub input: Value,
    /// The call this answers.
    pub tool_use_id: String,
    /// Whether the tool reported a failure, written as `status`, `error`
    /// or `ok`, the values `--status` takes.
    #[serde(rename = "status", serialize_with = "status")]
    pub is_error: bool,
    /// Claude Code's name for why the call did not run, such as
    /// `user-rejected` or `permission-rule`; empty, written as `null`,
    /// when it ran.
    #[serde(serialize_with = "null_if_empty")]
    pub denial: String,
    /// The output text, masked.
    pub text: String,
    /// The sub-agent file name, or empty, written as `null`, for the
    /// session itself.
    #[serde(serialize_with = "null_if_empty")]
    pub subagent: String,
    /// How the sub-agent was started.
    #[serde(flatten)]
    pub spawned: Spawned,
    /// Whether masking changed the text, the input, or the sub-agent's
    /// description.
    pub redacted: bool,
    /// Where the line is.
    pub source: Source,
    /// What the search made of the record.
    #[serde(flatten)]
    pub search: Search,
    /// The skill running when the call was made, for `--skill`; not
    /// written.
    #[serde(skip)]
    pub skill: String,
    /// What the call changed, from its input before masking, for
    /// `--touched`; not written.
    #[serde(skip)]
    pub touched: Touch,
    /// What masking the kind's own fields counted, for `--mask-report`;
    /// not written.
    #[serde(skip)]
    pub masked: Counts,
}

/// One line of `ccdig records`: a prompt, a reply, a tool call, a tool
/// result, a summary, or the assistant's thinking, written with a `type`
/// key naming which.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Turn {
    /// A tool call.
    Call(ToolCall),
    /// A prompt a person typed.
    Prompt(Prompt),
    /// A text block of the assistant.
    Reply(Reply),
    /// A tool result.
    Result(ToolResult),
    /// A compaction summary.
    Summary(Summary),
    /// A thinking block of the assistant.
    Thinking(Reply),
}

impl Group {
    /// Whether the lines whose keys before `count` are `columns` count
    /// the sessions, and a table shows them: not with `session`, where
    /// `session_count` is always 1.
    pub fn writes_sessions(columns: &[&str]) -> bool {
        !columns.contains(&"session")
    }

    /// Whether the lines whose keys before `count` are `columns` count
    /// the weeks, and a table shows them: not with `week` or `day`, where
    /// `week_count` is always 1.
    pub fn writes_weeks(columns: &[&str]) -> bool {
        !columns.contains(&"week") && !columns.contains(&"day")
    }
}

impl GroupDurations {
    /// How long the calls took, `None` unless the line writes it.
    pub const fn spread(self) -> Option<Durations> {
        match self {
            Self::Spread(durations) => Some(durations),
            Self::Null | Self::Omitted => None,
        }
    }
}

impl GroupUsage {
    /// The tokens, `None` unless the line writes some.
    pub const fn tokens(self) -> Option<Usage> {
        match self {
            Self::Tokens(tokens) => Some(tokens),
            Self::Null | Self::Omitted => None,
        }
    }
}

impl Kind {
    /// Every kind, in the order `--kind` lists them.
    pub const ALL: [Self; 6] = [
        Self::Text,
        Self::Slash,
        Self::Bash,
        Self::Rejection,
        Self::Answer,
        Self::Plan,
    ];

    /// The name the `kind` key writes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Answer => "answer",
            Self::Bash => "bash",
            Self::Plan => "plan",
            Self::Rejection => "rejection",
            Self::Slash => "slash",
            Self::Text => "text",
        }
    }
}

impl Record for Prompt {
    fn head(&self) -> &Head {
        &self.head
    }

    fn own_masked(&self) -> &Counts {
        &self.masked
    }

    fn search(&self) -> &Search {
        &self.search
    }

    fn source(&self) -> &Source {
        &self.source
    }

    fn spawned(&self) -> Option<&Spawned> {
        None
    }

    fn subagent(&self) -> &'static str {
        ""
    }
}

impl Record for Reply {
    fn head(&self) -> &Head {
        &self.head
    }

    fn own_masked(&self) -> &Counts {
        &self.masked
    }

    fn search(&self) -> &Search {
        &self.search
    }

    fn source(&self) -> &Source {
        &self.source
    }

    fn spawned(&self) -> Option<&Spawned> {
        Some(&self.spawned)
    }

    fn subagent(&self) -> &str {
        &self.subagent
    }
}

impl Record for Summary {
    fn head(&self) -> &Head {
        &self.head
    }

    fn own_masked(&self) -> &Counts {
        &self.masked
    }

    fn search(&self) -> &Search {
        &self.search
    }

    fn source(&self) -> &Source {
        &self.source
    }

    fn spawned(&self) -> Option<&Spawned> {
        None
    }

    fn subagent(&self) -> &'static str {
        ""
    }
}

impl Record for ToolCall {
    fn head(&self) -> &Head {
        &self.head
    }

    fn own_masked(&self) -> &Counts {
        &self.masked
    }

    fn search(&self) -> &Search {
        &self.search
    }

    fn source(&self) -> &Source {
        &self.source
    }

    fn spawned(&self) -> Option<&Spawned> {
        Some(&self.spawned)
    }

    fn subagent(&self) -> &str {
        &self.subagent
    }
}

impl Record for ToolResult {
    fn head(&self) -> &Head {
        &self.head
    }

    fn own_masked(&self) -> &Counts {
        &self.masked
    }

    fn search(&self) -> &Search {
        &self.search
    }

    fn source(&self) -> &Source {
        &self.source
    }

    fn spawned(&self) -> Option<&Spawned> {
        Some(&self.spawned)
    }

    fn subagent(&self) -> &str {
        &self.subagent
    }
}

impl Default for Search {
    /// A record the search matched, with no lines listed.
    fn default() -> Self {
        Self {
            hits: Vec::new(),
            matched: true,
            matches: Vec::new(),
        }
    }
}

impl Prompt {
    /// Leaves out the previews of the options a question offered: from the
    /// text of an answer, and from its options, keeping their labels.
    pub fn drop_previews(&mut self) {
        if self.kind == Kind::Answer
            && let Cow::Owned(text) = without_previews(&self.text)
        {
            self.text = text;
        }
        for asked in &mut self.options {
            for choice in &mut asked.choices {
                choice.preview.clear();
            }
        }
    }
}

/// Counts the characters of the UTF-8 written to it, to measure JSON
/// without keeping it.
struct CharCount(usize);

impl io::Write for CharCount {
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // Each character has one byte that does not continue another.
        let starts = buf.iter().filter(|byte| **byte & 0xC0 != 0x80).count();
        self.0 = self.0.saturating_add(starts);
        Ok(buf.len())
    }
}

impl Turn {
    /// Whether the record is a tool call that carries its result.
    pub const fn carries_result(&self) -> bool {
        matches!(*self, Self::Call(ref call) if call.result.is_some())
    }

    /// How many characters of text the record has: a tool call's input as
    /// compact JSON, the text of the other kinds.
    pub fn chars(&self) -> usize {
        match *self {
            Self::Call(ref call) => {
                let mut counted = CharCount(0);
                match serde_json::to_writer(&mut counted, &call.input) {
                    Ok(()) => counted.0,
                    // Writing to `CharCount` does not fail; count the string
                    // the slow way if it ever does.
                    Err(_) => call.input.to_string().chars().count(),
                }
            }
            Self::Prompt(ref prompt) => prompt.text.chars().count(),
            Self::Reply(ref reply) | Self::Thinking(ref reply) => reply.text.chars().count(),
            Self::Result(ref result) => result.text.chars().count(),
            Self::Summary(ref summary) => summary.text.chars().count(),
        }
    }

    /// How many characters of text the record shows: `chars`, and for a
    /// call, the text of the result it carries when `results`, as when
    /// `--fields` keeps `result`.
    pub fn chars_shown(&self, results: bool) -> usize {
        let carried = match *self {
            Self::Call(ref call) if results => call
                .result
                .as_ref()
                .map_or(0, |outcome| outcome.text.chars().count()),
            Self::Call(_)
            | Self::Prompt(_)
            | Self::Reply(_)
            | Self::Result(_)
            | Self::Summary(_)
            | Self::Thinking(_) => 0,
        };
        self.chars().saturating_add(carried)
    }

    /// Cuts the record's texts, and the lines `matches` lists of them, to
    /// what `cuts` keeps: a prompt's and its plan, a reply's, a summary's,
    /// or a thinking block's to `message`, and a tool's input and output,
    /// and what a shell command wrote, to
    /// `tool`, with the notes of each cut in `lang`. Returns whether it
    /// cut a prompt's plan.
    pub fn cut(&mut self, cuts: Cuts, lang: Lang) -> bool {
        if cuts.without_previews {
            self.drop_previews();
        }
        let mut plan_cut = false;
        if let Self::Prompt(ref mut prompt) = *self {
            if let Some(span) = cuts.message
                && !prompt.plan.is_empty()
            {
                let kept = cut_span(&prompt.plan, span, lang);
                plan_cut = kept != prompt.plan;
                prompt.plan = kept;
            }
            if let Some(span) = cuts.tool {
                prompt.output = cut_span(&prompt.output, span, lang);
            }
        }
        let (given, own_text, own_input, search) = match *self {
            Self::Prompt(ref mut prompt) => (
                cuts.message,
                Some(&mut prompt.text),
                None,
                &mut prompt.search,
            ),
            Self::Reply(ref mut reply) | Self::Thinking(ref mut reply) => {
                (cuts.message, Some(&mut reply.text), None, &mut reply.search)
            }
            Self::Summary(ref mut summary) => (
                cuts.message,
                Some(&mut summary.text),
                None,
                &mut summary.search,
            ),
            Self::Call(ref mut call) => (
                cuts.tool,
                call.result.as_mut().map(|result| &mut result.text),
                Some(&mut call.input),
                &mut call.search,
            ),
            Self::Result(ref mut result) => (
                cuts.tool,
                Some(&mut result.text),
                Some(&mut result.input),
                &mut result.search,
            ),
        };
        let Some(span) = given else {
            return plan_cut;
        };
        if let Some(text) = own_text {
            *text = cut_span(text, span, lang);
        }
        if let Some(input) = own_input {
            cut_strings(input, span, lang);
        }
        // A matched line is shown for where it is, so it keeps its start.
        for line in &mut search.matches {
            line.text = cut_text(&line.text, span.take, lang);
            line.spans = cut_spans(&line.spans, span.take);
        }
        plan_cut
    }

    /// Leaves out the previews of the options a question offered: from an
    /// answer and its options, and from the input and the result of an
    /// `AskUserQuestion` call, keeping the labels and the notes.
    fn drop_previews(&mut self) {
        let (input, text) = match *self {
            Self::Prompt(ref mut prompt) => {
                prompt.drop_previews();
                return;
            }
            Self::Call(ref mut call) if call.tool == ASK => (
                &mut call.input,
                call.result.as_mut().map(|result| &mut result.text),
            ),
            Self::Result(ref mut result) if result.tool == ASK => {
                (&mut result.input, Some(&mut result.text))
            }
            Self::Call(_)
            | Self::Reply(_)
            | Self::Result(_)
            | Self::Summary(_)
            | Self::Thinking(_) => {
                return;
            }
        };
        if let Some(questions) = input.get_mut("questions").and_then(Value::as_array_mut) {
            for question in questions {
                if let Some(options) = question.get_mut("options").and_then(Value::as_array_mut) {
                    for option in options.iter_mut().filter_map(Value::as_object_mut) {
                        option.remove("preview");
                    }
                }
            }
        }
        if let Some(said) = text
            && let Cow::Owned(kept) = without_previews(said)
        {
            *said = kept;
        }
    }

    /// The record inside.
    fn inner(&self) -> &dyn Record {
        match *self {
            Self::Prompt(ref prompt) => prompt,
            Self::Reply(ref reply) | Self::Thinking(ref reply) => reply,
            Self::Call(ref call) => call,
            Self::Result(ref result) => result,
            Self::Summary(ref summary) => summary,
        }
    }

    /// The model that wrote the record, or empty for a record no model
    /// wrote: a prompt, a result, a summary, or a reply Claude Code wrote
    /// itself, as when a request failed.
    pub fn model(&self) -> &str {
        let model = match *self {
            Self::Reply(ref reply) | Self::Thinking(ref reply) => &reply.model,
            Self::Call(ref call) => &call.model,
            Self::Prompt(_) | Self::Result(_) | Self::Summary(_) => "",
        };
        if model == HARNESS_MODEL { "" } else { model }
    }

    /// The tool's output the record carries: a result's text, or the one
    /// a call carries; `None` for any other record, and for a call without
    /// a result.
    pub fn tool_output_mut(&mut self) -> Option<&mut String> {
        match *self {
            Self::Result(ref mut result) => Some(&mut result.text),
            Self::Call(ref mut call) => call.result.as_mut().map(|result| &mut result.text),
            Self::Prompt(_) | Self::Reply(_) | Self::Summary(_) | Self::Thinking(_) => None,
        }
    }

    /// The name the `type` key writes.
    pub const fn type_name(&self) -> &'static str {
        match *self {
            Self::Call(_) => "call",
            Self::Prompt(_) => "prompt",
            Self::Reply(_) => "reply",
            Self::Result(_) => "result",
            Self::Summary(_) => "summary",
            Self::Thinking(_) => "thinking",
        }
    }
}

impl<T> Record for &T
where
    T: Record,
{
    fn head(&self) -> &Head {
        (**self).head()
    }

    fn own_masked(&self) -> &Counts {
        (**self).own_masked()
    }

    fn search(&self) -> &Search {
        (**self).search()
    }

    fn source(&self) -> &Source {
        (**self).source()
    }

    fn spawned(&self) -> Option<&Spawned> {
        (**self).spawned()
    }

    fn subagent(&self) -> &str {
        (**self).subagent()
    }
}

impl Record for Turn {
    fn head(&self) -> &Head {
        self.inner().head()
    }

    fn own_masked(&self) -> &Counts {
        self.inner().own_masked()
    }

    fn search(&self) -> &Search {
        self.inner().search()
    }

    fn source(&self) -> &Source {
        self.inner().source()
    }

    fn spawned(&self) -> Option<&Spawned> {
        self.inner().spawned()
    }

    fn subagent(&self) -> &str {
        self.inner().subagent()
    }
}

/// Keeps of each string in `value` the characters `span` keeps, saying
/// what it left out. A string no longer than `span` keeps, which a cut of
/// that many characters leaves whole, stays whole, so the part of an input
/// a range reads on comes with the short strings that say what it is, such
/// as its file's path. The notes are in `lang`.
fn cut_strings(value: &mut Value, span: Span, lang: Lang) {
    match *value {
        Value::String(ref mut text) => {
            if text.chars().nth(span.take).is_some() {
                *text = cut_span(text, span, lang);
            }
        }
        Value::Array(ref mut items) => {
            for item in items {
                cut_strings(item, span, lang);
            }
        }
        Value::Object(ref mut fields) => {
            for field in fields.values_mut() {
                cut_strings(field, span, lang);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// The answers in `text` without the previews of the options chosen,
/// which can be long and tell less than the answer does.
pub fn without_previews(text: &str) -> Cow<'_, str> {
    if !text.contains(PREVIEW) {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, preview)) = rest.split_once(PREVIEW) {
        out.extend([before, "\""]);
        rest = preview.get(preview_end(preview)..).unwrap_or_default();
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Where the preview at the start of `preview` ends. Nothing marks it, so
/// it is taken to end at the notes the user wrote, or at the first `, "`
/// that starts the next answer: a question on one line up to `"="`. A
/// preview runs over lines, and a question does not.
fn preview_end(preview: &str) -> usize {
    let next = preview.match_indices(NEXT_ANSWER).find_map(|(at, _)| {
        let after = preview.get(at.saturating_add(NEXT_ANSWER.len())..)?;
        let question = after.get(..after.find("\"=\"")?)?;
        (!question.contains('\n')).then_some(at)
    });
    [next, preview.find(NOTES)]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(preview.len())
}

/// Writes `is_error` as the status `--status` takes: `error` or `ok`.
///
/// # Errors
///
/// When `serializer` fails.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
fn status<S>(is_error: &bool, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(if *is_error { "error" } else { "ok" })
}

/// Writes `text` as a string, or as `null` when it is empty: a value the
/// record does not have.
///
/// # Errors
///
/// When `serializer` fails.
fn null_if_empty<S>(text: &str, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    if text.is_empty() {
        serializer.serialize_none()
    } else {
        serializer.serialize_str(text)
    }
}
