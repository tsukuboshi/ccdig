//! The command line as clap sees it: the flags, the subcommands, and how
//! they parse. This is the one place that uses clap; the rest of the crate
//! gets plain values from it.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use clap::builder::{EnumValueParser, PossibleValue, TypedValueParser};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{
    Arg, Args, Command as ClapCommand, CommandFactory as _, FromArgMatches as _, Parser,
    Subcommand, ValueEnum,
};

use crate::config;
use crate::failure::Failure;
use crate::filter;
use crate::stats::{By, Sort};
use crate::text;
use crate::when;

/// The flags people type for `--type`, after the `kind` key of a prompt,
/// which is how it was typed, not its record type.
const KIND_FLAGS: [&str; 2] = ["--kind", "--kinds"];

/// Pull the logs you want to share out of Claude Code session transcripts,
/// formatted and masked.
#[derive(Parser)]
#[command(
    name = "ccdig",
    long_about = "ccdig pulls the logs you want to share out of Claude Code session\n\
                  transcripts, formatted and masked. Filters for time, project, session,\n\
                  record type, tool, and text narrow the history down, and stats counts\n\
                  what they keep. records, sessions, and stats write JSON Lines by\n\
                  default, on a terminal and in a pipe alike; give --format md to read,\n\
                  or --format html for one page to pass on. Harness noise is dropped,\n\
                  slash commands are folded back, and common secrets are masked.\n\
                  Plans approved or rejected, tool calls turned down, and answers to a\n\
                  dialog are not noise: they stay as prompts of their own kind; keep\n\
                  only what the user wrote with --kind text. Your user name and other\n\
                  personal data stay unless you add them, as with --mask user.",
    after_help = "Recipes:\n\
                  \x20 # Read only what the user wrote, short; --superseded false keeps the last of a prompt sent again\n\
                  \x20 ccdig records --type prompt --kind text --superseded false --message-chars 300\n\
                  \x20 # Read how a session went, or pick one up: what was asked and what each turn came to\n\
                  \x20 ccdig records --session <id> --type prompt,reply --final true --superseded false --format md\n\
                  \x20 # Read some turns only\n\
                  \x20 ccdig records --session <id> --turn 76,95 --type reply --final true\n\
                  \x20 # Read on where a cut left off\n\
                  \x20 ccdig records --session <id> --turn 76 --type reply --message-chars 301-1500\n\
                  \x20 # Where a session is: its full ID, the directory it started in, its transcript, and the command that resumes it\n\
                  \x20 ccdig sessions --session <id> --format json --fields session,cwd,file,resume_command\n\
                  \x20 # Find a word, with the lines around each match\n\
                  \x20 ccdig records --igrep <word> --around-lines 2 --format md\n\
                  \x20 # Find the sessions that mention any of several words; --igrep given once per word finds the same\n\
                  \x20 ccdig sessions --session '!current' --igrep 'old-name|new-name' --sort prompt-matches --format md\n\
                  \x20 # Find the commands run before, in past sessions\n\
                  \x20 ccdig records --session '!current' --type call --tool Bash --igrep <word>\n\
                  \x20 # Read a backup zip of the history without extracting it; <zip>#<dir> names the root in it\n\
                  \x20 ccdig sessions --root ~/backup/claude-projects.zip --since 2025-01-01 --format md\n\
                  \n\
                  Examples:\n\
                  \x20 # Search past sessions\n\
                  \x20 ccdig sessions --session '!current' --igrep deploy --sort prompt-matches --format md --limit 10\n\
                  \x20 # Hand context to an LLM\n\
                  \x20 ccdig digest --session 1a2b --max-session-chars 4000\n\
                  \x20 # Share a log with people\n\
                  \x20 ccdig records --session 1a2b --type prompt,reply,call --format html --mask-report text > session.html\n\
                  \x20 # Count usage\n\
                  \x20 ccdig stats --by project,month --since 2026-11-01\n\
                  \x20 # Review how you use Claude Code\n\
                  \x20 ccdig records --type result --tool Bash --status error --subagents --format md\n\
                  \n\
                  ccdig records --help lists --type; the flags for some types: --tool, --touched, --status, --denial, --skill, --kind,\n\
                  --superseded, and --final; --subagents and --turn; --around-records, --around-turns, and --around-lines;\n\
                  the output flags --fields, --time-format, --max-chars, --message-chars, --tool-chars, and --no-preview;\n\
                  and the flags the commands share: the filters, --mask, --limit, and --format, which digest does not take.\n\
                  \n\
                  Exit status:\n\
                  \x20 0  the output was written\n\
                  \x20 1  the run failed, as when a file cannot be read or the output cannot be written\n\
                  \x20 2  the command line is wrong: an unknown flag, a value a flag does not take, or flags that do not go together\n\
                  \x20 3  --forbid found what it looks for; nothing was written\n\
                  \x20 4  --on-skip fail: input was skipped; the output was written",
    disable_help_subcommand = true,
    version = concat!("v", env!("CARGO_PKG_VERSION"))
)]
pub struct Cli {
    /// The subcommand; none prints the help.
    #[command(subcommand)]
    pub command: Option<Command>,
    /// The shared flags given before the subcommand.
    #[command(flatten)]
    pub common: Common,
}

/// The flags of `records` that apply to assistant lines and what answers
/// them.
#[derive(Args)]
pub struct Activity {
    /// Keep replies, thinking blocks, tool calls, and tool results written
    /// while this skill ran, or with a leading !, leave them out
    /// (comma-separated, repeatable).
    #[arg(
        long = "skill",
        value_name = "NAME",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 31
    )]
    pub skills: Vec<String>,
    /// Also read sub-agent transcripts, which are left out by default; the
    /// instruction a sub-agent was given is not listed.
    #[arg(long, help_heading = "Input", display_order = 41)]
    pub subagents: bool,
}

/// The flags of `records` that list what is around a match of `--grep`.
#[derive(Args)]
pub struct Surroundings {
    /// List the lines --grep or --igrep matched in each record, with
    /// this many lines before and after each, in `matches`; Markdown
    /// and HTML print those lines in place of the whole text [default:
    /// 0 in JSON and JSON Lines, none in Markdown and HTML].
    #[arg(
        id = "around_lines",
        long = "around-lines",
        value_name = "N",
        help_heading = "Records",
        display_order = 13
    )]
    pub lines: Option<usize>,
    /// Also list this many records before and after each record --grep
    /// or --igrep matched, of the types --type picks and in the same
    /// file, with `matched` false.
    #[arg(
        id = "around_records",
        long = "around-records",
        value_name = "N",
        help_heading = "Records",
        display_order = 11
    )]
    pub records: Option<usize>,
    /// Also list the records of the turns of each record --grep or
    /// --igrep matched, and of this many turns before and after them,
    /// of the types --type picks and in the same file, with `matched`
    /// false; the matches are those --final and --superseded keep.
    #[arg(
        id = "around_turns",
        long = "around-turns",
        value_name = "N",
        help_heading = "Records",
        display_order = 12
    )]
    pub turns: Option<usize>,
}

/// The flags of `records` and `stats` that pick the replies and the
/// records by their turns.
#[derive(Args)]
pub struct Turned {
    /// Keep only the last reply of each turn, what the turn came to
    /// (true), or only the replies before it (false); the other types
    /// stay. Last is in the whole history, whatever the filters keep,
    /// and in a turn still running, the last so far; a task notification
    /// starts a response whose last reply is final too, and `reply_to` says
    /// what a reply answers; md and html write "(final, to notification)"
    /// after the last reply to a notification, "(final)" after the others.
    #[arg(
        long = "final",
        value_name = "BOOL",
        help_heading = "Filters",
        display_order = 33
    )]
    pub final_reply: Option<bool>,
    /// Keep the records of these turns, numbered in each transcript
    /// file as the headings of md and html show them: N or FROM-TO, 0
    /// for the records before the first prompt and a sub-agent's, or
    /// with a leading !, leave them out (comma-separated, repeatable).
    #[arg(
        long = "turn",
        value_name = "N|FROM-TO",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 35
    )]
    pub turns: Vec<String>,
}

/// The flags of `records`, `stats`, and `digest` that pick the prompts by
/// how they were typed and whether another was sent in their place.
#[derive(Args)]
pub struct Prompted {
    /// Keep prompts of this kind, or with a leading !, leave them out
    /// (comma-separated, repeatable): text, words the user typed; slash, a slash command
    /// such as /review; bash, a command typed with !; rejection, a tool
    /// call turned down, as in "The user doesn't want to proceed with this
    /// tool use."; answer, the answers to an `AskUserQuestion` dialog; plan,
    /// a plan approved, as in "User has approved your plan.", or rejected.
    #[arg(
        long = "kind",
        value_name = "KIND",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 32
    )]
    pub kinds: Vec<String>,
    /// Keep only the prompts the user sent another in place of (true), or
    /// only the others (false), which folds a prompt sent again into the
    /// last one sent, or both (any) [default: any, and false for digest].
    #[arg(
        long,
        value_name = "true|false|any",
        hide_possible_values = true,
        help_heading = "Filters",
        display_order = 33
    )]
    pub superseded: Option<Superseded>,
}

/// The flags of `records` and `stats` that pick the records: their types,
/// and the tool, the status, and the reason a call did not run.
#[derive(Args)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "clap lists the help headings in the order their flags are declared"
)]
pub struct Selection {
    /// The record types to list (comma-separated, repeatable)
    /// [default: prompt,reply, or with --tool, --status, --denial,
    /// --skill, --touched, --kind, or --superseded, the types they all
    /// apply to, or when they share none, every type one applies to, calls
    /// alone for --touched].
    #[arg(
        long = "type",
        value_name = "TYPE",
        value_delimiter = ',',
        help_heading = "Records",
        display_order = 10
    )]
    pub types: Vec<RecordType>,
    /// Keep tool results whose call did not run for this reason, such
    /// as user-rejected or permission-rule, or with a leading !, leave
    /// them out (comma-separated, repeatable).
    #[arg(
        long = "denial",
        value_name = "REASON",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 30
    )]
    pub denials: Vec<String>,
    /// Keep tool results with this status (comma-separated,
    /// repeatable).
    #[arg(
        long = "status",
        value_name = "STATUS",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 29
    )]
    pub statuses: Vec<Status>,
    /// Keep tool calls and results of this tool, or with a leading !,
    /// leave them out (comma-separated, repeatable).
    #[arg(
        long = "tool",
        value_name = "NAME",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 28
    )]
    pub tools: Vec<String>,
    /// Keep the edits and writes of this file, or of a file under this
    /// directory, and the Bash commands that name it, or with a leading !,
    /// leave them out (repeatable); * and ? match within a part of the path
    /// and ** across parts, as in 'src/**/*.rs'.
    #[arg(
        long = "touched",
        value_name = "PATH",
        help_heading = "Filters",
        display_order = 34
    )]
    pub touched: Vec<String>,
}

/// The subcommands. Help lists them by `display_order`, most used first.
#[derive(Subcommand)]
pub enum Command {
    /// Write a size-capped Markdown digest of the prompts for an LLM.
    #[command(
        display_order = 4,
        after_help = "Run from inside Claude Code, leave out the session it runs in with\n\
                      --session '!current', as in\n\
                      \x20 ccdig digest --kind text --since 2026-11-16 --session '!current'"
    )]
    Digest {
        /// The shared flags.
        #[command(flatten)]
        common: Common,
        /// The flags for prompts.
        #[command(flatten)]
        prompted: Prompted,
        /// Keep this many characters of each prompt, or with FROM-TO, those
        /// characters, counted from 1, noting the cuts as records does, to
        /// read on where a cut left off; the previous reply keeps as many
        /// from its start.
        #[arg(
            long,
            default_value = "300",
            value_name = "N|FROM-TO",
            allow_negative_numbers = true,
            help_heading = "Output",
            display_order = 62
        )]
        message_chars: String,
        /// List at most this many characters per session.
        #[arg(
            long,
            default_value_t = 2000,
            value_name = "N",
            help_heading = "Output",
            display_order = 63
        )]
        max_session_chars: i64,
    },
    /// List prompts, replies, tool calls, and tool results in the order
    /// they were written.
    #[command(
        display_order = 1,
        long_about = "List prompts, replies, tool calls, and tool results in the order they were written.\n\
                      \n\
                      Flags by heading:\n\
                      \x20 Records: --type, --around-records, --around-turns, --around-lines\n\
                      \x20 Filters: --since, --until, --tz, --project, --session, --branch, --grep, --grep-mode, --igrep,\n\
                      \x20   --tool, --status, --denial, --skill, --kind, --final, --superseded, --touched, --turn\n\
                      \x20 Input: --root, --subagents, --on-skip\n\
                      \x20 Masking: --mask, --mask-values, --no-mask, --mask-report, --reveal-masked, --forbid\n\
                      \x20 Output: --format, --limit, --time-format, --message-chars, --no-preview, --tool-chars,\n\
                      \x20   --fields, --max-chars, --lang",
        after_help = "Without --type or a flag for some types, such as --tool or --kind, a search\n\
                      reads prompts and replies; add the tool calls with --type prompt,reply,call.\n\
                      Such a search says on stderr how many tool calls and results match too.\n\
                      A tool call's input can be long: narrow it with --limit, as in\n\
                      \x20 ccdig records --type prompt,reply,call --igrep deploy --limit 20\n\
                      or cut the texts and, in JSON and JSON Lines, leave out the keys every\n\
                      record of a session repeats, as in\n\
                      \x20 ccdig records --type prompt,reply,call --igrep deploy \\\n\
                      \x20   --message-chars 500 --tool-chars 100 \\\n\
                      \x20   --fields '!agent,!session_title,!project,!project_name,!cwd,!branch'\n\
                      Markdown and HTML write none of those keys in each record; read replies with\n\
                      \x20 ccdig records --session 1a2b --type reply --message-chars 1500 --format md\n\
                      or a session as its prompts and the last reply of each turn, with\n\
                      \x20 ccdig records --session 1a2b --type prompt,reply --final true --format md\n\
                      --type call shows each call with its result, so the answers to a\n\
                      question are not left out; --type result lists the results alone.\n\
                      Leave the results out, as before sharing the output, with\n\
                      \x20 ccdig records --type prompt,reply,call --fields '!result' --format html\n\
                      List the records around each match with --around-records, as in\n\
                      \x20 ccdig records --type prompt,reply,call --igrep deploy --around-records 2 --format md\n\
                      or the lines around it in each record with --around-lines, as in\n\
                      \x20 ccdig records --type call --tool Bash --igrep error --around-lines 3 --format md\n\
                      or each matched line alone, after its time, session, and type, with\n\
                      \x20 ccdig records --type prompt,reply,call --igrep deploy --format lines\n\
                      and the same matched lines put together, each with how many times it came, with\n\
                      \x20 ccdig records --type prompt,reply,call,result --igrep deploy --format lines --fields type | sort | uniq -c | sort -rn\n\
                      --around-records and --around-turns list only the records the other filters\n\
                      keep, of the types --type picks and the kinds --kind keeps, so a plan turned\n\
                      down shows with the prompts around it, as in\n\
                      \x20 ccdig records --type prompt --kind plan,text --grep 'want to proceed' --around-records 1 --format md\n\
                      Read on from a record with the timestamp JSON writes for it, as in\n\
                      \x20 ccdig records --session 1a2b --since 2026-10-15T09:01:00+09:00 --type prompt,reply --format md\n\
                      Read on where --tool-chars or --message-chars cut a text off with the\n\
                      range the cut names, as in\n\
                      \x20 ccdig records --type call --tool-chars 2001-4000\n\
                      Take out what was written to a file, its writes and edits in order, with\n\
                      \x20 ccdig records --type call --touched notes/plan.md --tool Write,Edit,MultiEdit --fields timestamp,tool,input\n\
                      Main keys by type: prompt: text, kind, questions; reply: text, final, model;\n\
                      call: tool, input, tool_use_id, result, result_at, duration_ms;\n\
                      result: tool, input, tool_use_id, status, denial, text. input holds the\n\
                      tool's own keys, such as file_path for Edit and command for Bash, which jq\n\
                      takes out, as in\n\
                      \x20 ccdig records --type call --tool Edit | jq -r '.input.file_path'\n\
                      \x20 ccdig records --type call --tool Bash | jq -r '.input.command'\n\
                      A call of ExitPlanMode whose input Claude Code wrote without the plan takes\n\
                      it from the plan file written before it, with plan_source: file, or has\n\
                      plan_missing: true.\n\
                      Keys for --fields: type, agent, agent_version, session, session_title,\n\
                      session_title_then, project, project_name, cwd, branch, timestamp, turn, tool, input,\n\
                      plan_missing, plan_source, tool_use_id, result, result_at, duration_ms, status, denial, text,\n\
                      kind, slash_command, questions, plan, approved, bash_output, permission_mode, superseded,\n\
                      final, reply_to, model, skill, subagent, subagent_type, subagent_description,\n\
                      parent_tool_use_id, usage, redacted, source, matched, matches."
    )]
    Records {
        /// The flags that pick the records.
        #[command(flatten)]
        selection: Selection,
        /// The flags for assistant lines.
        #[command(flatten)]
        activity: Activity,
        /// The flags for prompts.
        #[command(flatten)]
        prompted: Prompted,
        /// The flags that list what is around a match.
        #[command(flatten)]
        around: Surroundings,
        /// The shared flags.
        #[command(flatten)]
        common: Common,
        /// The flags that pick replies and records by their turns.
        #[command(flatten)]
        turned: Turned,
        /// Keep this many characters of the text of each prompt, reply, and
        /// summary, and of the plan a prompt approved or turned down, or with
        /// FROM-TO, those characters, counted from 1, to read on where a cut
        /// left off, saying on stderr how many plans it cut [default: all of
        /// them].
        #[arg(
            long,
            value_name = "N|FROM-TO",
            allow_negative_numbers = true,
            help_heading = "Output",
            display_order = 62
        )]
        message_chars: Option<String>,
        /// List the records only while the characters of their texts, as
        /// stats counts them after --message-chars and --tool-chars, and the
        /// result a call carries, and of a prompt, what md shows of the plan,
        /// `bash_output`, and questions --fields keeps, the questions and a
        /// plan's verdict in place of its text, add up to at most this many;
        /// say on stderr, and at the end of md and html, how many more there
        /// were, and when the records listed are in time order and show
        /// their times, the --since that reads on from the first of them.
        #[arg(long, value_name = "N", help_heading = "Output", display_order = 64)]
        max_chars: Option<usize>,
        /// Leave out the previews of the options a question offered, the
        /// ASCII drawings and tables shown beside them, from the answers and
        /// from the `AskUserQuestion` calls and results, keeping the labels
        /// and the notes.
        #[arg(long, help_heading = "Output", display_order = 63)]
        no_preview: bool,
        /// Keep this many characters of each string in a tool's input and
        /// of each tool result's output, the one a call carries too, or
        /// with FROM-TO, those characters, counted from 1 [default: all of
        /// them].
        #[arg(
            long,
            value_name = "N|FROM-TO",
            allow_negative_numbers = true,
            help_heading = "Output",
            display_order = 63
        )]
        tool_chars: Option<String>,
        /// The output format.
        #[command(flatten)]
        output: Output,
    },
    /// List sessions that have at least one selected prompt.
    #[command(
        display_order = 2,
        long_about = "List sessions that have at least one selected prompt.\n\
                      \n\
                      Flags by heading:\n\
                      \x20 Filters: --since, --until, --started-since, --tz, --project, --started-until, --session,\n\
                      \x20   --branch, --grep, --grep-mode, --igrep, --touched-tool, --touched\n\
                      \x20 Input: --root, --subagents, --on-skip\n\
                      \x20 Masking: --mask, --mask-values, --no-mask, --mask-report, --reveal-masked, --forbid\n\
                      \x20 Output: --format, --limit, --time-format, --fields, --keep-pastes, --sort, --lang\n\
                      \x20 Records: --type",
        after_help = "--grep and --igrep search the prompts and replies, and count the matches\n\
                      of each session; search the tool calls and results too with --type, and\n\
                      the sub-agents with --subagents, as in\n\
                      \x20 ccdig sessions --igrep deploy --type prompt,reply,call,result --subagents --format md\n\
                      Given more than once, they keep the sessions that match one of them; keep\n\
                      those that match every one, each in any of their records, as in\n\
                      \x20 ccdig sessions --igrep deploy --igrep rollback --grep-mode all --format md\n\
                      Run from inside Claude Code, a search finds the prompt that asked for it,\n\
                      and says so on stderr; leave out the session it runs in with\n\
                      --session '!current', as in\n\
                      \x20 ccdig sessions --session '!current' --igrep deploy --format md\n\
                      started_at, first_prompt, cwd, and branch are those of the first prompt selected,\n\
                      and prompt_count counts the prompts selected, so --since, --until, and --branch\n\
                      change them, and md says so above the table; for a session resumed in the range,\n\
                      --since lists it from the prompt it resumed with;\n\
                      keep the sessions that started in a week, from their first prompt, with\n\
                      \x20 ccdig sessions --started-since 2026-11-16 --started-until 2026-11-22\n\
                      prompt_count also counts plans approved or turned down, answers to questions, and\n\
                      comments on tool calls turned down, which stay in the turn they answer, so it can be\n\
                      more than the turns records numbers in its headings.\n\
                      --project matches part of the directory name of a project, so a repository\n\
                      that moved, as from ~/work/blog to ~/src/blog, is found in both places by the\n\
                      part they share, as in\n\
                      \x20 ccdig sessions --project blog --format md\n\
                      which also finds the sessions started in a worktree of it; find the session\n\
                      that wrote a file, its sub-agents' calls included, with\n\
                      \x20 ccdig sessions --touched src/report.rs --subagents\n\
                      branches lists every branch a session's lines were on; find the sessions of\n\
                      a branch with\n\
                      \x20 ccdig sessions --branch feat/x --fields session,started_at,branches --format md\n\
                      Each line holds every key, so for a tool that reads the output, as an AI\n\
                      agent, keep it small with --fields and --limit, or read a table, as in\n\
                      \x20 ccdig sessions --fields session,started_at,session_titles --limit 20\n\
                      \x20 ccdig sessions --started-since 2026-11-16 --format md\n\
                      Markdown and HTML show Started, Session (the start of its ID), Project (project_name),\n\
                      Prompts, and Title, with Matches and First match after a search; name the others,\n\
                      as Ended, Cwd, and Branch, in --fields to add them, as in\n\
                      \x20 ccdig sessions --fields started_at,ended_at,session,project,cwd,branch,prompt_count,session_titles --format md\n\
                      The Session column of md and html is the first 8 characters of its ID; read the full ID,\n\
                      with the directory it started in, its transcript, and the command that resumes it, from\n\
                      json, as in\n\
                      \x20 ccdig sessions --session <id> --format json --fields session,cwd,file,resume_command\n\
                      In Markdown and HTML, a table shows only the columns of the keys --fields names, as in\n\
                      \x20 ccdig sessions --igrep deploy --fields session,match_counts,first_match,session_titles --format md\n\
                      Keys for --fields: agent, session, session_title, session_titles, project, project_name, cwd, branch,\n\
                      branches, file, modified_at, started_at, ended_at, prompt_count, first_prompt, match_counts,\n\
                      first_match, read_match_command, usage, models, commits, resume_command, resume_unavailable."
    )]
    Sessions {
        /// The shared flags.
        #[command(flatten)]
        common: Common,
        /// The output format.
        #[command(flatten)]
        output: Output,
        /// The order of the sessions: newest first by the time of their
        /// first selected prompt, a resumed copy by the first it repeats
        /// from the session it copied, so --limit keeps the latest, or by
        /// how many prompts, replies, or records of every type --type picks
        /// --grep or --igrep matched, most first, then by the matches of
        /// every type, then newest first.
        #[arg(
            long,
            default_value = "time",
            help_heading = "Output",
            display_order = 65
        )]
        sort: SessionSort,
        /// Keep each paste in `first_prompt` and its `<pasted_content>` tags
        /// as Claude Code wrote them, in place of `[pasted N chars: line…]`,
        /// with the first line of the paste that is not blank cut to 40
        /// characters, which shows the words typed after it.
        #[arg(long, help_heading = "Output", display_order = 65)]
        keep_pastes: bool,
        /// Keep the sessions that started on or after this day or time,
        /// YYYY-MM-DD or YYYY-MM-DDTHH:MM[:SS] (in --tz), or a time with its
        /// offset: those whose first prompt, whatever --since and the other
        /// filters select, is then.
        #[arg(
            long,
            value_name = "WHEN",
            help_heading = "Filters",
            display_order = 22
        )]
        started_since: Option<String>,
        /// Keep the sessions that started on or before this day, minute, or
        /// second, YYYY-MM-DD or YYYY-MM-DDTHH:MM[:SS] (in --tz), or a time
        /// with its offset.
        #[arg(
            long,
            value_name = "WHEN",
            help_heading = "Filters",
            display_order = 23
        )]
        started_until: Option<String>,
        /// Also search sub-agent transcripts, counting the matches in their
        /// replies, calls, and results toward their session, adding their
        /// commits to it, and with --touched, their calls; the instruction a
        /// sub-agent was given is not searched.
        #[arg(long, help_heading = "Input", display_order = 41)]
        subagents: bool,
        /// With --touched, count only the calls of this tool, or with a
        /// leading !, leave its calls out (comma-separated, repeatable).
        #[arg(
            long = "touched-tool",
            value_name = "NAME",
            value_delimiter = ',',
            help_heading = "Filters",
            display_order = 28
        )]
        tools: Vec<String>,
        /// Keep the sessions with a call that edited or wrote this file, or
        /// a file under this directory, or a Bash command that names it;
        /// with a leading !, keep those with no such call (repeatable); *
        /// and ? match within a part of the path and ** across parts.
        /// Unlike records, where ! leaves records out, ! here leaves out
        /// the sessions that touched the path.
        #[arg(
            long = "touched",
            value_name = "PATH",
            help_heading = "Filters",
            display_order = 34
        )]
        touched: Vec<String>,
        /// The record types --grep and --igrep search, to count and show
        /// the matches of each session (comma-separated, repeatable)
        /// [default: prompt,reply]; a session is listed for its prompts all
        /// the same.
        #[arg(
            long = "type",
            value_name = "TYPE",
            value_delimiter = ',',
            help_heading = "Records",
            display_order = 10
        )]
        types: Vec<RecordType>,
    },
    /// Count the records that records would list, grouped by the keys
    /// --by names.
    #[command(
        display_order = 3,
        long_about = "Count the records that records would list, grouped by the keys --by names.\n\
                      \n\
                      Flags by heading:\n\
                      \x20 Groups: --by, --min-count\n\
                      \x20 Records: --type\n\
                      \x20 Filters: --since, --until, --tz, --project, --session, --branch, --grep, --grep-mode, --igrep,\n\
                      \x20   --tool, --status, --denial, --skill, --kind, --final, --superseded, --touched, --turn\n\
                      \x20 Input: --root, --subagents, --on-skip\n\
                      \x20 Masking: --mask, --mask-values, --no-mask, --mask-report, --reveal-masked, --forbid\n\
                      \x20 Output: --format, --limit, --time-format, --fields, --sort, --lang",
        after_help = "Without --by, all the records are one line, of count 0 when there are none.\n\
                      --type and the filters pick the records as records does: prompts\n\
                      and replies by default.\n\
                      \x20 ccdig stats --by session --type call --tool ExitPlanMode --min-count 2\n\
                      \x20 ccdig stats --by week,tool --type call --since 2026-11-01 --format md\n\
                      --touched takes a glob, * and ? within a part of a path and ** across parts, as in\n\
                      \x20 ccdig stats --by session --type call --touched 'src/**/*.rs'\n\
                      Count the prompts each pattern matches, in one read of the history, with\n\
                      --by grep, as in\n\
                      \x20 ccdig stats --type prompt --kind text --igrep 'commit' --igrep '^continue' --by grep\n\
                      week_count counts the ISO weeks the records are in; --by week adds the\n\
                      week's Monday and Sunday as week_start and week_end.\n\
                      usage adds up each response once; it is null with --by tool, command, type,\n\
                      kind, denial, status, or grep, which split a response's records, and when\n\
                      --type picks none of reply, call, and thinking, where --sort output-tokens\n\
                      or cache-read-tokens is an error.\n\
                      call_durations_ms spreads how long the calls took to their results, in\n\
                      milliseconds, with nearest-rank percentiles, as in\n\
                      \x20 ccdig stats --type call --tool AskUserQuestion --by tool\n\
                      --by command groups the Bash calls by the head of their command, as\n\
                      candidates for the rules of permissions.allow, as in\n\
                      \x20 ccdig stats --type call --tool Bash --by command --min-count 5\n\
                      Keys for --fields: session, project, branch, type, tool, command, skill,\n\
                      subagent, subagent_type, model, kind, denial, status, grep, day, week,\n\
                      week_start, week_end, month, session_title, file, count, empty_thinking_count, chars,\n\
                      session_count, week_count, first_at, last_at, usage, call_durations_ms."
    )]
    Stats {
        /// Group the records by these keys, in this order (comma-separated,
        /// repeatable) [default: none, one line for all the records].
        #[arg(
            long,
            value_name = "KEY",
            value_delimiter = ',',
            help_heading = "Groups",
            display_order = 10
        )]
        by: Vec<StatsKey>,
        /// Leave out the groups with fewer records than this.
        #[arg(long, value_name = "N", help_heading = "Groups", display_order = 11)]
        min_count: Option<usize>,
        /// The flags that pick the records.
        #[command(flatten)]
        selection: Selection,
        /// The flags for assistant lines.
        #[command(flatten)]
        activity: Activity,
        /// The flags for prompts.
        #[command(flatten)]
        prompted: Prompted,
        /// The flags that pick replies and records by their turns.
        #[command(flatten)]
        turned: Turned,
        /// The shared flags.
        #[command(flatten)]
        common: Common,
        /// The output format.
        #[command(flatten)]
        output: Output,
        /// The order of the groups: the most first, then by key, or by key.
        #[arg(
            long,
            default_value = "count",
            help_heading = "Output",
            display_order = 65
        )]
        sort: StatsSort,
    },
    /// Print the ccdig version.
    #[command(display_order = 5)]
    Version {
        /// The shared flags, accepted and ignored.
        #[command(flatten)]
        common: Common,
        /// Output format: the version as text, or with the schema and
        /// filter versions as one JSON object.
        #[arg(
            long,
            default_value = "text",
            help_heading = "Output",
            display_order = 60
        )]
        format: VersionFormat,
    },
}

/// The flags every subcommand takes, before or after its name. clap's
/// global flags keep only the last occurrence, so the flags are declared on
/// both levels and merged: lists add up, a later value wins, and a switch
/// given on either level is on.
#[derive(Args)]
#[expect(
    clippy::arbitrary_source_item_ordering,
    reason = "clap lists the help headings in the order their flags are declared"
)]
pub struct Common {
    /// First day or time to include, YYYY-MM-DD or YYYY-MM-DDTHH:MM[:SS]
    /// (record time, in --tz), or a time with its offset as JSON writes
    /// it, as 2026-10-15T09:01:00+09:00, whatever --tz is.
    #[arg(
        long,
        value_name = "WHEN",
        help_heading = "Filters",
        display_order = 20
    )]
    pub since: Option<String>,
    /// Last day, minute, or second to include, YYYY-MM-DD or
    /// YYYY-MM-DDTHH:MM[:SS] (record time, in --tz), or a time with its
    /// offset as JSON writes it.
    #[arg(
        long,
        value_name = "WHEN",
        help_heading = "Filters",
        display_order = 21
    )]
    pub until: Option<String>,
    /// IANA time zone for --since, --until, and the times in the output
    /// [default: Local, the system zone; set TZ to override].
    #[arg(
        long,
        value_name = "ZONE",
        help_heading = "Filters",
        display_order = 22
    )]
    pub tz: Option<String>,
    /// Keep projects whose directory name or cwd contains this, or with a
    /// leading =, whose directory is named this or after this path; . is
    /// the current directory, matched whole; with a leading !, leave them
    /// out (repeatable). A session started in a parent directory that moved
    /// under this one is not of this one. Nor is a session started in a
    /// worktree of it, as under .claude/worktrees, whose directory is named
    /// apart: find both by a part of the name they share, as --project
    /// blog.
    #[arg(
        long = "project",
        value_name = "NAME",
        help_heading = "Filters",
        display_order = 23
    )]
    pub projects: Vec<String>,
    /// Keep the session whose ID is this or starts with it, an error when
    /// it is no ID whole and starts more than one of the sessions the
    /// other filters keep, or with a leading !,
    /// leave out every one that starts with it
    /// (repeatable); `current` is the session Claude Code runs ccdig in
    /// [env: `CLAUDE_CODE_SESSION_ID`].
    #[arg(
        long = "session",
        value_name = "PREFIX",
        help_heading = "Filters",
        display_order = 24
    )]
    pub sessions: Vec<String>,
    /// Keep records on this git branch, or with a leading !, leave them
    /// out (comma-separated, repeatable).
    #[arg(
        long = "branch",
        value_name = "NAME",
        value_delimiter = ',',
        help_heading = "Filters",
        display_order = 25
    )]
    pub branches: Vec<String>,
    /// Keep records whose text matches this regular expression, after
    /// masking, or with a leading !, leave them out (repeatable): given
    /// more than once, a record matches one of those without a !, or with
    /// --grep-mode all, every one; in records, --around-records lists the
    /// records and --around-lines the lines around a match, and in sessions,
    /// they search the prompts and the replies by default, and with --type
    /// the records of the types it picks, such as --type
    /// prompt,reply,call,result; a tool call matches by its input alone, and
    /// the text of a tool result only with --type result; \b marks where a
    /// word starts or ends, so --igrep '\bbox\b' matches box but not inbox
    /// or sandbox.
    #[arg(
        long = "grep",
        value_name = "REGEX",
        help_heading = "Filters",
        display_order = 26
    )]
    pub grep: Vec<String>,
    /// Like --grep, ignoring case.
    #[arg(
        long = "igrep",
        value_name = "REGEX",
        help_heading = "Filters",
        display_order = 27
    )]
    pub igrep: Vec<String>,
    /// How the --grep and --igrep values without a leading ! combine: a
    /// record matches one of them, or every one; in sessions, all keeps a
    /// session whose records match every one between them, each in any of
    /// its records [default: any].
    #[arg(
        long = "grep-mode",
        value_name = "MODE",
        help_heading = "Filters",
        display_order = 27
    )]
    pub grep_mode: Option<GrepMode>,
    /// Transcript root, a directory or a zip of one; `<zip>#<dir>` reads
    /// from the directory `<dir>` in the zip, split at the last `#`, and
    /// a zip with only
    /// `projects/` at its top is read from there [default:
    /// `$CLAUDE_CONFIG_DIR/projects`, or ~/.claude/projects] [env:
    /// `CCDIG_ROOT`].
    #[arg(long, value_name = "PATH", help_heading = "Input", display_order = 40)]
    pub root: Option<PathBuf>,
    /// What to do when a file or line cannot be read: warn and go on, or
    /// also end with status 4 after writing the output [default: warn]
    /// [env: `CCDIG_ON_SKIP`].
    #[arg(
        long,
        value_name = "ACTION",
        help_heading = "Input",
        display_order = 42
    )]
    pub on_skip: Option<OnSkip>,
    /// Also mask these, or with a leading !, leave out the built-in rule
    /// of this name as --mask-report counts it, such as
    /// '!credential-assignment'; the masks listed here are not built-in
    /// rules (comma-separated, repeatable) [env: `CCDIG_MASK`, which it adds to].
    #[arg(
        long = "mask",
        value_name = "NAME",
        value_delimiter = ',',
        value_parser = MaskValueParser,
        help_heading = "Masking",
        display_order = 50
    )]
    pub masks: Vec<MaskValue>,
    /// Also mask the values in this JSON object of labels to lists of
    /// values, or with a leading @, in this file (repeatable): a value
    /// under a label becomes the label and a number, as in ［repo1］, and
    /// one under "" becomes ***REDACTED*** [env: `CCDIG_MASK_VALUES`, which it adds to].
    #[arg(
        long = "mask-values",
        value_name = "JSON",
        help_heading = "Masking",
        display_order = 51
    )]
    pub mask_values: Vec<String>,
    /// Do not mask anything, secrets included.
    #[arg(long, help_heading = "Masking", display_order = 52)]
    pub no_mask: bool,
    /// After the output, write on stderr how many times each rule masked
    /// something in the records printed, in all their fields as JSONL holds
    /// them, as text or as one JSON object.
    #[arg(
        long,
        value_name = "FORMAT",
        help_heading = "Masking",
        display_order = 53
    )]
    pub mask_report: Option<MaskReport>,
    /// Also write on stderr each value masked, with --mask-report, or as
    /// text without it, to check on your own terminal what was masked; it
    /// shows the secrets, so do not share it, nor run it inside Claude
    /// Code, whose transcript would keep them.
    #[arg(long, help_heading = "Masking", display_order = 53)]
    pub reveal_masked: bool,
    /// Write nothing and end with status 3 when the masked output still
    /// matches this regular expression, as written or before its format
    /// escapes it, saying on stderr what matched; with a leading @, one
    /// per line from this file (repeatable) [env: `CCDIG_FORBID`, which it adds to].
    #[arg(
        long,
        value_name = "REGEX",
        help_heading = "Masking",
        display_order = 54
    )]
    pub forbid: Vec<String>,
    /// Print at most this many records, or with stats, groups; records and
    /// sessions say on stderr how many more there were.
    #[arg(long, value_name = "N", help_heading = "Output", display_order = 61)]
    pub limit: Option<usize>,
    /// The language of the headings, labels, and notes that md, html, and
    /// the digest write around the records; the records' text stays as it
    /// is, and json and jsonl take no --lang [default: en] [env:
    /// `CCDIG_LANG`].
    #[arg(long, value_name = "LANG", help_heading = "Output", display_order = 66)]
    pub lang: Option<Lang>,
}

/// What `--mask` can ask to mask besides the built-in rules.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum MaskKind {
    /// AWS account IDs in ARNs, ECR hosts, account fields, and a PS1, and
    /// the names beside them there.
    AwsAccount,
    /// AWS profile names after --profile, in `AWS_PROFILE`, and in config
    /// files.
    AwsProfile,
    /// Email addresses.
    Email,
    /// The `user.email` of git config, wherever it appears.
    GitEmail,
    /// The `user.name` of git config, wherever it appears, as in a URL or
    /// a path, such as a GitHub owner of the same name.
    GitName,
    /// Both git-name and git-email.
    GitUser,
    /// IPv4 and IPv6 addresses.
    Ip,
    /// The user name, the last part of `$HOME`.
    User,
}

/// One value of `--mask`: a mask to add, or after a `!`, the name of a
/// built-in rule to leave out, which the flag does not check.
#[derive(Clone, Eq, PartialEq)]
pub enum MaskValue {
    /// A mask that is off by default.
    Add(MaskKind),
    /// The name of a rule, without the `!`.
    Skip(String),
}

/// Reads a `MaskValue`, listing the masks to add in the help.
#[derive(Clone)]
struct MaskValueParser;

impl TypedValueParser for MaskValueParser {
    type Value = MaskValue;

    fn parse_ref(
        &self,
        cmd: &ClapCommand,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<MaskValue, clap::Error> {
        if let Some(rule) = value.to_str().and_then(|text| text.strip_prefix('!')) {
            return Ok(MaskValue::Skip(rule.to_owned()));
        }
        EnumValueParser::<MaskKind>::new()
            .parse_ref(cmd, arg, value)
            .map(MaskValue::Add)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            MaskKind::value_variants()
                .iter()
                .filter_map(ValueEnum::to_possible_value),
        ))
    }
}

/// How `--grep-mode` combines the patterns.
#[derive(Clone, Copy, ValueEnum)]
pub enum GrepMode {
    /// Every pattern must match.
    All,
    /// One of the patterns must match.
    Any,
}

/// How `--mask-report` writes the counts.
#[derive(Clone, Copy, ValueEnum)]
pub enum MaskReport {
    /// `{"masked":{"rule":count,...}}` on one line.
    Json,
    /// `ccdig: masked N by rule, ...`.
    Text,
}

/// What `--on-skip` does when a file or line cannot be read.
#[derive(Clone, Copy, Default, Eq, PartialEq, ValueEnum)]
pub enum OnSkip {
    /// Warn, write the output, and end with status 4.
    Fail,
    /// Warn and go on.
    #[default]
    Warn,
}

/// The ways `--time-format` takes to write the times.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum TimeFormat {
    /// RFC 3339 with the offset, as 2026-06-04T15:46:21.133+09:00.
    Rfc3339,
    /// The seconds since the Unix epoch, with the fraction.
    Unix,
    /// The whole milliseconds since the Unix epoch.
    UnixMs,
}

/// The languages `--lang` takes.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum Lang {
    /// English.
    En,
    /// Japanese.
    Ja,
}

/// What `--type` can pick.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum RecordType {
    /// Tool calls; the text Write and Edit wrote is in a call's input.
    Call,
    /// The prompts a person typed: text, slash commands, ! commands, answers
    /// to a dialog, and plans approved or rejected; --kind narrows them in
    /// records, stats, and digest.
    Prompt,
    /// The assistant's text blocks.
    Reply,
    /// Tool results.
    Result,
    /// The summaries Claude Code writes when it compacts the context.
    Summary,
    /// The assistant's thinking blocks that kept their text.
    Thinking,
}

/// What `--superseded` keeps of the prompts.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum Superseded {
    /// The prompts sent again and the others.
    Any,
    /// The prompts no other was sent in place of.
    False,
    /// The prompts another was sent in place of.
    True,
}

/// What `--status` can keep.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum Status {
    /// Results the tool reported as failures.
    Error,
    /// Results the tool did not report as failures.
    Ok,
}

/// The output formats of `records`, `sessions`, and `stats`.
#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    /// One HTML page to read and to pass on.
    Html,
    /// One indented JSON document.
    Json,
    /// One JSON object per line.
    Jsonl,
    /// For records, one line per line --grep or --igrep matched, after its
    /// time, session, and type, tab by tab; a record matched only across
    /// lines writes none.
    Lines,
    /// Markdown for reading.
    #[value(name = "md")]
    Markdown,
}

/// The orders of `sessions --sort`.
#[derive(Clone, Copy, ValueEnum)]
pub enum SessionSort {
    /// Most prompts matched first, then most matches, then newest first.
    PromptMatches,
    /// Most replies matched first, then most matches, then newest first.
    ReplyMatches,
    /// Newest first, by the time of the first prompt.
    Time,
    /// Most matches of every type first, then newest first.
    TotalMatches,
}

/// The keys `stats --by` groups by.
#[derive(Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum StatsKey {
    /// The git branch.
    Branch,
    /// The head of the command a Bash call ran: the program, and its
    /// subcommand or first flag, after the cd commands before it, as git
    /// diff or sed -n; the other tools' calls are in the null line.
    Command,
    /// The day, in --tz.
    Day,
    /// Why a tool call did not run, from its result.
    Denial,
    /// Each --grep or --igrep pattern without a leading !, as typed; a
    /// record two patterns match counts in both lines, and --sort key
    /// keeps the order the patterns were typed.
    Grep,
    /// How a prompt was typed: text, slash, bash, rejection, answer, or
    /// plan.
    Kind,
    /// The model of a reply, a thinking block, or a tool call.
    Model,
    /// The month, in --tz.
    Month,
    /// The project directory's name.
    Project,
    /// The session, with its title, project, and file.
    Session,
    /// The skill running at the time.
    Skill,
    /// Whether a tool result is ok or an error.
    Status,
    /// The sub-agent file name.
    Subagent,
    /// The kind of sub-agent, such as Explore, from its meta file; the
    /// session's own records and a sub-agent of no known kind are in the
    /// null line.
    #[value(name = "subagent_type")]
    SubagentType,
    /// The tool of a call or a result.
    Tool,
    /// The record type.
    Type,
    /// The ISO 8601 week, from Monday, in --tz.
    Week,
}

/// The orders of `stats --sort`.
#[derive(Clone, Copy, ValueEnum)]
pub enum StatsSort {
    /// The most tokens read from the cache first.
    #[value(name = "cache-read-tokens")]
    CacheRead,
    /// The most characters first.
    Chars,
    /// The most records first.
    Count,
    /// By the values of the keys, in order; grep in the order the
    /// patterns were typed.
    Key,
    /// The most output tokens first.
    #[value(name = "output-tokens")]
    Output,
}

/// The output formats of `version`.
#[derive(Clone, Copy, ValueEnum)]
pub enum VersionFormat {
    /// The version, the schema version, and the filter as one JSON object.
    Json,
    /// `ccdig v` and the version.
    Text,
}

/// The `--format` and `--fields` flags.
#[derive(Args)]
pub struct Output {
    /// Write only these keys, or with a leading !, leave them out
    /// (comma-separated, repeatable); in md and html, the parts and
    /// columns they name [default: every key].
    #[arg(
        long = "fields",
        value_name = "KEY",
        value_delimiter = ',',
        help_heading = "Output",
        display_order = 64
    )]
    pub fields: Vec<String>,
    /// Output format: JSON Lines by default, on a terminal and in a pipe
    /// alike; md to read; html for one page to pass on; and for records,
    /// lines, one line per line a search matched.
    #[arg(
        long,
        default_value = "jsonl",
        help_heading = "Output",
        display_order = 60
    )]
    pub format: Format,
    /// How jsonl and json write the times: rfc3339 with the offset, or
    /// unix or unix-ms, the seconds or milliseconds since the Unix epoch as
    /// numbers jq can subtract [default: rfc3339].
    #[arg(
        long,
        value_name = "FORMAT",
        help_heading = "Output",
        display_order = 61
    )]
    pub time_format: Option<TimeFormat>,
}

/// What the command line asks for.
pub enum Parsed {
    /// Text for stdout, such as the help, and exit status 0.
    Print(String),
    /// A subcommand, with the shared flags given before it.
    Run {
        /// The subcommand.
        command: Box<Command>,
        /// The shared flags given before the subcommand.
        earlier: Box<Common>,
    },
    /// The first line of a usage error, without `error: `.
    Usage(String),
}

impl Common {
    /// These flags given before the subcommand, combined with `later`,
    /// given after it.
    pub fn merged(mut self, later: Self) -> Self {
        self.branches.extend(later.branches);
        self.forbid.extend(later.forbid);
        self.projects.extend(later.projects);
        self.sessions.extend(later.sessions);
        self.masks.extend(later.masks);
        self.mask_values.extend(later.mask_values);
        self.grep.extend(later.grep);
        self.igrep.extend(later.igrep);
        Self {
            branches: self.branches,
            forbid: self.forbid,
            grep: self.grep,
            grep_mode: later.grep_mode.or(self.grep_mode),
            igrep: self.igrep,
            lang: later.lang.or(self.lang),
            limit: later.limit.or(self.limit),
            mask_values: self.mask_values,
            masks: self.masks,
            mask_report: later.mask_report.or(self.mask_report),
            no_mask: self.no_mask || later.no_mask,
            on_skip: later.on_skip.or(self.on_skip),
            projects: self.projects,
            reveal_masked: self.reveal_masked || later.reveal_masked,
            root: later.root.or(self.root),
            sessions: self.sessions,
            since: later.since.or(self.since),
            tz: later.tz.or(self.tz),
            until: later.until.or(self.until),
        }
    }
}

impl Superseded {
    /// Whether the prompts kept are those sent again (`true`) or the others
    /// (`false`), or `None` for both.
    pub const fn keeps(self) -> Option<bool> {
        match self {
            Self::Any => None,
            Self::False => Some(false),
            Self::True => Some(true),
        }
    }
}

impl MaskKind {
    /// The name `--mask` takes for this mask.
    pub fn name(self) -> Option<String> {
        self.to_possible_value()
            .map(|value| value.get_name().to_owned())
    }
}

impl From<Format> for config::Format {
    fn from(format: Format) -> Self {
        match format {
            Format::Html => Self::Html,
            Format::Json => Self::Json,
            Format::Jsonl => Self::Jsonl,
            Format::Lines => Self::Lines,
            Format::Markdown => Self::Markdown,
        }
    }
}

impl From<TimeFormat> for when::TimeFormat {
    fn from(format: TimeFormat) -> Self {
        match format {
            TimeFormat::Rfc3339 => Self::Rfc3339,
            TimeFormat::Unix => Self::Unix,
            TimeFormat::UnixMs => Self::UnixMs,
        }
    }
}

impl From<Lang> for text::Lang {
    fn from(lang: Lang) -> Self {
        match lang {
            Lang::En => Self::En,
            Lang::Ja => Self::Ja,
        }
    }
}

impl From<GrepMode> for filter::GrepMode {
    fn from(mode: GrepMode) -> Self {
        match mode {
            GrepMode::All => Self::All,
            GrepMode::Any => Self::Any,
        }
    }
}

impl From<MaskReport> for config::MaskReport {
    fn from(report: MaskReport) -> Self {
        match report {
            MaskReport::Json => Self::Json,
            MaskReport::Text => Self::Text,
        }
    }
}

impl From<OnSkip> for config::OnSkip {
    fn from(on_skip: OnSkip) -> Self {
        match on_skip {
            OnSkip::Fail => Self::Fail,
            OnSkip::Warn => Self::Warn,
        }
    }
}

impl From<StatsKey> for By {
    fn from(key: StatsKey) -> Self {
        match key {
            StatsKey::Branch => Self::Branch,
            StatsKey::Command => Self::Command,
            StatsKey::Day => Self::Day,
            StatsKey::Denial => Self::Denial,
            StatsKey::Grep => Self::Grep,
            StatsKey::Kind => Self::Kind,
            StatsKey::Model => Self::Model,
            StatsKey::Month => Self::Month,
            StatsKey::Project => Self::Project,
            StatsKey::Session => Self::Session,
            StatsKey::Skill => Self::Skill,
            StatsKey::Status => Self::Status,
            StatsKey::Subagent => Self::Subagent,
            StatsKey::SubagentType => Self::SubagentType,
            StatsKey::Tool => Self::Tool,
            StatsKey::Type => Self::Type,
            StatsKey::Week => Self::Week,
        }
    }
}

impl From<StatsSort> for Sort {
    fn from(sort: StatsSort) -> Self {
        match sort {
            StatsSort::CacheRead => Self::CacheRead,
            StatsSort::Chars => Self::Chars,
            StatsSort::Count => Self::Count,
            StatsSort::Key => Self::Key,
            StatsSort::Output => Self::Output,
        }
    }
}

impl From<SessionSort> for config::SessionSort {
    fn from(sort: SessionSort) -> Self {
        match sort {
            SessionSort::PromptMatches => Self::PromptMatches,
            SessionSort::ReplyMatches => Self::ReplyMatches,
            SessionSort::Time => Self::Time,
            SessionSort::TotalMatches => Self::TotalMatches,
        }
    }
}

impl From<VersionFormat> for config::VersionFormat {
    fn from(format: VersionFormat) -> Self {
        match format {
            VersionFormat::Json => Self::Json,
            VersionFormat::Text => Self::Text,
        }
    }
}

/// The masks `CCDIG_MASK` names, comma-separated as `--mask` takes them.
///
/// # Errors
///
/// When it names a mask `--mask` does not take.
pub fn mask_kinds(value: &OsStr) -> Result<Vec<MaskValue>, Failure> {
    let text = value.to_string_lossy();
    text.split(',')
        .map(|item| {
            let name = item.trim();
            if let Some(rule) = name.strip_prefix('!') {
                return Ok(MaskValue::Skip(rule.to_owned()));
            }
            MaskKind::from_str(name, false)
                .map(MaskValue::Add)
                .map_err(|_unknown| Failure::EnvMask {
                    known: value_names::<MaskKind>(),
                    name: name.to_owned(),
                })
        })
        .collect()
}

/// The value of `variable`, `value`, as the flag it stands for takes it,
/// such as `CCDIG_ON_SKIP` for `--on-skip`.
///
/// # Errors
///
/// When it holds a value the flag does not take.
pub fn env_value<T>(variable: &'static str, value: &OsStr) -> Result<T, Failure>
where
    T: ValueEnum,
{
    let name = value.to_string_lossy();
    T::from_str(name.trim(), false).map_err(|_unknown| Failure::EnvValue {
        known: value_names::<T>(),
        name: name.trim().to_owned(),
        variable,
    })
}

/// What to add to the error's one line, with what parts them: for a value a
/// flag does not take, the values it takes, which clap writes on lines of
/// their own; and for an unknown flag a user may type for `--type`, where
/// the record types are picked. A renamed flag gets no hint: its old name
/// is unknown, as any other.
fn hint(error: &clap::Error) -> Option<String> {
    if error.kind() == ErrorKind::InvalidValue {
        let value = error.get(ContextKind::ValidValue)?;
        let ContextValue::Strings(ref values) = *value else {
            return None;
        };
        return (!values.is_empty()).then(|| format!(": use {}", listed(values)));
    }
    if error.kind() != ErrorKind::UnknownArgument {
        return None;
    }
    let arg = error.get(ContextKind::InvalidArg)?.to_string();
    KIND_FLAGS.contains(&arg.as_str()).then(|| {
        format!(
            "; records, stats, and digest pick prompts by how they were typed with --kind; pick the record types with --type: {}",
            value_names::<RecordType>()
        )
    })
}

/// Parses `args`, the program name first.
pub fn parse<I, T>(args: I) -> Parsed
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match top().try_get_matches_from(args).and_then(|matches| {
        Cli::from_arg_matches(&matches).map_err(|error| error.format(&mut top()))
    }) {
        Ok(cli) => cli,
        Err(error) if error.use_stderr() => {
            let rendered = error.render().to_string();
            let first = rendered.lines().next().unwrap_or_default();
            let line = first.strip_prefix("error: ").unwrap_or(first);
            return Parsed::Usage(
                hint(&error).map_or_else(|| line.to_owned(), |hint| format!("{line}{hint}")),
            );
        }
        Err(error) => return Parsed::Print(error.render().to_string()),
    };
    match cli.command {
        Some(command) => Parsed::Run {
            command: Box::new(command),
            earlier: Box::new(cli.common),
        },
        None => Parsed::Print(top().render_help().to_string()),
    }
}

/// The command line with the shared flags hidden from the top help, which
/// leads with the recipes; each command's help tells the flags, and they
/// still parse before the command.
fn top() -> ClapCommand {
    Cli::command().mut_args(|arg| match arg.get_id().as_str() {
        "help" | "version" => arg,
        _ => arg.hide(true),
    })
}

/// The values `--format` of `records` takes, in order.
#[cfg(test)]
pub fn format_names() -> Vec<String> {
    Format::value_variants()
        .iter()
        .filter_map(ValueEnum::to_possible_value)
        .map(|value| value.get_name().to_owned())
        .collect()
}

/// The long flags the help of `command` shows, as `--name`, sorted.
#[cfg(test)]
pub fn command_flags(command: &str) -> Vec<String> {
    let mut flags: Vec<String> = Cli::command()
        .get_subcommands()
        .filter(|sub| sub.get_name() == command)
        .flat_map(ClapCommand::get_arguments)
        .filter(|arg| !arg.is_hide_set())
        .filter_map(|arg| arg.get_long().map(|long| format!("--{long}")))
        .collect();
    flags.sort();
    flags
}

/// The long flags the commands that read the history show in their help,
/// as `--name`, sorted and without repeats; `version` reads none.
#[cfg(test)]
pub fn history_flags() -> Vec<String> {
    let mut flags: Vec<String> = Cli::command()
        .get_subcommands()
        .filter(|command| command.get_name() != "version")
        .flat_map(ClapCommand::get_arguments)
        .filter(|arg| !arg.is_hide_set())
        .filter_map(|arg| arg.get_long().map(|long| format!("--{long}")))
        .collect();
    flags.sort();
    flags.dedup();
    flags
}

/// The values a flag of `T` takes, as `a, b, or c`.
pub fn value_names<T>() -> String
where
    T: ValueEnum,
{
    let names: Vec<String> = T::value_variants()
        .iter()
        .filter_map(ValueEnum::to_possible_value)
        .map(|value| value.get_name().to_owned())
        .collect();
    listed(&names)
}

/// `names` as a list for a message: `a, b, or c`.
pub fn listed<S>(names: &[S]) -> String
where
    S: AsRef<str>,
{
    let all: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    match all.split_last() {
        Some((last, rest)) if rest.len() == 1 => format!("{} or {last}", rest.join(", ")),
        Some((last, rest)) if !rest.is_empty() => format!("{}, or {last}", rest.join(", ")),
        Some((last, _)) => (*last).to_owned(),
        None => String::new(),
    }
}
