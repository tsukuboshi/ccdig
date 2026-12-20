//! What the tables of `sessions` and `stats` show, apart from how a format
//! words and escapes it: which columns `--fields` keeps, in which order,
//! which of them hold numbers, and what each cell holds.

use core::iter;

use serde_json::Value;

use super::json::Fields;
use super::view::count_types;
use super::words::{self, SESSION_COLUMNS};
use crate::record::{Commit, Group, MatchCounts, Session};
use crate::text::Lang;
use crate::when::Stamp;

/// How many characters of a session ID the table shows, as the headings of
/// the records write it, when no other ID in the table starts the same.
const SHORT_ID: usize = 8;

/// A table: its columns, and its rows, each with a cell per column.
pub struct Table<'records> {
    /// The columns, in order.
    pub columns: Vec<Heading>,
    /// The rows, each with a cell per column.
    pub rows: Vec<Vec<Cell<'records>>>,
}

/// A column of a table.
pub struct Heading {
    /// Whether the column holds numbers, aligned right.
    pub number: bool,
    /// The heading, in the language of the table.
    pub text: String,
}

/// What a cell holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cell<'records> {
    /// A value read as written, such as an ID or a path; empty when it is
    /// empty.
    Code(&'records str),
    /// Values read as written, such as model names, in order.
    Codes(&'records [String]),
    /// The commits of a session, each its hash and its subject.
    Commits(&'records [Commit]),
    /// A count.
    Count(usize),
    /// Nothing: a key without a value, or tokens that are `null`.
    Empty,
    /// Text from a transcript with the parts a search matched, as
    /// `[start, end]` code points with the end left out.
    /// The turn it is in comes first unless it is 0.
    Marked(usize, &'records str, &'records [[usize; 2]]),
    /// How many matches a session has, with how many are of each type
    /// after it when more than one type has some.
    Matches(&'records MatchCounts),
    /// Text from a transcript, such as the first prompt.
    Text(&'records str),
    /// A time.
    Time(Stamp),
    /// A session's title, or the words for one without one.
    Title(&'records str),
    /// A session's titles: the first and the last.
    Titles(&'records [String]),
    /// A number of tokens.
    Tokens(u64),
}

/// What the table of `sessions` shows: how many sessions there are, with
/// a search how many matches and of which types, and the table.
pub struct Sessions<'records> {
    /// How many sessions there are.
    pub count: usize,
    /// With a search, how many prompts and replies it matched in all, and
    /// how many of each type.
    pub matches: Option<(usize, Vec<(&'static str, usize)>)>,
    /// The headings of the columns shown that are of the prompts
    /// selected, which `--since`, `--until`, and `--branch` narrow.
    pub narrowed: Vec<&'static str>,
    /// The table.
    pub table: Table<'records>,
}

/// What the table of `stats` shows: how many groups there are, and the
/// table.
pub struct Stats<'records> {
    /// Whether the table shows `chars`, which a note says what it counts.
    pub chars: bool,
    /// How many groups there are.
    pub groups: usize,
    /// The table.
    pub table: Table<'records>,
}

/// The table of `sessions`, one row per record, with how many prompts and replies a search
/// matched in each, and the first of them, when `matches` is set, in the
/// columns whose keys `fields` keeps, headed in `lang`.
pub fn sessions<'records>(
    records: &'records [Session],
    matches: bool,
    fields: &Fields,
    lang: Lang,
) -> Sessions<'records> {
    let counted = matches.then(|| {
        let total: usize = records
            .iter()
            .filter_map(|session| session.match_counts.as_ref())
            .map(MatchCounts::total)
            .sum();
        let types: Vec<&str> = records
            .iter()
            .filter_map(|session| session.match_counts.as_ref())
            .flat_map(|counts| counts.0.iter())
            .flat_map(|&(kind, count)| iter::repeat_n(kind, count))
            .collect();
        (total, count_types(&types))
    });
    let shown: Vec<_> = SESSION_COLUMNS
        .into_iter()
        .filter(|column| {
            // The Title column shows the last title too, and the Project
            // column shows project_name, which names and leaves it out as
            // project does.
            let named = |key: &str| {
                fields.names(key)
                    || (key == "session_titles" && fields.names("session_title"))
                    || (key == "project" && fields.names("project_name"))
            };
            let kept = fields.keeps(column.key)
                && (column.key != "project" || fields.keeps("project_name"));
            (kept || named(column.key))
                && (!column.named || named(column.key))
                && (matches
                    || !matches!(
                        column.key,
                        "match_counts" | "first_match" | "read_match_command"
                    ))
        })
        .collect();
    let lengths = id_lengths(records);
    let rows = records
        .iter()
        .zip(lengths)
        .map(|(session, length)| {
            shown
                .iter()
                .map(|column| match column.key {
                    "started_at" => Cell::Time(session.started_at),
                    "ended_at" => Cell::Time(session.ended_at),
                    // The start of the ID, as the headings of the records
                    // write it, and the project without the home directory:
                    // JSON has them whole.
                    "session" => Cell::Code(session.id.get(..length).unwrap_or(&session.id)),
                    "project" => Cell::Code(&session.project_name),
                    "cwd" => Cell::Code(&session.cwd),
                    "branch" => Cell::Code(&session.git_branch),
                    "prompt_count" => Cell::Count(session.prompt_count),
                    "match_counts" => session
                        .match_counts
                        .as_ref()
                        .map_or(Cell::Count(0), Cell::Matches),
                    "first_match" => session.first_match.as_ref().map_or(Cell::Empty, |found| {
                        Cell::Marked(found.turn, &found.text, &found.spans)
                    }),
                    "read_match_command" => session
                        .read_match
                        .as_deref()
                        .map_or(Cell::Empty, Cell::Code),
                    "commits" => Cell::Commits(&session.commits),
                    "branches" if session.branches.is_empty() => Cell::Empty,
                    "branches" => Cell::Codes(&session.branches),
                    "models" if session.models.is_empty() => Cell::Empty,
                    "models" => Cell::Codes(&session.models),
                    "first_prompt" => Cell::Text(&session.first_prompt),
                    _ => Cell::Titles(&session.titles),
                })
                .collect()
        })
        .collect();
    Sessions {
        count: records.len(),
        matches: counted,
        narrowed: shown
            .iter()
            .filter(|column| {
                matches!(
                    column.key,
                    "started_at" | "cwd" | "branch" | "prompt_count" | "first_prompt"
                )
            })
            .map(|column| column.heading(lang))
            .collect(),
        table: Table {
            columns: shown
                .iter()
                .map(|column| Heading {
                    number: column.number,
                    text: column.heading(lang).to_owned(),
                })
                .collect(),
            rows,
        },
    }
}

/// How many characters of the ID of each of `records` the table shows, in
/// their order: `SHORT_ID`, or more where another ID starts the same, up to
/// the first character they differ in, as git shortens a hash.
fn id_lengths(records: &[Session]) -> Vec<usize> {
    let mut sorted: Vec<(&str, usize)> = records
        .iter()
        .enumerate()
        .map(|(index, session)| (session.id.as_str(), index))
        .collect();
    sorted.sort_unstable();
    let mut lengths = vec![SHORT_ID; records.len()];
    // Sorted, an ID shares the longest start with one next to it. The same
    // ID twice, as one session listed twice, cannot be told apart by more.
    for pair in sorted.windows(2) {
        if let [(first, one), (second, other)] = *pair
            && first != second
        {
            let shared = first
                .bytes()
                .zip(second.bytes())
                .take_while(|&(left, right)| left == right)
                .count();
            for index in [one, other] {
                if let Some(length) = lengths.get_mut(index) {
                    *length = (*length).max(shared.saturating_add(1));
                }
            }
        }
    }
    lengths
}

/// The cells of what the records of `group` spent: its tokens, when
/// `usage` says the table shows them, and how long its calls took, when
/// `durations` does.
fn spent(group: &Group, usage: bool, durations: bool) -> Vec<Cell<'static>> {
    let mut cells = Vec::new();
    if usage {
        cells.extend(group.usage.tokens().map_or([Cell::Empty; 4], |tokens| {
            [
                tokens.input,
                tokens.output,
                tokens.cache_read,
                tokens.cache_creation,
            ]
            .map(Cell::Tokens)
        }));
    }
    if durations {
        cells.extend(
            group
                .duration_ms
                .spread()
                .map_or([Cell::Empty; 4], |spread| {
                    [spread.median, spread.p90, spread.p95, spread.max].map(Cell::Tokens)
                }),
        );
    }
    cells
}

/// The table of `ccdig stats`: a column for each of `columns`, the keys
/// before `count`, then the counts, the times, the tokens, and how long
/// the calls took, each when `fields` keeps its key, `usage` for the
/// tokens and `call_durations_ms` for the times taken, headed in `lang`. A key
/// without a value, and tokens or times taken that are `null`, leave the
/// cell empty; they have no columns when the lines do not write them.
pub fn stats<'records>(
    groups: &'records [Group],
    columns: &[&str],
    fields: &Fields,
    lang: Lang,
) -> Stats<'records> {
    // By session or week, each line counts 1 of them, a column only when
    // `--fields` names it.
    let sessions = Group::writes_sessions(columns) || fields.names("session_count");
    let weeks = Group::writes_weeks(columns) || fields.names("week_count");
    let empty = groups.iter().any(|group| group.empty.is_some());
    // A column `null` on every line tells nothing, so it is left out.
    let usage = groups.iter().any(|group| group.usage.tokens().is_some());
    let durations = groups
        .iter()
        .any(|group| group.duration_ms.spread().is_some());
    let mut names: Vec<&str> = columns.to_vec();
    names.push("count");
    if empty {
        names.push("empty_thinking_count");
    }
    names.push("chars");
    if sessions {
        names.push("session_count");
    }
    if weeks {
        names.push("week_count");
    }
    names.extend(["first_at", "last_at"]);
    if usage {
        names.extend(["input", "output", "cache_read", "cache_creation"]);
    }
    if durations {
        names.extend(["median_ms", "p90_ms", "p95_ms", "max_ms"]);
    }
    let kept: Vec<bool> = names
        .iter()
        .map(|name| {
            fields.keeps(match *name {
                "input" | "output" | "cache_read" | "cache_creation" => "usage",
                "median_ms" | "p90_ms" | "p95_ms" | "max_ms" => "call_durations_ms",
                key => key,
            })
        })
        .collect();
    let keep = |index: usize| kept.get(index).copied().unwrap_or_default();
    let headings = names
        .iter()
        .enumerate()
        .filter(|&(index, _)| keep(index))
        .map(|(_, name)| Heading {
            number: !columns.contains(name) && !matches!(*name, "first_at" | "last_at"),
            text: words::stats_column(lang, name),
        })
        .collect();
    let rows = groups
        .iter()
        .map(|group| {
            let mut cells: Vec<Cell<'records>> = Vec::with_capacity(names.len());
            cells.extend(columns.iter().map(|name| {
                let value = group.keys.get(*name).and_then(Value::as_str);
                if *name == "session_title" {
                    return Cell::Title(value.unwrap_or_default());
                }
                value.map_or(Cell::Empty, Cell::Code)
            }));
            cells.push(Cell::Count(group.count));
            if empty {
                cells.push(Cell::Count(group.empty.unwrap_or_default()));
            }
            cells.push(Cell::Count(group.chars));
            if sessions {
                cells.push(Cell::Count(group.sessions.unwrap_or_default()));
            }
            if weeks {
                cells.push(Cell::Count(group.weeks.unwrap_or_default()));
            }
            cells.extend(
                [group.first, group.last].map(|stamp| stamp.map_or(Cell::Empty, Cell::Time)),
            );
            cells.extend(spent(group, usage, durations));
            cells
                .into_iter()
                .enumerate()
                .filter(|&(index, _)| keep(index))
                .map(|(_, cell)| cell)
                .collect()
        })
        .collect();
    Stats {
        chars: fields.keeps("chars"),
        groups: groups.len(),
        table: Table {
            columns: headings,
            rows,
        },
    }
}
