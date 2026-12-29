# Changelog

All notable changes to this project will be documented in this file.

The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.6] - 2026-12-29

### Added

- `--root` and `CCDIG_ROOT` take a zip of the history root, such as a
  backup of `~/.claude/projects`, and read it without extracting it.
  A zip with only `projects/` at its top is read from there, and
  `<zip>#<dir>` names the directory in it. `file` names a session as
  `<zip>#<name>`, and `resume_command` is `null` with
  `resume_unavailable` `in-archive`, since Claude Code does not resume
  from a zip.

## [0.1.5] - 2026-12-29

### Fixed

- `records --max-chars` counts what Markdown shows of a prompt: its
  `plan`, its `bash_output`, and the words of the `questions` it answers
  and their options, as far as `--fields` keeps them, which it showed
  without counting, so an output with approved plans went far over the
  cap. The questions and a plan's verdict stand in place of the prompt's
  text, which is not counted then.

### Changed

- When `records --max-chars` leaves records out of a list in time order,
  as of one session without its sub-agents, the note on stderr and the
  line at the end of Markdown and HTML name the `--since` time of the
  first record left out, with its fraction of a second, which reads on
  from it, as in `read on with --since 2026-10-15T09:01:00.25+09:00`.
  They name none when `--fields` leaves out `timestamp`, or when the
  first record listed was written at that same instant.
- Markdown and HTML write `(final, to notification)`, or with `--lang ja`
  `(最終、通知への回答)`, after the last reply to a task notification,
  whose `reply_to` is `notification`, so it stands apart from the reply
  the turn came to, which keeps `(final)`.
- The top-level help and `sessions --help` show how to read where a
  session is, `ccdig sessions --session <id> --format json --fields
  session,cwd,file,resume_command`, and `sessions --help` says that the
  Session column of Markdown and HTML is the first 8 characters of the ID.
- The top-level help shows how to search for several words at once,
  `--igrep 'old-name|new-name'`, which finds the same sessions as
  `--igrep` given once per word.
- `sessions --help` and the guide say that `prompt_count` also counts
  plans approved or turned down, answers to questions, and comments on
  tool calls turned down, which stay in the turn they answer, so it can
  be more than the turns `records` numbers in its headings.

## [0.1.4] - 2026-12-20

### Added

- `--since`, `--until`, `--started-since`, and `--started-until` take a
  time with its offset, as JSON writes it, such as
  `2026-10-15T09:01:00+09:00`, which names that instant whatever `--tz` is.
- `sessions` writes `session_title`, the session's last title, as
  `records` names it, or `null` without one. The schema is now 26.
- `records --format lines` writes one line per line `--grep` or `--igrep`
  matched, after its time, the first 8 characters of its session, and its
  type, tab by tab; `--fields` picks those columns from `timestamp`,
  `session`, `project`, `type`, `turn`, and `tool`.
- `records` and `sessions` write `project_name`, the project directory's
  name without the home directory Claude Code wrote at its start, as
  `blog` for `-Users-alice-blog`.
- A call of `ExitPlanMode` writes `plan_source`, `input` when its plan
  was in its input and `file` when it was taken from the plan file
  written before it.
- `sessions` writes `branches`, every git branch the lines of a session
  were on, each once in the order it first appears, a column of Markdown
  and HTML when `--fields` names it.
- A reply writes `reply_to`, `prompt` or `notification`, what its
  response answers.
- `--touched` takes a glob: `*` and `?` match within a part of a path,
  and a part `**` any number of parts, as in `src/**/*.rs`, in
  `records`, `stats`, and `sessions`.

### Changed

- The table of `sessions` in Markdown and HTML shows Started, Session,
  Project, Prompts, and Title, with Matches and First match after a
  search. Session is the first 8 characters of the ID, more where
  another ID in the table starts the same, and Project is
  `project_name`; Ended, Cwd, Branch, Models, and First prompt are
  columns when `--fields` names them. The line above the table of
  Markdown names only the columns of the prompts selected it shows.
- Markdown writes each time, in the headings of the records and the cells
  of the tables, as RFC 3339 with whole seconds and the offset of `--tz`,
  such as `2026-10-13T10:25:01+09:00`, which `--since` takes as written,
  in place of `2026-10-13 10:25:01 JST` and `2026-10-13 10:25 JST`. HTML
  writes the times for people as before.
- A value a flag does not take, such as `--type tool_call`, is reported
  on one line with the values the flag takes: `--type`, `--format`,
  `--sort`, `--by`, `--status`, `--grep-mode`, and the others that take
  a fixed set of values.
- `records --fields time` names the key it stands for:
  `--fields: "time" is not a key; use "timestamp"`.
- A search of `records` that lists the session ccdig runs in says so on
  stderr and how to leave it out with `--session '!current'`, as
  `sessions` does.
- `records` and `sessions` say on stderr how many records or sessions
  `--limit` left out, as in
  `ccdig: --limit 40 left out the next 12 records; raise it to list them`.
- A search of `records` without `--type` counts the tool results that
  match too, in the note on stderr that counted the tool calls, as in
  `2 tool calls and 1 result also match`, and the help of `--type` says
  that the text `Write` and `Edit` wrote is in a call's input.
- The help of `records --message-chars` says that it cuts the plan a
  prompt approved or turned down too, and a line on stderr says how many
  plans it cut.
- The top help has two more recipes: a search for a word with the lines
  around each match, and a search of the commands run before, in past
  sessions.
- The help of `records`, `sessions`, and `stats` starts with an index
  of every flag by the heading it is shown under, so `--help | head`
  names them all.
- The help of `--grep` says that a tool call matches by its input alone,
  and the text of a tool result only with `--type result`.
- The help of `records` says that `--around-records` and `--around-turns`
  list only the records the other filters keep, as of the kinds `--kind`
  keeps, with an example that shows a plan turned down with the prompts
  around it.
- The help of `sessions` says that `cwd`, `branch`, and `prompt_count`,
  as `started_at` and `first_prompt`, are of the prompts selected, which
  `--since`, `--until`, and `--branch` change, and Markdown says above the
  table which of those flags were given.
- The help of `--project` says that `--project .` leaves out a session
  started in a worktree of the project, and how to find both by a part of
  their name, and the help of `sessions` shows how to find the session
  that wrote a file with `--touched` and `--subagents`.
- The heading of each record of Markdown ends with the first 8
  characters of its session ID, which `--fields '!session'` leaves out.
- The heading of a tool call in Markdown names its tool and, when it
  carries its result, how it ended, as in ``- `Bash` (error)``.
- A task notification, which Claude Code writes when a task in the
  background ends, starts a response whose last reply is `final` too,
  and `--final true` says on stderr how many of the prompts listed, typed
  as plain text, have no reply in their turn in the whole file.
- Markdown escapes only what would change it: a `!`, a `>` in a line,
  and an `&` that starts no character reference stay as they are, so a
  first prompt such as `!gps` no longer shows as `\!gps`.
- Markdown, the digest included, puts no blank line next to a heading or
  a code fence, which need none, and keeps those between paragraphs,
  before a table, and before `---`, so it reads in fewer lines.

### Documentation

- The README and GUIDE.md say that Markdown is for an agent, or you, to
  read, and HTML what goes to people: the use case of sharing a log with
  people writes HTML alone.

## [0.1.3] - 2026-12-12

### Changed

- The README keeps the overview, the install steps, and the use cases,
  and the reference for the commands, the shared options, the output
  format, what is read, and masking moves to GUIDE.md, in the same words.
  README.ja.md and GUIDE.ja.md are split the same way, and the release
  archives carry GUIDE.md next to README.md.
- The README's use cases say what each is for and when it helps, and
  explain the options in comments in the examples, leaving the details
  to GUIDE.md.

## [0.1.2] - 2026-12-12

### Added

- `records --around-turns N` lists the records of each turn with a match
  of `--grep` or `--igrep`, and of the N turns before and after it, as
  context. Unlike `--around-records`, it goes with `--final` and
  `--superseded`, whose matches pick the turns, and with `--turn`.
- `stats` takes `--final` and `--turn`, so it counts the records
  `records` lists with them, such as the size of a session read as its
  prompts and the last reply of each turn.
- `records --max-chars N` lists the records while their texts, counted
  as `stats` counts `chars` after the cuts and with the result a call
  carries, add up to at most N characters, and says on stderr, and at the
  end of Markdown and HTML, how many more there were, so a reader with a
  budget knows the output fits before reading it.
- The top help has a recipe to pick up another session, with
  `--type prompt,reply --final true --superseded false`.
- `sessions` gives `first_match` the `turn` it is in, and writes
  `read_match_command`, the `ccdig records` command that lists the records of
  that turn, with `--type` for a match in a tool call and `--subagents`
  for one in a sub-agent, so a session found reads on in one step.
  Markdown and HTML put the turn before the first match, and show
  `read_match_command` as a column when `--fields` names it. The schema is now
  23.
- `sessions` writes `commits`, the hash and the subject of each commit
  the session's `git commit` calls made, read from the lines they
  printed, with the subjects masked, so the work of a session can be
  listed without jq. Markdown and HTML show them as a column when
  `--fields` names `commits`. The schema is now 24.
- `sessions --help` shows how to pick the columns of the table with
  `--fields`, so a table to compare sessions can leave out the columns
  each repeats.
- The help of `--grep` says that `sessions` searches the prompts and the
  replies by default, and the other types with `--type`.
- `sessions --help` shows how `--project` finds a repository that moved,
  in both places, by the part of the directory name they share.
- The help of `--grep` shows how to match a whole word, as with
  `--igrep '\bbox\b'`, which matches neither `inbox` nor `sandbox`.
- The README states the rules the names of the flags, their values, and
  the keys follow.

### Changed

- `sessions` writes `match_counts`, how many records of each type the
  search read it matched, 0 included, as in `{"prompt": 4, "reply": 8}`,
  in place of `match_count`, and the `Matches` column of Markdown and
  HTML breaks the count down by type, as in `12 (prompt 4, reply 8)`.
  The schema is now 21.
- `sessions --sort matches` is gone. `--sort prompt-matches` and
  `--sort reply-matches` put the sessions with the most prompts or
  replies matched first, so one that only quoted a word in a reply comes
  later, and `--sort total-matches` counts every type, as `matches` did;
  as many are ordered by the matches of every type, then newest first.
- `sessions` writes `session_titles`, every title a session had, each
  once each time it changed, in place of `session_title`, the last one,
  so a long session shows each of its topics. The Title column of
  Markdown and HTML shows the first title and the last, as
  `Plan the move → Move the blog`. `records` and `stats --by session` still write
  `session_title`. The schema is now 22.
- `sessions` folds a paste in `first_prompt` into
  `[pasted N chars: line…]`, adding the first line of the paste that is
  not blank, cut to 40 characters, so what was pasted can be told.
- `records --around` is now `--around-records`, which names what it
  counts. The old name is an unknown flag.
- `records --context` is now `--around-lines`, and `records --help` lists
  it under Records next to `--around-records`. The old name is an unknown
  flag.
- `records` in Markdown and HTML leaves out the heading of each session
  when `--fields` leaves out `session_title`, as with
  `--fields '!session_title'` or `--fields text`, as it does the other
  lines about a session, and Markdown parts the sessions with `---`.
- The C0 control characters and DEL show as their Control Pictures, such
  as `␍` for a lone CR in a first prompt, in place of U+FFFD, which only
  the C1 controls and the format characters such as bidi overrides still
  become, in Markdown, HTML, the digest, and the `first_prompt` of
  `sessions`.
- `digest --max-prompt-chars` is now `--message-chars`, the name
  `records` uses for the same cut, and takes a range such as `301-600`
  and writes the notes of a cut as `records` does, to read on where a cut
  left off; the previous reply is cut from its start to as many
  characters. The old name is an unknown flag.
- `--fail-on` is now `--forbid`, and `CCDIG_FAIL_ON` is now
  `CCDIG_FORBID`, so the flag is not read as a sibling of `--on-skip fail`.
  The old names are an unknown flag and a variable ccdig does not read.
- `sessions --pastes fold|keep` is now the switch `--keep-pastes`, in the
  form of `--no-preview` and `--no-mask`. The old flag is unknown.
- `--kind`, `--tool`, `--denial`, `--skill`, and `--branch` take a
  comma-separated list too, as in `--kind text,slash` or
  `--branch main,develop`, each value with its own leading `!`, as `--type`
  and `--status` do. A name with a comma in it is no longer taken whole.
- The help names the values of `--denial` `<REASON>`, of `--mask`
  `<NAME>`, and of `--project` `<NAME>`, keeping `<KIND>` for `--kind`.
- `stats --sort output` is now `--sort output-tokens`, and
  `--sort cache_read` is now `--sort cache-read-tokens`, values in kebab
  case as the other flags take, which name the tokens they count and not
  the `output` of a prompt. The old values are errors.
- `sessions --tool` is now `--touched-tool`, since it only narrows the
  calls `--touched` counts, unlike `records --tool`, which keeps the
  records of a tool. The old flag is unknown to `sessions`.
- `--mask-report values` is gone. `--mask-report` takes `text` or
  `json`, how to write, and the switch `--reveal-masked` adds each value
  masked, the lines `values` wrote with `text`, which it is without
  `--mask-report`, and `revealed`, the counts of each value by rule, with
  `json`, as in
  `{"masked":{"git-name":1},"revealed":{"git-name":{"alice":1}}}`.
- `records` writes `status`, `error` or `ok`, the values `--status`
  takes and the groups of `stats --by status`, in place of `is_error`,
  in a result and in the `result` of a call. The schema is now 25.
- `records` and `sessions` write `session` in place of `session_id`, and
  `branch` in place of `git_branch`, the names of `--session`,
  `--branch`, `--by session`, and `--by branch`, which `--fields` takes
  too.
- The times are named with `_at`: `sessions` writes `modified_at` in
  place of `mtime`, `stats` writes `first_at` and `last_at` in place of
  `first` and `last`, and the columns of Markdown and HTML say
  `First at` and `Last at`, and a call of `records` writes `result_at`
  in place of `result_timestamp`.
- `stats` writes the counts with `_count`: `session_count` in place of
  `sessions`, `week_count` in place of `weeks`, and
  `empty_thinking_count`, how many thinking blocks kept no text, in place
  of `empty`, and Markdown and HTML head their columns so.
- The JSON envelope of `--format json` writes the ccdig version as
  `version`, in place of `ccdig`, as `ccdig version --format json` does.
- `stats` writes how long the calls took as `call_durations_ms`, in
  place of `duration_ms`, which in `records` is the number of one call.
- A prompt writes the slash command it ran as `slash_command`, in place
  of `command`, which `stats --by command` and the `input.command` of a
  Bash call use for a shell command.
- An answer to a question writes the questions as `questions`, in place
  of `options`, and the options of each as `options`, in place of
  `choices`, the names of the `input` of `AskUserQuestion`.
- A prompt typed with `!` writes what its command wrote as
  `bash_output`, in place of `output`, apart from the `output` tokens of
  `usage`.
- Each line of `matches` writes whether a pattern matched it as
  `matched`, in place of `hit`, as a record does.
- The JSON envelope and `version --format json` write `schema_version`
  and `filter_version`, in place of `schema` and `filter`, which read as
  versions next to `version` and not as the filters of a run.
- `sessions` writes `resume_command` and `read_match_command`, in place
  of `resume` and `read_match`, so their names say the values are
  commands to run. `resume_unavailable` stays.
- A prompt writes `null` for what its kind has not, in place of an empty
  string or `false`: `slash_command`, `plan`, `bash_output`, and
  `permission_mode` when they are empty, and `approved` for a prompt that
  is not a plan.
- A thinking block writes `final` as `null`, in place of `false`, since
  it is never the last reply of a turn; `--final true` and
  `--final false` still keep the thinking blocks.
- Replies, thinking blocks, calls, and results write `skill`,
  `subagent`, `subagent_type`, `subagent_description`, and
  `parent_tool_use_id` as `null` when they have none, in place of an
  empty string.
- A result, and the `result` of a call, write `denial` as `null` when
  the call ran, in place of an empty string.
- A result whose call is not found writes `tool` as `null`, as its
  `input` is, in place of an empty string.
- A call writes `plan_missing` always: `true` or `false` for a call of
  `ExitPlanMode`, and `null` for the other tools, in place of leaving it
  out unless it was `true`.
- Every record writes `agent_version`, `session_title`,
  `session_title_then`, `cwd`, `branch`, and the `uuid` of `source` as
  `null` when the line does not say them, in place of an empty string, and
  so does `sessions` its `cwd` and `branch`.
- `stats` writes `session_count` with `--by session`, and `week_count`
  with `--by week` or `--by day`, as 1, in place of leaving them out, so
  every line has the same keys; Markdown and HTML show those columns then
  only when `--fields` names them.
- `stats` writes `empty_thinking_count`, `usage`, and
  `call_durations_ms` on every line, `null` when the types picked do not
  carry them, in place of leaving them out, and `--fields usage` and
  `--fields call_durations_ms` are no longer errors without the types
  that carry them. `--sort output-tokens` and `--sort cache-read-tokens`
  still are.
- The exit status tells why a run ended: 0 when the output was
  written, 1 when the run failed, as when a file cannot be read, 2 for a
  command line ccdig does not take, as an unknown flag, 3 when `--forbid`
  found what it looks for, and 4 when `--on-skip fail` skipped input,
  in place of 1 for every one of them. The top help and the README list
  them.
- `sessions` lists the sessions newest first, as `git log` does, so
  `--limit N` keeps the latest N, in place of the oldest; sessions with as
  many matches under `--sort prompt-matches`, `reply-matches`, or
  `total-matches` are newest first too. `records` still lists the records
  in the order they were written.
- `stats` without `--by` writes a line of `count` 0 when no record is
  left, with `first_at`, `last_at`, and the keys of what records carry
  `null`, in place of nothing, so `jq .count` reads 0. With `--by`, no
  record still writes nothing.
- `digest` leaves out the prompts the user sent another in place of by
  default, as `--superseded false` does, since the same words sent again
  use up its size. `--superseded` takes `any`, which keeps both, the
  default of `records` and `stats`, and narrows nothing, so it neither
  needs `--type prompt` nor picks the prompts alone.
- `--session` with the start of more than one ID of the sessions the
  other filters keep, as a short ID can be, and no ID whole, is an error that lists the IDs, with status 2, as git does with
  a short hash, in place of reading every one of them. `--session '!1a2b'`
  still leaves out every session whose ID starts with `1a2b`.
- `--mask`, `--mask-values`, and `--forbid` add to `CCDIG_MASK`,
  `CCDIG_MASK_VALUES`, and `CCDIG_FORBID`, in place of replacing them, so
  one `--mask ip` no longer drops the masks and patterns a variable
  always holds without a word. Set a variable empty, as `CCDIG_MASK=`, to
  leave it out for one run.
- The Title column of `sessions` in Markdown and HTML shows the first
  title and the last whether `--fields` names `session_titles` or not,
  in place of every title when it does, as `--fields` picks the columns
  and not what is in them.
- The digest folds a paste into `[pasted N chars: line…]`, adding the
  first line of the paste that is not blank, cut to 40 characters, as
  `first_prompt` of `sessions` does, in place of the count alone; the line
  counts toward `--max-session-chars`.
- The help and the README call the record types picked by `--type`
  types, and keep kind for how a prompt was typed, which `--kind` picks.
- The `records` section of the README lists `--around-lines` with
  `--around-records` and `--around-turns`, as `records --help` does,
  and no longer among the options that shape the output.
- `records` and `stats` without `--type`, given flags that share no type,
  as `--kind text --tool Bash`, list every type one of them applies to,
  here prompts, calls, and results, in place of failing; flags that share
  a type, as `--tool Bash --status error`, still list it alone.

### Removed

- The old names `--max-input-chars`, `--max-tool-chars`, and
  `--max-message-chars` no longer point at `--tool-chars` and
  `--message-chars`; they are unknown flags, as the other old names are.
  `--kinds` still points at `--kind` and `--type`.

### Fixed

- The help of `records --skill` and `stats --by model` names the thinking
  blocks they apply to, the help of `sessions --subagents` names the
  commits it adds, and the top help names every flag `records --help`
  lists, the output flags included.

## [0.1.1] - 2026-12-06

### Added

- `sessions --help` shows how to keep the output small for a tool that
  reads it, as an AI agent, with `--fields` and `--limit`, or a table.
- `stats --by command` groups the Bash calls by the head of their
  command, as `git diff` or `sed -n`, after the `cd` commands before it,
  so the candidates for the rules of `permissions.allow` are counted
  without jq. It needs `--type call`.
- `records --help` lists the main keys of each type of record and shows
  how jq takes out a key of `input`, such as `file_path` of `Edit`, and
  the README lists the keys of `input` for the common tools.
- `records --no-preview` leaves the previews of the options out of the
  answers to a question, in their `text` and their `options`, and out of
  the input and the result of the `AskUserQuestion` calls, keeping the
  labels and the notes, as `digest` does.
- `--project '=VALUE'` keeps the projects whose directory name is the
  value, or the name Claude Code gives the directory of a session started
  in that path, and `--project .` those of the current directory, so a
  session started in a parent directory that moved under it is left out.
- `--time-format unix` and `unix-ms` write every time of JSON and JSON
  Lines as the seconds or milliseconds since the Unix epoch, numbers jq
  can subtract, as its `strptime` reads neither a fraction of a second
  nor an offset such as `+09:00`. `rfc3339` stays the default, and
  Markdown and HTML take none.
- A call carries `result_timestamp`, when its result was written, and
  `duration_ms`, how many milliseconds after the call, both `null`
  without a result, so the time a question took to answer comes without
  pairing calls and results in jq. `stats` writes `duration_ms` with the
  count, the median, the 90th and 95th percentiles, and the longest of
  the calls of each group, and Markdown and HTML show them as columns.
  The schema is now 18.
- `sessions --touched PATH` keeps the sessions that edited or wrote a
  path, or named it in a Bash command, and `--touched '!PATH'` those that
  never did, with `--tool` to count only the calls of some tools, so the
  sessions that never edited a directory are listed without jq.
- `ccdig --version` and `ccdig -V` print the version as `ccdig version`
  does, in place of failing with an unexpected argument.
- `sessions --started-since` and `--started-until` keep the sessions whose
  first prompt, whatever `--since` and the other filters select, falls
  between them, so a week's sessions can be listed from their first
  prompts. `sessions --help` now says that `--since` moves `started_at`
  and `first_prompt` of a session resumed in the range.
- `stats --by subagent_type` groups the records by the kind of sub-agent,
  such as `Explore`, read from its meta file, so the sub-agents of each
  kind can be counted without jq. Like `--by subagent`, it needs
  `--subagents`. The schema is now 16.
- `--mask git-name` masks the `user.name` of git config alone, and
  `--mask git-email` its `user.email`, so a name that is also a GitHub
  owner can stay in repository URLs while the email is masked. Each needs
  only its own key to be set. `git-user` still masks both.
- `--mask-report values` writes the `text` line, then the count of each
  value masked, quoted, on stderr alone, to check on your own terminal
  whether a mask hides more than it should. The output, the top of an
  HTML page, and `text` and `json` still never write the values.
- `--fail-on REGEX`, repeatable, or `@` and a file of one pattern a line,
  or `CCDIG_FAIL_ON`, writes nothing and ends with status 1 when the
  masked output still matches, as written or before its format escapes
  it, and says on stderr how often each pattern matched and its first
  match, so a list of names that must not go out can be checked before
  sharing in one run. A pattern that matches an empty string is refused.
- `records --turn 1-3,7` keeps the records of those turns, numbered in
  each transcript file as the headings of Markdown and HTML show them, so
  a few turns of a session can be shared without finding their times for
  `--since` and `--until`. A leading `!` leaves turns out.

### Changed

- `ccdig --help` leads with recipes for reading prompts and replies,
  with `--kind`, `--superseded`, `--final`, `--turn`, and
  `--message-chars`, and leaves the filters, masking, and output flags
  to the help of each command, where they were told too. It says that
  plans, tool calls turned down, and answers to a dialog stay as prompts
  of their own kind, and that `--kind text` keeps only what the user
  wrote. The help of `--kind` gives an example of each kind, and that of
  `--superseded` says that `false` folds a prompt sent again into the
  last one sent. The flags still parse before the command.
- The examples of `ccdig --help`, after the recipes for reading, follow
  the order of the README's use cases: searching past sessions, handing
  context to an LLM with `digest`, which is new among them, sharing a
  log, counting usage, then reviewing how you use Claude Code.
- `sessions` folds a paste and its `<pasted_content>` tags in
  `first_prompt` into `[pasted N chars]`, as `digest` does, so the words
  typed after a paste show within its 200 characters. `--pastes keep`
  keeps them as before. The schema is now 19.
- A call of `ExitPlanMode` whose input Claude Code wrote as `{}`, as it
  does when the plan file is written in the same message, takes the
  plan from the `Write` to a file under `.claude/plans/` before it, of
  the file its `planFilePath` names or else the last one written since
  the call before it, as `plan` and `planFilePath`, and so does the
  prompt of kind `plan` that answers it. When no such write holds it, as
  when the write was turned down or the file edited after it, the call
  has `plan_missing: true`, so a plan turned down can be read and a
  missing one told apart. The schema is now 20.
- `digest` heads a session without a title with `(untitled)` and the
  first 60 characters of its first prompt listed, in place of
  `(untitled)` alone, so it can be told apart. JSON keeps
  `session_title` empty.
- The Markdown and HTML tables of `stats` leave out the columns of
  `usage` and `duration_ms` that are `null` on every line, as `usage` is
  with `--by tool`, and say above the table what `Chars` counts.
- `--project .` and a `--project` value that starts with `=` no longer
  match the projects that contain them; `\=` starts a value with `=`.
- `sessions` writes the session's title as `session_title`, the key
  `records` and `stats --by session` write it with, in place of `title`.
  `--fields title` fails and names the new key. The schema is now 17.
- `--mask-report` and the HTML page count what `--mask git-user` masks
  under `git-email` and `git-name`, so the report says which of the two
  masked how much.
- When `records` writes tool calls with their results, stderr says how
  many and that `--fields '!result'` leaves the results out, and the
  count line of Markdown and HTML adds them, as in
  `2 calls with their results`, so the results do not go out unnoticed in
  an output to share. `records --help` shows the same flag.
- `records --help`, `sessions --help`, and `stats --help` end with the
  keys `--fields` takes, so a key such as `started_at`, which Markdown
  heads `Started`, can be found before a run fails on it.
- The result of an `Agent` or `Task` call that started a sub-agent in the
  background is only `Async agent launched successfully.`, in `result`
  and in the result's `text`, without the agent's ID, the path of its
  output file, and the notes Claude Code tells the model not to show.

### Fixed

- A call carries its result when Claude Code wrote the result on a line
  before the call, as it sometimes does, in place of `null`.
- `--mask user`, `git-name`, and `git-email` mask the name right after a
  terminal escape such as a color (`ESC[31m`), the same written out
  (`\e[31m`), a percent code (`%2F`), or an escaped newline (`\n`), where
  colored test output left it visible.

## [0.1.0] - 2026-12-03

### Added

- Each release carries an `install.sh`, so
  `curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh | bash`
  installs the binary for macOS on Apple silicon in `~/.local/bin` after
  checking it against the SHA-256 the release lists. A release tag as its
  argument or in `CCDIG_VERSION` installs that release, and
  `CCDIG_INSTALL_DIR` puts it elsewhere. On another platform it installs
  nothing and points to `cargo install`. The README installs with it in
  place of the steps by hand.
- `brew install tsukuboshi/tap/ccdig` installs the binary for macOS on
  Apple silicon with Homebrew, from the
  [tsukuboshi/tap](https://github.com/tsukuboshi/homebrew-tap) tap, whose
  update workflow points the formula at a new release. The README lists
  it first, and no longer shows how to build with Rust.

## [0.0.9] - 2026-12-03

### Added

- `--mask` and `CCDIG_MASK` take the name of a built-in rule after a `!`,
  as in `--mask '!credential-assignment'`, to leave that rule out while
  the others still mask, so a value a rule masks that is not a secret
  can be shown without `--no-mask`. The names are those `--mask-report`
  writes; an unknown name is an error, and one in `CCDIG_MASK` names the
  variable. `run.mask` of `--format json` lists the rules left out with
  their `!`, and a line on stderr after the output names them in every
  format, so a rule `CCDIG_MASK` leaves out does not go unnoticed.
- `--grep-mode all` makes the `--grep` and `--igrep` patterns without a
  leading `!` keep only the records that match every one, not one of
  them; in `sessions`, it keeps the sessions whose records match every
  one between them, so two words in different prompts find the session.
  `--grep-mode any`, the default, keeps the behavior before, and the
  help of `--grep` now says how repeated patterns combine.
  `--grep-mode` needs a pattern that does not start with `!`.
- When `sessions` searches from inside Claude Code and lists the session
  ccdig runs in, which the prompt that asked for the search matches, a
  line on stderr after the output says to leave it out with
  `--session '!current'`. It is not written when `--session` names
  `current`, and it does not change the exit status. The help and the
  README show `--session '!current'` in the examples of searching.
- A `reply` record has a new key after `text`, `final`: whether it is the
  last reply of its turn in the transcript file, after replies on the way
  such as one that says what it will look into; a thinking block's is
  `false`. `records --final true` keeps only those replies and
  `--final false` the others, the other types as they are, and Markdown
  and HTML write `(final)` after the kind of such a reply. `--final`
  needs `--type reply` and cannot go with `--around`. The `usage` of a
  response whose first record `--final true` leaves out moves to the
  next record of that response that is kept. The schema is now 15.
- When `records` searches with `--grep` or `--igrep` and neither
  `--type` nor an option that picks the kinds, such as `--tool` or
  `--kind`, is given, a line on stderr after the output says how many
  tool calls match too, and that `--type prompt,reply,call` lists them,
  as the text an agent wrote to a file is in its call. Counting them
  takes about as long as listing them; tool results are not counted. The
  line does not change the exit status, under `--on-skip fail` either.
- `stats --by grep` makes a group of each `--grep` and `--igrep` pattern
  without a leading `!`, its value the pattern as typed, so several
  patterns are counted in one read of the history. A record two patterns
  match is in both groups; the same pattern given twice is one group.
  With `--sort key`, the groups follow the order the patterns were typed.
  It needs such a pattern, the same pattern given to both `--grep` and
  `--igrep` is an error, and it leaves `usage` `null`, as `--by tool`
  does.
- A `stats` record has a new key after `sessions`, `weeks`: how many ISO
  8601 weeks its records are in, in the zone `--tz` names. It is not
  written with `--by week` or `--by day`.
- With `--by week`, a `stats` record has two new keys after `week`:
  `week_start` and `week_end`, the week's Monday and Sunday, as
  `2026-11-23`. The schema is now 13.
- `digest --help` and the README show how `--session '!current'` leaves
  out the session Claude Code runs ccdig in.
- `first_match` of `sessions` and each line of `matches` have a new last
  key, `spans`: where the patterns without a leading `!` matched in its
  `text`, as `[start, end]` code point offsets from 0 with the end left
  out, so `.text[start:end]` in jq takes a match out. In `first_match`
  they count in the `text` as written, collapsed and cut, and a line
  around a matched one has `[]`. The schema is now 14.
- Markdown puts what a search matched in bold in the `First match`
  column, or in a code span where the characters around it would keep
  CommonMark from reading the bold, and names up to five of the strings
  it matched in parentheses after the line numbers of the lines
  `--context` lists, as in ``- Line 1 (`ocu`)``. HTML marks them in both,
  and sets the matched lines apart with a tinted background in place of
  marking them whole.

### Changed

- The masking of values assigned to a credential-like name leaves alone,
  behind a name that ends in a word for an attribute of a credential or
  where it is used, such as `tokenEndpoint`, `tokenHost`,
  `credentialProviderVendor`, or `secret_name`, a value shaped like a
  label, as in `CustomOauth2`, and a URL with no user, query, fragment,
  or path segment that looks random, as in
  `https://api.box.com/oauth2/token`; these were masked behind a strong
  word such as `token` or `credential`. A value that looks random is
  masked there as before, and so is a URL behind any other
  credential-like name, as a webhook's path can hold its secret. Output
  shared before keeps fewer `***REDACTED***`, and `--mask-report` counts
  fewer.
- In English, the digest labels the first line of the reply before a
  prompt `- previous reply:` instead of `- after:`, which read as the
  reply to the prompt; scripts that match `- after:` need updating. The
  reply shown is the same, and so is `- 直前の返答:` with `--lang ja`.
- `records --help` and the README say that leaving out the keys every
  record of a session repeats with `--fields` is for JSON and JSON
  Lines, as Markdown and HTML write none of them in each record, and
  show how to read a session's replies in Markdown and how to keep the
  flags given every time in a shell function.
- The digest's note of the prompts it left out says how to show them:
  raise `--max-session-chars` or narrow with `--kind`.
- The help of `--type prompt` says it holds text, slash commands, `!`
  commands, answers to a dialog, and plans approved or rejected, and that
  `--kind` narrows them in `records`, `stats`, and `digest`.
- A `stats` record no longer writes `usage` when `--type` picks none of
  `reply`, `call`, and `thinking`, which carry the tokens, as with
  `--type prompt`; Markdown and HTML leave out the token columns then,
  and `--fields usage`, `--sort output`, and `--sort cache_read` are
  errors.

## [0.0.8] - 2026-11-29

### Added

- A prompt of kind `answer` has a new `options` key: the questions
  Claude Code asked, each with the options it offered, their descriptions
  and previews, whether the user picked each, and what the user typed and
  their notes, read from the answers Claude Code records apart from the
  text and masked as text is. `--grep` does not search them. Markdown and
  HTML show an answer by its options in place of its text, the picked ones
  marked, and HTML folds each preview. The other prompts, and the answers
  of a version that records none, have it empty. The schema is now 12.
- A new kind of prompt, `plan`, is what the user answered when
  `ExitPlanMode` showed them a plan, with two new keys: `approved`,
  whether they approved it, and `plan`, the plan approved, as the user
  edited it when they did, or turned down, masked as text is and cut by
  `--message-chars`. `--grep` does not search the plan. Markdown and HTML
  show a `plan` in place of its text as a question with the options
  `Approve` and `Reject`, the one the user took marked, and the plan under
  it, which HTML folds.
- A shell command the user typed with `!` is a prompt of the new kind
  `bash`, its text `!` and then the command, where it was left out as a
  line the harness wrote, with a new
  key, `output`: what the command wrote, its standard output and then its
  standard error, read from the line after, masked as text is and cut by
  `--tool-chars`. `--grep` does not search the output. Markdown shows it
  under the command, and HTML folds it there. Such a command counts toward
  `turn`, so the turns after one in a session go up by one. The filter is
  now `strict-v6`.

### Changed

- The kinds `approval` and `typed-answer` are gone: a plan approved is a
  `plan`, and an answer the user typed in their own words is an `answer`,
  whose `options` hold what they typed. A comment on an `AskUserQuestion`
  call turned down is an `answer`, its questions listed with none picked,
  and one on an `ExitPlanMode` call a `plan`; a plan turned down without
  a comment is a `plan` too. `rejection` is left for the comments on the
  other calls.
- Markdown and HTML head the prompts `Prompt`, `Answer`, or `Plan`; a
  `rejection` is headed `Prompt`.

## [0.0.7] - 2026-11-28

### Added

- With `--subagents`, a sub-agent's reply, thinking, call, and result
  have three new keys from the `.meta.json` next to its transcript:
  `subagent_type`, `subagent_description`, masked as text is, and
  `parent_tool_use_id`, the `tool_use_id` of the call that started it, in
  its session or in the sub-agent that started it. Markdown shows the type
  and the description under the sub-agent's heading. The schema is now 9.
- `--lang ja`, or `CCDIG_LANG=ja`, writes in Japanese the headings,
  labels, column names, and notes of a cut that Markdown and `digest` put
  around the records. The default, `en`, writes them as before. JSON and
  JSON Lines take no `--lang`, and leave `CCDIG_LANG` unused.
- `records --format html` writes the records as one page to pass on, with
  each tool call folded under its tool, what it was about, and how it
  ended, sub-agents in the calls that started them, and how many times
  each rule masked something at the top, in the words of `--lang`. It
  runs no script and loads nothing, follows dark mode, and prints with its
  folds open.
- `sessions --format html` and `stats --format html` write the table of
  Markdown as one page, with the same top as the records' page, the
  numbers aligned right, and the times in `<time>` elements.
- Every record of `records` has a new `agent_version` key, the version of
  Claude Code that wrote its line, or empty in older transcripts. The
  schema is now 10.
- Every record of `sessions` has two new keys: `first_prompt`, the first
  selected prompt, masked, on one line and cut to 200 characters, and
  `models`, the models that wrote the responses `usage` adds up, masked
  as the `model` of `records` is, each once in the order it first wrote
  one, without `<synthetic>`. Markdown and HTML show them in
  the table, with `ended_at` and `git_branch`. The schema is now 11.
- Markdown and HTML list under each transcript file's heading the models,
  the permission modes, and the Claude Code versions of the records
  shown, each once in the order it first appears, when `--fields` keeps
  `model`, `permission_mode`, and `agent_version`.
- Markdown and HTML show an `Edit` call's `old_string` and `new_string` as
  one diff, each line taken out marked `-` and each put in marked `+`,
  colored on the page.

### Changed

- The README has four use cases in place of six: sharing a log,
  searching past sessions, reviewing how you use Claude Code, and
  counting usage. Their examples now use `--grep`, `--superseded`,
  `--no-mask`, `--lang`, `--root`, `--on-skip`, and `--format json` too.
- `ccdig --help` shows one example of each use case, under its name.

## [0.0.6] - 2026-11-28

### Added

- Every record of `records` has a new `turn` key, how many prompts of
  kind `text` or `slash` its file has up to it, so a reply tells which
  prompt it answers. Markdown shows it in the heading.
- Answers that the user typed in their own words are prompts of the new
  kind `typed-answer`, apart from the options picked, which stay
  `answer`; `digest` marks them `(typed answer)`.
- `digest` shows under a prompt the first line of the reply before it.
- `--since` and `--until` take a time too, `YYYY-MM-DDTHH:MM[:SS]`, and
  `--until` includes the whole minute or second it names.
- `--fields` works with `--format md`, showing only the parts and the
  columns of the keys it names, where it was an error.
- A record of `sessions` has two new keys: `resume`, the command that
  resumes the session in the directory its transcript starts in, and
  `resume_unavailable`, why it is `null`: `no-cwd`, `cwd-masked`, or
  `cwd-missing` when the directory is gone. Markdown leaves both out. The
  schema is now 8.
- `--type thinking` lists the assistant's thinking blocks that kept their
  text, masked. It is not picked by default. With it, a line of `stats`
  has a new `empty` key, how many thinking blocks kept only their
  signature, which `count` and `chars` leave out.

### Changed

- Markdown headings show the time to the second.
- Markdown shows a string in a call's input that runs over lines, such
  as a plan, in a text block of its own, where it was an escaped line of
  JSON.
- The result of an `ExitPlanMode` call no longer repeats the plan in the
  call's input; a plan the user edited stays.
- A reply that is only `No response requested.`, which Claude Code
  writes for a turn that wants none, is left out. The filter is now
  `strict-v5`.
- `--help` says that your user name and other personal data stay unless
  you add them, as with `--mask user`.
- `digest` folds a paste and its `<pasted_content>` tags into
  `[pasted N chars]`, and leaves out the preview of each option chosen
  from the answers to a question, so the words the user typed fit in its
  limits. `records` keeps both.
- `--mask aws-account` also masks an account ID in brackets in a `PS1` or
  `PROMPT` and after the Japanese word for account, and the profile or
  account name beside it in brackets.

### Fixed

- Masking a text again no longer counts the AWS profiles it masked the
  first time.
- Masking a text again no longer counts a password or token that a
  built-in rule masked the first time, such as `mysql -p***REDACTED***`
  or a URL whose password is the marker.

## [0.0.5] - 2026-11-26

### Added

- A call has a new `result` key, what its result in the same file says:
  `is_error`, `denial`, and `text`, or `null` when there is none. So
  `--type call` no longer leaves out what a tool returned, such as the
  answers to a question, and Markdown shows the result under its call.
- The answers to an `AskUserQuestion` dialog are prompts of kind
  `answer`, a plan approved with `ExitPlanMode` one of kind `approval`,
  and a plan turned down without a comment one of kind `rejection`, so
  `--type prompt`, `sessions`, and `digest` hold every answer the user
  gave.
- `sessions --type` picks the types of record `--grep` and `--igrep`
  search and count, `prompt,reply` by default, and `sessions --subagents`
  counts the matches in a session's sub-agents toward the session.
- `--tool-chars` and `--message-chars` take a range such as `2001-4000`,
  and a cut names the range that comes next, so a long text can be read
  part by part.
- Markdown starts with how many records, sessions, or groups it lists,
  by type, so an empty list reads `- Records: 0`, and the sessions table
  has a `Session` and a `Cwd` column.
- Markdown indents a tool's output that is a JSON object or array, with
  its escapes such as `\u65e5` decoded.
- `records --help` and `sessions --help` show examples of `--around`,
  `--context`, `--tool-chars`, `--type`, and `--subagents`.
- `records --touched` and `stats --touched` keep the edits and writes of
  a file, or of a file under a directory, and the Bash commands that name
  it, matched part by part between the slashes, so the sessions that
  changed a file can be found without a regular expression.
- `stats --by denial` and `stats --by status` group the tool results by
  why the call did not run and by `ok` or `error`.
- `records`, `stats`, and `digest` take `--kind`, which keeps the prompts
  of a kind such as `rejection`, or with a leading `!`, leaves them out,
  and `--superseded true` or `false`, which keeps the prompts typed again
  in place of others, or the others.
- The README starts with use cases: sharing a log, searching past
  sessions, finding the sessions that changed a file, reviewing the calls
  that went wrong and how you ask, and counting usage.

### Changed

- `--max-tool-chars` is now `--tool-chars`, and `--max-message-chars`
  `--message-chars`; the old names fail with a line that names the new
  ones.
- A cut ends with the range that comes next, as in
  `… (12 more characters, next: 9-16)`.
- The JSON schema is 6: calls have `result`, a prompt's `kind` can be
  `answer` or `approval`, and a `stats` record can have `denial` and
  `status`.
- `--kind` is a flag of `records`, `stats`, and `digest` now, where it
  was only an error pointing to `--type`; a value that is not a kind of
  prompt, such as `--kind call`, fails with that pointer, and `--kind`
  elsewhere says which commands take it.
- `stats --by denial` and `--by status` need `--type result`, or a flag
  that picks the results.
- The filter is `strict-v4`: a tool result that answers an
  `AskUserQuestion` or `ExitPlanMode` call is kept as a prompt, so
  `prompt_count` and the digest count it.

## [0.0.4] - 2026-11-25

### Added

- `stats` groups the records `records` would list by the keys `--by`
  names, such as `session`, `tool`, or `week`, and writes how many there
  are, how many characters of text they have, how many sessions they are
  in, their first and last times, and their tokens, each response once.
  `--min-count`, `--sort`, and `--limit` pick and order the groups.
- A comment the user typed when they turned a tool call down, such as a
  plan they sent back with `ExitPlanMode`, is a prompt of kind
  `rejection`, so the prompts show every condition the user added.
- A result has a new `denial` key, Claude Code's name for why the call did
  not run, such as `user-rejected` or `permission-rule`, and
  `records --denial` keeps the results by it, or with a leading `!`,
  leaves them out.
- A prompt has a new `superseded` key, `true` when the user sent another
  prompt in its place: one that follows the same line, as after Esc or an
  interrupted reply.
- Every record has a new `session_title_then` key, the title the session
  had when the line was written.

### Changed

- `--mask` and `--mask-values` mask `skill` too, as they do `tool` and
  `model`. `--skill` still matches the name before masking.
- `records` with none of `--type`, `--tool`, `--status`, `--denial`, and
  `--skill` lists prompts and replies, no longer tool calls: give
  `--type prompt,reply,call` for the old output. Those four still pick the
  kinds they apply to. Without them, `--grep` and `--igrep` no longer
  search a call's input, `--max-tool-chars` cuts nothing, `--around` shows
  no calls around a match, and `--subagents` lists only the sub-agents'
  replies.
- The JSON schema is 5: records have `session_title_then`, prompts
  `superseded`, results `denial`, and a prompt's `kind` can be
  `rejection`.
- The filter is `strict-v3`: a tool result's line that carries the
  user's comment on a turned-down call is kept as a prompt.
- `--session` opens only the transcripts named after a session it picks,
  and their sub-agents', so reading one session no longer reads every
  transcript. A line is kept only when both its transcript's name and its
  `sessionId` start with a value.
- A comment on a turned-down call counts as a prompt in `sessions`
  (`prompt_count`, `started_at`) and in `digest`, where it is marked
  `(rejection)`; `records --format md` heads it `Rejection`.

### Fixed

- A call's `input` keeps the keys of the `tool_use` block that the line's
  `wireToolInputs` leaves out, so `ExitPlanMode` shows its `plan` instead
  of `{}`.

## [0.0.3] - 2026-11-24

### Added

- `records --max-message-chars N` cuts the text of each prompt, reply, and
  summary to N characters, in every format.
- `records --fields` and `sessions --fields` write only the keys they
  name in JSON and JSON Lines, or with a leading `!`, leave them out, so
  `--fields '!agent,!session_title,!project,!cwd,!git_branch'` drops the
  keys every record of a session repeats and `sessions --fields '!usage'`
  drops the tokens.
- `sessions --grep` gives each session a new `first_match` key, with a
  `First match` column in Markdown: the first prompt or reply it matched,
  as its type, time, line number, and the line cut to 200 characters, so
  a session can be judged without reading its records.
- `sessions --sort matches` lists the sessions a search matched most
  first; `--limit` then keeps the first N of them.

### Changed

- The JSON schema is 4: a session has `first_match`, and `ended_at`, the
  times' offsets, and `matches` without `--context` mean what follows.
- `records --max-input-chars` is now `--max-tool-chars`. It cuts each
  tool result's output as well as each string in a tool's input, and works
  in JSON and JSON Lines too. The old name fails with a pointer to the new
  one.
- With `--grep` or `--igrep`, `records` in JSON and JSON Lines lists the
  lines that matched in `matches` without `--context`, so a record with
  `matched` true says where it matched. Markdown still prints each record
  whole unless `--context` is given.
- A session's `ended_at` is the time of its last prompt, reply, tool call,
  or tool result in the range, not of its last prompt, so a session with
  one prompt no longer ends when it started.
- JSON and JSON Lines write `timestamp`, `started_at`, `ended_at`, and
  `mtime` with the offset of the zone `--tz` names, as Markdown shows
  them, so the times read in the zone the days were cut in.
- The help and the README say that `records` and `sessions` write JSON
  Lines by default, on a terminal and in a pipe alike, and that
  `--format md` gives Markdown to read. The help of `--grep` points at
  `--around` and `--context`, which list what is around a match.

## [0.0.2] - 2026-11-24

### Added

- `records --context N` lists the lines `--grep` or `--igrep` matched in
  each record, with N lines before and after each, in a new `matches` key,
  and Markdown prints those lines in place of the whole text. A tool
  call's input is split into lines string by string, as in
  `input.content`.
- `records --around N` also lists the N records before and after each
  record `--grep` matched, such as the prompt a matched reply answered,
  with a new `matched` key false, and `(context)` in Markdown. `--limit`
  then counts the matches.
- `sessions --grep` and `--igrep` read the replies too, and a new
  `match_count` key, with a `Matches` column in Markdown, says how many
  prompts and replies matched in each session.
- `--session current` keeps the session Claude Code runs ccdig in, read
  from `CLAUDE_CODE_SESSION_ID`, and `--session '!current'` leaves it out,
  so a search no longer lists the session doing it.
- The help of `ccdig` shows examples of a search and says which flags
  `ccdig records --help` lists, and the help of `records` says to narrow
  a search with `--type` and `--limit`.
- `--kind`, the name of a prompt's key for how it was typed, fails with a
  pointer to `--type`, which picks the record types.

### Changed

- The JSON schema is 3: every record ends with `matched` and `matches`,
  and a session has `match_count`.
- With `--grep` or `--igrep`, a `sessions` record now counts and spans
  every prompt the other filters keep, not only those that matched, and
  a session whose replies alone match is listed too. Its `usage` is what
  it has without `--grep`: a resumed copy no longer counts the tokens of
  the responses it copied from a session the search skips.
- In Markdown, a sub-agent's record names the sub-agent at the end of its
  own heading, not only once under the heading of its file, so a reader
  can tell it from the session's own records.
- The help of `--subagents` and the README say that sub-agent transcripts
  are left out by default and that the instruction a sub-agent was given
  is not listed.
- Building from source needs Rust 1.100.0 or later.

### Fixed

- A secret used as a key of a tool's input, such as a token, is now
  masked by the built-in rules. Only the masks asked for applied to the
  keys, so it was printed as typed, in `input` and in what `--context`
  lists.
- A Japanese name for a credential, such as the word for password, now has
  its value masked when it follows a value or an ASCII word directly, as in
  `token=...` or `ID：user1` followed by the name and a colon. Its value was
  left as it was.

## [0.0.1] - 2026-11-21

### Added

- Each release has a prebuilt binary for macOS on Apple silicon,
  `ccdig-aarch64-apple-darwin.tar.gz`, with its SHA-256 checksum.
- `--mask email`, `--mask ip`, and `--mask user` mask email addresses, IP
  addresses, and the user name from `$HOME`; `--mask aws-account` and
  `--mask aws-profile` mask AWS account IDs and profile names in context,
  and `--mask git-user` the `user.name` and `user.email` of git config;
  `--mask-values` masks the values in a JSON object of labels to lists of
  values, each as its label and a number, such as `［repo1］`, so that
  records stay apart by repository or person while the names are hidden.
  They are off by default and
  cover the fields that are not text, such as `project`, `git_branch`,
  `tool`, and the keys of a tool's input.
- `--mask-report text|json` writes on stderr how many times each masking
  rule masked something in the records printed, without the values, so
  the masking can be checked before the output is shared.
- Tool calls and results carry the untruncated tool input that Claude
  Code stores in `wireToolInputs`, instead of the shortened copy in the
  `tool_use` block.
- Masking of `Authorization` header credentials, `Bearer` tokens, `mysql`
  `-p` passwords, SendGrid keys, Google OAuth tokens and client secrets,
  Stripe webhook secrets, values assigned to credential-like names such as
  `password=`, `--api-token=`, `PGPASSWORD=`, or `client_secret:` (also
  inside escaped JSON), and strings under such keys in a tool's input.
- `ccdig records`: the prompts a person typed, the assistant's text
  blocks, tool calls with their input as JSON, and tool results with the
  tool and input of the call they answer, as JSON Lines, JSON, or
  Markdown. `--type prompt,reply,call,result` picks the kinds, by default
  `prompt,reply,call`, and they are listed in the order they were
  written, each with a `type` key. Harness traffic is dropped by the
  `strict-v2` rules, and slash command expansions are folded back into
  `/command args`. `--type summary` lists the summaries Claude Code
  writes when it compacts the context.
- A prompt carries the `permission_mode` Claude Code recorded on its line,
  such as `plan` or `auto`, or an empty one when the line has none.
- Replies and tool calls carry the `usage` tokens of their response, on
  the first record of each response, and `sessions` records their sum.
- `ccdig sessions`: sessions with at least one selected prompt.
- `ccdig digest`: a size-capped Markdown digest of the prompts for LLM
  input.
- `ccdig records --format md --max-input-chars N` cuts each string in a
  tool call's input to N characters; JSON and JSON Lines are not cut.
- `ccdig version`, and the help when no command is given.
  `ccdig version --format json` prints the version with the `schema` and
  `filter` of the output, so a script can check them before it reads it.
- `--format json` wraps the records with `schema` 2, the `filter`, the
  `ccdig` version, and a `run` object holding `--since`, `--until`, `--tz`,
  the `--mask` names, the `--mask-values` labels, and `--no-mask`.
- Filters for every command: `--since` and `--until` in the system time
  zone or one given with `--tz`, `--project`, `--grep` or `--igrep`
  (ignoring case; both matched after masking), `--session` (ID prefix),
  `--branch`, and `--limit`. For `records`: `--skill` and `--subagents`
  for replies, calls, and results, `--tool` for calls and results, and
  `--status error|ok` for results. These narrow only the kinds they apply
  to and need one of them in `--type`; without `--type`, `records` lists
  only those kinds. `--grep`, `--igrep`, and the flags that take a name
  are repeatable, and a value with a leading `!` leaves out what matches
  it.
- `CCDIG_ROOT`, `CCDIG_MASK`, and `CCDIG_MASK_VALUES` set the defaults of
  `--root`, `--mask`, and `--mask-values`.
- Without `--root` or `CCDIG_ROOT`, the root is
  `$CLAUDE_CONFIG_DIR/projects` when Claude Code's `CLAUDE_CONFIG_DIR` is
  set, so a moved config directory is read instead of a stale
  `~/.claude`.
- Help lists the flags under Records, Filters, Input, Masking, and
  Output, with the values `--type`, `--status`, `--format`, and `--mask`
  take.
- Masking on by default (`--no-mask` to turn it off) of AWS credentials,
  GitHub, GitLab, npm, Anthropic, OpenAI, Google, Stripe, and Slack tokens,
  Slack webhooks, JWTs, URL passwords, and PEM / PGP private keys, in
  prompts, replies, tool inputs, tool results, and session titles.
- Entries copied into resumed sessions are listed once, in the original.
- Unreadable files and undecodable, timestamp-less, or over-64-MiB lines
  are reported on stderr while the rest of the output is still written.
  `--on-skip fail` (or `CCDIG_ON_SKIP=fail`) then ends the run with status
  1, after the output.
  Symlinks and other non-regular files under `--root` are not read.
- Markdown and digest output neutralize terminal control characters, bidi
  overrides, and Markdown or HTML in transcript fields.

### Fixed

- With `--subagents`, a sub-agent's records carry the title of their
  session instead of an empty `session_title`, unless the session's own
  transcript was last written before `--since`.
- Slack workflow and trigger webhook URLs longer than 56 characters are
  masked to the end.

[Unreleased]: https://github.com/tsukuboshi/ccdig/compare/v0.1.6...HEAD
[0.1.6]: https://github.com/tsukuboshi/ccdig/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/tsukuboshi/ccdig/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/tsukuboshi/ccdig/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/tsukuboshi/ccdig/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/tsukuboshi/ccdig/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/tsukuboshi/ccdig/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/tsukuboshi/ccdig/compare/v0.0.9...v0.1.0
[0.0.9]: https://github.com/tsukuboshi/ccdig/compare/v0.0.8...v0.0.9
[0.0.8]: https://github.com/tsukuboshi/ccdig/compare/v0.0.7...v0.0.8
[0.0.7]: https://github.com/tsukuboshi/ccdig/compare/v0.0.6...v0.0.7
[0.0.6]: https://github.com/tsukuboshi/ccdig/compare/v0.0.5...v0.0.6
[0.0.5]: https://github.com/tsukuboshi/ccdig/compare/v0.0.4...v0.0.5
[0.0.4]: https://github.com/tsukuboshi/ccdig/compare/v0.0.3...v0.0.4
[0.0.3]: https://github.com/tsukuboshi/ccdig/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/tsukuboshi/ccdig/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/tsukuboshi/ccdig/releases/tag/v0.0.1
