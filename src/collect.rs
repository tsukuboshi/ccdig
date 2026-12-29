//! Reading every transcript under the root into the records a picker picks.
//! The stages run in this order: list the files, read each one, pick the
//! records with their text masked, filter them, mask their metadata, and
//! join the files, dropping resumed copies.

mod excerpt;
mod gather;
pub mod kinds;
pub mod mask;
mod read;

use alloc::borrow::Cow;
use alloc::collections::BTreeSet;
use core::mem;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;

use self::gather::{
    FileRecords, gather, in_session_order, inherit_title, mark_opened, mark_touched,
};
use self::kinds::Types;
use self::mask::{Draft, Mask};
use self::read::{Made, Mention, Read, Skipped, Touching, read_file};
use crate::failure::Failure;
use crate::filter::Query;
use crate::record::{AGENT, Head, Outcome, Record, Search, Session, Source, Spawned, Touch};
use crate::redact::Counts;
use crate::text::{Lang, clean_text};
use crate::transcript::entry::{Entry, Usage};
use crate::transcript::meta::Spawn;
use crate::transcript::reader::{MAX_LINE_BYTES, Roles};
use crate::transcript::walk::{Found, Root, SessionFile};
use crate::when::{DayRange, Stamp};

/// The selected records, and the sessions they came from, in output order.
pub struct Corpus<T> {
    /// With `Reading::elsewhere`, how many records of each of those kinds
    /// the including patterns matched, each once across resumed copies, in
    /// the order `Types::names` lists the kinds, without those of none.
    pub elsewhere: Vec<(&'static str, usize)>,
    /// The records, grouped by transcript file.
    pub records: Vec<T>,
    /// One record per transcript file with any selected records.
    pub sessions: Vec<Session>,
    /// What was skipped, each a line for stderr.
    pub warnings: Vec<String>,
}

/// What a search keeps next to each match, as context.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Around {
    /// With `--around-records`, this many records before and after it.
    Records(usize),
    /// With `--around-turns`, the records of its turn and of this many
    /// turns before and after it.
    Turns(usize),
}

/// The turns `--around-turns` keeps: those at most `around` turns from a
/// turn with a match.
struct TurnsNear {
    /// How many turns away from a match a turn is kept.
    around: usize,
    /// The turns with a match.
    matched: BTreeSet<usize>,
}

impl TurnsNear {
    /// Whether `turn` is at most `around` turns from a turn with a match.
    fn holds(&self, turn: usize) -> bool {
        self.matched
            .range(turn.saturating_sub(self.around)..=turn.saturating_add(self.around))
            .next()
            .is_some()
    }

    /// The turns near those of `matched`, at most `around` turns away.
    fn new<I>(matched: I, around: usize) -> Self
    where
        I: IntoIterator<Item = usize>,
    {
        Self {
            around,
            matched: matched.into_iter().collect(),
        }
    }
}

/// How to read the transcripts, besides which records to pick and keep.
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool turns on one thing to read, apart from the others"
)]
pub struct Reading {
    /// With `--around-records` or `--around-turns`, what to keep next to
    /// a record `--grep` matched, as context.
    pub around: Option<Around>,
    /// For `sessions`: whether to read the commits the Bash calls made.
    pub commits: bool,
    /// The kinds of record, besides those picked, whose matches of the
    /// including patterns to count, for the note that says a search would
    /// find more with `--type`; `None` not to count any.
    pub elsewhere: Option<Types>,
    /// With `--around-lines`, how many lines around each line `--grep` matched
    /// to list in a record's `matches`.
    pub excerpt: Option<usize>,
    /// For `stats --by grep`: whether to note in each record which of the
    /// including patterns matched it, testing every one rather than
    /// stopping at the first.
    pub hits: bool,
    /// For `sessions --keep-pastes`: whether `first_prompt` keeps each
    /// paste and its tags, in place of a count of what was pasted.
    pub keep_pastes: bool,
    /// The language of the note that marks a cut, as in `first_match`:
    /// English for JSON, whose values do not change with `--lang`.
    pub lang: Lang,
    /// For `sessions --grep`: the kinds of record whose matches of the
    /// including patterns to count, keeping every prompt the other filters
    /// let through rather than only the prompts the patterns match; `None`
    /// otherwise.
    pub mentions: Option<Types>,
    /// For `sessions --grep-mode all`: whether to keep only the sessions
    /// whose counted matches, between them, match every including pattern.
    pub mentions_all: bool,
    /// Whether to read how each sub-agent was started, for the records
    /// that say it; the others read none of its meta file.
    pub spawns: bool,
    /// For `sessions --started-since` and `--started-until`: the range
    /// a session's first prompt must fall in, whatever the range and the
    /// other filters select, for the session to be listed. Every file is
    /// read then, as a later copy of a session needs its prompts to tell
    /// its own from the copied.
    pub started: Option<DayRange>,
    /// Whether to read sub-agent transcripts too.
    pub subagents: bool,
    /// For `sessions --touched`: whether to note the calls that touched a
    /// `--touched` path, to keep the sessions that did or never did.
    pub touches: bool,
    /// Whether to add up the tokens of each session's responses in the
    /// range.
    pub usage: bool,
}

/// One kind of record and how it is picked out of transcript lines. A
/// picker is made for each file, so it can remember what it saw earlier in
/// the file.
pub trait Pick {
    /// The record it makes.
    type Record: Select;

    /// When the result of the call `tool_use_id` was written, as only the
    /// whole file tells: asked once every line has been seen. Only calls
    /// have one.
    fn answered_at(&self, _tool_use_id: &str) -> Option<Stamp> {
        None
    }

    /// Whether `record`, from the block `block` of its line, is the last
    /// reply of its turn, as only the whole file tells: asked once every
    /// line has been seen. Only replies can be.
    fn is_final(&self, _record: &Self::Record, _block: usize) -> bool {
        false
    }

    /// What the call `tool_use_id` came to, its text not yet masked, as
    /// only the whole file tells: asked once every line has been seen.
    /// Only calls have one.
    fn outcome(&self, _tool_use_id: &str) -> Option<&Outcome> {
        None
    }

    /// What the shell command on the line `line` wrote, not yet masked, as
    /// only a later line tells: asked once every line has been seen. Only
    /// prompts can have one.
    fn output(&self, _line: &str) -> Option<&str> {
        None
    }

    /// Makes the records of an entry that `wants` accepted, each with its
    /// block's index in the line. A record comes with its text masked and
    /// its metadata not, as a `Draft` that only `Mask::seal` opens.
    fn pick(&mut self, spot: &Spot<'_>, entry: &Entry) -> Vec<(usize, Draft<Self::Record>)>;

    /// The entries the reader should deliver.
    fn roles(&self) -> Roles;

    /// Whether the user sent another prompt in place of `record`, as only
    /// the whole file tells: asked once every line has been seen. Only
    /// prompts can be.
    fn superseded(&self, _record: &Self::Record) -> bool {
        false
    }

    /// Whether `record` is plain text whose turn has no reply in the whole
    /// file, as only the whole file tells: asked once every line has been
    /// seen. Only prompts can be.
    fn unanswered(&self, _record: &Self::Record) -> bool {
        false
    }

    /// Whether `entry` holds records of this kind. It sees every delivered
    /// entry in file order, so it can also take notes.
    fn wants(&mut self, entry: &Entry) -> bool;
}

/// What a record offers to the collector besides its shared keys.
pub trait Select: Record {
    /// For a call: its ID, its time, and where it says when its result was
    /// written and how long after it that was; `None` for the other kinds.
    fn answered_mut(&mut self) -> Option<(&str, Stamp, &mut Option<Stamp>, &mut Option<u64>)> {
        None
    }

    /// The kind's own facts for the filters.
    fn extra(&self) -> Extra<'_>;

    /// Where the kind says whether it is the last reply of its turn,
    /// `None` for a kind that does not.
    fn final_mut(&mut self) -> Option<&mut bool> {
        None
    }

    /// The texts `--around-lines` lists lines of, each named for `field`:
    /// `text` by default.
    fn grep_fields(&self) -> Vec<(String, Cow<'_, str>)> {
        vec![("text".to_owned(), self.grep_text())]
    }

    /// What `--grep` searches, built only when `--grep` is given.
    fn grep_text(&self) -> Cow<'_, str>;

    /// The shared keys, to fill in the session title.
    fn head_mut(&mut self) -> &mut Head;

    /// The record's `type`, as `--type` names it.
    fn kind(&self) -> &'static str;

    /// The kind's own fields that are not text, such as the tool's name,
    /// for the masks `--mask-values` asks for.
    fn labels_mut(&mut self) -> Vec<&mut String>;

    /// What masking the kind's own fields counted.
    fn masked_mut(&mut self) -> &mut Counts;

    /// The call's ID, where the kind carries what the call came to, and
    /// whether masking changed the record, `None` for a kind that is not a
    /// call.
    fn outcome_mut(&mut self) -> Option<(&str, &mut Option<Outcome>, &mut bool)> {
        None
    }

    /// The ID of the line of a shell command, where the kind carries what
    /// it wrote, the slot for that, and whether masking changed the
    /// record; `None` for the other records.
    fn output_mut(&mut self) -> Option<(&str, &mut String, &mut bool)> {
        None
    }

    /// What the search made of the record, which `--around-records` and
    /// `--around-lines` fill in.
    fn search_mut(&mut self) -> &mut Search;

    /// Where the record's line is, whose block `gather` fills in.
    fn source_mut(&mut self) -> &mut Source;

    /// Where the kind says whether the user sent another prompt in its
    /// place, `None` for a kind that does not.
    fn superseded_mut(&mut self) -> Option<&mut bool> {
        None
    }

    /// Where the kind says whether it is plain text with no reply in its
    /// turn, `None` for a kind that does not.
    fn unanswered_mut(&mut self) -> Option<&mut bool> {
        None
    }

    /// Where the kind carries the tokens of its response, `None` for a kind
    /// that does not.
    fn usage_mut(&mut self) -> Option<&mut Option<Usage>> {
        None
    }
}

/// The facts the filters see that only some kinds have, `None` for a kind
/// without them.
#[derive(Default)]
pub struct Extra<'record> {
    /// Why a tool call did not run, empty when it ran.
    pub denial: Option<&'record str>,
    /// Whether a tool reported a failure.
    pub is_error: Option<bool>,
    /// How a prompt was typed.
    pub kind: Option<&'static str>,
    /// The skill running at the time.
    pub skill: Option<&'record str>,
    /// The tool's name.
    pub tool: Option<&'record str>,
    /// What a tool call changed.
    pub touched: Option<&'record Touch>,
}

/// Where an entry is, for building its records.
pub struct Spot<'file> {
    /// The transcript file.
    pub file: &'file SessionFile,
    /// The 1-based line number.
    pub line: usize,
    /// The masking to apply.
    pub mask: &'file Mask,
    /// How the sub-agent whose transcript this is was started.
    pub started: &'file Started,
    /// When the line was written.
    pub timestamp: Stamp,
    /// The session title when the line was written, masked; empty in a
    /// sub-agent's transcript, whose records take their session's title.
    pub title: &'file str,
    /// What masking `title` counted, which each record of the line counts
    /// again, as it does the last title.
    pub title_masked: &'file Counts,
}

impl Spot<'_> {
    /// The shared keys of a record of `entry`. A line without a session ID
    /// takes it from the file name.
    pub fn head(&self, entry: &Entry) -> Head {
        let session_id = if entry.session_id.is_empty() {
            self.file
                .path
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
        } else {
            entry.session_id.clone()
        };
        Head {
            agent: AGENT,
            agent_version: entry.version.clone(),
            session_id,
            session_title: String::new(),
            session_title_then: self.title.to_owned(),
            project: self.file.project.clone(),
            project_name: String::new(),
            cwd: entry.cwd.clone(),
            git_branch: entry.git_branch.clone(),
            timestamp: self.timestamp,
            turn: 0,
            masked: self.title_masked.clone(),
            meta_masked: Counts::default(),
        }
    }

    /// How the sub-agent was started, adding what masking its description
    /// counted to `masked`, as each of its records counts it again.
    pub fn spawned(&self, masked: &mut Counts) -> Spawned {
        masked.merge(&self.started.masked);
        self.started.spawned.clone()
    }

    /// The sub-agent file name, or empty for the session itself.
    pub fn subagent(&self) -> String {
        self.file.subagent.clone().unwrap_or_default()
    }
}

/// How the sub-agent of a file was started, with its description masked
/// once for all its records; empty for a session's own transcript.
#[derive(Default)]
pub struct Started {
    /// What masking the description counted.
    pub masked: Counts,
    /// Whether masking changed the description.
    pub redacted: bool,
    /// The keys its records carry.
    pub spawned: Spawned,
}

impl Started {
    /// `spawn` with its description masked by `mask`. The type is masked
    /// with the other labels when a record is sealed.
    pub fn of(spawn: Spawn, mask: &Mask) -> Self {
        let mut masked = Counts::default();
        let (description, redacted) = mask.text(&spawn.description, &mut masked);
        Self {
            masked,
            redacted,
            spawned: Spawned {
                subagent_type: spawn.agent_type,
                subagent_description: description,
                parent_tool_use_id: spawn.tool_use_id,
            },
        }
    }

    /// How the sub-agent of `file` was started, read from its meta file
    /// when `reading` asks for it, with a warning when that file cannot be
    /// used; empty for a session's own transcript.
    fn read(
        source: &mut Root,
        file: &SessionFile,
        reading: Reading,
        mask: &Mask,
        warnings: &mut Vec<String>,
    ) -> Self {
        if !reading.spawns || file.parent.is_none() {
            return Self::default();
        }
        match source.read_spawn(file) {
            Ok(spawn) => Self::of(spawn, mask),
            Err(warning) => {
                warnings.push(warning_line(&warning.path, &warning.error.to_string()));
                Self::default()
            }
        }
    }
}

/// What each session's sub-agents found, by the session's file, which
/// counts toward the session: the matches of `Reading::mentions`, the
/// calls of `Reading::touches`, and the commits of `Reading::commits`.
#[derive(Default)]
struct Delegated {
    /// The commits.
    commits: HashMap<PathBuf, Vec<Made>>,
    /// The matches.
    mentions: HashMap<PathBuf, Vec<Mention>>,
    /// The calls that touched a path.
    touches: HashMap<PathBuf, Vec<Touching>>,
}

impl Delegated {
    /// Adds what the sub-agents of `session` found to it.
    fn hand_over<T>(&mut self, session: &mut FileRecords<'_, T>) {
        if let Some(theirs) = self.commits.remove(&session.file.path) {
            session.commits.extend(theirs);
            session.commits.sort_by_key(|made| made.timestamp.instant());
        }
        if let Some(theirs) = self.mentions.remove(&session.file.path)
            && let Some(ref mut mentions) = session.mentions
        {
            mentions.extend(theirs);
            // The first match of the session is the earliest of all.
            mentions.sort_by_key(Mention::instant);
        }
        if let Some(theirs) = self.touches.remove(&session.file.path)
            && let Some(ref mut touches) = session.touches
        {
            touches.calls.extend(theirs);
        }
    }

    /// Takes what `read` found from `file` when it is a sub-agent's, to
    /// hand it over to its session.
    fn take_from<T>(&mut self, file: &SessionFile, read: &mut Read<T>) {
        let Some(ref parent) = file.parent else {
            return;
        };
        let (mentions, touches) = (&mut read.mentions, &mut read.touches);
        self.commits
            .entry(parent.clone())
            .or_default()
            .append(&mut read.commits);
        if let Some(theirs) = mentions.take() {
            self.mentions
                .entry(parent.clone())
                .or_default()
                .extend(theirs);
        }
        if let Some(theirs) = touches.take() {
            self.touches
                .entry(parent.clone())
                .or_default()
                .extend(theirs.calls);
        }
    }
}

/// The records of `Reading::elsewhere` the patterns matched across the
/// files, by type, line ID, and block, which a resumed copy repeats.
#[derive(Default)]
struct Elsewhere {
    /// The keys of the records with a line ID.
    keys: HashSet<(&'static str, String, usize)>,
    /// How many records without a line ID of each type, which cannot be
    /// told apart.
    unkeyed: HashMap<&'static str, usize>,
}

impl Elsewhere {
    /// Adds the records of one file, by type, line ID, and block.
    fn add(&mut self, keys: Vec<(&'static str, String, usize)>) {
        for key in keys {
            if key.1.is_empty() {
                let count = self.unkeyed.entry(key.0).or_default();
                *count = count.saturating_add(1);
            } else {
                self.keys.insert(key);
            }
        }
    }

    /// How many records there are of each of the types `reading` counts,
    /// each once, in their order, without the types of none.
    fn counts(&self, reading: Reading) -> Vec<(&'static str, usize)> {
        reading
            .elsewhere
            .map_or_else(Vec::new, Types::names)
            .into_iter()
            .filter_map(|kind| {
                let keyed = self.keys.iter().filter(|key| key.0 == kind).count();
                let count =
                    keyed.saturating_add(self.unkeyed.get(kind).copied().unwrap_or_default());
                (count > 0).then_some((kind, count))
            })
            .collect()
    }
}

/// Reads every transcript under `root`, a directory or a zip of one whose
/// DOS times are read in `zone`, and keeps the records that `new_picker`
/// picks and `query` lets through, reading them as `reading` says. A file
/// that cannot be read is skipped with a warning, so one bad file does not
/// hide the rest.
///
/// # Errors
///
/// When `root` cannot be listed or read as a zip archive. A file whose
/// modification time cannot be shown is skipped with a warning.
pub fn collect<P, F>(
    root: &Path,
    zone: &TimeZone,
    reading: Reading,
    given: &Query,
    mask: &Mask,
    new_picker: F,
) -> Result<Corpus<P::Record>, Failure>
where
    P: Pick,
    F: Fn() -> P,
{
    let (mut source, found) = list(root, zone, reading.subagents)?;
    let query = &Query {
        whole_sessions: whole_sessions(&found.sessions, given),
        ..given.clone()
    };
    let mut warnings: Vec<String> = found
        .warnings
        .iter()
        .map(|warning| warning_line(&warning.path, &warning.error.to_string()))
        .collect();
    let mut skipped = Skipped::default();
    let mut troubled_files = 0_usize;
    let mut sessions = Vec::new();
    // The masked title of each session's own transcript, for its sub-agents.
    let mut titles: HashMap<PathBuf, (String, Counts)> = HashMap::new();
    // What masking a sub-agent's own title counted, kept until it is known
    // whether its session's title replaces it.
    let mut own_titles: HashMap<PathBuf, Counts> = HashMap::new();
    let mut delegated = Delegated::default();
    let mut elsewhere = Elsewhere::default();
    // With `Reading::started`, the prompts of each session's transcript.
    let mut openings = Vec::new();
    for file in &found.sessions {
        // A time outside the supported years skips this file, not the run.
        let modified = match Stamp::from_system_time(file.modified) {
            Ok(stamp) => stamp,
            Err(failure) => {
                warnings.push(warning_line(&file.path, &failure.to_string()));
                continue;
            }
        };
        if reading.started.is_none() && cannot_hold(file, modified, query) {
            continue;
        }
        let started = Started::read(&mut source, file, reading, mask, &mut warnings);
        let picker = new_picker();
        match read_file(&mut source, file, &started, query, mask, picker, reading) {
            Ok(mut read) => {
                elsewhere.add(mem::take(&mut read.elsewhere));
                delegated.take_from(file, &mut read);
                if file.parent.is_some() {
                    own_titles.insert(file.path.clone(), read.title_masked);
                } else if reading.subagents && !read.title.is_empty() {
                    titles.insert(file.path.clone(), (read.title, read.title_masked));
                } else {
                    // No sub-agent reads this title.
                }
                if !read.skipped.is_empty() {
                    skipped.add(read.skipped);
                    troubled_files = troubled_files.saturating_add(1);
                }
                openings.push((file, mem::take(&mut read.openings)));
                if !read.records.is_empty() {
                    sessions.push(FileRecords {
                        branches: read.branches,
                        cwd: read.cwd,
                        file,
                        last: read.last,
                        modified,
                        mentions: read.mentions,
                        opened: true,
                        commits: read.commits,
                        records: read.records,
                        titles: read.titles,
                        touches: read.touches,
                        usage: read.usage,
                    });
                }
            }
            Err(error) => warnings.push(warning_line(&file.path, &error)),
        }
    }
    warnings.extend(skipped_warning(skipped, troubled_files));
    if let Some(range) = reading.started {
        mark_opened(&mut sessions, openings, range);
    }
    for session in &mut sessions {
        inherit_title(session.file, &mut session.records, &titles, &own_titles);
        delegated.hand_over(session);
    }
    sessions.sort_by(|left, right| {
        let first = |session: &FileRecords<'_, P::Record>| {
            session.records.first().map(|pair| pair.1.head().timestamp)
        };
        in_session_order((first(left), left.file), (first(right), right.file))
    });
    mark_touched(&mut sessions);
    // A warning quotes a path, which can hold a masked value.
    let shown = warnings
        .iter()
        .map(|warning| mask.meta(warning, &mut Counts::default()))
        .collect();
    let mut corpus = gather(sessions, shown, mask, &query.grep, &reading);
    corpus.elsewhere = elsewhere.counts(reading);
    let kept: BTreeSet<&str> = corpus
        .records
        .iter()
        .map(|record| record.head().session_id.as_str())
        .chain(corpus.sessions.iter().map(|session| session.id.as_str()))
        .collect();
    check_session_prefixes(&kept, query)?;
    Ok(corpus)
}

/// Opens `root`, a directory or a zip of one whose DOS times are read in
/// `zone`, and lists its transcripts, with the sub-agents' when
/// `subagents` is set.
///
/// # Errors
///
/// When `root` cannot be listed or read as a zip archive.
fn list(root: &Path, zone: &TimeZone, subagents: bool) -> Result<(Root, Found), Failure> {
    let source = Root::open(root, zone)?;
    let found = source
        .find_sessions(subagents)
        .map_err(Failure::ListProjects)?;
    Ok((source, found))
}

/// Whether `file`, last written at `modified`, holds nothing `query` can
/// keep, so it need not be read: it was last written before the first day,
/// as far as `modified` is exact, or it is of a session `--session` leaves
/// out. To tell when sessions
/// started, every file is read all the same, as a later copy of a session
/// needs its prompts; the filters still drop its records then.
fn cannot_hold(file: &SessionFile, modified: Stamp, query: &Query) -> bool {
    // A sub-agent's transcript belongs to its parent's session.
    let session = file.parent.as_deref().unwrap_or(&file.path).file_stem();
    (file.modified_exact && query.range.starts_after(modified.instant()))
        || !session.is_none_or(|id| query.may_hold_session(&id.to_string_lossy()))
}

/// The warning for the lines `skipped` in `troubled_files` files, or `None`
/// when no file had any.
fn skipped_warning(skipped: Skipped, troubled_files: usize) -> Option<String> {
    (troubled_files > 0).then(|| {
        format!(
            "ccdig: warning: skipped {} undecodable, {} timestamp-less, and {} over-{}-MiB line(s) in {troubled_files} file(s)",
            skipped.undecodable,
            skipped.untimed,
            skipped.oversized,
            MAX_LINE_BYTES >> 20_u32,
        )
    })
}

/// A warning about `path`. Control characters are neutralized because the
/// message can quote a file name from someone else's archive.
fn warning_line(path: &Path, error: &str) -> String {
    clean_text(&format!(
        "ccdig: warning: skipping {}: {error}",
        path.display()
    ))
}

/// The values of `--session` without a leading `!` that are a whole ID of
/// a session of `files`, which name that one.
fn whole_sessions(files: &[SessionFile], query: &Query) -> Vec<String> {
    let ids: BTreeSet<String> = files
        .iter()
        .filter(|file| file.parent.is_none())
        .filter_map(|file| file.path.file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .collect();
    query
        .sessions
        .include
        .iter()
        .filter(|value| ids.contains(*value))
        .cloned()
        .collect()
}

/// Checks that each `--session` value without a leading `!` that is no
/// whole ID starts one of the sessions the other filters `kept` at most,
/// as a short ID is typed to read one session.
///
/// # Errors
///
/// When a value starts more than one of them.
fn check_session_prefixes(kept: &BTreeSet<&str>, query: &Query) -> Result<(), Failure> {
    for prefix in &query.sessions.include {
        if query.whole_sessions.contains(prefix) {
            continue;
        }
        let named: Vec<String> = kept
            .iter()
            .filter(|id| id.starts_with(prefix.as_str()))
            .map(|id| (*id).to_owned())
            .collect();
        if named.len() > 1 {
            return Err(Failure::AmbiguousSession {
                ids: named,
                prefix: prefix.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
