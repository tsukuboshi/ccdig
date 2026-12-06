//! Grouping records into the lines of `ccdig stats`: the records that
//! share the values of the `--by` keys, counted and added up.

use alloc::collections::BTreeMap;
use core::cmp::Reverse;
use std::collections::HashSet;
use std::io;

use jiff::tz::TimeZone;
use serde_json::Value;

use crate::classify::command;
use crate::failure::Failure;
use crate::record::{Durations, Group, GroupDurations, GroupUsage, Record as _, Turn};
use crate::transcript::entry::Usage;
use crate::when::Stamp;

/// A key `--by` groups records by.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum By {
    /// The git branch.
    Branch,
    /// The head of the command a Bash call ran, such as `git diff`.
    Command,
    /// The day the record was written, in the output's zone.
    Day,
    /// Why a tool call did not run, from its result.
    Denial,
    /// The patterns of `--grep` and `--igrep` without a leading `!` that
    /// matched the record, each a group of its own.
    Grep,
    /// How a prompt was typed.
    Kind,
    /// The model of a reply or a tool call.
    Model,
    /// The month the record was written, in the output's zone.
    Month,
    /// The project directory's name.
    Project,
    /// The session ID.
    Session,
    /// The skill running at the time.
    Skill,
    /// Whether a tool result is `ok` or an `error`, the words `--status`
    /// takes.
    Status,
    /// The sub-agent file name.
    Subagent,
    /// The kind of sub-agent, from its meta file.
    SubagentType,
    /// The tool of a call or a result.
    Tool,
    /// The kind of record: `prompt`, `reply`, `call`, `result`, or
    /// `summary`.
    Type,
    /// The ISO 8601 week the record was written, in the output's zone.
    Week,
}

/// How to group records and which groups to keep.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool turns on one key the lines write, apart from the others"
)]
pub struct Grouping {
    /// The keys, in the order the lines write them; none for one line of
    /// every record.
    pub by: Vec<By>,
    /// Whether the lines write `duration_ms`: when calls are picked.
    pub durations: bool,
    /// Whether the lines write `empty`: with `--type thinking`.
    pub empty: bool,
    /// How many groups to keep after sorting, `None` for all of them.
    pub limit: Option<usize>,
    /// The fewest records a group needs to be kept.
    pub min_count: usize,
    /// The patterns of `--grep` then `--igrep` without a leading `!`, as
    /// typed, which `--by grep` writes for the indices a record's search
    /// holds.
    pub patterns: Vec<String>,
    /// The order of the groups.
    pub sort: Sort,
    /// Whether the lines write `usage`: when a type picked carries tokens,
    /// a reply, a call, or a thinking block.
    pub usage: bool,
    /// Whether `--fields` keeps `weeks`, so the lines count them.
    pub weeks: bool,
}

/// The order of the groups: the most first, or by key.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Sort {
    /// The most tokens read from the cache first.
    CacheRead,
    /// The most characters first.
    Chars,
    /// The most records first.
    #[default]
    Count,
    /// By the values of the keys, in order, `null` last; `--by grep` in
    /// the order its patterns were typed.
    Key,
    /// The most output tokens first.
    Output,
}

impl Sort {
    /// The token count the order sorts by, as `--sort` names it, or `None`
    /// for an order that does not need tokens.
    pub const fn tokens(self) -> Option<&'static str> {
        match self {
            Self::CacheRead => Some("cache_read"),
            Self::Output => Some("output"),
            Self::Chars | Self::Count | Self::Key => None,
        }
    }
}

/// Counts the characters of the UTF-8 written to it, to measure JSON
/// without keeping it.
struct CharCount(usize);

/// The values of a group's keys, in order.
type Key = Vec<Part>;

/// The value of one key of a group, ordered by its fields in turn.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Part {
    /// Whether the value is `null`, so that `null` sorts after every value.
    none: bool,
    /// With `--by grep`, the place of the first pattern with the text
    /// among those typed, so that its groups keep that order; 0 for the
    /// other keys.
    rank: usize,
    /// The value, empty for `null`.
    text: String,
}

/// What one group has added up so far.
struct Tally<'records> {
    /// How many characters.
    chars: usize,
    /// How many records, the thinking blocks without text left out.
    count: usize,
    /// How long each call that got a result took to it, in milliseconds.
    durations: Vec<u64>,
    /// How many thinking blocks without text.
    empty: usize,
    /// The time of the first record.
    first: Stamp,
    /// The time of the last record.
    last: Stamp,
    /// The record whose session `--by session` describes: the first of
    /// the session itself, or the first of a sub-agent when it has none.
    lead: &'records Turn,
    /// The session IDs seen.
    sessions: HashSet<&'records str>,
    /// The tokens the records carry, `None` until one does.
    usage: Option<Usage>,
    /// The ISO 8601 weeks seen, when the line writes `weeks`.
    weeks: HashSet<(i16, i8)>,
}

/// The values of one key for a record.
enum Values {
    /// Several, as `--by grep` gives a record two patterns match.
    Many(Vec<Part>),
    /// One, `null` included.
    One(Part),
}

impl By {
    /// The name `--by` takes and the line writes the value under.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Command => "command",
            Self::Day => "day",
            Self::Denial => "denial",
            Self::Grep => "grep",
            Self::Kind => "kind",
            Self::Model => "model",
            Self::Month => "month",
            Self::Project => "project",
            Self::Session => "session",
            Self::Skill => "skill",
            Self::Status => "status",
            Self::Subagent => "subagent",
            Self::SubagentType => "subagent_type",
            Self::Tool => "tool",
            Self::Type => "type",
            Self::Week => "week",
        }
    }

    /// Whether the key can put the records of one response in different
    /// groups, so a response's tokens belong to none of them: a reply and
    /// the tool calls of one response have different types and tools, and
    /// different patterns can match them.
    pub const fn splits_responses(self) -> bool {
        matches!(
            self,
            Self::Command
                | Self::Denial
                | Self::Grep
                | Self::Kind
                | Self::Status
                | Self::Tool
                | Self::Type
        )
    }

    /// The values of the key for `turn`, `null` when it has none or it is
    /// empty: one, but with `--by grep` one for each of `patterns` that
    /// matched it, the same text once.
    fn values(self, turn: &Turn, zone: &TimeZone, patterns: &[String]) -> Result<Values, Failure> {
        let head = turn.head();
        let text = match self {
            Self::Branch => head.git_branch.clone(),
            Self::Command => match *turn {
                Turn::Call(ref call) if call.tool == "Bash" => call
                    .input
                    .get("command")
                    .and_then(Value::as_str)
                    .and_then(command::head)
                    .unwrap_or_default(),
                Turn::Call(_)
                | Turn::Prompt(_)
                | Turn::Reply(_)
                | Turn::Result(_)
                | Turn::Summary(_)
                | Turn::Thinking(_) => String::new(),
            },
            Self::Day => head.timestamp.date_label(zone)?,
            Self::Denial => match *turn {
                Turn::Result(ref result) => result.denial.clone(),
                Turn::Call(_)
                | Turn::Prompt(_)
                | Turn::Reply(_)
                | Turn::Summary(_)
                | Turn::Thinking(_) => String::new(),
            },
            Self::Grep => return Ok(grep_values(turn, patterns)),
            Self::Kind => match *turn {
                Turn::Prompt(ref prompt) => prompt.kind.name().to_owned(),
                Turn::Call(_)
                | Turn::Reply(_)
                | Turn::Result(_)
                | Turn::Summary(_)
                | Turn::Thinking(_) => String::new(),
            },
            Self::Model => match *turn {
                Turn::Call(ref call) => call.model.clone(),
                Turn::Reply(ref reply) | Turn::Thinking(ref reply) => reply.model.clone(),
                Turn::Prompt(_) | Turn::Result(_) | Turn::Summary(_) => String::new(),
            },
            Self::Month => head.timestamp.month_label(zone)?,
            Self::Project => head.project.clone(),
            Self::Session => head.session_id.clone(),
            Self::Skill => match *turn {
                Turn::Call(ref call) => call.skill.clone(),
                Turn::Reply(ref reply) | Turn::Thinking(ref reply) => reply.skill.clone(),
                Turn::Result(ref result) => result.skill.clone(),
                Turn::Prompt(_) | Turn::Summary(_) => String::new(),
            },
            Self::Status => match *turn {
                Turn::Result(ref result) => if result.is_error { "error" } else { "ok" }.to_owned(),
                Turn::Call(_)
                | Turn::Prompt(_)
                | Turn::Reply(_)
                | Turn::Summary(_)
                | Turn::Thinking(_) => String::new(),
            },
            Self::Subagent => turn.subagent().to_owned(),
            Self::SubagentType => turn
                .spawned()
                .map_or_else(String::new, |spawned| spawned.subagent_type.clone()),
            Self::Tool => match *turn {
                Turn::Call(ref call) => call.tool.clone(),
                Turn::Result(ref result) => result.tool.clone(),
                Turn::Prompt(_) | Turn::Reply(_) | Turn::Summary(_) | Turn::Thinking(_) => {
                    String::new()
                }
            },
            Self::Type => turn.type_name().to_owned(),
            Self::Week => head.timestamp.week_label(zone)?,
        };
        Ok(Values::One(Part::of(text)))
    }
}

impl<'records> Tally<'records> {
    /// The value of `name`, a key `--by session` adds, for the group's
    /// session, `None` when it is empty.
    fn about_session(&self, name: &str) -> Option<String> {
        let head = self.lead.head();
        let text = match name {
            "file" => self.lead.source().file.clone(),
            "project" => head.project.clone(),
            "session_title" => head.session_title.clone(),
            _ => String::new(),
        };
        Some(text).filter(|value| !value.is_empty())
    }

    /// Adds `turn` to the group, and its week in `weeks`, the zone, when
    /// the line writes them.
    fn add(&mut self, turn: &'records Turn, weeks: Option<&TimeZone>) {
        let head = turn.head();
        if let Some(zone) = weeks {
            self.weeks.insert(head.timestamp.week_of(zone));
        }
        if is_empty_thinking(turn) {
            self.empty = self.empty.saturating_add(1);
        } else {
            self.count = self.count.saturating_add(1);
            self.chars = self.chars.saturating_add(chars(turn));
        }
        self.sessions.insert(&head.session_id);
        if head.timestamp.instant() < self.first.instant() {
            self.first = head.timestamp;
        }
        if head.timestamp.instant() > self.last.instant() {
            self.last = head.timestamp;
        }
        if let Some(tokens) = usage(turn) {
            self.usage.get_or_insert_default().add(tokens);
        }
        if let Turn::Call(ref call) = *turn
            && let Some(took) = call.duration_ms
        {
            self.durations.push(took);
        }
        if !self.lead.subagent().is_empty() && turn.subagent().is_empty() {
            self.lead = turn;
        }
    }

    /// The line of the group whose keys have the values in `key`, grouped
    /// as `grouping` says, with the days of its week in `zone`.
    fn group(self, key: Key, grouping: &Grouping, zone: &TimeZone) -> Result<Group, Failure> {
        let by = &grouping.by;
        let names = columns(by);
        let days = if by.contains(&By::Week) {
            Some(self.lead.head().timestamp.week_bounds(zone)?)
        } else {
            None
        };
        let mut values = key
            .into_iter()
            .map(|part| (!part.none).then_some(part.text));
        let keys = names
            .iter()
            .map(|&name| {
                let value = match name {
                    "week_start" => days.as_ref().map(|week| week.0.clone()),
                    "week_end" => days.as_ref().map(|week| week.1.clone()),
                    _ if by.iter().any(|given| given.name() == name) => values.next().flatten(),
                    _ => self.about_session(name),
                };
                (name.to_owned(), value.map_or(Value::Null, Value::String))
            })
            .collect();
        let splits = by.iter().any(|given| given.splits_responses());
        Ok(Group {
            keys,
            count: self.count,
            empty: grouping.empty.then_some(self.empty),
            chars: self.chars,
            sessions: Group::writes_sessions(&names).then_some(self.sessions.len()),
            weeks: (grouping.weeks && Group::writes_weeks(&names)).then_some(self.weeks.len()),
            first: self.first,
            last: self.last,
            usage: match (grouping.usage, splits, self.usage) {
                (false, _, _) => GroupUsage::Omitted,
                (true, false, Some(tokens)) => GroupUsage::Tokens(tokens),
                (true, true, _) | (true, false, None) => GroupUsage::Null,
            },
            duration_ms: if grouping.durations {
                spread(self.durations).map_or(GroupDurations::Null, GroupDurations::Spread)
            } else {
                GroupDurations::Omitted
            },
        })
    }

    /// A group of `turn` alone.
    fn new(turn: &'records Turn) -> Self {
        let at = turn.head().timestamp;
        Self {
            chars: 0,
            count: 0,
            durations: Vec::new(),
            empty: 0,
            first: at,
            last: at,
            lead: turn,
            sessions: HashSet::new(),
            usage: None,
            weeks: HashSet::new(),
        }
    }
}

impl Part {
    /// The value `null`.
    const fn null() -> Self {
        Self {
            none: true,
            rank: 0,
            text: String::new(),
        }
    }

    /// The value of a key other than `--by grep`: `text`, or `null` when
    /// it is empty.
    fn of(text: String) -> Self {
        if text.is_empty() {
            Self::null()
        } else {
            Self {
                none: false,
                rank: 0,
                text,
            }
        }
    }
}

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

/// The keys a line of `--by` names before `count`: the keys themselves,
/// `week` followed by `week_start` and `week_end`, then, with `session`
/// among them, `session_title`, `project` unless it is one of them, and
/// `file`.
pub fn columns(by: &[By]) -> Vec<&'static str> {
    let mut names: Vec<&str> = Vec::new();
    for key in by {
        names.push(key.name());
        if *key == By::Week {
            names.extend(["week_start", "week_end"]);
        }
    }
    if by.contains(&By::Session) {
        names.push("session_title");
        if !by.contains(&By::Project) {
            names.push("project");
        }
        names.push("file");
    }
    names
}

/// Groups `records` by the keys of `grouping`, with the day, the week, and
/// the month in `zone`, and keeps, sorts, and cuts the groups as it says. A
/// record with several values of a key, as `--by grep` gives one, is in a
/// group for each.
///
/// # Errors
///
/// When a time cannot be shown in `zone`.
pub fn tally(
    records: &[Turn],
    grouping: &Grouping,
    zone: &TimeZone,
) -> Result<Vec<Group>, Failure> {
    let mut tallies: BTreeMap<Key, Tally<'_>> = BTreeMap::new();
    let weeks = (grouping.weeks && Group::writes_weeks(&columns(&grouping.by))).then_some(zone);
    for turn in records {
        let mut key: Key = Vec::with_capacity(grouping.by.len());
        // The keys with several values, by their place in `key`, which
        // holds `null` for them until the values are crossed below.
        let mut several: Vec<(usize, Vec<Part>)> = Vec::new();
        for given in &grouping.by {
            match given.values(turn, zone, &grouping.patterns)? {
                Values::Many(parts) => {
                    several.push((key.len(), parts));
                    key.push(Part::null());
                }
                Values::One(part) => key.push(part),
            }
        }
        if several.is_empty() {
            tallies
                .entry(key)
                .or_insert_with(|| Tally::new(turn))
                .add(turn, weeks);
            continue;
        }
        let mut keys = vec![key];
        for (position, parts) in several {
            keys = keys
                .iter()
                .flat_map(|crossed| {
                    parts.iter().map(move |part| {
                        let mut longer = crossed.clone();
                        if let Some(slot) = longer.get_mut(position) {
                            slot.clone_from(part);
                        }
                        longer
                    })
                })
                .collect();
        }
        for crossed in keys {
            tallies
                .entry(crossed)
                .or_insert_with(|| Tally::new(turn))
                .add(turn, weeks);
        }
    }
    let mut groups: Vec<Group> = tallies
        .into_iter()
        // A group of thinking blocks without text alone still has records.
        .filter(|entry| entry.1.count.saturating_add(entry.1.empty) >= grouping.min_count)
        .map(|(key, tally)| tally.group(key, grouping, zone))
        .collect::<Result<_, Failure>>()?;
    // A stable sort, so groups that tie stay in the order of their keys.
    match grouping.sort {
        Sort::CacheRead => {
            groups.sort_by_key(|group| Reverse(tokens(group).cache_read));
        }
        Sort::Chars => groups.sort_by_key(|group| Reverse(group.chars)),
        Sort::Count => groups.sort_by_key(|group| Reverse(group.count)),
        Sort::Key => {}
        Sort::Output => groups.sort_by_key(|group| Reverse(tokens(group).output)),
    }
    if let Some(limit) = grouping.limit {
        groups.truncate(limit);
    }
    Ok(groups)
}

/// How many characters of text `turn` has: a tool call's input as compact
/// JSON, the text of the other kinds.
fn chars(turn: &Turn) -> usize {
    match *turn {
        Turn::Call(ref call) => {
            let mut counted = CharCount(0);
            match serde_json::to_writer(&mut counted, &call.input) {
                Ok(()) => counted.0,
                // Writing to `CharCount` does not fail; count the string
                // the slow way if it ever does.
                Err(_) => call.input.to_string().chars().count(),
            }
        }
        Turn::Prompt(ref prompt) => prompt.text.chars().count(),
        Turn::Reply(ref reply) | Turn::Thinking(ref reply) => reply.text.chars().count(),
        Turn::Result(ref result) => result.text.chars().count(),
        Turn::Summary(ref summary) => summary.text.chars().count(),
    }
}

/// The values of `--by grep` for `turn`: the text of each of `patterns`
/// its search hit, the same text once, or `null` when it hit none.
fn grep_values(turn: &Turn, patterns: &[String]) -> Values {
    let mut first: Option<Part> = None;
    let mut more: Vec<Part> = Vec::new();
    for (index, pattern) in turn
        .search()
        .hits
        .iter()
        .filter_map(|&index| Some(index).zip(patterns.get(index)))
    {
        let rank = patterns
            .iter()
            .position(|typed| typed == pattern)
            .unwrap_or(index);
        if first.iter().chain(&more).any(|part| part.rank == rank) {
            continue;
        }
        let part = Part {
            none: false,
            rank,
            text: pattern.clone(),
        };
        if first.is_none() {
            first = Some(part);
        } else {
            more.push(part);
        }
    }
    match first {
        None => Values::One(Part::null()),
        Some(part) if more.is_empty() => Values::One(part),
        Some(part) => {
            more.push(part);
            Values::Many(more)
        }
    }
}

/// Whether `turn` is a thinking block that kept no text.
const fn is_empty_thinking(turn: &Turn) -> bool {
    matches!(*turn, Turn::Thinking(ref thought) if thought.text.is_empty())
}

/// The tokens of a group, none counting as zero, for sorting.
fn tokens(group: &Group) -> Usage {
    group.usage.tokens().unwrap_or_default()
}

/// The tokens `turn` carries for its response, if it is the record that
/// carries them.
const fn usage(turn: &Turn) -> Option<Usage> {
    match *turn {
        Turn::Call(ref call) => call.usage,
        Turn::Reply(ref reply) | Turn::Thinking(ref reply) => reply.usage,
        Turn::Prompt(_) | Turn::Result(_) | Turn::Summary(_) => None,
    }
}

#[cfg(test)]
mod tests;

/// How long `values`, in milliseconds, took: how many, the median, the
/// 90th and the 95th percentiles by nearest rank, and the longest; `None`
/// for none.
fn spread(mut values: Vec<u64>) -> Option<Durations> {
    values.sort_unstable();
    let count = values.len();
    // The nearest rank of `percent`: the smallest value with at least that
    // share of the values at or below it.
    let rank = |percent: usize| {
        let at = count
            .saturating_mul(percent)
            .div_ceil(100)
            .saturating_sub(1);
        values.get(at).copied()
    };
    Some(Durations {
        count,
        median: rank(50)?,
        p90: rank(90)?,
        p95: rank(95)?,
        max: values.last().copied()?,
    })
}
