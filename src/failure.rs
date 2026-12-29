//! The errors ccdig reports, each with a prefix naming what failed.

use std::io;

/// An error that stops a command. The message is printed after `ccdig: `.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    /// `--fields` names a key by another name a user may type for it, as
    /// `time` for `timestamp`.
    #[error("--fields: {name:?} is not a key; use {key:?}")]
    AliasedField {
        /// The key it stands for.
        key: &'static str,
        /// The name given.
        name: String,
    },
    /// A value of `--session` is the start of more than one session ID.
    #[error(
        "--session {prefix} names more than one session: {}; give more of the ID",
        either(ids)
    )]
    AmbiguousSession {
        /// The session IDs it starts, in order.
        ids: Vec<String>,
        /// The value as given.
        prefix: String,
    },
    /// `--around-records`, `--around-turns`, or `--around-lines` is given
    /// without a pattern for it to find.
    #[error("{flag} needs --grep or --igrep with a pattern that does not start with !")]
    AroundNeedsGrep {
        /// The flag.
        flag: &'static str,
    },
    /// `--around-records` and `--around-turns` are both given, which keep
    /// context in two ways.
    #[error("--around-records cannot be used with --around-turns")]
    AroundRecordsWithTurns,
    /// `stats --by grep` is given without a pattern to group by.
    #[error("--by grep needs --grep or --igrep with a pattern that does not start with !")]
    ByGrepNeedsGrep,
    /// `stats --by grep` is given the same pattern through `--grep` and
    /// `--igrep`, whose groups it would write as one.
    #[error(
        "--grep and --igrep are both given {pattern}, which --by grep would write as one group; give it to one of them"
    )]
    ByGrepTwice {
        /// The pattern given to both.
        pattern: String,
    },
    /// `stats --by subagent` or `--by subagent_type` is given without
    /// `--subagents`, so no record has a sub-agent.
    #[error("--by {by} needs --subagents")]
    ByNeedsSubagents {
        /// The `--by` key.
        by: &'static str,
    },
    /// `--message-chars` or `--tool-chars` is neither a positive count nor
    /// a range counted from 1.
    #[error(
        "{flag} takes a count of characters such as 2000, or a range such as 2001-4000 counted from 1: {given:?}"
    )]
    CharRange {
        /// The flag.
        flag: &'static str,
        /// What it was given.
        given: String,
    },
    /// The session limit of the digest is not positive.
    #[error("--max-session-chars must be positive")]
    DigestLimitNotPositive,
    /// The prompt limit leaves no room in the session limit. A cut prompt
    /// is the limit plus an ellipsis, so a limit that is not below the
    /// session limit lets one long prompt use the whole budget.
    #[error("--message-chars must keep fewer characters than --max-session-chars")]
    DigestPromptLimitTooLarge,
    /// `CCDIG_MASK` names a mask `--mask` does not know.
    #[error("CCDIG_MASK: unknown mask {name:?}: use {known}")]
    EnvMask {
        /// The masks `--mask` takes, listed.
        known: String,
        /// The unknown name.
        name: String,
    },
    /// A variable holds a value its flag does not take.
    #[error("{variable}: unknown value {name:?}: use {known}")]
    EnvValue {
        /// The values the flag takes, listed.
        known: String,
        /// The unknown value.
        name: String,
        /// The variable.
        variable: &'static str,
    },
    /// `--final` is given with `--around-records`, which keeps the records next
    /// to a reply before its file tells whether it is the last of its turn.
    #[error("--final cannot be used with --around-records")]
    FinalWithAround,
    /// A pattern of `--forbid`, or of `CCDIG_FORBID` as `flag` says, is
    /// not a valid regular expression.
    #[error("{flag}: parse {pattern:?}: {source}")]
    Forbid {
        /// The flag or variable that gave it.
        flag: &'static str,
        /// The pattern.
        pattern: String,
        /// Why it is not valid.
        #[source]
        source: regex::Error,
    },
    /// A pattern of `--forbid`, or of `CCDIG_FORBID` as `flag` says,
    /// matches an empty string, which every output holds.
    #[error("{flag}: {pattern:?} matches an empty string, so it would stop every run")]
    ForbidEmpty {
        /// The flag or variable that gave it.
        flag: &'static str,
        /// The pattern.
        pattern: String,
    },
    /// The file after `@` in `--forbid`, or in `CCDIG_FORBID` as `flag`
    /// says, cannot be read.
    #[error("{flag}: read {path}: {source}")]
    ForbidFile {
        /// The flag or variable that gave it.
        flag: &'static str,
        /// The file.
        path: String,
        /// Why it could not be read.
        #[source]
        source: io::Error,
    },
    /// `--grep` is not a valid regular expression.
    #[error("parse grep: {0}")]
    Grep(#[source] regex::Error),
    /// `--grep-mode` is given without a pattern for it to combine.
    #[error("--grep-mode needs --grep or --igrep with a pattern that does not start with !")]
    GrepModeNeedsGrep,
    /// `--root` is not given and there is no home directory to default to.
    #[error("find the default --root: HOME is not set")]
    Home,
    /// A record cannot be encoded as JSON.
    #[error("write json: {0}")]
    Json(#[source] serde_json::Error),
    /// `--kind` names something other than a kind of prompt, as a record
    /// type.
    #[error("--kind takes {kinds}; pick the record types with --type: {types}")]
    KindValue {
        /// The kinds of prompt.
        kinds: String,
        /// The record types.
        types: String,
    },
    /// `--lang` is given for a format that writes no words of ccdig's
    /// own around the records.
    #[error("--lang needs --format md or html, as json and jsonl write the records alone")]
    LangNeedsWords,
    /// `--fields` names a key `--format lines` does not write before a line.
    #[error(
        "--format lines writes only timestamp, session, project, type, turn, or tool before each line, not {name:?}"
    )]
    LinesField {
        /// The key named.
        name: String,
    },
    /// `--format lines` is given to a command other than `records`.
    #[error("--format lines is for records; use jsonl, json, md, or html")]
    LinesForRecords,
    /// `--format lines` is given without a pattern whose lines to write.
    #[error("--format lines needs --grep or --igrep with a pattern that does not start with !")]
    LinesNeedGrep,
    /// The history root cannot be listed.
    #[error("list projects: {0}")]
    ListProjects(#[source] io::Error),
    /// The file after `@` in `--mask-values` cannot be read.
    #[error("read mask values file {path}: {source}")]
    MaskFile {
        /// The file given to `--mask-values`.
        path: String,
        /// Why it could not be read.
        #[source]
        source: io::Error,
    },
    /// `--mask git-name`, `git-email`, or `git-user` is given and git
    /// config has no `key`.
    #[error("mask {kind}: git config has no {key}")]
    MaskGitUser {
        /// `user.name` or `user.email`.
        key: &'static str,
        /// The mask given, as `git-user`.
        kind: &'static str,
    },
    /// `--mask user` is given and `$HOME` names no user.
    #[error("mask user: HOME is not set or has no last part")]
    MaskUser,
    /// `--mask-values` is not a JSON object of labels to lists of values.
    #[error("{given}: {reason}")]
    MaskValues {
        /// `--mask-values`, with the file when one was given.
        given: String,
        /// What is wrong.
        reason: String,
    },
    /// `--no-mask` is given with `--mask` or `--mask-values`.
    #[error("--no-mask cannot be used with --mask or --mask-values")]
    MaskWithNoMask,
    /// `--project .` is given and the current directory cannot be read.
    #[error("--project . needs the current directory, which cannot be read")]
    NoCurrentDir,
    /// `--session current` is given outside Claude Code, where no variable
    /// names the session ccdig runs in.
    #[error(
        "--session current: CLAUDE_CODE_SESSION_ID is not set; run ccdig inside Claude Code or give a session ID"
    )]
    NoCurrentSession,
    /// The history root is a file that cannot be read as a zip archive.
    #[error("read archive {path}: {source}")]
    ReadArchive {
        /// The file.
        path: String,
        /// Why it could not be read.
        #[source]
        source: io::Error,
    },
    /// `--fields` names a key by the name it had before it was renamed.
    #[error("--fields: {name:?} is now {now:?}")]
    RenamedField {
        /// The key's current name.
        now: &'static str,
        /// The old name given.
        name: String,
    },
    /// The masking rules do not compile, which is a bug.
    #[error("compile masking rules: {0}")]
    Rules(#[source] regex::Error),
    /// A flag of `sessions` that changes which matches are counted is given
    /// without a pattern to count.
    #[error("sessions {flag} needs --grep or --igrep with a pattern that does not start with !")]
    SessionFlagNeedsGrep {
        /// The flag.
        flag: &'static str,
    },
    /// `--since` is not a calendar day.
    #[error("parse since: {0}")]
    Since(String),
    /// `--since` and `--until` describe an empty range.
    #[error("since is after until")]
    SinceAfterUntil,
    /// `sessions --sort` by the matches is given without a pattern to
    /// count.
    #[error("{sort} needs --grep or --igrep with a pattern that does not start with !")]
    SortNeedsGrep {
        /// `--sort` and the order, as typed.
        sort: &'static str,
    },
    /// `stats --sort` orders by tokens that no record `--type` picks
    /// carries.
    #[error("--sort {sort} needs --type reply, call, or thinking")]
    SortWithoutTokens {
        /// The `--sort` order.
        sort: &'static str,
    },
    /// `stats --sort` orders by tokens that a `--by` key leaves `null`.
    #[error("--sort {sort} cannot be used with --by {by}, which leaves usage null")]
    SortWithoutUsage {
        /// The `--by` key.
        by: &'static str,
        /// The `--sort` order.
        sort: &'static str,
    },
    /// `--started-since` or `--started-until` is neither a day nor a time,
    /// or the two describe an empty range: the message, which names them.
    #[error("{0}")]
    Started(String),
    /// `--superseded` is given with `--around-records`, which keeps the records
    /// next to a prompt before its file tells whether it was sent again.
    #[error("--superseded cannot be used with --around-records")]
    SupersededWithAround,
    /// A time cannot be formatted, such as one outside the supported years.
    #[error("format time: {0}")]
    TimeFormat(#[source] jiff::Error),
    /// `--time-format` is given with `--format md` or `html`, which write
    /// the times in a form of their own: RFC 3339 in Markdown, for people
    /// in HTML.
    #[error("--time-format needs --format jsonl or json")]
    TimeFormatNeedsJson,
    /// `sessions --touched-tool` is given without `--touched`, the calls
    /// it narrows.
    #[error("--touched-tool needs --touched")]
    ToolNeedsTouched,
    /// A `--touched` value has no part to match, as `.` or `/`.
    #[error("--touched needs a path with a part other than / and ., not {value:?}")]
    TouchedPath {
        /// The value given.
        value: String,
    },
    /// A value of `--turn` is not a turn or a range of turns.
    #[error(
        "--turn: {value:?} is not a turn or a range of turns from low to high, such as 3 or 1-3"
    )]
    Turn {
        /// The value as given.
        value: String,
    },
    /// A kind-specific flag is given without a `--type` it applies to.
    #[error("{flag} needs --type {kinds}")]
    TypeForFlag {
        /// The flag.
        flag: &'static str,
        /// The kinds it applies to.
        kinds: &'static str,
    },
    /// `--fields` names a key the command does not write.
    #[error("--fields: unknown key {name:?}: use {known}")]
    UnknownField {
        /// The keys the command writes, listed.
        known: String,
        /// The unknown key.
        name: String,
    },
    /// `--mask` or `CCDIG_MASK` leaves out a rule, after a `!`, that is
    /// not one of the built-in rules.
    #[error("{flag}: unknown rule {name:?}: use {known}")]
    UnknownRule {
        /// `--mask` or `CCDIG_MASK`, where the name was given.
        flag: &'static str,
        /// The names of the built-in rules, listed.
        known: String,
        /// The unknown name, without the `!`.
        name: String,
    },
    /// `--tz` names no known time zone.
    #[error("load time zone: unknown time zone {name}")]
    UnknownZone {
        /// The name given to `--tz`.
        name: String,
        /// Why the time zone database did not have it.
        #[source]
        source: jiff::Error,
    },
    /// `--until` is not a calendar day.
    #[error("parse until: {0}")]
    Until(String),
}

impl Failure {
    /// Whether the command line asked for something ccdig does not take:
    /// a flag or a variable with a value it does not take, or flags that
    /// do not go together. The other failures are of the run, such as a
    /// file that cannot be read.
    #[expect(
        clippy::unneeded_field_pattern,
        reason = "naming each field keeps a field added to a variant from going unseen here, where `..` is denied"
    )]
    pub const fn is_usage(&self) -> bool {
        match *self {
            Self::AliasedField { key: _, name: _ }
            | Self::AmbiguousSession { ids: _, prefix: _ }
            | Self::AroundNeedsGrep { flag: _ }
            | Self::AroundRecordsWithTurns
            | Self::ByGrepNeedsGrep
            | Self::ByGrepTwice { pattern: _ }
            | Self::ByNeedsSubagents { by: _ }
            | Self::CharRange { flag: _, given: _ }
            | Self::DigestLimitNotPositive
            | Self::DigestPromptLimitTooLarge
            | Self::EnvMask { known: _, name: _ }
            | Self::EnvValue {
                known: _,
                name: _,
                variable: _,
            }
            | Self::FinalWithAround
            | Self::Forbid {
                flag: _,
                pattern: _,
                source: _,
            }
            | Self::ForbidEmpty {
                flag: _,
                pattern: _,
            }
            | Self::Grep(_)
            | Self::GrepModeNeedsGrep
            | Self::KindValue { kinds: _, types: _ }
            | Self::LangNeedsWords
            | Self::LinesField { name: _ }
            | Self::LinesForRecords
            | Self::LinesNeedGrep
            | Self::MaskValues {
                given: _,
                reason: _,
            }
            | Self::MaskWithNoMask
            | Self::RenamedField { now: _, name: _ }
            | Self::SessionFlagNeedsGrep { flag: _ }
            | Self::Since(_)
            | Self::SinceAfterUntil
            | Self::SortNeedsGrep { sort: _ }
            | Self::SortWithoutTokens { sort: _ }
            | Self::SortWithoutUsage { by: _, sort: _ }
            | Self::Started(_)
            | Self::SupersededWithAround
            | Self::TimeFormatNeedsJson
            | Self::ToolNeedsTouched
            | Self::TouchedPath { value: _ }
            | Self::Turn { value: _ }
            | Self::TypeForFlag { flag: _, kinds: _ }
            | Self::UnknownField { known: _, name: _ }
            | Self::UnknownRule {
                flag: _,
                known: _,
                name: _,
            }
            | Self::UnknownZone { name: _, source: _ }
            | Self::Until(_) => true,
            Self::ForbidFile {
                flag: _,
                path: _,
                source: _,
            }
            | Self::Home
            | Self::Json(_)
            | Self::ListProjects(_)
            | Self::MaskFile { path: _, source: _ }
            | Self::MaskGitUser { key: _, kind: _ }
            | Self::MaskUser
            | Self::NoCurrentDir
            | Self::NoCurrentSession
            | Self::ReadArchive { path: _, source: _ }
            | Self::Rules(_)
            | Self::TimeFormat(_) => false,
        }
    }
}

/// `names` as a list for a message: `a, b, or c`.
fn either(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if rest.len() == 1 => format!("{} or {last}", rest.join(", ")),
        Some((last, rest)) if !rest.is_empty() => format!("{}, or {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}
