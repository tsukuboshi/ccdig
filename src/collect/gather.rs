//! Joining the files' records: titles for sub-agents, each record once
//! across resumed copies, and one session record per file.

use alloc::borrow::Cow;
use core::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use super::kinds::Types;
use super::mask::Mask;
use regex::Regex;

use super::read::{Made, Mention, Opening, Spent, Touches};
use super::{Around, Corpus, Reading, Select, TurnsNear};
use crate::classify::human::HARNESS_MODEL;
use crate::filter::Filter;
use crate::record::{AGENT, Commit, FIRST_MATCH_CHARS, MatchCounts, Record, Session};
use crate::redact::Counts;
use crate::text::{Lang, cut_text, fold_pastes, one_line, shell_quote};
use crate::transcript::entry::Usage;
use crate::transcript::walk::{self, SessionFile, is_dir};
use crate::when::{DayRange, Stamp};

/// A file's selected records, with what the session record needs of it.
pub struct FileRecords<'file, T> {
    /// Every git branch its lines were on, unmasked, each once in order.
    pub branches: Vec<String>,
    /// With `Reading::commits`, the commits its Bash calls, and its
    /// sub-agents', made in the range, in order.
    pub commits: Vec<Made>,
    /// The working directory the transcript starts in, unmasked.
    pub cwd: String,
    /// The transcript file.
    pub file: &'file SessionFile,
    /// The time of the last record read in the range.
    pub last: Option<Stamp>,
    /// With `Reading::mentions`, the prompts and replies the including
    /// patterns matched, in file order.
    pub mentions: Option<Vec<Mention>>,
    /// When the file was last written to.
    pub modified: Stamp,
    /// Whether the session started in the range `Reading::started` gives,
    /// or there is none, and passes `--touched`; a session that does not is
    /// left out, after the records it holds are marked as seen.
    pub opened: bool,
    /// The records, each with its block's index in the line.
    pub records: Vec<(usize, T)>,
    /// Every title of a session's own transcript, masked, each once each
    /// time it changed, with what masking it counted and its line.
    pub titles: Vec<(String, Counts, usize)>,
    /// With `Reading::touches`, the calls that touched a `--touched` path,
    /// its sub-agents' too.
    pub touches: Option<Touches>,
    /// What the file's responses in the range spent, by response ID.
    pub usage: Vec<Spent>,
}

/// Keeps each record once across sessions, in session order, and builds
/// the session records. A resumed or forked session starts with a copy of
/// earlier entries, IDs included; the first session in order wins. A
/// record `--around-records` or `--around-turns` kept as context goes too
/// when no match it is as near as `reading.around` keeps is left in its
/// file. The note of a cut
/// first match is in `reading.lang`, and `first_prompt` folds each paste
/// unless `reading.keep_pastes`.
pub fn gather<T>(
    sessions: Vec<FileRecords<'_, T>>,
    warnings: Vec<String>,
    mask: &Mask,
    grep: &Filter<Regex>,
    reading: &Reading,
) -> Corpus<T>
where
    T: Select,
{
    let mut seen = HashSet::new();
    // The responses already added to a session, which a resumed copy
    // repeats.
    let mut priced: HashSet<String> = HashSet::new();
    // The matched prompts and replies already counted, which a resumed copy
    // repeats.
    let mut mentioned: HashSet<(String, usize)> = HashSet::new();
    // The commits already listed, which a resumed copy repeats.
    let mut committed: HashSet<(String, usize, usize)> = HashSet::new();
    // Whether each working directory seen is there, looked up once.
    let mut dirs: HashMap<String, bool> = HashMap::new();
    let mut corpus = Corpus {
        elsewhere: Vec::new(),
        records: Vec::new(),
        sessions: Vec::new(),
        warnings,
    };
    for session in sessions {
        let (kept, copied_until) = fresh_records(session.records, &mut seen, reading.around);
        let titles = own_titles(session.titles, copied_until);
        // Before any session is left out, so a copy does not list them.
        let mut commits_masked = Counts::default();
        let commits = fresh_commits(session.commits, &mut committed, &mut commits_masked);
        let (Some(first), Some(last)) = (kept.first(), kept.last()) else {
            continue;
        };
        let (match_counts, first_match) = match session.mentions {
            Some(found) => {
                let patterns = reading.mentions_all.then_some(grep.include.len());
                let Some(counted) = fresh_mentions(found, &mut mentioned, patterns) else {
                    continue;
                };
                let searched = reading.mentions.map_or_else(Vec::new, Types::names);
                let counts = MatchCounts::of(&searched, counted.iter().map(Mention::kind));
                let Some(earliest) = counted.into_iter().next() else {
                    // A resumed copy repeats these responses, and must not
                    // count them as its own.
                    for response in &session.usage {
                        if !response.id.is_empty() {
                            priced.insert(response.id.clone());
                        }
                    }
                    continue;
                };
                (Some(counts), Some(earliest))
            }
            None => (None, None),
        };
        let mut models_masked = Counts::default();
        let (usage, models) = unpriced(session.usage, &mut priced, mask, &mut models_masked);
        let head = first.head();
        let last_kept = last.head().timestamp;
        models_masked.merge(&commits_masked);
        let branches: Vec<String> = session
            .branches
            .iter()
            .map(|branch| mask.meta(branch, &mut models_masked))
            .collect();
        let mut masked = printed(first, first_match.as_ref(), (&titles, &models_masked));
        // `session_title` writes the last title once more.
        if let Some(last_title) = titles.last()
            && last_title.0 == head.session_title
        {
            masked.merge(&last_title.1);
        }
        // `printed` counted the path with the first record.
        let shown_file = mask.meta(&session.file.path.to_string_lossy(), &mut Counts::default());
        let (resume, resume_unavailable) = if session.file.entry.is_some() {
            // Only a zip holds it, so Claude Code cannot resume it.
            (None, Some("in-archive"))
        } else {
            resume(&head.session_id, &session.cwd, mask, &mut dirs)
        };
        // One left out still marks its records seen and its responses
        // priced above, so a copy of it lists as it does without it.
        if session.opened {
            corpus.sessions.push(Session {
                agent: AGENT,
                id: head.session_id.clone(),
                last_title: head.session_title.clone(),
                titles: titles.into_iter().map(|(title, _, _)| title).collect(),
                project: head.project.clone(),
                project_name: head.project_name.clone(),
                cwd: head.cwd.clone(),
                git_branch: head.git_branch.clone(),
                branches,
                file: shown_file,
                mtime: session.modified,
                started_at: head.timestamp,
                ended_at: session
                    .last
                    .filter(|read| read.instant() > last_kept.instant())
                    .unwrap_or(last_kept),
                prompt_count: kept.len(),
                first_prompt: first_prompt(&first.grep_text(), reading.keep_pastes, reading.lang),
                match_counts,
                read_match: first_match
                    .as_ref()
                    .map(|earliest| earliest.read_match(&head.session_id)),
                first_match: first_match.map(|earliest| earliest.first_match(grep, reading.lang)),
                usage,
                models,
                commits,
                resume,
                resume_unavailable,
                masked,
            });
            corpus.records.extend(kept);
        }
    }
    corpus
}

/// Orders two sessions, each given by the time of its first record and
/// its transcript, as `collect` lists them: by that time. A resumed copy
/// starts with the original's times, so ties go to the older file, the
/// original, and only then to the path, keeping the output deterministic.
pub fn in_session_order(
    (left_first, left): (Option<Stamp>, &SessionFile),
    (right_first, right): (Option<Stamp>, &SessionFile),
) -> Ordering {
    left_first
        .map(|at| at.instant())
        .cmp(&right_first.map(|at| at.instant()))
        .then_with(|| left.modified.cmp(&right.modified))
        .then_with(|| walk::bytes(&left.path).cmp(walk::bytes(&right.path)))
}

/// Marks which of `sessions` started in `range`, by the time of the first
/// prompt of their own transcript in `openings` that no transcript before
/// it has, in the order `collect` lists them. A resumed copy starts with
/// the original's prompts, IDs and times kept, so it started at its first
/// prompt of its own; a session whose prompts are all copies did not
/// start in any range.
pub fn mark_opened<T>(
    sessions: &mut [FileRecords<'_, T>],
    mut openings: Vec<(&SessionFile, Vec<Opening>)>,
    range: DayRange,
) {
    openings.sort_by(|left, right| {
        let first = |prompts: &[Opening]| prompts.first().map(|prompt| prompt.2);
        in_session_order((first(&left.1), left.0), (first(&right.1), right.0))
    });
    let mut seen: HashSet<(String, usize)> = HashSet::new();
    let mut started = HashMap::new();
    for (file, prompts) in openings {
        let mut own = None;
        for (uuid, block, at) in prompts {
            let fresh = uuid.is_empty() || seen.insert((uuid, block));
            if fresh && own.is_none() {
                own = Some(at);
            }
        }
        if let Some(at) = own {
            started.insert(&file.path, at);
        }
    }
    for session in sessions {
        let own = session.file.parent.as_ref().unwrap_or(&session.file.path);
        session.opened = started
            .get(own)
            .is_some_and(|at| range.contains(at.instant()));
    }
}

/// Leaves out of `sessions`, in the order `collect` lists them, those that
/// fail `--touched`, by their calls `Reading::touches` noted that no
/// session before counted, as a resumed copy repeats them: a session needs
/// one that matched a value without a leading `!`, when one was given, and
/// none that matched a value with it.
pub fn mark_touched<T>(sessions: &mut [FileRecords<'_, T>]) {
    let mut counted: HashSet<(String, usize)> = HashSet::new();
    for session in sessions {
        let Some(ref touches) = session.touches else {
            continue;
        };
        let fresh: Vec<_> = touches
            .calls
            .iter()
            .filter(|call| call.key.0.is_empty() || counted.insert(call.key.clone()))
            .collect();
        let passes = (!touches.needs_one || fresh.iter().any(|call| call.included))
            && !fresh.iter().any(|call| call.excluded);
        session.opened = session.opened && passes;
    }
}

/// The mentions of `found` that a file before has not counted, noting
/// them in `mentioned`, as a resumed copy repeats them; `None` when `all`
/// says how many including patterns the file's mentions must match
/// between them, as `--grep-mode all` asks, and they do not, so the
/// session is left out without counting them, and a copy of it that
/// matches them all can still count them.
fn fresh_mentions(
    found: Vec<Mention>,
    mentioned: &mut HashSet<(String, usize)>,
    all: Option<usize>,
) -> Option<Vec<Mention>> {
    if all.is_some_and(|patterns| !covers(&found, patterns)) {
        return None;
    }
    Some(
        found
            .into_iter()
            .filter(|mention| mention.key().0.is_empty() || mentioned.insert(mention.key().clone()))
            .collect(),
    )
}

/// Whether `mentions`, between them, matched each of the `patterns`
/// including patterns.
fn covers(mentions: &[Mention], patterns: usize) -> bool {
    (0..patterns).all(|index| {
        mentions
            .iter()
            .any(|mention| mention.hits().contains(&index))
    })
}

/// For each of `records`, whether a match that is `fresh` is as near as
/// `around` keeps context: at most that many records away, or that many
/// turns. The records of a file are its matches and the context kept
/// around them, so a record of context is that near the match it was kept
/// for.
fn near_a_match<T>(records: &[(usize, T)], fresh: &[bool], around: Option<Around>) -> Vec<bool>
where
    T: Record,
{
    let hits: Vec<bool> = records
        .iter()
        .zip(fresh)
        .map(|(pair, &is_fresh)| is_fresh && pair.1.matched())
        .collect();
    let within = match around {
        Some(Around::Turns(turns)) => {
            let near = TurnsNear::new(
                records
                    .iter()
                    .zip(&hits)
                    .filter(|&(_, &hit)| hit)
                    .map(|(pair, _)| pair.1.head().turn),
                turns,
            );
            return records
                .iter()
                .map(|pair| near.holds(pair.1.head().turn))
                .collect();
        }
        Some(Around::Records(count)) => count,
        None => 0,
    };
    let mut near = vec![false; hits.len()];
    // How far the last match is, in the direction of the pass.
    let mut pass = |index: usize, since: &mut Option<usize>| {
        if hits.get(index).copied().unwrap_or_default() {
            *since = Some(0);
        } else {
            *since = since.map(|count| count.saturating_add(1));
        }
        if since.is_some_and(|count| count <= within)
            && let Some(slot) = near.get_mut(index)
        {
            *slot = true;
        }
    };
    let mut since = None;
    for index in 0..hits.len() {
        pass(index, &mut since);
    }
    since = None;
    for index in (0..hits.len()).rev() {
        pass(index, &mut since);
    }
    near
}

/// Gives the records of a sub-agent's transcript the title of its session,
/// as a sub-agent's transcript has no `ai-title` line of its own. The
/// session's transcript must have been read in the same run, so one last
/// written before `--since` leaves the title empty. What masking counted
/// goes with the title the records keep: the session's, or without it the
/// sub-agent's own, from `own_titles`.
pub fn inherit_title<T>(
    file: &SessionFile,
    records: &mut [(usize, T)],
    titles: &HashMap<PathBuf, (String, Counts)>,
    own_titles: &HashMap<PathBuf, Counts>,
) where
    T: Select,
{
    if file.parent.is_none() {
        return;
    }
    let parent = file.parent.as_ref().and_then(|parent| titles.get(parent));
    let Some(counts) = parent
        .map(|found| &found.1)
        .or_else(|| own_titles.get(&file.path))
    else {
        return;
    };
    for pair in records {
        let head = pair.1.head_mut();
        if let Some(found) = parent {
            head.session_title.clone_from(&found.0);
        }
        // The title then is the same title, so its masks count again.
        head.session_title_then.clone_from(&head.session_title);
        head.masked.merge(counts);
        head.masked.merge(counts);
    }
}

/// What masking counted in what a session's record prints: the metadata
/// and the text of `first`, its first record, `earliest`, its first match,
/// each of its `titles` once, without the titles `first` counted for
/// `records`, and its `models`.
/// The own counts of `first` hold those of its file's path too, and a
/// session's records all come from its file, so they count the session's
/// `file`.
fn printed<T>(
    first: &T,
    earliest: Option<&Mention>,
    (titles, models): (&[(String, Counts, usize)], &Counts),
) -> Counts
where
    T: Select,
{
    let mut masked = first.head().meta_masked.clone();
    masked.merge(models);
    for title in titles {
        masked.merge(&title.1);
    }
    if let Some(found) = earliest {
        masked.merge(found.masked());
    }
    masked.merge(first.own_masked());
    masked
}

/// The line of the first of `records` that is `fresh` when one before it
/// is not, as in a resumed or forked copy, which starts with the records of
/// the session it copied; `None` otherwise.
fn copied_until<T>(records: &[(usize, T)], fresh: &[bool]) -> Option<usize>
where
    T: Record,
{
    let first = fresh.iter().position(|&is_fresh| is_fresh)?;
    (first > 0).then(|| records.get(first).map(|pair| pair.1.source().line))?
}

/// The titles of a session that are its own: in a copy, those after
/// `copied_until`, as those before it came with the records it copied; or
/// when it has none of its own, the last it took, so it keeps a title.
fn own_titles(
    titles: Vec<(String, Counts, usize)>,
    copied_until: Option<usize>,
) -> Vec<(String, Counts, usize)> {
    let Some(start) = copied_until else {
        return titles;
    };
    let (taken, own): (Vec<_>, Vec<_>) = titles.into_iter().partition(|title| title.2 < start);
    if own.is_empty() {
        taken.into_iter().last().into_iter().collect()
    } else {
        own
    }
}

/// The records of `records`, a file's, that are not in `seen`, which then
/// holds them, each given its block: a match, and a record of context
/// still as near a match that is new as `around` keeps it; and with them,
/// `copied_until` of the file.
fn fresh_records<T>(
    records: Vec<(usize, T)>,
    seen: &mut HashSet<(String, usize)>,
    around: Option<Around>,
) -> (Vec<T>, Option<usize>)
where
    T: Select,
{
    // Whether each record is new, here and in the files before. Only a
    // record kept is marked as seen, so context a copy drops can come
    // back for a later match.
    let mut here = HashSet::new();
    let fresh: Vec<bool> = records
        .iter()
        .map(|&(block, ref record)| {
            let key = (record.source().uuid.clone(), block);
            key.0.is_empty() || (!seen.contains(&key) && here.insert(key))
        })
        .collect();
    let near = near_a_match(&records, &fresh, around);
    let copied = copied_until(&records, &fresh);
    let kept = records
        .into_iter()
        .zip(fresh.iter().zip(near))
        .filter(|&(ref pair, (&is_fresh, is_near))| is_fresh && (pair.1.matched() || is_near))
        .map(|((block, mut record), _)| {
            let source = record.source_mut();
            source.block = block;
            if !source.uuid.is_empty() {
                seen.insert((source.uuid.clone(), block));
            }
            record
        })
        .collect();
    (kept, copied)
}

/// The commits of `made` not in `seen`, which then holds them, with what
/// masking their subjects counted added to `masked`. A commit without a
/// line ID cannot be told from a copy, so it is always new.
fn fresh_commits(
    made: Vec<Made>,
    seen: &mut HashSet<(String, usize, usize)>,
    masked: &mut Counts,
) -> Vec<Commit> {
    made.into_iter()
        .filter(|found| found.key.0.is_empty() || seen.insert(found.key.clone()))
        .map(|found| {
            masked.merge(&found.masked);
            found.commit
        })
        .collect()
}

/// The command that resumes session `id` in `cwd`, the unmasked
/// directory its transcript starts in, or why there is none: `no-cwd` when
/// the transcript gave none, `cwd-masked` when `mask` changes it, so the
/// command would print what the masks hide, and `cwd-missing` when it is
/// not a directory now. `dirs` keeps what was found for each directory, so
/// each is looked up once.
fn resume(
    id: &str,
    cwd: &str,
    mask: &Mask,
    dirs: &mut HashMap<String, bool>,
) -> (Option<String>, Option<&'static str>) {
    if cwd.is_empty() {
        return (None, Some("no-cwd"));
    }
    // Nothing is printed when the masks change it, so nothing is counted.
    if mask.meta(cwd, &mut Counts::default()) != cwd {
        return (None, Some("cwd-masked"));
    }
    let there = if let Some(&known) = dirs.get(cwd) {
        known
    } else {
        let found = is_dir(cwd);
        dirs.insert(cwd.to_owned(), found);
        found
    };
    if !there {
        return (None, Some("cwd-missing"));
    }
    (
        Some(format!(
            "cd {} && claude --resume {}",
            shell_quote(cwd),
            shell_quote(id)
        )),
        None,
    )
}

/// The sum of the tokens of `responses` not in `priced`, each then added
/// to it, and the models that wrote them, masked as a record's `model` is,
/// each once in the order it first wrote one, Claude Code itself left out;
/// a response without an ID is always counted. What masking the models
/// counted, once per model shown, goes in `masked`.
fn unpriced(
    responses: Vec<Spent>,
    priced: &mut HashSet<String>,
    mask: &Mask,
    masked: &mut Counts,
) -> (Usage, Vec<String>) {
    let mut usage = Usage::default();
    let mut models: Vec<String> = Vec::new();
    for response in responses {
        if response.id.is_empty() || priced.insert(response.id) {
            usage.add(response.tokens);
            // Claude Code names itself on a reply it wrote, as when a
            // request failed; no model wrote that.
            if response.model.is_empty() || response.model == HARNESS_MODEL {
                continue;
            }
            let mut counts = Counts::default();
            let shown = mask.meta(&response.model, &mut counts);
            if !models.contains(&shown) {
                models.push(shown);
                masked.merge(&counts);
            }
        }
    }
    (usage, models)
}

/// The `first_prompt` of a session whose first selected prompt is `text`:
/// on one line, each paste folded into a count of what was pasted unless
/// `keep_pastes`, and cut to `FIRST_MATCH_CHARS` characters, so the words
/// typed after a paste show.
fn first_prompt(text: &str, keep_pastes: bool, lang: Lang) -> String {
    let folded = if keep_pastes {
        Cow::Borrowed(text)
    } else {
        fold_pastes(text, lang, true)
    };
    cut_text(&one_line(&folded), FIRST_MATCH_CHARS, lang)
}
