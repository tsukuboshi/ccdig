//! The filters every subcommand shares, and matching a record against them.

use jiff::Timestamp;
use regex::{Regex, RegexBuilder};

use crate::failure::Failure;
use crate::record::Touch;
use crate::when::DayRange;

/// What a record offers to the filters. A kind without a skill, a tool, or
/// an error flag has `None` there, and the filter on it lets the record
/// through, so the kinds can be mixed.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'record> {
    /// The git branch checked out at the time.
    pub branch: &'record str,
    /// The working directory.
    pub cwd: &'record str,
    /// Why a tool call did not run, empty when it ran.
    pub denial: Option<&'record str>,
    /// Whether the tool reported a failure.
    pub is_error: Option<bool>,
    /// How a prompt was typed.
    pub kind: Option<&'record str>,
    /// The project directory's name.
    pub project: &'record str,
    /// The session ID.
    pub session_id: &'record str,
    /// The skill running at the time.
    pub skill: Option<&'record str>,
    /// What `--grep` searches: the text as it will be printed, so after
    /// masking unless masking is off.
    pub text: &'record str,
    /// When the record was written.
    pub timestamp: Timestamp,
    /// The tool's name.
    pub tool: Option<&'record str>,
    /// What a tool call changed.
    pub touched: Option<&'record Touch>,
    /// The turn of the transcript file the record is in.
    pub turn: usize,
}

/// The values of one filter flag. A record passes when it matches one of
/// `include`, or `include` is empty, and none of `exclude`.
#[derive(Clone, Debug)]
pub struct Filter<T> {
    /// The values given with a leading `!`, without it.
    pub exclude: Vec<T>,
    /// The other values.
    pub include: Vec<T>,
}

/// What the filters make of a record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// It passes every filter: `--grep` or `--igrep` matched it, or none
    /// was given without a leading `!`.
    Hit,
    /// It passes every filter but that no including pattern matched it,
    /// so `--around-records` or `--around-turns` can keep it next to a
    /// match.
    Near,
    /// A filter other than the including patterns left it out.
    Out,
}

/// How the patterns of `--grep` and `--igrep` given without a leading `!`
/// combine.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GrepMode {
    /// A record must match every pattern.
    All,
    /// A record must match one of the patterns.
    #[default]
    Any,
}

/// The filters given on the command line. An empty filter or `None` lets
/// everything through.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// `--branch`: exact branch names.
    pub branches: Filter<String>,
    /// `--denial`: exact reasons a call did not run.
    pub denials: Filter<String>,
    /// `--final`: only the last reply of each turn when `true`, only the
    /// others when `false`. A file tells it only once it is read to the
    /// end, so `admits` does not see it.
    pub final_reply: Option<bool>,
    /// `--grep` and `--igrep`, compiled by `patterns`.
    pub grep: Filter<Regex>,
    /// `--grep-mode`: whether a record must match one of the including
    /// patterns or every one of them.
    pub grep_mode: GrepMode,
    /// `--status`: only failed tool results when `true`, only the others
    /// when `false`.
    pub is_error: Option<bool>,
    /// `--kind`: exact kinds of prompt.
    pub kinds: Filter<String>,
    /// `--project`: substrings of the project directory or the cwd.
    pub projects: Filter<String>,
    /// `--since` and `--until`.
    pub range: DayRange,
    /// `sessions --touched-tool`: exact tool names, for the calls `sessions
    /// --touched` counts alone.
    pub session_tools: Filter<String>,
    /// `sessions --touched`: paths, matched part by part by `touches`, for
    /// the sessions alone, not the records a search counts.
    pub session_touched: Filter<String>,
    /// `--session`: session ID prefixes.
    pub sessions: Filter<String>,
    /// `--skill`: exact skill names.
    pub skills: Filter<String>,
    /// `--superseded`: only the prompts sent again in place of when
    /// `true`, only the others when `false`. A file tells it only once it
    /// is read to the end, so `admits` does not see it.
    pub superseded: Option<bool>,
    /// `--tool`: exact tool names.
    pub tools: Filter<String>,
    /// `--touched`: paths, matched part by part by `touches`.
    pub touched: Filter<String>,
    /// `--turn`: the first and the last turn of each range.
    pub turns: Filter<(usize, usize)>,
    /// The values of `--session` without a leading `!` that are a whole
    /// session ID, which name that session alone.
    pub whole_sessions: Vec<String>,
}

impl<T> Default for Filter<T> {
    fn default() -> Self {
        Self {
            exclude: Vec::new(),
            include: Vec::new(),
        }
    }
}

impl<T> Filter<T> {
    /// Whether a record for which `test` tells which values it matches
    /// passes.
    pub fn allows<F>(&self, test: F) -> bool
    where
        F: Fn(&T) -> bool,
    {
        self.included(&test) && !self.excluded(test)
    }

    /// Whether a record for which `test` tells which values it matches
    /// matches a value given with a leading `!`.
    fn excluded<F>(&self, test: F) -> bool
    where
        F: Fn(&T) -> bool,
    {
        self.exclude.iter().any(test)
    }

    /// Whether a record for which `test` tells which values it matches
    /// matches a value given without a leading `!`, or none was given.
    fn included<F>(&self, test: F) -> bool
    where
        F: Fn(&T) -> bool,
    {
        self.include.is_empty() || self.include.iter().any(test)
    }

    /// Whether no value was given.
    pub const fn is_empty(&self) -> bool {
        self.include.is_empty() && self.exclude.is_empty()
    }
}

impl Filter<String> {
    /// Whether a record with `name` passes, matched exactly. A kind
    /// without the name (`None`) passes, so the kinds can be mixed.
    pub fn allows_name(&self, name: Option<&str>) -> bool {
        name.is_none_or(|have| self.allows(|want| want == have))
    }

    /// The values of a name flag: one with a leading `!` excludes, and a
    /// leading `\!` stands for a `!` that does not.
    pub fn names(values: Vec<String>) -> Self {
        let mut filter = Self::default();
        for value in values {
            if let Some(name) = value.strip_prefix('!') {
                filter.exclude.push(name.to_owned());
            } else if let Some(name) = value.strip_prefix("\\!") {
                filter.include.push(format!("!{name}"));
            } else {
                filter.include.push(value);
            }
        }
        filter
    }
}

impl Filter<Regex> {
    /// Whether `text` matches a pattern given with a leading `!`.
    pub fn excludes(&self, text: &str) -> bool {
        self.excluded(|pattern| pattern.is_match(text))
    }

    /// The indices of the patterns given without a leading `!` that `text`
    /// matches, in order. Unlike `includes`, it tests every one.
    pub fn hits(&self, text: &str) -> Vec<usize> {
        self.include
            .iter()
            .enumerate()
            .filter(|&(_, pattern)| pattern.is_match(text))
            .map(|(index, _)| index)
            .collect()
    }

    /// Whether `text` matches a pattern given without a leading `!`, or
    /// none was given.
    pub fn includes(&self, text: &str) -> bool {
        self.included(|pattern| pattern.is_match(text))
    }

    /// Where the patterns given without a leading `!` match `text`, as
    /// `[start, end]` in code points, counted from 0 with the end left
    /// out, so `text.chars().skip(start).take(end - start)` is the match.
    /// The spans are in order; ones that overlap or touch are merged, and
    /// empty matches are left out.
    pub fn spans(&self, text: &str) -> Vec<[usize; 2]> {
        self.spans_before(text, usize::MAX)
    }

    /// `spans` of `text`, from the matches that start before byte `bound`
    /// alone: a pattern is not run past it, so a long text costs no more
    /// than the start that is shown.
    pub fn spans_before(&self, text: &str, bound: usize) -> Vec<[usize; 2]> {
        let mut found: Vec<[usize; 2]> = self
            .include
            .iter()
            .flat_map(|pattern| {
                pattern
                    .find_iter(text)
                    .take_while(|matched| matched.start() < bound)
            })
            .filter(|matched| !matched.is_empty())
            .map(|matched| [matched.start(), matched.end()])
            .collect();
        found.sort_unstable();
        let mut merged: Vec<[usize; 2]> = Vec::with_capacity(found.len());
        for [start, end] in found {
            match merged.last_mut() {
                Some(&mut [_, ref mut last_end]) if start <= *last_end => {
                    *last_end = (*last_end).max(end);
                }
                _ => merged.push([start, end]),
            }
        }
        // Byte offsets to code points, counting each stretch once.
        let (mut byte, mut point) = (0_usize, 0_usize);
        let mut at = |offset: usize| {
            let between = text
                .get(byte..offset)
                .map_or(0, |part| part.chars().count());
            point = point.saturating_add(between);
            byte = offset;
            point
        };
        merged
            .into_iter()
            .map(|[start, end]| [at(start), at(end)])
            .collect()
    }
}

impl Query {
    /// Whether a record with `facts` passes every filter but `--grep` and
    /// `--igrep`.
    pub fn admits(&self, facts: &Facts<'_>) -> bool {
        self.range.contains(facts.timestamp)
            && self.matches_project(facts.project, facts.cwd)
            && self.allows_session(facts.session_id)
            && self.branches.allows(|branch| branch == facts.branch)
            && self.skills.allows_name(facts.skill)
            && self.tools.allows_name(facts.tool)
            && self.denials.allows_name(facts.denial)
            && self.kinds.allows_name(facts.kind)
            && facts.touched.is_none_or(|touch| self.admits_touch(touch))
            && self
                .turns
                .allows(|&(first, last)| (first..=last).contains(&facts.turn))
            && self
                .is_error
                .is_none_or(|want| facts.is_error.is_none_or(|failed| failed == want))
    }

    /// Whether a call that `touch` tells of passes `--touched`: one that
    /// changed nothing passes only without it, so a leading `!` leaves a
    /// path out of the calls that change one.
    fn admits_touch(&self, touch: &Touch) -> bool {
        self.touched.is_empty()
            || (*touch != Touch::Nothing && self.touched.allows(|want| touch_matches(touch, want)))
    }

    /// Whether `--session` keeps the records of the session `id`: a value
    /// without a leading `!` names it, and none with one starts it.
    fn allows_session(&self, id: &str) -> bool {
        (self.sessions.include.is_empty()
            || self
                .sessions
                .include
                .iter()
                .any(|want| self.names_session(want, id)))
            && !self
                .sessions
                .exclude
                .iter()
                .any(|unwanted| id.starts_with(unwanted.as_str()))
    }

    /// Whether a filter other than the including patterns leaves a record
    /// with `facts` out.
    fn is_out(&self, facts: &Facts<'_>) -> bool {
        !self.admits(facts) || self.grep.excludes(facts.text)
    }

    /// Whether `text` matches the including patterns as `grep_mode` asks,
    /// or none was given.
    fn matches_including(&self, text: &str) -> bool {
        match self.grep_mode {
            GrepMode::All => self
                .grep
                .include
                .iter()
                .all(|pattern| pattern.is_match(text)),
            GrepMode::Any => self.grep.includes(text),
        }
    }

    /// Whether the project directory's name or the cwd contains a
    /// `--project` value, or with a leading `=`, whether the directory's
    /// name is the value or what Claude Code names a directory after it as
    /// a path. The directory name is how Claude Code encodes the cwd the
    /// session started in (`/` and `.` become `-`), so both spellings work;
    /// a whole match leaves the cwd of each record alone, as a session
    /// started in a parent directory can move under the value. A leading
    /// `\=` stands for a `=` that is part of the value.
    pub fn matches_project(&self, project: &str, cwd: &str) -> bool {
        self.projects.allows(|filter| {
            if let Some(whole) = filter.strip_prefix('=') {
                return project == whole || project == project_dir(whole);
            }
            let part = filter
                .strip_prefix('\\')
                .filter(|rest| rest.starts_with('='))
                .unwrap_or(filter);
            project.contains(part) || cwd.contains(part)
        })
    }

    /// Whether a transcript of the session `id` can hold a record
    /// `--session` lets through, so a file of another session need not be
    /// opened. Claude Code names a transcript after its session and writes
    /// that ID on each of its lines, including the lines it copies into a
    /// resumed session. A value with a leading `!` cannot rule a file out,
    /// as other files are still read.
    pub fn may_hold_session(&self, id: &str) -> bool {
        self.sessions.include.is_empty()
            || self
                .sessions
                .include
                .iter()
                .any(|want| self.names_session(want, id))
    }

    /// Whether `want`, a value of `--session` without a leading `!`, names
    /// the session `id`: as that whole ID, or as the start of it.
    fn names_session(&self, want: &str, id: &str) -> bool {
        if self.whole_sessions.iter().any(|whole| whole == want) {
            id == want
        } else {
            id.starts_with(want)
        }
    }

    /// Whether a call of `tool` that `touch` tells of counts for `sessions
    /// --touched`: whether it matches a value given without a leading `!`,
    /// and one given with it, of the calls `sessions --touched-tool` lets through.
    pub fn touch_sides(&self, tool: &str, touch: &Touch) -> (bool, bool) {
        if !self.session_tools.allows_name(Some(tool)) {
            return (false, false);
        }
        let matches = |values: &[String]| values.iter().any(|want| touch_matches(touch, want));
        (
            matches(&self.session_touched.include),
            matches(&self.session_touched.exclude),
        )
    }

    /// What the filters make of a record with `facts`.
    pub fn verdict(&self, facts: &Facts<'_>) -> Verdict {
        if self.is_out(facts) {
            Verdict::Out
        } else if self.matches_including(facts.text) {
            Verdict::Hit
        } else {
            Verdict::Near
        }
    }

    /// What `verdict` makes of a record with `facts`, and for a hit the
    /// indices of the including patterns that matched it, as
    /// `Filter::hits` lists them; every pattern is tested once.
    pub fn verdict_hits(&self, facts: &Facts<'_>) -> (Verdict, Vec<usize>) {
        if self.is_out(facts) {
            return (Verdict::Out, Vec::new());
        }
        let hits = self.grep.hits(facts.text);
        let matched = match self.grep_mode {
            GrepMode::All => hits.len() == self.grep.include.len(),
            GrepMode::Any => !hits.is_empty(),
        };
        if self.grep.include.is_empty() || matched {
            (Verdict::Hit, hits)
        } else {
            (Verdict::Near, hits)
        }
    }
}

/// The parts of `path` between its slashes, or the backslashes of a
/// Windows path, without the empty ones and `.`.
fn path_parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect()
}

/// Whether `value` has a part `touches` can match, one other than `/` and
/// `.`.
pub fn names_a_path(value: &str) -> bool {
    !path_parts(value).is_empty()
}

/// The name Claude Code gives the project directory of `path`: each
/// character other than an ASCII letter or digit becomes `-`.
fn project_dir(path: &str) -> String {
    path.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect()
}

/// The ranges of turns `--turn` keeps, from values such as `3` and
/// `1-3`, or with a leading `!`, leaves out.
///
/// # Errors
///
/// When a value is not a turn or a range of them from low to high.
pub fn turn_ranges(values: Vec<String>) -> Result<Filter<(usize, usize)>, Failure> {
    let mut ranges = Filter::default();
    for value in values {
        let (side, spec) = match value.strip_prefix('!') {
            Some(rest) => (&mut ranges.exclude, rest),
            None => (&mut ranges.include, value.as_str()),
        };
        let number = |text: &str| text.parse::<usize>().ok();
        let range = match spec.split_once('-') {
            Some((low, high)) => number(low).zip(number(high)),
            None => number(spec).map(|turn| (turn, turn)),
        }
        .filter(|&(low, high)| low <= high)
        .ok_or_else(|| Failure::Turn {
            value: value.clone(),
        })?;
        side.push(range);
    }
    Ok(ranges)
}

/// Whether `path` is or is under `want`, a `--touched` value: the parts of
/// `want` appear in a row among the parts of `path`, from the root when
/// `want` is absolute. A part is matched whole, so `src/cli` is not in
/// `src/client`, but as a glob: `*` matches any characters of a part, `?`
/// one, and a part `**` any number of parts, none included.
pub fn touches(want: &str, path: &str) -> bool {
    let wanted = path_parts(want);
    let parts = path_parts(path);
    if wanted.is_empty() {
        return false;
    }
    let starts = glob_starts(&wanted, &parts);
    if want.starts_with('/') {
        return path.starts_with('/') && starts.first() == Some(&true);
    }
    starts.contains(&true)
}

/// For each place in `parts`, from the first to past the last, whether the
/// glob parts of `wanted` match the parts from there on, a part `**` any
/// number of them. Each glob part is tested against each part once, so no
/// run of `**` makes it slow.
fn glob_starts(wanted: &[&str], parts: &[&str]) -> Vec<bool> {
    let width = parts.len().saturating_add(1);
    // `after` holds the row of the glob parts after the one at hand.
    let mut after = vec![true; width];
    for &glob in wanted.iter().rev() {
        let mut row = vec![false; width];
        for at in (0..width).rev() {
            let next = at.saturating_add(1);
            let matched = if glob == "**" {
                after.get(at) == Some(&true) || (at < parts.len() && row.get(next) == Some(&true))
            } else {
                parts.get(at).is_some_and(|&part| part_matches(glob, part))
                    && after.get(next) == Some(&true)
            };
            if let Some(slot) = row.get_mut(at) {
                *slot = matched;
            }
        }
        after = row;
    }
    after
}

/// Whether `part` of a path matches `glob`, whose `*` matches any
/// characters and `?` one.
fn part_matches(glob: &str, part: &str) -> bool {
    let pattern: Vec<char> = glob.chars().collect();
    let text: Vec<char> = part.chars().collect();
    // Whether the pattern so far matches each prefix of the text.
    let mut row = vec![false; text.len().saturating_add(1)];
    if let Some(start) = row.first_mut() {
        *start = true;
    }
    for &wild in &pattern {
        let mut next = vec![false; row.len()];
        for at in 0..row.len() {
            let before = at.checked_sub(1);
            let matched = match wild {
                '*' => {
                    row.get(at) == Some(&true)
                        || before.is_some_and(|prev| next.get(prev) == Some(&true))
                }
                '?' => before.is_some_and(|prev| row.get(prev) == Some(&true)),
                literal => before.is_some_and(|prev| {
                    row.get(prev) == Some(&true) && text.get(prev) == Some(&literal)
                }),
            };
            if let Some(slot) = next.get_mut(at) {
                *slot = matched;
            }
        }
        row = next;
    }
    row.last() == Some(&true)
}

/// Whether a word of the shell command `command` is a path `touches`
/// `want`. The words are split at spaces, quotes, and the characters that
/// end a word in a command line, such as `;`, `|`, `>`, and the `=` of an
/// option, so a redirect or a `--out=FILE` is read too, and at `{`, `}`,
/// `,`, and `:`, for a brace expansion, a list, or a `FILE:LINE`.
pub fn command_touches(want: &str, command: &str) -> bool {
    command
        .split(|character: char| {
            character.is_whitespace() || "'\";|&<>()=`{},:".contains(character)
        })
        .any(|word| touches(want, word))
}

/// Whether `touch` changed `want`, or names it in a shell command.
fn touch_matches(touch: &Touch, want: &str) -> bool {
    match *touch {
        Touch::Command(ref command) => command_touches(want, command),
        Touch::Nothing => false,
        Touch::Path(ref path) => touches(want, path),
    }
}

/// Compiles the `--grep` pattern, ignoring case when `ignore_case` is set.
/// The regex crate runs in linear time, so no pattern can stall a search.
///
/// # Errors
///
/// When `pattern` is not a valid regular expression.
pub fn compile_grep(pattern: &str, ignore_case: bool) -> Result<Regex, Failure> {
    RegexBuilder::new(pattern)
        .case_insensitive(ignore_case)
        .build()
        .map_err(Failure::Grep)
}

/// Compiles the values of `--grep` and of `--igrep`, which ignores case.
/// One with a leading `!` excludes; a pattern that starts with `\!`
/// matches a `!`, as the regex crate reads `\!` as `!`.
///
/// # Errors
///
/// When a pattern is not a valid regular expression.
pub fn patterns<S>(grep: &[S], igrep: &[S]) -> Result<Filter<Regex>, Failure>
where
    S: AsRef<str>,
{
    let mut filter = Filter::default();
    for (values, ignore_case) in [(grep, false), (igrep, true)] {
        for value in values.iter().map(AsRef::as_ref) {
            match value.strip_prefix('!') {
                Some(pattern) => filter.exclude.push(compile_grep(pattern, ignore_case)?),
                None => filter.include.push(compile_grep(value, ignore_case)?),
            }
        }
    }
    Ok(filter)
}

#[cfg(test)]
mod tests;
