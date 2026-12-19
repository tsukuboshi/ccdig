//! Turning the command line and the environment into a `Config`: the flags
//! given before and after the subcommand are merged, the environment fills
//! in the defaults, and every value is checked and converted once.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::args::{
    Activity, Command, Common, GrepMode as ArgGrepMode, MaskKind, MaskValue, Output, Prompted,
    RecordType, Selection, Status, Superseded, Surroundings, TimeFormat as TimeFormatArg, Turned,
    env_value, listed, mask_kinds, value_names,
};
use super::environment::Environment;
use super::values::{self, Values};
use crate::collect::kinds::Types;
use crate::collect::mask::Mask;
use crate::collect::{Around, Reading};
use crate::config::{Config, Format, MaskReport, SessionSort, Shared};
use crate::failure::Failure;
use crate::filter::{Filter, GrepMode, Query, names_a_path, patterns, turn_ranges};
use crate::record::{Cuts, Kind, RECORD_KEYS, SESSION_KEYS, STATS_KEYS};
use crate::redact::{ExtraMasks, rule_names};
use crate::render::digest::Limits;
use crate::render::json::{Fields, Run};
use crate::render::lines::{DEFAULT_LINE_COLUMNS, LINE_COLUMNS};
use crate::stats::{By, Grouping, Sort};
use crate::text::{Lang, Span};
use crate::when::{DayRange, TimeFormat};
use jiff::tz::TimeZone;
use regex::Regex;

/// The keys renamed in the output, each by its old name, for `--fields`
/// to point from the old name to the new one.
const RENAMED_KEYS: [(&str, &str); 1] = [("title", "session_title")];

/// The names a user may type for a key that has another, each with the
/// key, for `--fields` to point from the one to the other.
const ALIASED_KEYS: [(&str, &str); 1] = [("time", "timestamp")];

/// The shared flags with the environment's defaults filled in, and what
/// they ask to be looked up.
struct Flags {
    /// The flags.
    common: Common,
    /// The git user email, looked up for `--mask git-email` or `git-user`.
    git_email: Option<String>,
    /// The git user name, looked up for `--mask git-name` or `git-user`.
    git_name: Option<String>,
    /// The language `CCDIG_LANG` names, kept apart from `--lang`, which
    /// only the formats it applies to take.
    lang: Option<Lang>,
    /// The values `--mask-values` gave.
    values: Values,
}

/// Which of the flags that apply to tool results alone are given.
#[derive(Clone, Copy, Debug)]
struct ResultFlags {
    /// `--denial`.
    denial: bool,
    /// `--status`.
    status: bool,
}

/// Which of the flags for calls and results are given.
#[derive(Clone, Copy)]
struct CallFlags {
    /// `--tool`.
    tool: bool,
    /// `--touched`.
    touched: bool,
}

/// The type-specific flags given, by the types they apply to.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says whether a flag of some types is given"
)]
struct Given {
    /// `--kind` or `--superseded`: prompts.
    prompt: bool,
    /// `--skill`: replies, calls, and results.
    skill: bool,
    /// `--status` or `--denial`: results.
    status: bool,
    /// `--tool` or `--touched`: calls and results.
    tool: bool,
}

/// The kind-specific filters, empty for `sessions`.
#[derive(Default)]
struct Narrowing {
    /// `--around-records` or `--around-turns`: what to keep around each
    /// match.
    around: Option<Around>,
    /// `--around-lines`: how many lines around each matched line to list.
    context: Option<usize>,
    /// How many lines around each matched line a search lists without
    /// `--around-lines`: none, but the lines themselves, in JSON and JSON Lines.
    /// Markdown prints those lines in place of the whole text, so it lists
    /// them only when asked.
    context_by_default: Option<usize>,
    /// `--denial`.
    denials: Vec<String>,
    /// The kinds, besides those picked, whose matches a search counts for
    /// the note that `--type` would list them.
    elsewhere: Option<Types>,
    /// `--final`.
    final_reply: Option<bool>,
    /// `--status`: whether to keep only failed results, only the others,
    /// or both.
    is_error: Option<bool>,
    /// `--kind`.
    kinds: Vec<String>,
    /// For `sessions`: the kinds of record whose matches a search counts.
    mentions: Option<Types>,
    /// `--skill`.
    skills: Vec<String>,
    /// Whether to read how each sub-agent was started, for `records`,
    /// whose records say it, and `stats --by subagent_type`.
    spawns: bool,
    /// `--subagents`.
    subagents: bool,
    /// `--superseded`.
    superseded: Option<bool>,
    /// `--tool`.
    tools: Vec<String>,
    /// `--touched`.
    touched: Vec<String>,
    /// `--turn`, as ranges of turns.
    turns: Filter<(usize, usize)>,
    /// Whether to add up each session's tokens, for `sessions`.
    usage: bool,
}

/// What `ccdig records` was given, its shared flags merged.
struct RecordsFlags {
    /// `--skill` and `--subagents`.
    activity: Activity,
    /// `--around-records`, `--around-turns`, and `--around-lines`.
    around: Surroundings,
    /// The shared flags, given before and after the subcommand.
    common: Common,
    /// `--max-chars`.
    max_chars: Option<usize>,
    /// `--message-chars`.
    message_chars: Option<String>,
    /// `--no-preview`.
    no_preview: bool,
    /// `--format` and `--fields`.
    output: Output,
    /// `--kind` and `--superseded`.
    prompted: Prompted,
    /// `--type`, `--tool`, `--status`, and `--denial`.
    selection: Selection,
    /// `--tool-chars`.
    tool_chars: Option<String>,
    /// `--final` and `--turn`.
    turned: Turned,
}

/// What `ccdig sessions` was given, its shared flags merged.
struct SessionsFlags {
    /// The shared flags.
    common: Common,
    /// `--keep-pastes`.
    keep_pastes: bool,
    /// `--fields` and `--format`.
    output: Output,
    /// `--sort`.
    sort: SessionSort,
    /// `--started-since`.
    started_since: Option<String>,
    /// `--started-until`.
    started_until: Option<String>,
    /// `--subagents`.
    subagents: bool,
    /// `--tool`.
    tools: Vec<String>,
    /// `--touched`.
    touched: Vec<String>,
    /// `--type`.
    types: Vec<RecordType>,
}

/// What `ccdig stats` was given, its shared flags merged.
struct StatsFlags {
    /// `--skill` and `--subagents`.
    activity: Activity,
    /// `--by`.
    by: Vec<By>,
    /// The shared flags, given before and after the subcommand.
    common: Common,
    /// `--min-count`.
    min_count: Option<usize>,
    /// `--format` and `--fields`.
    output: Output,
    /// `--kind` and `--superseded`.
    prompted: Prompted,
    /// `--type`, `--tool`, `--status`, and `--denial`.
    selection: Selection,
    /// `--sort`.
    sort: Sort,
    /// `--final` and `--turn`.
    turned: Turned,
}

impl ResultFlags {
    /// Whether any of them is given.
    const fn any(self) -> bool {
        self.denial || self.status
    }
}

impl Flags {
    /// `--root`, or `~/.claude/projects`; `with_env` has already filled in
    /// `CCDIG_ROOT` and `CLAUDE_CONFIG_DIR`.
    fn history_root(&self, environment: &Environment) -> Result<PathBuf, Failure> {
        if let Some(ref root) = self.common.root {
            return Ok(root.clone());
        }
        let home = environment.home.as_ref().ok_or(Failure::Home)?;
        Ok(PathBuf::from(home).join(".claude").join("projects"))
    }

    /// What to read and how to report it, with the filters in `narrowing`,
    /// and the language of the words when `worded`, as in Markdown, HTML,
    /// and the digest. The checks run in the order the errors are reported.
    fn shared(
        self,
        narrowing: Narrowing,
        worded: bool,
        environment: &Environment,
    ) -> Result<Shared, Failure> {
        // JSON and JSON Lines get English whatever the variable says: the
        // notes of a cut are written into the records' text before they are
        // rendered, and the JSON values must not change with the language.
        let lang = match (self.common.lang, worded) {
            (Some(_), false) => return Err(Failure::LangNeedsWords),
            (Some(given), true) => given.into(),
            (None, true) => self.lang.unwrap_or_default(),
            (None, false) => Lang::default(),
        };
        let zone = environment.zone(self.common.tz.as_deref().unwrap_or("Local"))?;
        let grep = patterns(&self.common.grep, &self.common.igrep)?;
        let finds = !grep.include.is_empty();
        let (record_mode, sessions_all) = grep_modes(self.common.grep_mode, &narrowing, finds)?;
        check_around(&narrowing, finds)?;
        let range = DayRange::parse(
            self.common.since.as_deref().unwrap_or_default(),
            self.common.until.as_deref().unwrap_or_default(),
            &zone,
        )?;
        let root = self.history_root(environment)?;
        let user = self.user(environment)?;
        let sessions = current_session(&self.common.sessions, environment)?;
        let projects = current_project(&self.common.projects, environment)?;
        let current = unnamed_current(&self.common.sessions, environment);
        let Self {
            common,
            git_email,
            git_name,
            lang: _env_lang,
            values,
        } = self;
        let has = |kind| common.masks.contains(&MaskValue::Add(kind));
        let skipped = skipped_rules(&common.masks, "--mask")?;
        let mask = Mask::new(
            common.no_mask,
            ExtraMasks {
                aws_accounts: has(MaskKind::AwsAccount),
                aws_profiles: has(MaskKind::AwsProfile),
                emails: has(MaskKind::Email),
                git_email,
                git_name,
                ips: has(MaskKind::Ip),
                user,
                values: values.pairs,
                skipped,
            },
        )?
        .with_home(project_of(environment.home.as_deref()));
        let names = mask_names(&common.masks);
        let reading = reading(&narrowing, finds, sessions_all, lang);
        Ok(Shared {
            current,
            forbid: forbid(&common.forbid, environment)?,
            lang,
            limit: common.limit,
            mask,
            mask_report: mask_report(&common),
            on_skip: common.on_skip.map_or_default(Into::into),
            query: Query {
                branches: Filter::names(common.branches),
                denials: Filter::names(narrowing.denials),
                final_reply: narrowing.final_reply,
                grep,
                grep_mode: record_mode,
                is_error: narrowing.is_error,
                kinds: Filter::names(narrowing.kinds),
                projects: Filter::names(projects),
                range,
                sessions: Filter::names(sessions),
                skills: Filter::names(narrowing.skills),
                superseded: narrowing.superseded,
                tools: Filter::names(narrowing.tools),
                touched: Filter::names(narrowing.touched),
                turns: narrowing.turns,
                ..Query::default()
            },
            reading,
            reveal_masked: common.reveal_masked,
            root,
            run: Run {
                since: common.since,
                until: common.until,
                tz: common.tz,
                mask: names,
                mask_values: values.labels,
                no_mask: common.no_mask,
            },
            time_format: TimeFormat::default(),
            zone,
        })
    }

    /// The user name `--mask user` asks to mask, after checking that
    /// `--no-mask` is not given with `--mask` or `--mask-values`.
    fn user(&self, environment: &Environment) -> Result<Option<String>, Failure> {
        let common = &self.common;
        if common.no_mask && !(common.masks.is_empty() && common.mask_values.is_empty()) {
            return Err(Failure::MaskWithNoMask);
        }
        if !common.masks.contains(&MaskValue::Add(MaskKind::User)) {
            return Ok(None);
        }
        let home = environment
            .home
            .as_deref()
            .and_then(|home| home.to_str())
            .unwrap_or_default();
        user_name(home).map(Some).ok_or(Failure::MaskUser)
    }

    /// `common` with the defaults in `environment` filled in. Masks from
    /// the environment are dropped under `--no-mask`.
    fn with_env(mut common: Common, environment: &Environment) -> Result<Self, Failure> {
        if common.root.is_none() {
            common.root = environment.root.clone().map(PathBuf::from).or_else(|| {
                environment
                    .claude_config_dir
                    .as_ref()
                    .map(|dir| PathBuf::from(dir).join("projects"))
            });
        }
        if common.on_skip.is_none()
            && let Some(ref value) = environment.on_skip
        {
            common.on_skip = Some(env_value("CCDIG_ON_SKIP", value)?);
        }
        // As with CCDIG_ON_SKIP, the flag replaces the variable, so a bad
        // value is reported only when the variable is read.
        let lang = environment
            .lang
            .as_deref()
            .filter(|_| common.lang.is_none())
            .map(|value| env_value::<super::args::Lang>("CCDIG_LANG", value))
            .transpose()?
            .map(Into::into);
        let mut flags = Self {
            common,
            git_email: None,
            git_name: None,
            lang,
            values: Values::default(),
        };
        if flags.common.no_mask {
            return Ok(flags);
        }
        // The flags add to the variables, which hold what is always masked;
        // an empty variable is unset, which leaves its masks out for once.
        if let Some(ref value) = environment.mask {
            let mut masks = mask_kinds(value)?;
            skipped_rules(&masks, "CCDIG_MASK")?;
            masks.append(&mut flags.common.masks);
            flags.common.masks = masks;
        }
        if let Some(ref value) = environment.mask_values {
            flags
                .common
                .mask_values
                .insert(0, value.to_string_lossy().into_owned());
        }
        flags.values = values::parse(&flags.common.mask_values, Environment::read_file)?;
        let has = |kind| flags.common.masks.contains(&MaskValue::Add(kind));
        let both = has(MaskKind::GitUser).then_some("git-user");
        let name = both.or_else(|| has(MaskKind::GitName).then_some("git-name"));
        let email = both.or_else(|| has(MaskKind::GitEmail).then_some("git-email"));
        let look_up = |asked: Option<&'static str>, key| {
            asked
                .map(|kind| {
                    environment
                        .git_config(key)
                        .ok_or(Failure::MaskGitUser { key, kind })
                })
                .transpose()
        };
        flags.git_name = look_up(name, "user.name")?;
        flags.git_email = look_up(email, "user.email")?;
        Ok(flags)
    }
}

impl From<Activity> for Narrowing {
    fn from(activity: Activity) -> Self {
        Self {
            skills: activity.skills,
            subagents: activity.subagents,
            ..Self::default()
        }
    }
}

/// Checks that `--around-records`, `--around-turns`, and `--around-lines`,
/// when `narrowing` has them, have a pattern to find, which `finds` says.
const fn check_around(narrowing: &Narrowing, finds: bool) -> Result<(), Failure> {
    if finds {
        return Ok(());
    }
    let flag = match narrowing.around {
        Some(Around::Records(_)) => "--around-records",
        Some(Around::Turns(_)) => "--around-turns",
        None if narrowing.context.is_some() => "--around-lines",
        None => return Ok(()),
    };
    Err(Failure::AroundNeedsGrep { flag })
}

/// Checks that each kind-specific flag given has a kind in `kinds` it
/// applies to: `tool` says which of the flags for calls and results are
/// given, and `results` which of the flags for results alone are.
fn check_kinds(
    kinds: Types,
    activity: &Activity,
    prompted: &Prompted,
    tool: CallFlags,
    results: ResultFlags,
) -> Result<(), Failure> {
    let assistant = kinds.reads_assistant();
    for (given, applies, flag, needed) in [
        (
            tool.touched,
            kinds.calls || kinds.results,
            "--touched",
            "call or result",
        ),
        (
            !prompted.kinds.is_empty(),
            kinds.prompts,
            "--kind",
            "prompt",
        ),
        (
            prompted.superseded.and_then(Superseded::keeps).is_some(),
            kinds.prompts,
            "--superseded",
            "prompt",
        ),
        (
            tool.tool,
            kinds.calls || kinds.results,
            "--tool",
            "call or result",
        ),
        (results.status, kinds.results, "--status", "result"),
        (results.denial, kinds.results, "--denial", "result"),
        (
            !activity.skills.is_empty(),
            assistant,
            "--skill",
            "reply, thinking, call, or result",
        ),
        (
            activity.subagents,
            assistant,
            "--subagents",
            "reply, thinking, call, or result",
        ),
    ] {
        if given && !applies {
            return Err(Failure::TypeForFlag {
                flag,
                kinds: needed,
            });
        }
    }
    Ok(())
}

/// Checks that each `--touched` value, a leading `!` aside, has a part to
/// match: `.` or `/` alone would match nothing.
fn check_touched(values: &[String]) -> Result<(), Failure> {
    values
        .iter()
        .find(|value| !names_a_path(value.strip_prefix('!').unwrap_or(value)))
        .map_or(Ok(()), |value| {
            Err(Failure::TouchedPath {
                value: value.clone(),
            })
        })
}

/// Checks that each `--kind` value, a leading `!` aside, is a kind of
/// prompt: a record type there is a mix-up with `--type`.
fn check_prompt_kinds(values: &[String]) -> Result<(), Failure> {
    for value in values {
        let name = value.strip_prefix('!').unwrap_or(value);
        if !Kind::ALL.iter().any(|kind| kind.name() == name) {
            let kinds: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
            return Err(Failure::KindValue {
                kinds: listed(&kinds),
                types: value_names::<RecordType>(),
            });
        }
    }
    Ok(())
}

/// The kinds `selection`, `activity`, and `prompted` pick, after checking
/// that each kind-specific flag given applies to one of them, and the
/// filters they ask for.
fn picked(
    selection: Selection,
    activity: Activity,
    prompted: Prompted,
) -> Result<(Types, Narrowing), Failure> {
    let Selection {
        denials,
        statuses,
        tools,
        touched,
        types,
    } = selection;
    // A record type given to --kind is a mix-up with --type, whatever else
    // is given; so is a path with nothing to match.
    check_prompt_kinds(&prompted.kinds)?;
    check_touched(&touched)?;
    let results_only = ResultFlags {
        denial: !denials.is_empty(),
        status: !statuses.is_empty(),
    };
    let mut kinds = record_types(
        &types,
        Given {
            prompt: !prompted.kinds.is_empty()
                || prompted.superseded.and_then(Superseded::keeps).is_some(),
            skill: !activity.skills.is_empty(),
            status: results_only.any(),
            tool: !tools.is_empty() || !touched.is_empty(),
        },
    );
    // A result would list each call --touched picks a second time.
    if types.is_empty() && !touched.is_empty() && !results_only.any() {
        kinds.results = false;
    }
    check_kinds(
        kinds,
        &activity,
        &prompted,
        CallFlags {
            tool: !tools.is_empty(),
            touched: !touched.is_empty(),
        },
        results_only,
    )?;
    let narrowing = Narrowing {
        is_error: status_filter(&statuses),
        denials,
        kinds: prompted.kinds,
        superseded: prompted.superseded.and_then(Superseded::keeps),
        tools,
        touched,
        ..activity.into()
    };
    Ok((kinds, narrowing))
}

/// The keys `--by` names, each once, in the order first given, after
/// checking that `sort` has tokens to sort by with them.
fn grouping_keys(given: Vec<By>, sort: Sort) -> Result<Vec<By>, Failure> {
    let mut keys: Vec<By> = Vec::new();
    for key in given {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    if let Some(tokens) = sort.tokens()
        && let Some(key) = keys.iter().find(|key| key.splits_responses())
    {
        return Err(Failure::SortWithoutUsage {
            by: key.name(),
            sort: tokens,
        });
    }
    Ok(keys)
}

/// The ID of the session Claude Code runs ccdig in, unless `sessions`, the
/// `--session` values, name it as `current` or `!current`.
fn unnamed_current(sessions: &[String], environment: &Environment) -> Option<String> {
    let named = sessions
        .iter()
        .any(|value| value.strip_prefix('!').unwrap_or(value) == "current");
    environment
        .session_id
        .as_ref()
        .filter(|_| !named)
        .map(|id| id.to_string_lossy().into_owned())
}

/// The `--grep-mode` a record is matched with, and whether `sessions`
/// keeps only the sessions whose records match every pattern between
/// them: there, a record matches one of the patterns.
///
/// # Errors
///
/// When `--grep-mode` is given and `finds` says no pattern without a
/// leading `!` is.
fn grep_modes(
    given: Option<ArgGrepMode>,
    narrowing: &Narrowing,
    finds: bool,
) -> Result<(GrepMode, bool), Failure> {
    if given.is_some() && !finds {
        return Err(Failure::GrepModeNeedsGrep);
    }
    let mode = given.map_or_default(GrepMode::from);
    let sessions_all = narrowing.mentions.is_some() && mode == GrepMode::All;
    Ok((
        if sessions_all { GrepMode::Any } else { mode },
        sessions_all,
    ))
}

/// The names `masks` gives, each once, in the order given: the masks
/// added, and the rules left out with their `!`, for the run `--format
/// json` writes.
fn mask_names(masks: &[MaskValue]) -> Vec<String> {
    let mut names = Vec::new();
    let shown = masks.iter().filter_map(|value| match *value {
        MaskValue::Add(kind) => kind.name(),
        MaskValue::Skip(ref rule) => Some(format!("!{rule}")),
    });
    for name in shown {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The built-in rules `masks`, from `flag`, leaves out with a leading `!`,
/// each once.
///
/// # Errors
///
/// When one is not the name of a built-in rule.
fn skipped_rules(masks: &[MaskValue], flag: &'static str) -> Result<Vec<String>, Failure> {
    let known = rule_names();
    let mut skipped = Vec::new();
    for value in masks {
        let MaskValue::Skip(ref rule) = *value else {
            continue;
        };
        if !known.contains(&rule.as_str()) {
            return Err(Failure::UnknownRule {
                flag,
                known: listed(&known),
                name: rule.clone(),
            });
        }
        if !skipped.contains(rule) {
            skipped.push(rule.clone());
        }
    }
    Ok(skipped)
}

/// The `--project` values with `.`, alone or after `!`, replaced by `=`
/// and the current directory, which matches that project alone.
///
/// # Errors
///
/// When `.` is given and the current directory cannot be read.
fn current_project(projects: &[String], environment: &Environment) -> Result<Vec<String>, Failure> {
    replace_named(projects, ".", |bang| {
        let cwd = environment.cwd.as_deref().ok_or(Failure::NoCurrentDir)?;
        Ok(format!("{bang}={}", cwd.to_string_lossy()))
    })
}

/// The `--session` values with `current`, alone or after `!`, replaced by
/// the ID of the session ccdig runs in.
///
/// # Errors
///
/// When `current` is given and the environment names no session.
fn current_session(sessions: &[String], environment: &Environment) -> Result<Vec<String>, Failure> {
    replace_named(sessions, "current", |bang| {
        let id = environment
            .session_id
            .as_deref()
            .ok_or(Failure::NoCurrentSession)?;
        // `Filter::names` reads a leading `!` as leaving out, so an ID
        // that starts with one is escaped to stay an ID.
        let shown = id.to_string_lossy();
        let escape = if bang.is_empty() && shown.starts_with('!') {
            "\\"
        } else {
            ""
        };
        Ok(format!("{bang}{escape}{shown}"))
    })
}

/// `values` with each that is `name`, alone or after `!`, replaced by
/// what `replace` makes of the `!`, or of none.
///
/// # Errors
///
/// When `replace` fails.
fn replace_named<F>(values: &[String], name: &str, replace: F) -> Result<Vec<String>, Failure>
where
    F: Fn(&str) -> Result<String, Failure>,
{
    values
        .iter()
        .map(|value| {
            let (bang, given) = value
                .strip_prefix('!')
                .map_or(("", value.as_str()), |rest| ("!", rest));
            if given == name {
                replace(bang)
            } else {
                Ok(value.clone())
            }
        })
        .collect()
}

/// How `--mask-report` writes, as text when only `--reveal-masked` asks
/// for a report.
fn mask_report(common: &Common) -> Option<MaskReport> {
    common
        .mask_report
        .map(Into::into)
        .or_else(|| common.reveal_masked.then_some(MaskReport::Text))
}

/// Checks the digest limits and converts them.
fn digest_limits(message_chars: String, session_chars: i64) -> Result<Limits, Failure> {
    let prompt = span_of(message_chars, "--message-chars")?;
    let session = usize::try_from(session_chars)
        .ok()
        .filter(|&session| session > 0)
        .ok_or(Failure::DigestLimitNotPositive)?;
    if prompt.take >= session {
        return Err(Failure::DigestPromptLimitTooLarge);
    }
    Ok(Limits {
        prompt,
        session_chars: session,
    })
}

/// Checks the keys `--fields` names against those the command writes,
/// `known`, and converts them.
fn fields(names: Vec<String>, known: &[&str]) -> Result<Fields, Failure> {
    if names.is_empty() {
        return Ok(Fields::default());
    }
    let mut picked = Filter::names(names);
    // A trailing comma, as in `text,`, names no key.
    picked.include.retain(|name| !name.is_empty());
    picked.exclude.retain(|name| !name.is_empty());
    if let Some(unknown) = picked
        .include
        .iter()
        .chain(&picked.exclude)
        .find(|name| !known.contains(&name.as_str()))
    {
        if let Some(&(_, now)) = RENAMED_KEYS
            .iter()
            .find(|&&(old, now)| old == unknown && known.contains(&now))
        {
            return Err(Failure::RenamedField {
                now,
                name: unknown.clone(),
            });
        }
        if let Some(&(_, key)) = ALIASED_KEYS
            .iter()
            .find(|&&(alias, key)| alias == unknown && known.contains(&key))
        {
            return Err(Failure::AliasedField {
                key,
                name: unknown.clone(),
            });
        }
        return Err(Failure::UnknownField {
            known: listed(known),
            name: unknown.clone(),
        });
    }
    Ok(Fields {
        exclude: picked.exclude,
        include: picked.include,
    })
}

/// The characters `flag` keeps: `N`, the first N, or `FROM-TO`, those
/// from FROM to TO, both counted from 1 as `cut -c` counts.
fn char_span(chars: Option<String>, flag: &'static str) -> Result<Option<Span>, Failure> {
    chars.map(|given| span_of(given, flag)).transpose()
}

/// The characters `given`, a value of `flag`, keeps, as `char_span`
/// reads them.
fn span_of(given: String, flag: &'static str) -> Result<Span, Failure> {
    let ends = match given.split_once('-') {
        Some((from, to)) => from.parse::<usize>().ok().zip(to.parse::<usize>().ok()),
        None => given.parse::<usize>().ok().map(|to| (1, to)),
    };
    match ends {
        Some((from, to)) if from >= 1 && to >= from => Ok(Span {
            skip: from.saturating_sub(1),
            take: to.saturating_sub(from).saturating_add(1),
        }),
        Some(_) | None => Err(Failure::CharRange { flag, given }),
    }
}

/// The types `--type` picks. Without it: the types every flag `given`
/// applies to, or when they share none, every type one of them applies to,
/// or prompts and replies when none is given.
fn record_types(types: &[RecordType], given: Given) -> Types {
    if types.is_empty() {
        // (whether given, prompts, replies, calls, results)
        let applies = [
            (given.prompt, [true, false, false, false]),
            (given.skill, [false, true, true, true]),
            (given.status, [false, false, false, true]),
            (given.tool, [false, false, true, true]),
        ];
        let flags: Vec<[bool; 4]> = applies
            .iter()
            .filter(|&&(on, _)| on)
            .map(|&(_, kinds)| kinds)
            .collect();
        if flags.is_empty() {
            return Types::CONVERSATION;
        }
        let shared = flags.iter().fold([true; 4], |all, kinds| {
            [0, 1, 2, 3].map(|at| all.get(at) == Some(&true) && kinds.get(at) == Some(&true))
        });
        let picked = if shared.contains(&true) {
            shared
        } else {
            flags.iter().fold([false; 4], |any, kinds| {
                [0, 1, 2, 3].map(|at| any.get(at) == Some(&true) || kinds.get(at) == Some(&true))
            })
        };
        let [prompts, replies, calls, results] = picked;
        return Types {
            calls,
            prompts,
            replies,
            results,
            summaries: false,
            thinking: false,
        };
    }
    Types {
        calls: types.contains(&RecordType::Call),
        prompts: types.contains(&RecordType::Prompt),
        replies: types.contains(&RecordType::Reply),
        results: types.contains(&RecordType::Result),
        summaries: types.contains(&RecordType::Summary),
        thinking: types.contains(&RecordType::Thinking),
    }
}

/// Resolves `command`, with `earlier` the shared flags given before it,
/// into what it runs. The checks run in a fixed order, so the first error
/// reported does not depend on how the code is laid out.
///
/// # Errors
///
/// When a flag or an environment variable holds a value it does not take,
/// a file a flag names cannot be read, or a value to look up is missing.
pub fn resolve(
    earlier: Common,
    command: Command,
    environment: &Environment,
) -> Result<Config, Failure> {
    match command {
        Command::Digest {
            common: later,
            max_session_chars,
            message_chars,
            prompted,
        } => digest_config(
            earlier.merged(later),
            prompted,
            (message_chars, max_session_chars),
            environment,
        ),
        Command::Records {
            activity,
            around,
            common: later,
            max_chars,
            message_chars,
            no_preview,
            output,
            prompted,
            selection,
            tool_chars,
            turned,
        } => records_config(
            RecordsFlags {
                activity,
                around,
                common: earlier.merged(later),
                max_chars,
                message_chars,
                no_preview,
                output,
                prompted,
                selection,
                tool_chars,
                turned,
            },
            environment,
        ),
        Command::Sessions {
            common: later,
            keep_pastes,
            output,
            sort,
            started_since,
            started_until,
            subagents,
            tools,
            touched,
            types,
        } => sessions_config(
            SessionsFlags {
                common: earlier.merged(later),
                keep_pastes,
                output,
                sort: sort.into(),
                started_since,
                started_until,
                subagents,
                tools,
                touched,
                types,
            },
            environment,
        ),
        Command::Stats {
            activity,
            by,
            common: later,
            min_count,
            output,
            prompted,
            selection,
            sort,
            turned,
        } => stats_config(
            StatsFlags {
                activity,
                by: by.into_iter().map(Into::into).collect(),
                common: earlier.merged(later),
                min_count,
                output,
                prompted,
                selection,
                sort: sort.into(),
                turned,
            },
            environment,
        ),
        Command::Version {
            common: _ignored,
            format,
        } => Ok(Config::Version {
            format: format.into(),
        }),
    }
}

/// Resolves `digest`, with `given` the prompt and session limits, after
/// checking the `--kind` values.
fn digest_config(
    common: Common,
    prompted: Prompted,
    given: (String, i64),
    environment: &Environment,
) -> Result<Config, Failure> {
    check_prompt_kinds(&prompted.kinds)?;
    let narrowing = Narrowing {
        kinds: prompted.kinds,
        // The digest leaves out a prompt sent again unless asked to keep it.
        superseded: prompted.superseded.map_or(Some(false), Superseded::keeps),
        ..Narrowing::default()
    };
    let flags = Flags::with_env(common, environment)?;
    let limits = digest_limits(given.0, given.1)?;
    Ok(Config::Digest {
        limits,
        shared: Box::new(flags.shared(narrowing, true, environment)?),
    })
}

/// Puts in `narrowing` what `records` and `stats` keep of the turns,
/// `--final` and `--turn` in `turned`, for the records of `kinds`.
///
/// # Errors
///
/// When `--turn` holds a value it does not take, or `--final` is given
/// without replies.
fn by_turns(narrowing: &mut Narrowing, turned: Turned, kinds: Types) -> Result<(), Failure> {
    if turned.final_reply.is_some() && !kinds.replies {
        return Err(Failure::TypeForFlag {
            flag: "--final",
            kinds: "reply",
        });
    }
    narrowing.final_reply = turned.final_reply;
    narrowing.turns = turn_ranges(turned.turns)?;
    Ok(())
}

/// The configuration of `records`.
///
/// # Errors
///
/// When a flag or an environment variable holds a value it does not take,
/// or the flags do not go together.
fn records_config(given: RecordsFlags, environment: &Environment) -> Result<Config, Failure> {
    let RecordsFlags {
        activity,
        around:
            Surroundings {
                lines: context,
                records: records_around,
                turns: around_turns,
            },
        common,
        max_chars,
        message_chars,
        no_preview,
        output,
        prompted,
        selection,
        tool_chars,
        turned,
    } = given;
    let around = match (records_around, around_turns) {
        (Some(_), Some(_)) => return Err(Failure::AroundRecordsWithTurns),
        (Some(records), None) => Some(Around::Records(records)),
        (None, Some(count)) => Some(Around::Turns(count)),
        (None, None) => None,
    };
    let around_records = match around {
        Some(Around::Records(records)) => records,
        Some(Around::Turns(_)) | None => 0,
    };
    if around_records > 0 && prompted.superseded.and_then(Superseded::keeps).is_some() {
        return Err(Failure::SupersededWithAround);
    }
    if around_records > 0 && turned.final_reply.is_some() {
        return Err(Failure::FinalWithAround);
    }
    // Only when the kinds are the default, which a search may not
    // know leaves the tool calls out.
    let by_default = selection.types.is_empty();
    let (kinds, mut picks) = picked(selection, activity, prompted)?;
    by_turns(&mut picks, turned, kinds)?;
    let format: Format = output.format.into();
    let written = time_format(output.time_format, format)?;
    let fields = fields(output.fields, &RECORD_KEYS)?;
    let columns = if format == Format::Lines {
        line_columns(&fields)?
    } else {
        Vec::new()
    };
    let cuts = Cuts {
        message: char_span(message_chars, "--message-chars")?,
        tool: char_span(tool_chars, "--tool-chars")?,
        without_previews: no_preview,
    };
    let narrowing = Narrowing {
        around,
        context,
        context_by_default: (!format.is_read()).then_some(0),
        elsewhere: (by_default && kinds == Types::CONVERSATION).then_some(Types {
            calls: true,
            results: true,
            ..Types::default()
        }),
        spawns: true,
        ..picks
    };
    let flags = Flags::with_env(common, environment)?;
    let mut shared = flags.shared(narrowing, format.is_read(), environment)?;
    shared.time_format = written;
    if format == Format::Lines && shared.query.grep.include.is_empty() {
        return Err(Failure::LinesNeedGrep);
    }
    Ok(Config::Records {
        columns,
        cuts,
        fields,
        format,
        kinds,
        max_chars,
        shared: Box::new(shared),
    })
}

/// The keys `--format lines` writes before each line: those `fields`
/// names, in the order named, or the default ones, less those it leaves
/// out.
///
/// # Errors
///
/// When `fields` names a key `--format lines` does not write.
fn line_columns(fields: &Fields) -> Result<Vec<&'static str>, Failure> {
    if let Some(name) = fields
        .include
        .iter()
        .chain(&fields.exclude)
        .find(|name| !LINE_COLUMNS.contains(&name.as_str()))
    {
        return Err(Failure::LinesField { name: name.clone() });
    }
    let named: Vec<&'static str> = fields
        .include
        .iter()
        .filter_map(|name| LINE_COLUMNS.iter().copied().find(|column| column == name))
        .collect();
    let picked = if named.is_empty() {
        DEFAULT_LINE_COLUMNS.to_vec()
    } else {
        named
    };
    Ok(picked
        .into_iter()
        .filter(|column| fields.keeps(column))
        .collect())
}

/// How to read the transcripts for the filters in `narrowing`: what a
/// search counts and shows only when it `finds` with a pattern without a
/// leading `!`, `sessions_all` for `sessions --grep-mode all`, and `lang`
/// for the notes of a cut.
fn reading(narrowing: &Narrowing, finds: bool, sessions_all: bool, lang: Lang) -> Reading {
    Reading {
        around: narrowing.around,
        elsewhere: narrowing.elsewhere.filter(|_| finds),
        excerpt: narrowing
            .context
            .or_else(|| narrowing.context_by_default.filter(|_| finds)),
        hits: false,
        lang,
        mentions: narrowing.mentions.filter(|_| finds),
        mentions_all: sessions_all && finds,
        spawns: narrowing.spawns,
        subagents: narrowing.subagents,
        usage: narrowing.usage,
        ..Reading::default()
    }
}

/// The way JSON writes the times that `given` names, for `format`.
///
/// # Errors
///
/// When `given` names one for Markdown or HTML, which write times for
/// people.
fn time_format(given: Option<TimeFormatArg>, format: Format) -> Result<TimeFormat, Failure> {
    match given {
        Some(_) if format.is_read() => Err(Failure::TimeFormatNeedsJson),
        Some(chosen) => Ok(chosen.into()),
        None => Ok(TimeFormat::default()),
    }
}

/// Resolves `sessions`, after checking that the flags that change which
/// matches are counted have a pattern to count.
fn sessions_config(given: SessionsFlags, environment: &Environment) -> Result<Config, Failure> {
    let flags = Flags::with_env(given.common, environment)?;
    check_touched(&given.touched)?;
    if !given.tools.is_empty() && given.touched.is_empty() {
        return Err(Failure::ToolNeedsTouched);
    }
    let touches = !given.touched.is_empty();
    let narrowing = Narrowing {
        mentions: Some(record_types(
            &given.types,
            Given {
                prompt: false,
                skill: false,
                status: false,
                tool: false,
            },
        )),
        subagents: given.subagents,
        usage: true,
        ..Narrowing::default()
    };
    let format: Format = given.output.format.into();
    if format == Format::Lines {
        return Err(Failure::LinesForRecords);
    }
    let written = time_format(given.output.time_format, format)?;
    let picked = fields(given.output.fields, &SESSION_KEYS)?;
    let mut shared = flags.shared(narrowing, format.is_read(), environment)?;
    shared.time_format = written;
    // An empty value, as from an unset variable, leaves that end open.
    let since = given.started_since.unwrap_or_default();
    let until = given.started_until.unwrap_or_default();
    if !since.is_empty() || !until.is_empty() {
        shared.reading.started = Some(started_range(&since, &until, &shared.zone)?);
    }
    // They pick the sessions, not the records a search counts.
    shared.query.session_tools = Filter::names(given.tools);
    shared.query.session_touched = Filter::names(given.touched);
    shared.reading.touches = touches;
    shared.reading.keep_pastes = given.keep_pastes;
    shared.reading.commits = true;
    let counts = shared.reading.mentions.is_some();
    for (flagged, flag) in [
        (!given.types.is_empty(), "--type"),
        // The sub-agents' calls count toward --touched too.
        (given.subagents && !touches, "--subagents"),
    ] {
        if flagged && !counts {
            return Err(Failure::SessionFlagNeedsGrep { flag });
        }
    }
    if let Some((sort, first)) = given.sort.by_matches() {
        if !counts {
            return Err(Failure::SortNeedsGrep { sort });
        }
        if let Some(kind) = first
            && !shared
                .reading
                .mentions
                .is_some_and(|types| types.names().contains(&kind))
        {
            return Err(Failure::TypeForFlag {
                flag: sort,
                kinds: kind,
            });
        }
    }
    Ok(Config::Sessions {
        fields: picked,
        format,
        shared: Box::new(shared),
        sort: given.sort,
    })
}

/// The range `--started-since` and `--started-until` give, read as
/// `--since` and `--until` are, with a failure that names them.
fn started_range(since: &str, until: &str, zone: &TimeZone) -> Result<DayRange, Failure> {
    DayRange::parse(since, until, zone).map_err(|failure| {
        if let Failure::Since(ref message) = failure {
            Failure::Started(format!("parse started-since: {message}"))
        } else if let Failure::Until(ref message) = failure {
            Failure::Started(format!("parse started-until: {message}"))
        } else if matches!(failure, Failure::SinceAfterUntil) {
            Failure::Started("started-since is after started-until".to_owned())
        } else {
            failure
        }
    })
}

/// Resolves `stats`, with `--limit` taken out of the shared flags to count
/// groups, so every record is read.
fn stats_config(given: StatsFlags, environment: &Environment) -> Result<Config, Failure> {
    let subagents = given.activity.subagents;
    let (kinds, mut narrowing) = picked(given.selection, given.activity, given.prompted)?;
    by_turns(&mut narrowing, given.turned, kinds)?;
    let format: Format = given.output.format.into();
    if format == Format::Lines {
        return Err(Failure::LinesForRecords);
    }
    let written = time_format(given.output.time_format, format)?;
    let picked_fields = fields(given.output.fields, &STATS_KEYS)?;
    let keys = grouping_keys(given.by, given.sort)?;
    // Only a result has a denial and a status, so without one every
    // record would fall in the group whose value is null.
    for (key, flag) in [(By::Denial, "--by denial"), (By::Status, "--by status")] {
        if keys.contains(&key) && !kinds.results {
            return Err(Failure::TypeForFlag {
                flag,
                kinds: "result",
            });
        }
    }
    // Only a Bash call has a command.
    if keys.contains(&By::Command) && !kinds.calls {
        return Err(Failure::TypeForFlag {
            flag: "--by command",
            kinds: "call",
        });
    }
    // Without the sub-agent transcripts, every record has no sub-agent.
    for key in [By::Subagent, By::SubagentType] {
        if keys.contains(&key) && !subagents {
            return Err(Failure::ByNeedsSubagents { by: key.name() });
        }
    }
    // A sub-agent's kind is in its meta file, read only when asked for.
    narrowing.spawns = keys.contains(&By::SubagentType);
    // Only a reply, a call, or a thinking block carries tokens, so the
    // lines of the others write `usage` as null, which no order sorts by.
    let usage = kinds.replies || kinds.calls || kinds.thinking;
    if !usage && let Some(sort) = given.sort.tokens() {
        return Err(Failure::SortWithoutTokens { sort });
    }
    if keys.contains(&By::Grep) {
        // `--by grep` names a group by its pattern's text, so the same
        // text given both ways would make two groups of one name.
        if let Some(pattern) = given
            .common
            .grep
            .iter()
            .find(|pattern| !pattern.starts_with('!') && given.common.igrep.contains(pattern))
        {
            return Err(Failure::ByGrepTwice {
                pattern: pattern.clone(),
            });
        }
    }
    let flags = Flags::with_env(given.common, environment)?;
    let mut shared = flags.shared(narrowing, format.is_read(), environment)?;
    shared.time_format = written;
    let limit = shared.limit.take();
    let mut patterns: Vec<String> = Vec::new();
    if keys.contains(&By::Grep) {
        // The patterns in the order `patterns` compiled them, which the
        // indices a record's search holds count in.
        patterns = shared
            .query
            .grep
            .include
            .iter()
            .map(|pattern| pattern.as_str().to_owned())
            .collect();
        if patterns.is_empty() {
            return Err(Failure::ByGrepNeedsGrep);
        }
        shared.reading.hits = true;
    }
    let weeks = picked_fields.keeps("week_count");
    // The results are read for the times only when the lines write them.
    let durations = kinds.calls && picked_fields.keeps("call_durations_ms");
    Ok(Config::Stats {
        fields: picked_fields,
        format,
        grouping: Grouping {
            by: keys,
            durations,
            empty: kinds.thinking,
            limit,
            min_count: given.min_count.unwrap_or_default(),
            patterns,
            sort: given.sort,
            usage,
            weeks,
        },
        kinds,
        shared: Box::new(shared),
    })
}

/// What `--status` keeps: only failed results, only the others, or
/// `None` for both.
fn status_filter(statuses: &[Status]) -> Option<bool> {
    match (
        statuses.contains(&Status::Error),
        statuses.contains(&Status::Ok),
    ) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        (true, true) | (false, false) => None,
    }
}

/// `home` as Claude Code names a project directory after a path, each
/// character but an ASCII letter or digit a `-`, without the `/` or `\`
/// at its end, or empty without a home directory or for `/`.
fn project_of(home: Option<&OsStr>) -> String {
    let path = home.map_or_else(String::new, |dir| {
        dir.to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_owned()
    });
    path.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect()
}

/// The user name in `home`: its last part, or `None` for an empty or root
/// directory or a name that is not UTF-8.
pub fn user_name(home: &str) -> Option<String> {
    Path::new(home.trim_end_matches('/'))
        .file_name()?
        .to_str()
        .map(str::to_owned)
}

/// The patterns of `CCDIG_FORBID` and then of `--forbid`, which adds to
/// it: each value, or with a leading `@`, each line of the
/// file it names but the blank ones, compiled as typed. A pattern that
/// matches an empty string is refused, as every output would stop.
fn forbid(given: &[String], environment: &Environment) -> Result<Vec<(String, Regex)>, Failure> {
    let from_variable = environment
        .forbid
        .as_ref()
        .map(|value| ("CCDIG_FORBID", value.to_string_lossy().into_owned()));
    let mut patterns = Vec::new();
    for (flag, spec) in from_variable
        .into_iter()
        .chain(given.iter().map(|spec| ("--forbid", spec.clone())))
    {
        match spec.strip_prefix('@') {
            Some(path) => {
                let text = Environment::read_file(path).map_err(|source| Failure::ForbidFile {
                    flag,
                    path: path.to_owned(),
                    source,
                })?;
                patterns.extend(
                    text.trim_start_matches('\u{feff}')
                        .lines()
                        .filter(|line| !line.trim().is_empty())
                        .map(|line| (flag, line.to_owned())),
                );
            }
            None => patterns.push((flag, spec)),
        }
    }
    patterns
        .into_iter()
        .map(|(flag, pattern)| match Regex::new(&pattern) {
            Ok(regex) if regex.is_match("") => Err(Failure::ForbidEmpty { flag, pattern }),
            Ok(regex) => Ok((pattern, regex)),
            Err(source) => Err(Failure::Forbid {
                flag,
                pattern,
                source,
            }),
        })
        .collect()
}
