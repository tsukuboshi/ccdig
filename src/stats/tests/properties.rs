//! Properties of grouping that hold for any records and any keys.

use std::collections::HashSet;

use jiff::tz::TimeZone;
use proptest::collection::{btree_set, vec};
use proptest::option;
use proptest::sample::select;
use proptest::strategy::Strategy;
use serde_json::json;

use super::{by, by_grep, call, matched, prompt, reply, result, tokens};
use crate::record::Turn;
use crate::stats::{By, tally};
use crate::testing::{TestResult, check_eq, for_all, hostile_text};

/// Every key `--by` takes.
const KEYS: &[By] = &[
    By::Branch,
    By::Command,
    By::Day,
    By::Kind,
    By::Model,
    By::Month,
    By::Project,
    By::Session,
    By::Skill,
    By::Subagent,
    By::SubagentType,
    By::Tool,
    By::Type,
    By::Week,
];

/// The patterns `--by grep` names the indices by, one given twice.
const PATTERNS: &[&str] = &["a", "b", "a"];

/// One record of a few sessions, tools, and days, as the kind, the
/// session, the tool, the day, the text, and the output tokens it carries.
type Spec = (
    u8,
    &'static str,
    &'static str,
    &'static str,
    String,
    Option<u64>,
);

/// Builds the record `spec` describes.
fn record(spec: &Spec) -> Result<Turn, String> {
    let &(kind, session, tool, day, ref text, output) = spec;
    let time = format!("{day}T12:00:00Z");
    let usage = output.map(|count| tokens(count, 0));
    match kind {
        0 => prompt(session, &time, text),
        1 => reply(session, &time, text, tool, usage),
        2 => call(session, &time, tool, json!({ "text": text }), usage),
        _ => result(session, &time, tool, text),
    }
}

/// Any records, and any keys to group them by.
fn records_and_keys() -> impl Strategy<Value = (Vec<Spec>, Vec<By>)> {
    let spec = (
        0_u8..4,
        select(&["s1", "s2", "s3"][..]),
        select(&["Bash", "Read", ""][..]),
        select(&["2026-11-29", "2026-11-30", "2027-01-01"][..]),
        hostile_text(),
        option::of(0_u64..1_000),
    );
    (vec(spec, 0..24), vec(select(KEYS), 0..3))
}

#[test]
fn the_groups_split_the_records_without_losing_or_repeating_any() -> TestResult {
    for_all(&records_and_keys(), |(specs, keys)| {
        let records = specs.iter().map(record).collect::<Result<Vec<_>, _>>()?;
        let groups = tally(&records, &by(&keys), &TimeZone::UTC)?;
        let count: usize = groups.iter().map(|group| group.count).sum();
        check_eq(&count, &records.len(), "count adds up to the records")?;
        let chars: usize = groups.iter().map(|group| group.chars).sum();
        let whole = tally(&records, &by(&[]), &TimeZone::UTC)?;
        let want = whole.first().map_or(0, |group| group.chars);
        check_eq(&chars, &want, "chars adds up to that of every record")?;
        let distinct: HashSet<String> = groups
            .iter()
            .map(|group| serde_json::to_string(&group.keys))
            .collect::<Result<_, _>>()?;
        check_eq(
            &distinct.len(),
            &groups.len(),
            "each group has its own keys",
        )?;
        if !keys.iter().any(|key| key.splits_responses()) {
            let output: u64 = groups
                .iter()
                .filter_map(|group| group.usage.tokens())
                .map(|usage| usage.output)
                .sum();
            let carried: u64 = specs
                .iter()
                .filter(|spec| matches!(spec.0, 1 | 2))
                .filter_map(|spec| spec.5)
                .sum();
            check_eq(&output, &carried, "each response's tokens once")?;
        }
        Ok(())
    })
}

#[test]
fn by_grep_counts_each_record_at_least_once_and_once_per_pattern_text() -> TestResult {
    let spec = (
        0_u8..4,
        select(&["s1", "s2"][..]),
        select(&["2026-11-29", "2026-11-30"][..]),
        btree_set(0_usize..PATTERNS.len(), 1..=PATTERNS.len()),
    );
    for_all(&vec(spec, 0..16), |specs| {
        let records = specs
            .iter()
            .map(|&(kind, session, day, ref hits)| {
                let indices: Vec<usize> = hits.iter().copied().collect();
                record(&(kind, session, "Bash", day, "x".to_owned(), None))
                    .map(|turn| matched(turn, &indices))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let groups = tally(&records, &by_grep(PATTERNS, &[]), &TimeZone::UTC)?;
        let split: usize = groups.iter().map(|group| group.count).sum();
        // One pattern that matches whatever any of them matched.
        let merged = tally(&records, &by(&[]), &TimeZone::UTC)?
            .first()
            .map_or(0, |group| group.count);
        check_eq(&(split >= merged), &true, "at least the records in one")?;
        for group in &groups {
            let text = group.keys.get("grep").and_then(|value| value.as_str());
            let want = specs
                .iter()
                .filter(|given| {
                    given
                        .3
                        .iter()
                        .any(|&index| PATTERNS.get(index).copied() == text)
                })
                .count();
            check_eq(&group.count, &want, "each record once per text")?;
        }
        Ok(())
    })
}
