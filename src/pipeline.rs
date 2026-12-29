//! The stages each subcommand runs, joined: collect the records, render
//! them, and add up what masking counted. Everything comes in a `Config`,
//! and the output goes back as text for the caller to write.

use core::cmp::Reverse;
use std::collections::HashSet;

use serde::Serialize;

use crate::classify::human::FILTER_VERSION;
use crate::collect::kinds::{Prompts, Records, Types};
use crate::collect::{Around, Corpus, Pick, Select as _, collect};
use crate::config::{Config, Format, MaskReport, OnSkip, SessionSort, Shared, VersionFormat};
use crate::failure::Failure;
use crate::record::{Cuts, Group, MatchCounts, Record, Session, Turn};
use crate::redact::Counts;
use crate::render::digest::digest;
use crate::render::html::{self, Masking};
use crate::render::json::{self, Fields, Run, document, lines, version};
use crate::render::lines::lines as render_lines;
use crate::render::markdown;
use crate::render::{Omitted, chars_shown};
use crate::stats::{Grouping, columns, tally};
use crate::when::Stamp;
use jiff::tz::TimeZone;
use regex::Regex;

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The most characters of a match `--forbid` quotes on stderr.
const MAX_FOUND_CHARS: usize = 80;

/// What a subcommand produced.
pub struct Printed {
    /// The lines for stderr that say what `--forbid` found in the output,
    /// which is then not written; empty when it found nothing.
    pub found: Vec<String>,
    /// The lines for stderr after the output that tell the user something
    /// about the run, such as where else a search matched. Unlike the
    /// warnings, they do not fail a run under `--on-skip fail`.
    pub notes: Vec<String>,
    /// What to do when there are warnings.
    pub on_skip: OnSkip,
    /// What goes to stdout.
    pub out: String,
    /// The `--mask-report` line for stderr.
    pub report: Option<String>,
    /// The warning lines for stderr.
    pub warnings: Vec<String>,
}

/// How many records and sessions `--limit` left out.
#[derive(Clone, Copy, Debug, Default)]
struct LeftOut {
    /// The records.
    records: usize,
    /// The sessions.
    sessions: usize,
}

/// How a subcommand writes its records in the formats a person reads.
struct Writers<H, M> {
    /// The page.
    html: H,
    /// The Markdown.
    markdown: M,
}

/// Runs the subcommand in `config` and returns its output.
///
/// # Errors
///
/// When the root cannot be listed or the output cannot be rendered.
pub fn execute(config: Config) -> Result<Printed, Failure> {
    match config {
        Config::Digest { limits, shared } => {
            let (corpus, _) = gather(&shared, SessionSort::Time, Prompts::with_replies)?;
            printed(
                &shared,
                digest(&corpus.records, &shared.zone, limits, shared.lang)?,
                &texts(&shared, &corpus.records, &Fields::default())?,
                corpus.warnings,
                corpus.records.iter().map(Record::masked),
            )
        }
        Config::Records {
            columns,
            cuts,
            fields,
            format,
            kinds,
            max_chars,
            shared,
        } => records(
            cuts,
            (&fields, &columns),
            format,
            (kinds, max_chars),
            &shared,
        ),
        Config::Sessions {
            fields,
            format,
            shared,
            sort,
        } => sessions(&fields, format, &shared, sort),
        Config::Stats {
            fields,
            format,
            grouping,
            kinds,
            shared,
        } => stats(&fields, format, &grouping, kinds, &shared),
        Config::Version { format } => Ok(Printed {
            found: Vec::new(),
            notes: Vec::new(),
            on_skip: OnSkip::default(),
            out: match format {
                VersionFormat::Json => version(VERSION, FILTER_VERSION)?,
                VersionFormat::Text => format!("ccdig v{VERSION}\n"),
            },
            report: None,
            warnings: Vec::new(),
        }),
    }
}

/// Runs `sessions`: lists the sessions in the order `sort` asks for, and
/// writes the keys `fields` keeps in `format`.
fn sessions(
    fields: &Fields,
    format: Format,
    shared: &Shared,
    sort: SessionSort,
) -> Result<Printed, Failure> {
    let (corpus, left_out) = gather(shared, sort, Prompts::default)?;
    let matches = shared.reading.mentions.is_some();
    let out = write(
        format,
        fields,
        &corpus.sessions,
        &shared.run,
        Writers {
            html: |sessions: &[Session]| {
                let masked = sessions.iter().map(|session| session.masked.clone());
                html::sessions(
                    sessions,
                    &shared.zone,
                    matches,
                    fields,
                    shared.lang,
                    &masking(shared, masked),
                )
            },
            markdown: |sessions: &[Session]| {
                let narrowed: Vec<&str> = [
                    (shared.run.since.is_some(), "--since"),
                    (shared.run.until.is_some(), "--until"),
                    (!shared.query.branches.is_empty(), "--branch"),
                ]
                .into_iter()
                .filter_map(|(given, flag)| given.then_some(flag))
                .collect();
                markdown::sessions(
                    sessions,
                    &shared.zone,
                    (matches, &narrowed),
                    fields,
                    shared.lang,
                )
            },
        },
    )?;
    let mut done = printed(
        shared,
        out,
        &texts(shared, &corpus.sessions, fields)?,
        corpus.warnings,
        corpus.sessions.iter().map(|session| session.masked.clone()),
    )?;
    done.notes.extend(current_found(
        shared,
        matches,
        corpus.sessions.iter().map(|session| session.id.as_str()),
    ));
    done.notes
        .extend(limit_left_out(shared.limit, left_out.sessions, "session"));
    Ok(done)
}

/// The note that a search, when `searched`, found the session ccdig runs
/// in, among the sessions of `listed`, and how to leave it out; `None`
/// when it did not, and outside Claude Code.
fn current_found<'id>(
    shared: &Shared,
    searched: bool,
    mut listed: impl Iterator<Item = &'id str>,
) -> Option<String> {
    let current = shared.current.as_deref()?;
    (searched && listed.any(|id| id == current)).then(|| {
        "ccdig: the session ccdig runs in matches too; leave it out with --session '!current'"
            .to_owned()
    })
}

/// Runs `stats`: counts the records of `kinds` in the groups `grouping`
/// makes, and writes the keys `fields` keeps in `format`.
fn stats(
    fields: &Fields,
    format: Format,
    grouping: &Grouping,
    kinds: Types,
    shared: &Shared,
) -> Result<Printed, Failure> {
    // Turns are numbered only when a filter reads them.
    let numbered = shared.query.final_reply.is_some() || !shared.query.turns.is_empty();
    let (corpus, _) = gather(shared, SessionSort::Time, || {
        Records::counting_empty_thinking(kinds, grouping.durations, numbered)
    })?;
    let groups = tally(&corpus.records, grouping, &shared.zone)?;
    let keys = columns(&grouping.by);
    let out = write(
        format,
        fields,
        &groups,
        &shared.run,
        Writers {
            html: |lines: &[Group]| {
                html::stats(
                    lines,
                    &keys,
                    &shared.zone,
                    fields,
                    shared.lang,
                    &masking(shared, corpus.records.iter().map(Record::masked)),
                )
            },
            markdown: |lines: &[Group]| {
                markdown::stats(lines, &keys, &shared.zone, fields, shared.lang)
            },
        },
    )?;
    printed(
        shared,
        out,
        &texts(shared, &groups, fields)?,
        corpus.warnings,
        corpus.records.iter().map(Record::masked),
    )
}

/// Runs `records`: picks the records of `kinds`, cuts their texts to
/// `cuts`, and writes the parts `fields` keeps in `format`.
fn records(
    cuts: Cuts,
    (fields, columns): (&Fields, &[&str]),
    format: Format,
    (kinds, max_chars): (Types, Option<usize>),
    shared: &Shared,
) -> Result<Printed, Failure> {
    let (mut corpus, left_out) =
        gather(shared, SessionSort::Time, || Records::with_results(kinds))?;
    let elsewhere = corpus.elsewhere;
    let mut plans_cut = 0_usize;
    for record in &mut corpus.records {
        // Before the cut, which would leave the JSON unreadable.
        if format.is_read() {
            shared.mask.indent_json(record);
        }
        if record.cut(cuts, shared.lang) {
            plans_cut = plans_cut.saturating_add(1);
        }
    }
    let omitted = left_out_by(max_chars, &mut corpus.records, fields, &shared.zone);
    let out = if format == Format::Lines {
        render_lines(&corpus.records, columns)?
    } else {
        write(
            format,
            fields,
            &corpus.records,
            &shared.run,
            Writers {
                html: |records: &[_]| {
                    let masked = records.iter().map(Record::masked);
                    html::records(
                        records,
                        &shared.zone,
                        fields,
                        shared.lang,
                        &masking(shared, masked),
                        &omitted,
                    )
                },
                markdown: |records: &[_]| {
                    markdown::records(records, &shared.zone, fields, shared.lang, &omitted)
                },
            },
        )?
    };
    let mut done = printed(
        shared,
        out,
        &texts(shared, &corpus.records, fields)?,
        corpus.warnings,
        corpus.records.iter().map(Record::masked),
    )?;
    done.notes
        .extend(limit_left_out(shared.limit, left_out.records, "record"));
    done.notes
        .extend(max_chars.and_then(|max| max_chars_left_out(max, &omitted)));
    done.notes.extend(current_found(
        shared,
        !shared.query.grep.include.is_empty(),
        corpus
            .records
            .iter()
            .map(|record| record.head().session_id.as_str()),
    ));
    done.notes.extend(match plans_cut {
        0 => None,
        1 => Some(
            "ccdig: --message-chars cut the plan of 1 prompt too; read on with the range its cut names"
                .to_owned(),
        ),
        _ => Some(format!(
            "ccdig: --message-chars cut the plans of {plans_cut} prompts too; read on with the range each cut names"
        )),
    });
    if shared.query.final_reply == Some(true) {
        done.notes.extend(turns_without_reply(&corpus.records));
    }
    done.notes.extend(also_match(&elsewhere));
    if fields.keeps("result") {
        let carried = corpus
            .records
            .iter()
            .filter(|turn| turn.carries_result())
            .count();
        done.notes.extend(results_carried(carried));
    }
    Ok(done)
}

/// Leaves out of `records` those after `max_chars` characters, counted as
/// `fitting` counts them with `fields`, saying how many and the time in
/// `zone` that `--since` reads on from; none when `max_chars` is `None`.
fn left_out_by(
    max_chars: Option<usize>,
    records: &mut Vec<Turn>,
    fields: &Fields,
    zone: &TimeZone,
) -> Omitted {
    let Some(max) = max_chars else {
        return Omitted::default();
    };
    let fit = fitting(records, max, fields);
    let since = reads_on_from(records, fit, fields).map(|stamp| stamp.shown_in(zone).rfc3339());
    let count = records.len().saturating_sub(fit);
    records.truncate(fit);
    Omitted { count, since }
}

/// The note that `--max-chars`, given as `max`, left out the records
/// `omitted` counts, with the `--since` that reads on when it has one;
/// `None` when it left out none.
fn max_chars_left_out(max: usize, omitted: &Omitted) -> Option<String> {
    let next = match omitted.count {
        0 => return None,
        1 => "record".to_owned(),
        count => format!("{count} records"),
    };
    let read_on = omitted
        .since
        .as_ref()
        .map_or_else(String::new, |at| format!("read on with --since {at}, "));
    Some(format!(
        "ccdig: --max-chars {max} left out the next {next}; {read_on}raise it, or narrow the records with --turn or --limit"
    ))
}

/// The time of the first of `records` that `--max-chars` leaves out when
/// `fit` of them fit, which `--since` reads on from: `None` when none is
/// left out; when `fields` leaves the time out, as the output does not
/// show it; when the records are not in time order, as those of several
/// sessions, or of a session and its sub-agents, list file by file; and
/// when the first record listed was written at the same instant, as the
/// same output would come again.
fn reads_on_from(records: &[Turn], fit: usize, fields: &Fields) -> Option<Stamp> {
    let left_out = records.get(fit)?.head().timestamp;
    let first = records.first()?.head().timestamp;
    let in_time = records
        .iter()
        .zip(records.iter().skip(1))
        .all(|(earlier, later)| {
            earlier.head().timestamp.instant() <= later.head().timestamp.instant()
        });
    (fields.keeps("timestamp") && in_time && first.instant() < left_out.instant())
        .then_some(left_out)
}

/// How many of `records`, from the first, have at most `max` characters of
/// the text they show as `fields` keeps their parts, counted as
/// `chars_shown` counts them;
/// none when those are context alone, as `--around-records` or
/// `--around-turns` puts ahead of a match that does not fit.
fn fitting(records: &[Turn], max: usize, fields: &Fields) -> usize {
    let mut total = 0_usize;
    let fit = records
        .iter()
        .take_while(|turn| {
            total = total.saturating_add(chars_shown(turn, fields));
            total <= max
        })
        .count();
    if records.iter().take(fit).any(Record::matched) {
        fit
    } else {
        0
    }
}

/// The note that `calls` tool calls in the output carry their results, and
/// how to leave the results out; `None` when none does.
fn results_carried(calls: usize) -> Option<String> {
    match calls {
        0 => None,
        1 => Some(
            "ccdig: 1 tool call carries its result; leave it out with --fields '!result'"
                .to_owned(),
        ),
        _ => Some(format!(
            "ccdig: {calls} tool calls carry their results; leave them out with --fields '!result'"
        )),
    }
}

/// The note that some prompts of `records`, as `--final true` lists them,
/// are plain text whose turn has no reply in the whole file, as when it was
/// interrupted, whatever the filters keep; `None` when there are none.
fn turns_without_reply(records: &[Turn]) -> Option<String> {
    let silent: HashSet<(&str, usize)> = records
        .iter()
        .filter_map(|turn| match *turn {
            Turn::Prompt(ref prompt) if prompt.unanswered => {
                Some((prompt.source.file.as_str(), prompt.head.turn))
            }
            Turn::Call(_)
            | Turn::Prompt(_)
            | Turn::Reply(_)
            | Turn::Result(_)
            | Turn::Summary(_)
            | Turn::Thinking(_) => None,
        })
        .collect();
    match silent.len() {
        0 => None,
        1 => Some(
            "ccdig: 1 turn listed has no reply, as when it was interrupted or is still running"
                .to_owned(),
        ),
        count => Some(format!(
            "ccdig: {count} turns listed have no reply, as when they were interrupted or are still running"
        )),
    }
}

/// The note that the records of `counted`, by type, which a search without
/// `--type` left out, match too, and how to list them; `None` when none
/// does.
fn also_match(counted: &[(&'static str, usize)]) -> Option<String> {
    let named: Vec<String> = counted
        .iter()
        .map(|&(kind, count)| {
            let name = if kind == "call" { "tool call" } else { kind };
            if count == 1 {
                format!("1 {name}")
            } else {
                format!("{count} {name}s")
            }
        })
        .collect();
    let types: Vec<&str> = counted.iter().map(|&(kind, _)| kind).collect();
    let one = matches!(counted, [(_, 1)]);
    (!named.is_empty()).then(|| {
        format!(
            "ccdig: {} also {}; list {} with --type prompt,reply,{}",
            named.join(" and "),
            if one { "matches" } else { "match" },
            if one { "it" } else { "them" },
            types.join(",")
        )
    })
}

/// Reads every transcript into records of the kind `new_picker` picks, with
/// the sessions in the order `sort` asks for, keeping at most `--limit` of
/// them, with their times in the zone the day range was read in, and how
/// many `--limit` left out.
fn gather<P, F>(
    shared: &Shared,
    sort: SessionSort,
    new_picker: F,
) -> Result<(Corpus<P::Record>, LeftOut), Failure>
where
    P: Pick,
    F: Fn() -> P,
{
    let mut corpus = collect(
        &shared.root,
        &shared.zone,
        shared.reading,
        &shared.query,
        &shared.mask,
        new_picker,
    )?;
    // Newest first, as `git log` lists commits: the sessions come in the
    // order of their first selected prompts.
    corpus.sessions.reverse();
    if let Some((_, first)) = sort.by_matches() {
        // A stable sort keeps sessions with as many matches newest first.
        corpus.sessions.sort_by_key(|session| {
            let counts = session.match_counts.as_ref();
            let total = counts.map_or(0, MatchCounts::total);
            let of_type = first.map_or(total, |kind| counts.map_or(0, |found| found.of_kind(kind)));
            (Reverse(of_type), Reverse(total))
        });
    }
    let mut left_out = LeftOut::default();
    if let Some(limit) = shared.limit {
        let end = limit_end(&corpus.records, limit, shared.reading.around);
        left_out.records = corpus.records.len().saturating_sub(end);
        corpus.records.truncate(end);
        left_out.sessions = corpus.sessions.len().saturating_sub(limit);
        corpus.sessions.truncate(limit);
    }
    // Sorting and joining compared instants; only the offset written, and
    // how JSON writes the time, change.
    let shown = |stamp: Stamp| stamp.shown_in(&shared.zone).written_as(shared.time_format);
    for record in &mut corpus.records {
        let head = record.head_mut();
        head.timestamp = shown(head.timestamp);
        if let Some((_, _, &mut Some(ref mut answered), _)) = record.answered_mut() {
            *answered = shown(*answered);
        }
    }
    for session in &mut corpus.sessions {
        session.mtime = shown(session.mtime);
        session.started_at = shown(session.started_at);
        session.ended_at = shown(session.ended_at);
        if let Some(ref mut first) = session.first_match {
            first.timestamp = shown(first.timestamp);
        }
    }
    Ok((corpus, left_out))
}

/// The note that `--limit`, given as `limit`, left out the next `count`
/// records or sessions, `what` in the singular; `None` when it left out
/// none.
fn limit_left_out(limit: Option<usize>, count: usize, what: &str) -> Option<String> {
    let given = limit.filter(|_| count > 0)?;
    Some(if count == 1 {
        format!("ccdig: --limit {given} left out the next {what}; raise it to list it")
    } else {
        format!("ccdig: --limit {given} left out the next {count} {what}s; raise it to list them")
    })
}

/// How many of `records` `--limit` keeps: those up to the `limit`-th that
/// matched, and after it, the context from its file `around` added after
/// it: up to that many records, or the rest of the turns near it. Without
/// `--around-records` or `--around-turns` every record matched, so this is
/// `limit`.
fn limit_end<T>(records: &[T], limit: usize, around: Option<Around>) -> usize
where
    T: Record,
{
    if limit == 0 {
        return 0;
    }
    let mut seen = 0_usize;
    for (index, record) in records.iter().enumerate() {
        if record.matched() {
            seen = seen.saturating_add(1);
            if seen == limit {
                return context_end(records, index, record, around);
            }
        }
    }
    records.len()
}

/// Where the context after `matched`, at `index`, ends: after the records
/// from the same file that `around` keeps, those that did not match up to
/// the next match with `--around-records`, and every record of the turns
/// near `matched` with `--around-turns`.
fn context_end<T>(records: &[T], index: usize, matched: &T, around: Option<Around>) -> usize
where
    T: Record,
{
    let same_file = records
        .iter()
        .skip(index.saturating_add(1))
        .take_while(|record| record.source().file == matched.source().file);
    let following = match around {
        // The turns kept are whole, a match in them too.
        Some(Around::Turns(turns)) => {
            let last = matched.head().turn.saturating_add(turns);
            same_file
                .take_while(|record| record.head().turn <= last)
                .count()
        }
        Some(Around::Records(count)) => same_file
            .take_while(|record| !record.matched())
            .take(count)
            .count(),
        None => 0,
    };
    index.saturating_add(1).saturating_add(following)
}

/// The `--mask-report` lines for `total` in `format`, without a newline
/// at the end, and with `reveal`, each value masked too.
fn mask_report(format: MaskReport, reveal: bool, total: &Counts) -> Result<String, Failure> {
    let ranked = total.ranked();
    match format {
        MaskReport::Json => {
            let mut report = serde_json::Map::new();
            let counts: serde_json::Map<String, serde_json::Value> = ranked
                .iter()
                .map(|&(ref rule, count)| (rule.clone(), count.into()))
                .collect();
            report.insert("masked".to_owned(), counts.into());
            if reveal {
                let by_value = total.by_value();
                let revealed: serde_json::Map<String, serde_json::Value> = ranked
                    .iter()
                    .map(|ranked_rule| {
                        let rule = &ranked_rule.0;
                        let values: serde_json::Map<String, serde_json::Value> = by_value
                            .iter()
                            .filter(|entry| entry.0 == *rule)
                            .map(|&(_, ref value, times)| (value.clone(), times.into()))
                            .collect();
                        (rule.clone(), values.into())
                    })
                    .collect();
                report.insert("revealed".to_owned(), revealed.into());
            }
            serde_json::to_string(&report).map_err(Failure::Json)
        }
        MaskReport::Text => {
            let mut lines = vec![if ranked.is_empty() {
                "ccdig: masked nothing".to_owned()
            } else {
                let parts: Vec<String> = ranked
                    .iter()
                    .map(|&(ref rule, count)| format!("{count} by {rule}"))
                    .collect();
                format!("ccdig: masked {}", parts.join(", "))
            }];
            if reveal {
                lines.extend(total.by_value().into_iter().map(|(rule, value, count)| {
                    format!("ccdig: masked {count} by {rule}: {value:?}")
                }));
            }
            Ok(lines.join("\n"))
        }
    }
}

/// How the records were masked, as the top of a page says it: off with
/// `--no-mask`, or else what masking counted in all of `masked`, most
/// first, which the `--mask-report` line adds up the same way.
fn masking(shared: &Shared, masked: impl Iterator<Item = Counts>) -> Masking {
    if shared.run.no_mask {
        Masking::Off
    } else {
        Masking::On(total(masked).ranked())
    }
}

/// What masking counted in all of `masked`, added up.
fn total(masked: impl Iterator<Item = Counts>) -> Counts {
    let mut total = Counts::default();
    for counts in masked {
        total.merge(&counts);
    }
    total
}

/// What a command printed: `out`, the `warnings`, and with
/// `--mask-report`, the sum of what masking counted in each record.
fn printed(
    shared: &Shared,
    out: String,
    texts: &str,
    warnings: Vec<String>,
    masked: impl Iterator<Item = Counts>,
) -> Result<Printed, Failure> {
    let report = match shared.mask_report {
        Some(format) => Some(mask_report(format, shared.reveal_masked, &total(masked))?),
        None => None,
    };
    // A rule left out shows only in the run of JSON, so a page or a file
    // read later does not say it; this does.
    let skipped: Vec<&str> = shared
        .run
        .mask
        .iter()
        .filter_map(|name| name.strip_prefix('!'))
        .collect();
    let notes = if skipped.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "ccdig: left out of masking: {}; the secrets it finds are not masked",
            skipped.join(", ")
        )]
    };
    let found = shared
        .forbid
        .iter()
        .filter_map(|given| found(given, &out, texts))
        .collect();
    Ok(Printed {
        found,
        notes,
        on_skip: shared.on_skip,
        out,
        report,
        warnings,
    })
}
/// The keys and the string values of `items` for `--forbid` to look in,
/// or nothing when it is not given, which saves encoding them.
fn texts<T>(shared: &Shared, items: &[T], fields: &Fields) -> Result<String, Failure>
where
    T: Serialize,
{
    if shared.forbid.is_empty() {
        Ok(String::new())
    } else {
        json::texts(items, fields)
    }
}

/// The stderr line that says what a `--forbid` pattern, with the text it
/// was given as, found in `out`, or else in `texts`, the records' text
/// before a format escapes or marks it up, as `&` in HTML: how many times,
/// and the first match, with its line in `out`, quoted so no control
/// character reaches the terminal. `None` when it found nothing.
fn found(given: &(String, Regex), out: &str, texts: &str) -> Option<String> {
    let (ref pattern, ref regex) = *given;
    let in_out = regex.is_match(out);
    let haystack = if in_out { out } else { texts };
    let first = regex.find(haystack)?;
    let place = if in_out {
        let line = out
            .get(..first.start())
            .unwrap_or_default()
            .matches('\n')
            .count()
            .saturating_add(1);
        format!(", first on line {line}")
    } else {
        " in the text before it is formatted".to_owned()
    };
    let times = match regex.find_iter(haystack).count() {
        1 => "1 time".to_owned(),
        count => format!("{count} times"),
    };
    let text: String = first.as_str().chars().take(MAX_FOUND_CHARS).collect();
    Some(format!(
        "ccdig: --forbid {pattern:?} matches {times}{place}: {text:?}"
    ))
}

/// Writes `records` in `format`, with the keys `fields` keeps, using
/// `writers` for HTML and Markdown and `run` in the JSON envelope.
fn write<T, H, M>(
    format: Format,
    fields: &Fields,
    records: &[T],
    run: &Run,
    writers: Writers<H, M>,
) -> Result<String, Failure>
where
    T: Serialize,
    H: FnOnce(&[T]) -> Result<String, Failure>,
    M: FnOnce(&[T]) -> Result<String, Failure>,
{
    match format {
        Format::Html => (writers.html)(records),
        Format::Json => document(FILTER_VERSION, VERSION, run, records, fields),
        // Only `records` takes lines, which it writes itself.
        Format::Jsonl | Format::Lines => lines(records, fields),
        Format::Markdown => (writers.markdown)(records),
    }
}
