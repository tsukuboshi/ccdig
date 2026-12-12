# ccdig

[![CI](https://github.com/tsukuboshi/ccdig/actions/workflows/ci.yml/badge.svg)](https://github.com/tsukuboshi/ccdig/actions/workflows/ci.yml)

Pull the logs you need out of your Claude Code session transcripts,
formatted and masked: to read a session back, to search past sessions,
to pass them to an LLM or to people, or to count them and look back on
how you work. Combine filters for time, project, session, branch, text,
record type, tool, outcome, and skill to narrow the history down to the
part that matters, and count the records and tokens with `stats`. `records`, `sessions`, and `stats` write
JSON Lines to process by default, on a terminal and in a pipe alike; give
`--format md` for Markdown to read, or `--format html` for one page to
pass on. Common secrets are masked by default,
and email addresses, IP addresses, your user name, and values you list
can be masked too.

[日本語](README.ja.md)

## Install

Each [release](https://github.com/tsukuboshi/ccdig/releases) has a
prebuilt binary for macOS on Apple silicon. Install it with Homebrew from
the [tsukuboshi/tap](https://github.com/tsukuboshi/homebrew-tap) tap, and
`brew upgrade ccdig` installs a newer release later:

```sh
brew install tsukuboshi/tap/ccdig
```

Without Homebrew, this puts the latest one in `~/.local/bin`, after
checking it against the SHA-256 the release lists:

```sh
curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh | bash
```

To install another release, pass its tag; to put `ccdig` in another
directory, set `CCDIG_INSTALL_DIR`. When the directory is not on your
`PATH`, the script says how to add it, and it edits no shell
configuration. It downloads with `curl`, so macOS does not quarantine the
binary, which is not notarized; download the release from a browser and
macOS will.

```sh
curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh |
  CCDIG_INSTALL_DIR=~/bin bash -s -- v0.1.2
```

## Use cases

### Read a session

Read what was asked and what it came to without opening the transcript.
`--kind text` keeps only the words the user typed, leaving out every
other kind, such as plans, answers to a dialog, and slash commands, and
`--superseded false` folds a prompt sent again into the last one sent. `--final true` keeps the last
reply of each turn, what the turn came to, and `--turn` the turns
numbered as the headings of Markdown and HTML show them. A text cut by
`--message-chars` can be read on with a range of characters.

```sh
# Only what the user typed in a session, 300 characters a prompt, keeping
# only the last of a prompt sent again
ccdig records --session 1a2b --type prompt --kind text --superseded false --message-chars 300

# How a session went: its prompts and the last reply of each turn
ccdig records --session 1a2b --type prompt,reply --final true --format md

# What turns 76 and 95 came to, alone
ccdig records --session 1a2b --turn 76,95 --type reply --final true --format md

# A session's replies, each cut to 1500 characters; Markdown writes
# none of the repeated keys in each record, so it needs no --fields
ccdig records --session 1a2b --type reply --message-chars 1500 --format md

# Read on where the cut left off
ccdig records --session 1a2b --turn 76 --type reply --message-chars 1501-3000 --format md

# Pick up another session: what was asked, the last of a prompt sent
# again, and what each turn came to
ccdig records --session 1a2b --type prompt,reply --final true --superseded false --format md

# The flags given every time, kept in a shell function: ccread --session 1a2b
ccread() { ccdig records --type reply --message-chars 1500 --format md "$@"; }
```

### Search past sessions

Run ccdig from inside Claude Code, and it finds what was decided or tried
in the other sessions; `current` leaves out the session that is running,
and leaving out the keys every session repeats and cutting the texts
keeps the tokens of reading the results down. `--igrep` ignores case,
`--grep` does not, and a pattern with a leading `!` leaves out the
records it matches.
Find the sessions that matched most with `sessions` first, then read
around each match with `records --around-records` to follow the prompts and
replies of the time as they went. `--started-since` and
`--started-until` list the sessions started in a week by their first
prompts, and `--project .` keeps those of the current directory.

Search the edits and writes by path, and it finds the sessions that
changed a file and when, to check later which request a change came from.

```sh
# The sessions whose prompts mention "deploy" most, with the line each
# first matched; a session that only quoted it in a reply comes later
ccdig sessions --session '!current' --igrep deploy --sort prompt-matches \
  --fields '!usage' --limit 10

# A narrow table of the sessions that mention "deploy": the columns
# --fields names, without the project and the directory each repeats
ccdig sessions --igrep deploy --fields session,match_counts,first_match,session_titles \
  --format md

# The sessions of a repository that moved, as from ~/work/blog to
# ~/src/blog, in both places, by the part of the directory name they share
ccdig sessions --project blog --format md

# The sessions that mention both "deploy" and "rollback", each in any record
ccdig sessions --igrep deploy --igrep rollback --grep-mode all --format md

# The sessions that mention "box" as a word, not "inbox" or "sandbox"
ccdig sessions --igrep '\bbox\b' --format md

# The sessions of the current directory started in a week, with the pastes
# in their first prompts kept as written
ccdig sessions --project . --started-since 2026-10-05 --started-until 2026-10-11 \
  --keep-pastes --format md

# In the session found, the records that matched and 2 before and after
ccdig records --session b799 --igrep deploy --around-records 2 --format md

# The turns where the final replies mention "deploy", and 1 turn before and after
ccdig records --session b799 --type prompt,reply --final true --igrep deploy \
  --around-turns 1 --format md

# Of a long reply, only the lines that matched and 1 line around each
ccdig records --type reply --igrep deploy --around-lines 1 --format md

# The other sessions' prompts, replies, and tool calls on deploying,
# but not those that mention WIP in capitals, 20 at most
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --grep '!WIP' --format md --limit 20

# The same search in JSON Lines, without repeated keys, texts and tool I/O
# cut short
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --message-chars 500 --tool-chars 200 \
  --fields '!agent,!session_title,!project,!cwd,!branch'

# A session as its prompts and final replies, up to 20000 characters of
# text, saying on stderr how many records did not fit
ccdig records --session b799 --type prompt,reply --final true --max-chars 20000

# The calls that changed src/main.rs, with the session, time, and tool
ccdig records --touched src/main.rs --fields session,timestamp,tool

# The sessions that edited or wrote src/cli, leaving out the Bash commands
# that only name it
ccdig sessions --touched src/cli --touched-tool Edit,Write --format md
```

### Hand context to an LLM

`digest` writes the prompts of the sessions selected as Markdown capped
in size, so an LLM can be given what past sessions asked for without
their whole logs: to start a new session where another left off, or to
draft a weekly report from the week's prompts, leaving out the prompts
the user sent another in place of, as `--superseded false` does by
default for `digest`. For
what the sessions came to, give the last reply of each turn, cut short.

```sh
# What a session asked for, at most 4000 characters, to start a new session
# where it left off
ccdig digest --session 1a2b --max-session-chars 4000

# A week's prompts for a weekly report, keeping only the last of a prompt
# sent again, 300 characters a prompt, 2000 a session
ccdig digest --since 2026-10-05 --until 2026-10-11 \
  --message-chars 300 --max-session-chars 2000

# What the other sessions of the current directory came to, 800 characters
# a reply, for Claude to read before it starts
ccdig records --project . --session '!current' --type reply --final true \
  --message-chars 800 --format md
```

### Share a log with people

A session can go out as Markdown in the order it was written, with
secrets masked by default. List the names of customers and repositories
in a file, and they read as labels such as `［repo1］`, while
`--mask-report` writes what was masked, and how many times, on stderr, so
a log can be checked and shown outside the team as it is. `--no-mask`
prints the log as it was written, and `--reveal-masked` each value
masked, to compare on your own terminal with what masking hid; never
pass either on, nor run them inside Claude Code, whose transcript would
keep them. A PR can be given a digest of the prompts on its branch as
the story of the work, and someone in another time zone the times in
theirs with `--tz`.

`records --format html` writes the same records as one page, with each
tool call folded under its tool, what it was about, and how it ended. The
page runs no script and loads nothing, so it can be attached to a PR as
the story of the work, handed to a customer as a record of what the agent
ran and changed, printed to a PDF for a report, or shared as an example of
a session that went well. Before it goes to a customer, keep the turns to
share with `--turn`, leave out the results of the calls with
`--fields '!result'` and the previews of a question with `--no-preview`,
and let `--forbid` stop the run when a name listed in a file is left.
`--lang ja` writes its headings and labels in Japanese. See [HTML](#html)
for what it shows and what to check before it goes out.

```sh
# One session, also masking emails, IPs, the user name, and a file's values
ccdig records --session 1a2b --format md --mask email,ip,user \
  --mask-values @secrets.json --mask-report text

# The same session unmasked, to check the masks on your own machine;
# never pass this output on
ccdig records --session 1a2b --format md --no-mask

# Each value the masks hid, the git email too, on stderr alone; run it on
# your own terminal, not inside Claude Code, and never pass it on
ccdig records --session 1a2b --mask git-email --reveal-masked > /dev/null

# The prompts on the branch feature/login, as a digest to attach to a PR
ccdig digest --branch feature/login

# A log for a teammate on the US west coast, in their local time
ccdig records --session 1a2b --format md --tz America/Los_Angeles

# For a customer: turns 1 to 3 and 7, the calls without their results or the
# previews of a question, stopped before writing if a name listed in a file
# is left in the page
ccdig records --session 1a2b --turn 1-3,7 --type prompt,reply,call --fields '!result' \
  --no-preview --forbid @do-not-share.txt --format html --mask-report text > session.html

# For a customer: the shell commands the agent ran, each input and output
# cut to 2000 characters, with the headings and labels in Japanese
ccdig records --session 1a2b --tool Bash --tool-chars 2000 --lang ja \
  --format html --mask-report text > commands.html
```

### Count usage

Count the records, sessions, and tokens per project, month, or skill, to
see how much AI each project used or which skills are used most.
`--time-format unix` writes the times as seconds, which jq can subtract,
as for how long each session ran.
`--root` counts the transcripts kept elsewhere, such as a copy from
another machine. For a script, `--format json` writes the range and the
masks of the run with the counts, and `--on-skip fail` ends with status
4 when a line cannot be read, so a gap does not pass for a quiet month;
write to a new file and move it over the old one only when ccdig
succeeds, as a redirect empties the old one first.

```sh
# Records and tokens per project and month
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31

# The project of the current directory, month by month
ccdig stats --project . --by month

# Output tokens per skill, most first
ccdig stats --by skill --type reply,call --since 2026-10-01 --sort output-tokens

# How many minutes each session of a month ran, from the times as seconds
ccdig sessions --since 2026-10-01 --until 2026-10-31 --time-format unix \
  --fields session_titles,started_at,ended_at |
  jq '{title: .session_titles[-1], minutes: ((.ended_at - .started_at) / 60 | floor)}'

# A month's counts from a copy of the transcripts, as JSON for a script
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31 \
  --root ~/backup/claude/projects --format json --on-skip fail > usage.json.new &&
  mv usage.json.new usage.json
```

### Review how you use Claude Code

Count the calls a permission rule stopped and those you turned down, per
tool, and the Bash commands run most by the head of their command, as
`git diff`, as material for tuning the allow and deny lists of
`settings.json`. The failed calls can be read with the sub-agents', so a
command that keeps failing stands out, and narrowed to a skill, they show
where in its steps the skill fails. `--by subagent_type` counts the
sub-agents of each kind, such as `Explore`.

A session where plans were turned down or asked for again and again is a
sign that the first prompt left conditions out. Each answer to a plan is
kept as a prompt whose `kind` is `plan`, with the comment typed when
turning one down, so the conditions added later can be read as they were
typed.

```sh
# The calls a permission rule stopped, per tool
ccdig stats --denial permission-rule --by tool --since 2026-10-05 --until 2026-10-11

# The Bash commands run most, by their head, as candidates for permissions.allow
ccdig stats --by command --type call --tool Bash --since 2026-10-05 --until 2026-10-11

# The calls you turned down
ccdig records --denial user-rejected --format md

# Failed Bash calls, with the sub-agents'
ccdig records --type result --tool Bash --status error --subagents --format md

# The calls that failed while the skill weekly-report ran
ccdig records --type result --skill weekly-report --status error --format md

# Records and tokens per kind of sub-agent
ccdig stats --by subagent_type --subagents --since 2026-10-01

# The sessions that asked to approve a plan twice or more
ccdig stats --by session --type call --tool ExitPlanMode --min-count 2

# The plans turned down, with the comments typed
ccdig records --kind plan --fields session_title,approved,text | jq 'select(.approved | not)'
```

## Commands

| Command | Lists | Own options |
| --- | --- | --- |
| `records` | One record per prompt, reply, tool call, tool result, summary, or thinking block, of the types `--type` picks, in the order they were written | `--type`, `--tool`, `--touched`, `--status`, `--denial`, `--skill`, `--kind`, `--superseded`, `--final`, `--subagents`, `--turn`, `--around-records`, `--around-turns`, `--around-lines`, `--format`, `--fields`, `--time-format`, `--max-chars`, `--message-chars`, `--tool-chars`, `--no-preview` |
| `sessions` | One record per session with a selected prompt | `--type`, `--subagents`, `--touched`, `--touched-tool`, `--started-since`, `--started-until`, `--format`, `--fields`, `--time-format`, `--sort`, `--keep-pastes` |
| `stats` | One record per group of the records `records` would list, by the keys `--by` names | `--by`, `--min-count`, `--type`, `--tool`, `--touched`, `--status`, `--denial`, `--skill`, `--kind`, `--superseded`, `--final`, `--turn`, `--subagents`, `--format`, `--fields`, `--time-format`, `--sort` |
| `digest` | A size-capped Markdown digest of the prompts | `--kind`, `--superseded`, `--message-chars`, `--max-session-chars` |
| `version` | The installed version | `--format` |

Every command also takes the options under Shared options.

### records

`--type` picks the types of record, comma-separated or repeated, and
defaults to `prompt,reply`:

| Type | Record |
| --- | --- |
| `prompt` | A prompt a person typed: text, a slash command, a command typed with `!`, an answer to a dialog, or a plan approved or rejected. `--kind` narrows them in `records`, `stats`, and `digest` |
| `reply` | A text block of the assistant |
| `call` | A tool call, with what its result says |
| `result` | A tool result, with the call's tool and input |
| `summary` | The summary Claude Code writes when it compacts the context |
| `thinking` | A thinking block of the assistant that kept its text |

`thinking` lists the assistant's thinking blocks, masked as the other
types are. Claude Code keeps only the signature of many of them, with no
text; those are never listed, and `stats` counts them in `empty_thinking_count`. A
pattern that does not start with `!` never matches one, as it has no
text.

When `--grep` or `--igrep` searches without `--type` or an option that
picks the types, such as `--tool` or `--kind`, a line on stderr after the
output says how many tool calls match too, as in
`ccdig: 2 tool calls also match; list them with --type prompt,reply,call`.
Counting them takes about as long as listing them would; give `--type`
to skip it. The line leaves the exit status as it is, under
`--on-skip fail` too, and tool results are not counted.

Nine options apply to some types only:

| Flag | Applies to | Keeps |
| --- | --- | --- |
| `--tool` | `call`, `result` | Calls to this tool and their results |
| `--touched` | `call`, `result` | Edits and writes of this file, or of a file under this directory, and Bash commands that name it |
| `--status` | `result` | Results with this status: `error` or `ok` |
| `--denial` | `result` | Results of calls that did not run for this reason, such as `user-rejected` |
| `--skill` | `reply`, `thinking`, `call`, `result` | Records written while the skill ran |
| `--kind` | `prompt` | Prompts typed this way: `text`, words the user typed; `slash`, a slash command such as `/review`; `bash`, a command typed with `!`; `rejection`, a tool call turned down, as in `The user doesn't want to proceed with this tool use.`; `answer`, the answers to an `AskUserQuestion` dialog; or `plan`, a plan approved, as in `User has approved your plan.`, or rejected |
| `--superseded` | `prompt` | With `true`, the prompts the user sent another in place of, with `false`, the others, which folds a prompt sent again into the last one sent, and with `any`, the default, both |
| `--final` | `reply` | With `true`, the last reply of each turn, and with `false`, the replies before it; `records` and `stats` only |
| `--subagents` | `reply`, `thinking`, `call`, `result` | Sub-agent transcripts too |

- `--tool`, `--touched`, `--denial`, `--skill`, and `--kind` are
  repeatable and take a leading `!`, as the shared filters do, and
  `--tool`, `--denial`, `--skill`, and `--kind` take a comma-separated
  list too, as in `--kind text,slash`, as `--status`, `--type`, and
  `--branch` do.
  `--touched` takes a path, which can hold a comma, so it is only
  repeated. `--final` takes `true` or `false`, and `--superseded` `any`
  too.
- `--tool`, `--touched`, `--status`, `--denial`, `--skill`, `--kind`,
  `--superseded`, and `--final` narrow only the types that have what
  they test and let the other types through, so
  `ccdig records --type prompt,reply,call --skill tdd` keeps every prompt
  along with the replies and calls written while `tdd` ran.
- Without `--type`, `records` lists only the types that every one of
  `--tool`, `--status`, `--denial`, `--skill`, `--kind`, and
  `--superseded` given applies to:
  `ccdig records --tool Bash` prints the `Bash` calls and their results.
  `--touched` lists the calls alone, as each result would list its call
  again, and `--kind` and `--superseded` list the prompts. When the flags
  given share no type, it lists every type one of them applies to, so
  `ccdig records --kind text --tool Bash` lists the prompts and the `Bash`
  calls and results.
- Each of the nine needs a `--type` it applies to, or the command fails.
  `--kind` takes only the kinds of prompt above, so `--kind call` fails with a
  pointer to `--type`.
- A search with no `--type` and none of the flags above but
  `--subagents` reads prompts and replies only: give
  `--type prompt,reply,call` to read the tool calls too. A call's input
  can be long, so keep the output small with `--limit`, or cut the texts
  with `--message-chars` and `--tool-chars` and leave keys out
  with `--fields`.
- An answer to a question holds the preview of each option chosen, as an
  ASCII drawing or a table, after `selected preview:`, which can make up
  half of the prompts. `--no-preview` leaves the previews out of the
  `text` of the answers and of their `questions`, and out of the `input`
  and the result of the `AskUserQuestion` calls, keeping the labels and
  the notes, as `digest` always does.
- A call carries its result, so `--type call` does not leave out what a
  tool returned, such as the answers to a question; `--type result` lists
  the results on their own. A call whose file has no result for it, as
  when it was interrupted, has a `null` result. When the output holds
  calls with their results, stderr says how many, and so does the count
  line of Markdown and HTML; leave the results out with
  `--fields '!result'`, as before sharing the output.
- Sub-agent transcripts are left out unless `--subagents` is given. The
  instruction a sub-agent was given is not a prompt a person typed, so it
  is never listed; its replies, calls, and results are, of the types
  `--type` picks. `--subagents` alone lists their replies: give
  `--type prompt,reply,call` to read their calls too.
- `--touched` reads the `file_path` of `Edit`, `MultiEdit`, and `Write`,
  the `notebook_path` of `NotebookEdit`, and each word of a `Bash`
  command, split at spaces, quotes, and characters such as `;`, `>`, `=`,
  `,`, and `:`. A value matches a path whose parts, between the slashes or
  backslashes, hold its parts in a row, so `src/cli` matches
  `/repo/src/cli/args.rs` but not `/repo/src/client.rs`, and a value that
  starts with `/` matches from the root. A value with a leading `!` leaves
  a path out of the calls that change one, so a read is never kept, and a
  value with no part but `/` and `.` is an error. A command is matched as written, so a relative path in it
  matches only a relative value, and a command that only reads a file,
  such as `cat`, matches too: leave such commands out with
  `--tool '!Bash'`. The paths are matched before masking, as
  `--project` is.
- `--superseded` is known only once a transcript is read to the end, so
  it cannot be used with `--around-records` above 0.
- `--around-records N` also lists the N records before and after each record
  `--grep` or `--igrep` matched, such as the prompt a matched reply
  answered: records of the types `--type` picks that pass every other
  filter, from the same file. They have `matched` false, and in Markdown
  `(context)` after their type. A record a `!` pattern leaves out is not
  listed as context either. It needs a pattern without a leading `!`.
- `--around-turns N` also lists the records of each turn with a record
  `--grep` or `--igrep` matched, and of the N turns before and after it,
  as `--around-records` does with records. The turns are those of the
  matches `--final` and `--superseded` keep, and `--turn` still applies.
  A sub-agent's records are all of turn 0, so a match there lists its
  whole transcript. It cannot go with `--around-records`.
- `--around-lines N` lists the lines `--grep` or `--igrep` matched in
  each record, with N lines before and after each, in `matches`. Markdown
  and HTML print those lines in place of the whole text: Markdown names
  what matched after the line numbers, and HTML marks it. Without it,
  JSON and JSON Lines list the matched lines alone.

Four options pick turns, or list what is around a match:

| Flag | Does |
| --- | --- |
| `--turn N\|FROM-TO` | Keeps the records of these turns, numbered in each transcript file as the headings of Markdown and HTML show them, comma-separated or repeated; `0` keeps the records before the first prompt and a sub-agent's, and a leading `!` leaves turns out. See `turn` under Record keys |
| `--around-records N` | Also lists the N records before and after each record `--grep` or `--igrep` matched, with `matched` false |
| `--around-turns N` | Also lists the records of each turn with a record `--grep` or `--igrep` matched, and of the N turns before and after it, with `matched` false |
| `--around-lines N` | Lists the lines `--grep` or `--igrep` matched in each record, with N lines before and after each, in `matches` |

Five options shape the output:

| Flag | Does |
| --- | --- |
| `--format` | `jsonl` (default) writes one JSON object per line, `json` one document, `md` Markdown to read, and `html` one page to pass on |
| `--max-chars N` | Lists the records only while their texts add up to at most N characters, counted as `stats` counts `chars` after `--message-chars` and `--tool-chars`, with the result a call carries. The record that would go over and those after it are left out, all of them when the first goes over or only context fits, and a line on stderr, and at the end of Markdown and HTML, says how many |
| `--message-chars N` | Keeps the first N characters of the text of each prompt, reply, and summary, followed by `… (M more characters, next: N+1-2N)`. `--message-chars FROM-TO` keeps the characters from FROM to TO, counted from 1 as `cut -c` counts, after `(K characters before) …`, so the range a cut names reads on where it left off |
| `--tool-chars N` | Does the same to each string in a tool's input, and to each tool result's output, the one a call carries too, so a `Write` of a whole file does not fill the output. It also takes `FROM-TO`, which leaves whole a string of an input no longer than TO - FROM + 1 characters, one the cut of that many left whole, such as a file's path |
| `--no-preview` | Leaves the preview of each option chosen out of the answers to a question and of the `AskUserQuestion` calls and their results, keeping the labels and the notes |

### sessions

One record per session that has a selected prompt: the filters apply to
the prompts. `--format` takes `jsonl` (default), `json`, `md`, or `html`.

| Flag | Does |
| --- | --- |
| `--type` | Picks the types of record `--grep` and `--igrep` search and count in `match_counts`, as `records --type` takes them; `prompt,reply` by default |
| `--subagents` | Counts the matches, the calls `--touched` tests, and the `commits` of each session's sub-agent transcripts toward the session |
| `--touched PATH` | Keeps the sessions with a call that edited or wrote this file, or a file under this directory, or a Bash command that names it; with a leading `!`, those with no such call |
| `--touched-tool NAME` | Counts only the calls of this tool for `--touched`, comma-separated or repeated, or with a leading `!`, leaves its calls out |
| `--started-since`, `--started-until` | Keep the sessions whose first prompt, whatever the filters select, falls between them |
| `--sort SORT` | `time` (default), newest first, or `prompt-matches`, `reply-matches`, or `total-matches`, the most matches first |
| `--keep-pastes` | Keeps the pastes of `first_prompt` as Claude Code wrote them |

- `--grep` and `--igrep` pick the sessions whose prompts or replies they
  match, and `match_counts` says how many records of each type searched
  matched in each, 0 included, as in `{"prompt": 4, "reply": 8}`, so
  the session that mentions a word most can be read first. `--type` picks
  other types of record to search, as `records --type` does, such as
  `--type prompt,reply,call,result`, and `--subagents` adds the matches in
  the replies, calls, and results of each session's sub-agent
  transcripts to the session; the instruction a sub-agent was given is
  not a prompt, so it is not searched. Both need a pattern that does not
  start with `!`. Given more than once, the patterns pick the sessions
  that match one of them; with `--grep-mode all`, those that match every
  one, each in one of their records or several, and `match_counts` still
  counts the records that match one. The other keys
  come from every prompt the other filters keep, as without `--grep`,
  less those a pattern with a leading `!` leaves out, and Markdown adds a
  `Matches` column, such as `12 (prompt 4, reply 8)`, which leaves out
  the types without a match, and the types when only one has some.
  Without a pattern that does not start with `!`, `match_counts` is
  `null`.
- Run from inside Claude Code, a search finds the prompt that asked for
  it, so when the session ccdig runs in is listed, a line on stderr after
  the output says how to leave it out:
  `ccdig: the session ccdig runs in matches too; leave it out with --session '!current'`.
  Giving `--session current` or `--session '!current'` says what to do
  with it, so the line is not written then, and it leaves the exit status
  as it is.
- `prompt_count` and `started_at` count the selected prompts and give the
  first one's time. `ended_at` is the time of the session's last prompt,
  reply, tool call, or tool result in the range, so it shows when the
  work ended even when a session has one prompt. A comment the user typed
  when they turned a tool call down counts as a prompt, and so do the
  answers to a question and a plan approved or turned down, and the shell
  commands typed with `!`.
- `first_prompt` is the first selected prompt, masked, on one line and
  cut to 200 characters, as the `text` of `first_match` is, so a session
  without a title can be told apart. A paste and its `<pasted_content>`
  tags become `[pasted N chars: line…]`, with the first line of the paste
  that is not blank cut to 40 characters, so the words typed after a
  paste show and what was pasted can be told, as `digest` folds them.
  `--keep-pastes` keeps them as Claude Code
  wrote them.
- As they come from the selected prompts, `--since` and the other
  filters move `started_at`, `prompt_count`, and `first_prompt`: a
  session resumed in the range is listed from the prompt it resumed with.
  `--started-since` and `--started-until`, which take what `--since` and
  `--until` take, keep the sessions whose first prompt, whatever the
  filters select, falls between them, so
  `ccdig sessions --started-since 2026-11-16 --started-until 2026-11-22`
  lists the sessions started that week from their first prompts. A
  resumed copy of a session starts with the prompts it copied, so it
  started at its first prompt of its own. They read every transcript,
  as a copy needs the session it copied to tell them apart.
- `--touched PATH` keeps the sessions with a call that edited or wrote
  that file, or a file under that directory, or a Bash command that names
  it, as `records --touched` picks them; with a leading `!`, it keeps the
  sessions with no such call, so
  `ccdig sessions --touched '!lint/rules' --touched-tool Edit,Write`
  lists the sessions that never edited `lint/rules`. In `records`, `!`
  leaves records out; here it leaves out the sessions. `--touched-tool`
  counts only the calls of that tool, and needs `--touched`. A resumed copy
  repeats the calls of the session it copied, which count for that
  session alone, so the sessions match those of the calls
  `records --touched` lists. `--subagents` counts the calls of each
  session's sub-agents toward it.
- `models` lists the models that wrote the responses `usage` adds up,
  masked as the `model` of `records` is, each once in the order it first
  wrote one. A reply Claude Code wrote itself, as when a request failed,
  names `<synthetic>` and is left out. Without a response, `models` is
  `[]`.
- `commits` lists the commits the session's Bash calls made in the range,
  each with its `hash` and its `subject`, masked and counted by
  `--mask-report`, as the lines `git commit` printed say them, such as
  `[main 1a2b3c4] Add the parser`: each commit of a chain of commands, and
  an amended commit as one more, whether the call failed or not, as a
  hook can fail it after the commit. `--subagents` adds those of its
  sub-agents. Markdown and HTML show them as a column only when
  `--fields` names `commits`, as in
  `sessions --fields session,session_titles,commits --format md`.
- Markdown and HTML show `started_at`, `ended_at`, `session`,
  `project`, `cwd`, `branch`, `prompt_count`, `models`,
  `first_prompt`, and `session_titles` as a table in this order, with
  `match_counts` and `first_match` after `prompt_count` when there are
  matches. `--fields` leaves out the columns of the keys it leaves out.
  The Title column shows the first title and the last, as
  `Plan the move → Move the blog`, or one when they are the same, whether
  `--fields` names `session_titles` or not, as `--fields` picks the
  columns and not what is in them; every title is in `session_titles` of
  JSON and JSON Lines.
- `first_match` holds the first record a search matched in the
  session, so it can be judged without reading its records: its `type`,
  `timestamp`, the `turn` of its file it is in, as `records --turn` takes
  it, 0 in a sub-agent's transcript, the `line` a pattern matched in its
  text, and that line,
  masked, on one line and cut to 200 characters, as `text`. When the
  match spans lines, `line` is `null` and `text` starts the whole text.
  `spans` lists where the patterns that do not start with `!` matched in
  that `text`, as `[start, end]` pairs: code point offsets from 0 with
  the end left out, so `.text[start:end]` in jq or a Python slice takes a
  match out. They count in `text` as it is written, after its whitespace
  is collapsed and it is cut, and a match past the cut is left out.
  Without a pattern that does not start with `!`, `first_match` is
  `null`. Markdown adds a `First match` column next to `Matches`, with
  what matched in bold, or in a code span where the characters around it
  would keep CommonMark from reading the bold, as in `foo(bar)baz` with
  `(bar)` matched, after its turn, as in `turn 12: `; HTML marks it.
- `read_match_command` is the command that reads on from the first match: the
  records of its turn, as `ccdig records --session <id> --turn 12`, with
  `--type prompt,reply,call` for a match in a tool call, and with
  `--subagents --turn 0` in place of the turn for a match in a
  sub-agent's transcript; `null` without a search. Markdown and HTML show
  it as a column only when `--fields` names it, as in
  `sessions --igrep deploy --fields session,first_match,read_match_command --format md`.
- `--sort prompt-matches` lists the sessions with the most prompts
  matched first, `--sort reply-matches` those with the most replies, and
  `--sort total-matches` those with the most matches of every type; as
  many of the type are ordered by the matches of every type, then newest
  first, and `--limit` then keeps the first N of them. A sort by a type
  `--type` leaves out is an error. It needs a pattern that does not start with `!`. The default,
  `--sort time`, lists them newest first by their first selected prompt,
  so `--limit N` keeps the latest N, as `git log` does. A resumed
  copy repeats the prompts of the session it copied, so it is placed by
  the first of those, which can put it out of the order of `started_at`.
- `resume_command` is the command that resumes the session in the directory its
  transcript starts in, whatever the range and the filters keep, such as
  `cd /Users/alice/blog && claude --resume <session id>`, with each part
  quoted for a POSIX shell when it needs to be. Claude Code keeps a
  session under that directory, so the command runs there. When there is
  no such command, `resume_command` is `null` and `resume_unavailable` says why:
  `no-cwd` when the transcript has no `cwd`, `cwd-masked` when a mask
  would change it, and `cwd-missing` when it is not a directory now, as
  after its worktree was removed. Markdown leaves both out.

A record has these keys, in this order:

| Key | Holds |
| --- | --- |
| `agent` | `claude-code` |
| `session` | The session ID |
| `session_titles` | Every title the session had, each once each time it changed, in order, so the topics of a long session show; `[]` without one. A resumed or forked copy leaves out the titles that came with the records it copied, keeping the last of them when it has none of its own. `records` and `stats --by session` write the last one as `session_title` |
| `project` | The project directory's name |
| `cwd`, `branch` | Those of the first selected prompt, `null` when its line does not say them |
| `file` | The transcript file |
| `modified_at` | When the file was last written to |
| `started_at`, `ended_at`, `prompt_count`, `first_prompt`, `match_counts`, `first_match`, `read_match_command` | As above |
| `usage` | The tokens; see Tokens |
| `models`, `commits` | As above |
| `resume_command`, `resume_unavailable` | As above |

### stats

Groups the records `records` would list by the keys `--by` names, and
writes one record per group. `--type`, `--tool`, `--touched`,
`--status`, `--denial`, `--skill`, `--kind`, `--superseded`,
`--subagents`, and the filters pick the records as they do for
`records`, so `--type` defaults to `prompt,reply` here too. `--format`
takes `jsonl` (default), `json`, or `md` or `html`, a table.

```sh
# Tool calls per tool in a week, with how long their input is
ccdig stats --by tool --type call --since 2026-11-16 --until 2026-11-22

# Output tokens per skill, most first
ccdig stats --by skill --type reply,call --since 2026-11-01 --sort output-tokens

# Plans the user turned down, per week
ccdig stats --by week --type result --tool ExitPlanMode --status error

# How many prompts each pattern matches, and in how many sessions and weeks
ccdig stats --type prompt --kind text --igrep 'commit' --igrep '^continue' --by grep
```

| Flag | Does |
| --- | --- |
| `--by KEY` | Groups by these keys, comma-separated or repeated, in that order: `session`, `project`, `branch`, `type`, `tool`, `command`, `skill`, `subagent`, `subagent_type`, `model`, `kind`, `denial`, `status`, `grep`, `day`, `week`, or `month`. Without it, all the records are one group, a line of `count` 0 when there are none, as `stats --since 2099-01-01 \| jq .count` reads; with it, nothing is written when there are none |
| `--min-count N` | Leaves out the groups with fewer than N records, counting the thinking blocks without text with `--type thinking` |
| `--sort SORT` | `count` (default), `chars`, `output-tokens`, or `cache-read-tokens`, the most first, or `key`, by the values of the keys, those of `grep` in the order the patterns were typed. Groups that tie are in the order of their keys |
| `--limit N` | Keeps the first N groups after sorting |

- `day` is written as `2026-11-25`, `week` as the ISO 8601 week from
  Monday, `2026-W48`, and `month` as `2026-11`, all in the zone `--tz`
  names. `week` is followed by `week_start` and `week_end`, its Monday and
  Sunday, as `2026-11-23` and `2026-11-29`.
- `grep` makes a group of each `--grep` and `--igrep` pattern without a
  leading `!`, its value the pattern as typed, so the patterns are counted
  in one read of the history. A record two patterns match is in both
  groups, and the counts can add up to more than the records; the same
  pattern given twice is one group. With `--sort key`, the groups follow
  the order the patterns were typed, the `--grep` ones first. It needs
  such a pattern, and the same pattern given to both `--grep` and
  `--igrep` is an error, as both would be one group.
- `kind` is how a prompt was typed, as in the `kind` key, and `model`
  that of a reply, a thinking block, or a tool call. `denial` and `status` are those of a
  tool result, in the words `--denial` and `--status` take, so
  `--type result --by denial,tool` counts the calls that did not run per
  reason and tool. They need `--type result`, or a flag such as
  `--denial` that picks the results. A record without the key, such as a
  prompt with `--by tool`, or with it empty, such as a reply outside a
  skill with `--by skill`, is in a group whose value is `null`, after the
  others with `--sort key`.
- `subagent` is the sub-agent's file name, and `subagent_type` its kind,
  such as `Explore`, as in the `subagent_type` key of `records`, so
  `--subagents --type call --by subagent_type` counts the calls of each
  kind of sub-agent. The session's own records and a sub-agent whose kind
  is not known are both in the `null` group; `--by subagent_type,subagent`
  tells them apart.
- The keys hold the values after masking, so with `--mask-values` the
  projects are grouped by their labels.
- `--by command` groups the Bash calls by the head of their command: in
  its first line that is not a comment, after the `cd` commands that
  start it and the variables set before the program, the program, with
  its second word when that is a flag, as `sed -n`, up to an `=` that
  gives it a value, or the program takes a subcommand, as `git diff`.
  So `ccdig stats --type call --tool Bash --by command --min-count 5`
  lists candidates for the rules of `permissions.allow`. The calls of the
  other tools are in the `null` group, and it needs `--type call`.
- Markdown and HTML say above the table what `Chars` counts, and leave
  out the columns of `usage` and `call_durations_ms` when they are `null` on
  every line, as `usage` is with `--by tool`. JSON and JSON Lines write
  them all the same.
- `--final` and `--turn` keep the records as `records` does, so
  `stats --type prompt,reply --final true --fields count,chars` counts
  what `records --type prompt,reply --final true` lists.
- `--around-records`, `--around-turns`, `--around-lines`, `--message-chars`, and `--tool-chars`
  are errors, as they would change what is counted. So are `--by subagent`
  and `--by subagent_type` without `--subagents`, which leaves out every
  sub-agent's record.

A record has these keys, in this order:

| Key | Holds |
| --- | --- |
| The `--by` keys | Their values, in the order `--by` names them, or `null` |
| `session_title`, `project`, `file` | With `--by session`, the session's last title, project, and transcript file, each `null` when empty, so it can be passed on to `records --session` |
| `count` | How many records; with `--type thinking`, the thinking blocks that kept their text alone |
| `empty_thinking_count` | With `--type thinking`, how many thinking blocks kept no text, which `count` and `chars` leave out; `null` otherwise |
| `chars` | How many characters of text they have, after masking: a tool call's input as compact JSON, and the text of the other types. Tokens depend on the model, so `usage` holds them instead. `--tool-chars` cuts each string in an input, so it measures something else |
| `session_count` | How many sessions the records are in; 1 with `--by session`, where Markdown and HTML leave its column out unless `--fields` names it |
| `week_count` | How many ISO 8601 weeks the records are in, in the zone `--tz` names; 1 with `--by week` or `--by day`, where Markdown and HTML leave its column out unless `--fields` names it |
| `first_at`, `last_at` | The times of the first and the last record, written as `timestamp` is; `null` on the line of no records |
| `usage` | The tokens; see Tokens. `null` when `--type` picks none of `reply`, `call`, and `thinking` |
| `call_durations_ms` | How long the calls took to their results, in milliseconds: `count`, `median`, `p90`, `p95`, and `max`, the percentiles by nearest rank; `null` when no call got a result, and when `--type` does not pick `call`. Markdown and HTML show the last four as `Median ms`, `P90 ms`, `P95 ms`, and `Max ms` |

### digest

A Markdown digest of the prompts, capped in size. The filters apply to
the prompts, and so do `--kind` and `--superseded`, as for `records`,
but `--superseded` is `false` by default, which leaves out the prompts
the user typed again; `--superseded any` keeps them. A comment the user typed when they turned a tool call down is
listed with `(rejection)` before it, an answer to a question with
`(answer)`, and an answer to a plan with `(plan)`; a shell command typed
with `!` shows by its `!`. A paste and its
`<pasted_content>` tags become `[pasted N chars: line…]`, with the first
line of the paste that is not blank cut to 40 characters, as in
`first_prompt` of `sessions`, so the typed words show, and the answers leave out the preview of each option chosen
(`selected preview:`); `records` keeps both, but for `--no-preview`. A
session without a title is headed `(untitled)` and the first 60
characters of its first prompt listed, so it can be told apart. Under a prompt that follows
a reply, `- previous reply:` (`- 直前の返答:` with `--lang ja`) shows
the first line of that reply, so a short prompt such as "keep four of
them" reads in context; it is cut from its start to as many characters
as a prompt keeps, and counts toward `--max-session-chars`.

| Flag | Default | Does |
| --- | --- | --- |
| `--message-chars N\|FROM-TO` | 300 | Keeps N characters of each prompt, or with FROM-TO, those characters, counted from 1, with the notes `records` writes, as `… (M more characters, next: N+1-2N)`, to read on where a cut left off; the notes do not count toward `--max-session-chars` |
| `--max-session-chars N` | 2000 | Lists at most N characters per session |

Run from inside Claude Code, `--session '!current'` leaves out the
session it runs in:

```sh
ccdig digest --kind text --since 2026-11-16 --session '!current'
```

### version

`ccdig version` prints the installed version, and so do `ccdig --version`
and `ccdig -V`. With `--format json` it
prints the version together with `schema_version` and `filter_version`, described under
JSON envelope:

```json
{"version":"0.1.2","schema_version":25,"filter_version":"strict-v6"}
```

## Shared options

Every command takes these, before or after the command name. The values
of a repeatable flag on both sides add up.

### Filters

| Flag | Keeps |
| --- | --- |
| `--since`, `--until` | Records from the first to the last day, `YYYY-MM-DD`, or minute or second, `YYYY-MM-DDTHH:MM[:SS]`, with a space for the `T` if you like. In `sessions`, they move `started_at` and `first_prompt` to the first prompt in the range |
| `--tz` | Day boundaries and the times in the output, Markdown and JSON alike, in this IANA zone. Defaults to the system time zone (`TZ`, else `/etc/localtime`) |
| `--project` | Projects whose directory name or cwd contains the value; with a leading `=`, those whose directory name is the value, or the name Claude Code gives the directory of a session started in that path, and `.` for `=` and the current directory, so a session started in a parent directory that moved under it is not one of them. `\=` starts a value that contains `=` |
| `--session` | The session whose ID starts with the value, or with `current`, the session ccdig runs in. A whole ID names that session; a value that only starts more than one ID of the sessions the other filters keep, as a short ID can, is an error that lists them, as git does with a short hash; with a leading `!`, it leaves them all out |
| `--branch` | Records on this git branch; comma-separated or repeated, as `--branch main,develop` |
| `--grep` | Records whose text matches the regular expression; `sessions` searches the prompts and the replies unless `--type` names other types, such as `--type prompt,reply,call,result` |
| `--igrep` | The same, ignoring case |
| `--grep-mode` | With `all`, records that match every `--grep` and `--igrep` pattern, not one of them (`any`, the default) |

- `--project`, `--session`, `--branch`, `--grep`, and `--igrep` are
  repeatable and keep records that match any value; `--grep-mode all`
  makes the patterns of `--grep` and `--igrep` keep only the records that
  match every one, and in `sessions` the sessions whose records do between
  them. To ask that both be in one record there, write one pattern, such
  as `(?s)deploy.*rollback|rollback.*deploy`.
- A value with a leading `!` leaves out the records that match it instead,
  so `--session '!1a2b'` keeps every session but one and `--grep '!WIP'`
  drops the records that mention `WIP`. Write `\!` for a value that starts
  with `!`, and quote such a value, as `!` starts a history expansion in
  most shells.
- `--session current` is the session Claude Code runs ccdig in, read from
  `CLAUDE_CODE_SESSION_ID`, so `--session '!current'` leaves out the
  session that is doing the search. Outside Claude Code, `current` is an
  error.
- Give the whole ID to pick one session, as an ID that starts another
  matches it too. Claude Code names each transcript after its session, so
  `--session` opens only the transcripts whose name starts with a value
  given, and their sub-agents', and one session reads fast. A line is kept
  only when both the name of its transcript and its `sessionId` start with
  a value. With only values that start with `!`, every transcript is read.
- `--grep` searches the text as it will be printed: after masking, so a
  secret cannot be found by its value. It reads the prompt or reply text,
  a call's input as compact JSON, or a result's text.

### Input

| Flag | Does |
| --- | --- |
| `--root` | Reads the transcripts under this directory. Defaults to what Environment variables set, else `~/.claude/projects` |
| `--on-skip` | Says what to do when a file or line cannot be read: `warn` (default) reports it and goes on, and `fail` also ends with status 4 after writing the output. See Skipped lines |

### Masking

Common secrets are masked without any flag. These flags change what is
masked; the Masking section lists the rules.

| Flag | Does |
| --- | --- |
| `--mask` | Adds masks, comma-separated or repeated: `aws-account`, `aws-profile`, `email`, `git-name`, `git-email`, `git-user`, `ip`, and `user`; with a leading `!`, leaves out the built-in rule of that name, as in `'!credential-assignment'` |
| `--mask-values` | Masks the values in a JSON object of labels to lists of values, or with a leading `@`, in a file. Repeatable |
| `--mask-report` | Writes on stderr how many times each rule masked something, as `text` or `json` |
| `--reveal-masked` | Also writes on stderr each value masked, as `text` without `--mask-report`; it shows the secrets, so do not share it, nor run it inside Claude Code |
| `--no-mask` | Turns all masking off. Cannot be combined with `--mask` or `--mask-values` |
| `--forbid` | Writes nothing and ends with status 3 when the masked output still matches this regular expression, as written or before its format escapes it, and says on stderr how often each pattern matched and its first match; repeatable, or with a leading `@`, one pattern a line from a file |

### Output

| Flag | Commands | Does |
| --- | --- | --- |
| `--limit N` | `records`, `sessions`, `stats`, `digest` | Prints the first N records, or with `stats`, groups |
| `--fields` | `records`, `sessions`, `stats` | Writes only the keys it names, or with a leading `!`, leaves them out |
| `--lang` | `records`, `sessions`, `stats`, `digest` | Writes the words around the records in Markdown, HTML, and `digest` in `en` (default) or `ja` |
| `--time-format` | `records`, `sessions`, `stats` | Writes the times of JSON and JSON Lines as `rfc3339` (default), `unix`, or `unix-ms` |

`--limit N` prints the first N records. With `--around-records` or `--around-turns`, it counts the
records that matched and keeps the context after the last of them. With
`stats`, it keeps the first N groups.
`--format` belongs to each command; see Commands.

`records`, `sessions`, and `stats` take `--fields` too: in JSON and JSON
Lines it writes only the keys it names, comma-separated or repeated, in
the order the records write them, and in Markdown and HTML it shows only
the parts and the columns of those keys. A key with a leading `!` is left out instead, as
with the filters, so
`--fields '!agent,!session_title,!project,!cwd,!branch'` drops the keys
every record of a session repeats in JSON and JSON Lines, and
`sessions --fields '!usage'` drops the tokens. Markdown and HTML write
none of those keys in each record, so reading them needs no `--fields`. A key the command does not write is an error. In Markdown and
HTML, the type in each heading always shows, and a key it does
not show, such as `usage` of `records`, changes nothing. A `--fields`
without `session_title`, as `--fields '!session_title'` or
`--fields text`, leaves out the heading of each session too, and
Markdown parts the sessions with `---`.

`--lang ja` writes in Japanese the words Markdown, HTML, and `digest` put
around the records: the headings, the labels, the column names, and the notes of
a cut, such as `… (1900 more characters, next: 101-200)`. The default is
`en`. The records' own text, the tool names, the `input.<key>` names, the
`denial` values, and the type names in the count line, which `--type`
takes, stay as they are. JSON and JSON Lines write the records alone, so
`--lang` with them is an error, while `CCDIG_LANG` is left unused there.
Warnings, errors, the `--mask-report` line, and `--help` stay in English.

`records`, `sessions`, and `stats` take `--time-format` too, which sets
how JSON and JSON Lines write every time: `rfc3339` (default), as
`2026-06-04T15:46:21.133+09:00`, or `unix` and `unix-ms`, the seconds,
with the fraction, and the whole milliseconds since the Unix epoch, as
numbers. jq can subtract those, as its `strptime` reads neither the
fraction nor an offset such as `+09:00`, so
`ccdig records --time-format unix-ms | jq '.timestamp'` prints numbers.
Markdown and HTML write times for people, so `--time-format` with them
is an error.

### Environment variables

| Variable | Sets the default of | Value |
| --- | --- | --- |
| `CCDIG_ROOT` | `--root` | A directory. It comes before `CLAUDE_CONFIG_DIR` |
| `CLAUDE_CONFIG_DIR` | `--root` | Claude Code's own variable; its `projects` directory is the root |
| `CLAUDE_CODE_SESSION_ID` | `--session current` | Claude Code's own variable; the ID of the session it runs ccdig in |
| `CCDIG_ON_SKIP` | `--on-skip` | `warn` or `fail` |
| `CCDIG_LANG` | `--lang` | `en` or `ja`. Formats that take no `--lang` leave it unused, though another value is an error there too |
| `CCDIG_MASK` | `--mask` | A comma-separated list |
| `CCDIG_MASK_VALUES` | `--mask-values` | One JSON object, or `@` and a file |
| `CCDIG_FORBID` | `--forbid` | One regular expression, or `@` and a file |

- `--mask`, `--mask-values`, and `--forbid` add to `CCDIG_MASK`,
  `CCDIG_MASK_VALUES`, and `CCDIG_FORBID`, which hold what is always
  masked or looked for, so `--mask ip` given once keeps them. Leave a
  variable out for one run by setting it empty, as `CCDIG_MASK= ccdig ...`.
- The other flags replace their variables.
- `--no-mask` ignores the mask variables.
- An empty variable counts as unset.

## Output format

### Naming rules

The flags, their values, and the keys follow these rules, so one name
can be guessed from another:

1. A concept has one word in the flags, the values of `--by`, and the
   keys, as `--session`, `--by session`, and `session`.
2. Keys are in snake case, and flags and their values in kebab case;
   `--fields` and `--by` take keys, as `--fields first_at`.
3. A key of a time ends in `_at`, as `started_at`, but the `timestamp`
   of a record itself.
4. A key of a count ends in `_count`, as `prompt_count`, and of counts by
   type in `_counts`, as `match_counts`; the `count` and `chars` of
   `stats` stay.
5. A flag that cuts each text is `--<what>-chars`, as `--message-chars`,
   and one that stops listing at a size is `--max-<scope>-chars`, as
   `--max-session-chars`, or `--max-chars` for the whole output.
6. A repeatable flag that takes words from a fixed list or names, as
   `--kind` or `--tool`, takes a comma-separated list too; one that takes
   a regular expression, a path, or a part of a name, as `--grep`,
   `--touched`, or `--project`, is only repeated.
7. Every key is written. A value that does not apply or is not known is
   `null`, and a list without items `[]`; only a text a person or Claude
   wrote, as `text`, `typed`, or `notes`, is `""` when empty.
8. The prose calls what `--type` picks the type of a record, and how a
   prompt was typed, which `--kind` picks, its kind.
9. In Markdown and HTML, naming a key with `--fields` picks whether its
   column shows, not what is in it.

### Record keys

`ccdig records --type prompt` writes one object per line:

```json
{"type":"prompt","agent":"claude-code","agent_version":"2.1.326",
 "session":"<uuid>","session_title":"Weekly report draft",
 "session_title_then":"Weekly report draft",
 "project":"-Users-alice-blog","cwd":"/Users/alice/blog","branch":"main",
 "timestamp":"2026-10-13T10:00:01+09:00","turn":1,
 "text":"/weekly-report last week","kind":"slash","slash_command":"/weekly-report",
 "questions":[],"plan":null,"approved":null,"bash_output":null,"permission_mode":null,"superseded":false,"redacted":false,
 "source":{"file":"/Users/alice/.claude/projects/-Users-alice-blog/<uuid>.jsonl",
           "line":3,"uuid":"<entry uuid>"},
 "matched":true,"matches":[]}
```

Every record starts with `type`, the type `--type` names. The other types
have the same keys from `type` to `turn`, and end with `redacted`,
`source`, `matched`, and `matches`:

| Type | Keys in between |
| --- | --- |
| `reply`, `thinking` | `text`, `final`, `model`, `skill`, `subagent`, `subagent_type`, `subagent_description`, `parent_tool_use_id`, `usage` |
| `call` | `tool`, `input`, `plan_missing`, `tool_use_id`, `result`, `result_at`, `duration_ms`, `skill`, `subagent`, `subagent_type`, `subagent_description`, `parent_tool_use_id`, `usage` |
| `result` | `tool`, `input`, `tool_use_id`, `status`, `denial`, `text`, `subagent`, `subagent_type`, `subagent_description`, `parent_tool_use_id` |
| `summary` | `text` |

`input` holds the arguments the tool was called with, under the tool's
own keys. `--fields` picks the top-level keys alone, so take one of
these out with jq:

| Tool | Keys of `input` |
| --- | --- |
| `Edit`, `MultiEdit`, `Write`, `Read` | `file_path` |
| `NotebookEdit` | `notebook_path` |
| `Bash` | `command`, `description` |
| `Grep`, `Glob` | `pattern`, `path` |
| `AskUserQuestion` | `questions` |
| `Agent`, `Task` | `subagent_type`, `description`, `prompt` |

```sh
ccdig records --type call --tool Edit | jq -r '.input.file_path'
ccdig records --type call --tool Bash | jq -r '[.timestamp, .input.command] | @tsv'
```

Every key is always present unless `--fields` leaves it out. The `kind` of a prompt is how it was typed,
`slash` or `text`, `bash` for a shell command typed with `!`, or
`rejection` for what the user typed when they turned a tool call down,
`answer` for an answer to a question, and `plan` for an answer to a plan;
the record type is `type`, which `--type` picks. Markdown and HTML head
the first four `Prompt`, an `answer` `Answer`, and a `plan` `Plan`.

- `result` of a call is what its result in the same file says, masked:
  `status`, `denial`, and `text`, as a result has them, or `null` when
  the file has no result for it.
- `result_at` of a call is when that result was written, in the
  zone of `timestamp`, and `duration_ms` how many milliseconds after the
  call: for an `AskUserQuestion` call, how long the user took to answer,
  as in
  `ccdig records --type call --tool AskUserQuestion --fields timestamp,duration_ms`.
  Both are `null` when the file has no result for it, and `duration_ms`
  when the result's time is before the call's.
- The result of an `ExitPlanMode` call leaves out the plan when it is the
  one in the call's input, with `(the plan in the call's input)` under
  `## Approved Plan:` in its place, in `result` and in the `text` of the
  result alike. A plan the user edited is not the one in the input, so it
  stays.
- The result of an `Agent` or `Task` call that started a sub-agent in
  the background is only `Async agent launched successfully.`, in
  `result` and in the `text` of the result alike: the agent's ID, the
  path of its output file, and the notes after it are for Claude Code
  alone.
- `turn` counts the prompts of kind `text`, `slash`, and `bash` in the transcript
  file up to the record, in the order written, a prompt sent again in
  place of another included, so a record has the number of the prompt it
  follows, as a reply to the second prompt has `turn` 2. An answer to a
  dialog and a comment on a call turned down have the number of the
  prompt before them. It is 0 before the first prompt and in a
  sub-agent's transcript. `records --turn 1-3,7` keeps the records of
  those turns, numbered in each file on its own, as the headings of
  Markdown and HTML show them; `0` keeps the records before the first
  prompt and a sub-agent's, and a leading `!` leaves turns out.
- A reply that is only `No response requested.`, which Claude Code writes
  with the model `<synthetic>` when a turn wants no reply, is left out.
- `matched` is `false` for a record `--around-records` or `--around-turns` lists next to a match, and
  `true` for every other record.
- `matches` lists, with `--around-lines`, the lines `--grep` or `--igrep`
  matched and those around them, in order: `field` is the text the line is
  in, `text` for every type but a call, and for a call where the string is
  in its input, such as `input.command` or `input.edits[0].new_string`,
  with a key other than letters, digits, `_`, and `-` quoted, as in
  `input["a.b"]`; `line` is the line's 1-based
  number in that text, `text` the line, masked, `matched` whether a
  pattern matched it, and `spans` where, as `[start, end]` code point
  pairs in that entry's own `text`: the line as it is, its whitespace
  kept, unlike the `text` of `first_match`, which is collapsed and cut.
  A cut of `--message-chars` or `--tool-chars` leaves out the spans past
  it, and a line around a matched one has `[]`. Each
  pattern is tried on each line alone, so `^` and `$` match at the start
  and end of each line, and a match that spans
  lines, is in a call's key names, or needs the escapes of the call's
  compact JSON, such as `\\`, lists no line, and the record is printed
  whole. Without `--around-lines`, JSON and JSON Lines list the matched lines
  alone, and Markdown lists none, so it prints each record whole.
  `matches` is empty without a pattern that does not start with `!`.
- `session_title_then` is the title the session had when the line was
  written, `null` before Claude Code wrote the first. Claude Code writes a
  title after the prompt it comes from, so the prompt that changed the
  title carries the one before. `session_title` is the last title, on
  every record of the session.
- A prompt of kind `rejection` is the comment the user typed when they
  turned down a call other than `AskUserQuestion` and `ExitPlanMode`. It
  is on the line of the call's result, so its `source.uuid` is the
  result's, and the result's `tool` names the tool.
- A prompt of kind `answer` is what the user answered in an
  `AskUserQuestion` dialog: the options they picked or the words they
  typed, without Claude Code's words around them, or the comment they
  typed when they turned the questions down. Claude Code's own text when
  the user picks "clarify" is not a comment, and questions turned down
  without one are no prompt.
- A prompt of kind `plan` is what the user answered when `ExitPlanMode`
  showed them a plan: approved or turned down without a comment, the
  first sentence of Claude Code's text, or turned down with one, the
  comment. Like a `rejection`, an `answer` and a `plan` are on the line of
  the call's result.
- `questions` of an `answer` lists the questions Claude
  Code asked, each with its `question`, its `options`, the options it
  offered in order, and what the user wrote: `typed`, the words they typed
  in place of an option or after the ones picked, and `notes`, the notes
  they added, each empty when there is none. An option has its `label`, its
  `description` and its `preview`, each empty when Claude Code gave none,
  and `picked`, whether the user picked it. They
  are read from the answers Claude Code records apart from the text, so
  `questions` is empty for an answer of a version that records none. They
  are masked as text is, but `--grep` does not search them, so a pattern
  matches only the text. Markdown and HTML show an answer by its options,
  the picked ones marked, in place of its text, unless `--fields` leaves
  `questions` out; HTML folds each preview. The comment the questions were
  turned down with shows as what the user typed for the last of them.
  `questions` is empty for the other kinds.
- `approved` of a `plan` is `true` when the user approved the plan, and
  `false` when they turned it down; it is `null` for the other kinds.
  Markdown and HTML show a `plan` in place of its text as a question with
  two options, `Approve` and `Reject`, the one the user took marked, and
  the comment it was turned down with as what the user typed, unless
  `--fields` leaves `approved` out. Claude Code does not record the
  options its dialog showed, so these words are ccdig's.
- `plan` of a `plan` is the plan the user approved, as they edited it
  when they did, or the plan they turned down; when Claude Code's text
  does not repeat an approved plan, as in versions before it did, it is
  the plan in the call's input. It is masked as text is, and
  `--message-chars` cuts it as it cuts text, but `--grep` does not search
  it. Markdown shows it in a text block under the options, and HTML
  folds it there, unless `--fields` leaves `plan` out. `plan` is `null`
  for the other kinds.
- A prompt of kind `bash` is a shell command the user typed with `!`,
  whose text is `!` and then the command, as typed; Claude Code records
  the command without the `!`, as typed otherwise. It counts toward `turn` as a typed prompt does. `bash_output` of a `bash` is
  what the command wrote, read from the line Claude Code writes after it:
  its standard output, then its standard error on the lines after, each
  with the entities Claude Code writes turned back into characters. It is
  masked as text is and cut by `--tool-chars` as a tool's output is, but
  `--grep` does not search it. Markdown shows it in a text block under the
  command, and HTML folds it there, unless `--fields` leaves `bash_output` out.
  `bash_output` is `null` for the other kinds, and when the file has no output
  for the command.
- `final` is `true` for the last reply of its turn in the transcript
  file, what the turn came to after the replies on the way, such as one
  that says what it is about to look into. It is decided in the whole
  file, whatever the filters keep, and in a turn still running it is the
  last reply so far. A thinking block's is always `null`, and `--final` keeps the thinking blocks. Markdown and
  HTML write `(final)`, or with `--lang ja` `(最終)`, after the type of
  such a reply, and
  `records --type prompt,reply --final true --format md` reads a session
  as its prompts and what each came to. `--final` cannot go with
  `--around-records`, as `--superseded` cannot. The `usage` of a response whose
  first record `--final true` leaves out moves to the next record of that
  response that is kept, and shows nowhere when none is.
- `superseded` is `true` for a prompt the user sent another prompt in
  place of, later in the file: one that follows the same line, as when
  they press Esc and edit the prompt, or interrupt the reply and send it
  again. A `rejection` is never superseded.
- `denial` is Claude Code's name for why a call did not run, such as
  `user-rejected`, `permission-rule`, `automode-blocked`, or `cancelled`,
  and `null` when it ran. Before Claude Code recorded it, only
  `user-rejected` is read, from the result's text. `status` is `error` for
  each of them too.
- A prompt keeps pasted text where Claude Code put it, between
  `<pasted_content id="...">` tags; only `digest` and the `first_prompt`
  of `sessions` fold it. To read the
  typed words alone, drop the tags with jq:

  ```sh
  ccdig records --type prompt | jq '.text |= gsub(
    "<pasted_content id=\"[0-9a-f]+\">(.|\n)*?</pasted_content id=\"[0-9a-f]+\">"; "")'
  ```

- `agent_version` is the version of Claude Code that wrote the line, such
  as `2.1.326`, and `null` in transcripts older than the field.
- `permission_mode` is the mode Claude Code recorded on the prompt's line,
  such as `default`, `plan`, or `auto`. It is `null` when the line does not
  say: Claude Code writes none for a slash command or in older sessions.
- `subagent` is `null` for the session itself and the file name, such as
  `agent-1a2b`, for a sub-agent. A sub-agent's record carries the
  `session` and `session_title` of its session; the title is `null` when
  the session's own transcript was last written before `--since`.
- `subagent_type`, `subagent_description`, and `parent_tool_use_id` say
  how a sub-agent was started: its kind, such as `Explore`, what the
  caller wrote it was for, masked as text is, and the `tool_use_id` of the
  call that started it. That call is in the session's transcript, or for a
  sub-agent another one started, in that sub-agent's, so the record with
  that `tool_use_id` outside the sub-agent's own file is its parent. They
  come from the `.meta.json` next to the sub-agent's transcript, as
  Claude Code has been observed to write it, and are `null` for the session
  itself, when that file is missing, and when it does not say, as for a
  skill run in a forked sub-agent, which no call starts.
- `input` is the `tool_use` block's input with the untruncated values
  from the line's `wireToolInputs` laid over it when Claude Code stored
  them, so the keys the model did not send, such as the `plan` of
  `ExitPlanMode`, stay. A result
  whose call was not found has `tool` and `input` `null`.
- Claude Code adds the `plan` and `planFilePath` of `ExitPlanMode` from
  the plan file, so it writes the input as `{}` when the plan file was
  not there yet, as when the plan file is written in the same message as
  the call. A call whose `input` has no `plan`, or an empty one, takes
  the `content` of a `Write` to a file under `.claude/plans/` before it
  in the transcript, as `plan` and its path as `planFilePath`: of the
  file its `planFilePath` names, or else of the last one written since
  the call of `ExitPlanMode` before it. A `Write` whose result is an
  error, as when the user turned it down, does not count, nor does one
  followed by an `Edit` or a `MultiEdit` of that file, as what the file
  then held is not known. Without one, the call has `plan_missing: true`
  and `input` stays as it was; the other calls of `ExitPlanMode` have
  `plan_missing: false`, and the calls of the other tools
  `plan_missing: null`. The plan of a
  prompt of kind `plan` comes from the same input. Read the plans with:

  ```sh
  ccdig records --type call --tool ExitPlanMode | jq -r 'select(.plan_missing | not) | .input.plan'
  ```

- `usage` is the tokens of the response; see Tokens.
- `timestamp`, like the times of a `sessions` record, is RFC 3339 with
  the offset of the zone `--tz` names at that time, as in
  `2026-10-13T10:00:01+09:00`, so the times read in the zone the days
  were cut in. UTC is written `Z`.

### Tokens

`usage` holds the tokens of a response:

```json
{"input":12,"output":340,"cache_read":51000,"cache_creation":800}
```

- A response is written over several lines, each with the same tokens, so
  only the first reply, thinking block, or call that the filters keep of a
  response in a file carries them. The others have `null`, as do lines without tokens.
- The records do not always add up to the whole. A response with no reply
  or call, such as one of thinking alone, has no record to carry its
  tokens unless `--type thinking` lists a block of it, and neither has
  one whose records `--type` or a filter all leave out.
- A `sessions` record ends with the same four keys in `usage`: the sum
  over the session's responses in the range, each once. For it,
  `sessions` also reads the assistant lines.
- A `stats` record adds up in `usage` the tokens its records carry, so
  each response counts once, and only when a record of it is kept; the
  sum is not that of `sessions`. With `--by tool`, `command`, `type`,
  `kind`, `denial`, `status`, or `grep`, the
  records of one response are in different groups, so `usage` is `null`,
  and `--sort output-tokens` and `--sort cache-read-tokens` are errors. It is `null`
  too when no record carries tokens, and when `--type` picks none of the
  types that carry them, as with `--type prompt`; then
  `--sort output-tokens` and `--sort cache-read-tokens` are errors.

### JSON envelope

`--format json` wraps the records with the versions and the flags of the
run:

```json
{"schema_version":25,"filter_version":"strict-v6","version":"0.1.2",
 "run":{"since":"2026-10-05","until":"2026-10-11","tz":"Asia/Tokyo",
        "mask":["email","user"],"mask_values":["repo","person"],
        "no_mask":false},
 "items":[...]}
```

| Key | Holds |
| --- | --- |
| `schema_version` | A number that goes up whenever a key of the records or the envelope is added, removed, or changes meaning |
| `filter_version` | The name of the rule set under Typed prompts, which changes whenever a rule change can change which prompts are kept |
| `version` | The version that wrote the document, as `ccdig version --format json` writes it |
| `run` | `--since`, `--until`, and `--tz` as given, `null` when not given, the `--mask` names, those of the rules left out with their `!`, the labels of `--mask-values` without their values, and `--no-mask`, so a gap in the records can be told apart from a narrower run |
| `items` | The records |

A script can check `schema_version` and `filter_version` with
`ccdig version --format json` before it reads the output.

### Markdown

`records --format md` starts with how many records it lists, by type,
how many `--around-records` added as context, and how many calls show their
results, as in
`- Records: 7 (prompt 4, call 3) + 2 context, 3 calls with their results`,
so an empty list reads
`- Records: 0`. `sessions` and `stats` start with how many sessions or
groups they list, and a search of `sessions` with how many matches, by
type. The sessions table has a `Session` and a `Cwd` column, which
`records --session` and `--project` take.

`records --format md` puts the records of each transcript file under one
heading with the project, the session, and the models, permission modes,
and Claude Code versions of the records shown, each once in the order it
first appears, and each record under a heading
with its time to the second, its turn when it follows a prompt, and its
type. A string in a call's input that runs over lines, such as the plan
of `ExitPlanMode`, follows the rest of the input in a text block named
for its key, such as `input.plan`, so it reads as written. An `Edit`
shows its `old_string` and `new_string` as one `diff` block, each line
it takes out marked `-` and each it puts in marked `+`; nothing is
compared, as an `Edit` holds only the text it replaces. A call shows
its result under its input, and the
result is not shown again on its own unless `--around-lines` lists its matched
lines, or a search matched it and not its call, which then shows as
context. `--limit` counts a result shown under its call, as JSON lists
it, so Markdown and HTML can show fewer records than the limit. A tool's output that is a JSON object or array is indented, with
its escapes such as `\u65e5` decoded; JSON and JSON Lines keep it as the
tool wrote it. A sub-agent's record names the sub-agent at the
end of its own heading too, as in ``### 2026-10-13 10:25:01 JST - Tool call -
`agent-1` ``, so it stands apart from the session's own records. The
heading of a sub-agent's transcript also says its type and, on one line,
its description, as in ``- Subagent type: `Explore` ``.

With `--around-lines`, a record shows its matched lines in place of its text:
each run of adjacent lines is a list item that says which lines it holds,
and which of them matched, followed by the lines in a text block. The
numbers stay out of the block, apart from any numbers in the text, such
as those of a file a tool read:

````markdown
- Lines 41-43, matched 42

```text
...
```
````

Markdown and digest output treat transcript fields as untrusted: the C0
control characters and DEL show as their Control Pictures, such as `␛`
for ESC and `␍` for a lone CR, the C1 controls and bidi overrides become
U+FFFD, metadata is flattened to one line, titles escape inline Markdown and HTML, and digest prompts sit
in code spans.

### HTML

`records --format html` writes one page on stdout, which a redirect saves.
It starts with the count line of Markdown and how many times each rule
masked something, or `Not masked (--no-mask)`. Each transcript file gets a
section with the project, the session, the models, permission modes, and
Claude Code versions, as in Markdown, the branch, and when the earliest
and the latest record shown were written: a filter can leave out records
at either end, so this is not when the session started and ended. Each
record is under its time, its turn, and its type, with an `id` made of its
type, its line's ID, and its block in the line, such as
`reply-3f2a9c1e-…-0`, so a link to it stays the same whatever the filters
keep. A record whose line has no ID gets its place on the page, such as
`r7`.

- A call folds under one line: its tool, the first line of the first of
  `command`, `file_path`, `pattern`, `url`, `query`, `description`,
  `skill`, and `path` in its input, cut to 80 characters, and a badge
  that says `ok`, `error`, `denied`, or `no result`. Its result folds
  inside it. A result that stands on its own, as in Markdown, links to
  its call, and the call back to it.
- A sub-agent's records show in the call that started it when the page
  has that call, as with `--type prompt,reply,call --subagents`, and in a
  section of their own after the session's otherwise, as in Markdown.
- A summary marks where the context was compacted, with its text folded.
- An `Edit` shows its change as in Markdown, with the lines taken out and
  put in colored, and their `-` and `+` kept for copying.
- Replies, thinking, and summaries are Markdown and are rendered, with
  tables and struck-through text. Prompts, inputs, and outputs show as
  written. A record `--around-records` added is faded, and the lines `--around-lines`
  lists have the matched ones marked.
- A long output is not cut but scrolls in its box; `--tool-chars` cuts it.
- The page follows the system's dark mode. Printing it, or saving it as a
  PDF, opens every fold, in Chrome and Edge 131, Firefox 143, Safari
  18.4, and later; in an older browser, open the folds first.

The page treats transcript fields as untrusted, as Markdown does, and runs
no script and loads nothing: its `Content-Security-Policy` allows only the
styles written in it. Text is escaped, raw HTML in a reply shows as text,
a link goes only to an `http` or `https` address, and an image shows only
its description, so opening the page sends no request.

`sessions --format html` and `stats --format html` write the table of
Markdown as one page, with the same top: the title, the count lines, and
how the records were masked. It has the columns Markdown has, with the
numbers aligned right and the times in `<time>` elements. IDs, paths, and
names stay on one line, and a table wider than the page scrolls on its
own.

Before a page goes outside the team:

1. Make it with the masks its content needs, such as
   `--mask email,ip,user --mask-values @secrets.json`, and with
   `--mask-report text`.
2. Check that the count on stderr is the one at the top of the page.
3. Open the page, open the folds or the print preview, and read it through
   for names, paths, and values no rule knows. Masking finds the patterns
   it knows, not what a customer would rather keep to themselves.

## What is read

### Typed prompts

A `user` entry is dropped, with the first matching reason, when it:

1. is marked `isMeta`, `isSidechain`, or `isCompactSummary`;
2. has an `origin.kind` other than `human`;
3. carries a `tool_result` block, unless the user turned the call down
   with a comment: the comment is kept, as a prompt of kind `rejection`,
   or `answer` or `plan` for the calls below;
   or the block answers an `AskUserQuestion` or `ExitPlanMode` call: the
   answer is kept, as a prompt of kind `answer` or `plan`;
4. starts with a harness tag such as `<system-reminder>`,
   `<task-notification>`, `<local-command-…>`, `<bash-stdout>`, or
   `<user-prompt-submit-hook>`, unless it is a shell command typed with
   `!`, in `<bash-input>`: the command is kept, as a prompt of kind
   `bash`, with what it wrote, which the line after holds in
   `<bash-stdout>`;
5. is empty, or is the `[Request interrupted by user` marker.

Rule 4 applies even when `origin.kind` is `human`, as Claude Code records
the output of a `!` shell escape as human input too. Sessions recorded before Claude
Code wrote `origin` skip rule 2. Thinking blocks are printed only with
`--type thinking`, and only those that kept their text.

### Files

- Only regular files are read: `<root>/<project>/<session>.jsonl`, and
  with `--subagents` also `<root>/<project>/<session>/subagents/*.jsonl`.
  `records` also reads the `.meta.json` of the same name next to each
  sub-agent transcript it reads, up to 1 MiB. A missing one, or one that
  is not a regular file, says nothing; one that cannot be read or decoded
  is a warning, which `--on-skip fail` counts.
- Symlinks are not followed.
- A resumed session repeats earlier entries; each entry (by `uuid` and
  position in the line) is listed once, in the original session, when the
  run reads both transcripts. Claude Code writes the new session's ID on
  the copies, so `--session` with the new ID lists them too.

### Skipped lines

A directory or file that cannot be read, and lines that cannot be decoded,
have no timestamp, or exceed 64 MiB, are skipped and reported on stderr
while the rest of the output is still written. The run still ends with
status 0 unless `--on-skip fail` (or `CCDIG_ON_SKIP=fail`) is given; then
it ends with status 4 after writing the output, so a script can keep its
previous copy instead of an incomplete one.

### Exit status

The exit status tells a script why a run ended, so it can tell a name
`--forbid` found from a flag typed wrong:

| Status | When |
| --- | --- |
| 0 | The output was written |
| 1 | The run failed, as when a file cannot be read or the output cannot be written |
| 2 | The command line is wrong: an unknown flag, a value a flag does not take, or flags that do not go together |
| 3 | `--forbid` found what it looks for; nothing was written |
| 4 | `--on-skip fail` and input was skipped; the output was written |

## Masking

Masking is on unless `--no-mask` is given. Session titles, every string in
a tool's input, and tool results are masked too.

### Built-in rules

These are always on, and replace what they match with `***REDACTED***`:

- AWS credentials: `AWS_SECRET_ACCESS_KEY`-style names with `=` or `:`,
  credentials files, `aws sts` JSON (`SecretAccessKey`, `SessionToken`),
  and bare `AKIA` / `ASIA` access key IDs
- GitHub (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`), GitLab,
  and npm tokens
- Anthropic and OpenAI `sk-` keys, Google API keys, OAuth tokens, and
  client secrets, Stripe keys and webhook secrets, and SendGrid keys
- Slack tokens and webhook URLs, and JWTs
- `Authorization` header credentials and `Bearer` tokens
- Passwords in URLs (`postgres://user:…@host`) and glued to the `-p` of
  `mysql` and its relatives
- PEM and PGP private key blocks
- Values assigned to a credential-like name:
  - The forms are `name=value`, `name: value`, `name => value`,
    `--name=value`, `?name=value`, the same inside escaped JSON
    (`\"password\":\"...\"`), and the Japanese words for password and
    token. A quoted value is masked to its closing quote, so a passphrase
    with spaces goes whole. An unquoted value must be printable ASCII, so
    prose after the separator stays
  - A name is split at `_`, `.`, `-`, and camelCase. A strong word such as
    `token`, `secret`, or `password` counts alone or at the end of a part
    (`PGPASSWORD`), a weak word such as `key` or `auth` only next to
    another part (`api_key`, not `key`)
  - Left alone are names about paths, URLs, or database keys
    (`token_path`, `primary_key`), digits behind a quantity
    (`token_limit: 100000`), and values that are references (`$VAR`,
    `ENV[...]`, `<placeholder>`, `%s`, `\u0000`), code (`self.token`,
    `config[`, `last_token`), or type names (`token: string`)
  - Behind a name that ends in a word for an attribute of a credential or
    where it is used (`tokenEndpoint`, `tokenHost`,
    `credentialProviderVendor`, `secret_name`; the words are `callback`,
    `domain`, `endpoint`, `host`, `issuer`, `kind`, `name`, `provider`,
    `redirect`, `server`, `type`, and `vendor`), a value is left alone
    when it is shaped like a label (`CustomOauth2`, `my-app/prod/db`) or is
    a URL with no user, query, fragment, or path segment that looks random
    (`https://api.box.com/oauth2/token`). A value that looks random is
    masked there too, and so is any URL behind another credential-like
    name, as a webhook's path can hold its secret
- In a tool's input, a string under a key that names a credential, as in
  `{"password": "..."}`, by the same test

### More masks

These are off by default. `--mask` adds them to any command,
comma-separated or repeated, as in `--mask email,user`:

| Value | Masks |
| --- | --- |
| `aws-account` | 12-digit AWS account IDs in context: in an ARN, assigned to a name such as `Account`, `AWS_ACCOUNT_ID`, `OwnerId`, or an `AWS` principal, in an ECR, S3, or console sign-in host, after `--account-id` or `--owners`, in brackets in a `PS1` or `PROMPT`, and after the Japanese word for account, directly or as a comma-separated list, or in brackets on its line or on the line after it when it is a heading, with the profile or account name beside an ID in brackets; 12 digits on their own stay |
| `aws-profile` | AWS profile names in context: after `--profile`, assigned to `AWS_PROFILE`, `AWS_DEFAULT_PROFILE`, or a `profile` key, in a `[profile name]` or `[sso-session name]` header or a credentials file header, and as a `source_profile`; a name in prose stays |
| `email` | Email addresses, but not an SSH remote such as `git@github.com:` |
| `git-name` | The `user.name` of git config, in any case; the command fails when it is not set. It masks the name inside a URL or a path too, so when it is also a GitHub owner name, `https://github.com/<name>/repo` loses the owner: give `git-email` alone to keep it |
| `git-email` | The `user.email` of git config, in any case; the command fails when it is not set |
| `git-user` | Both `git-name` and `git-email`; the command fails when either is not set |
| `ip` | IPv4 addresses other than `127.x.x.x`, `0.0.0.0`, and `255.255.255.255`, and IPv6 addresses of three groups or more |
| `user` | The user name, the last part of `$HOME`, in any case and with any of `.`, `_`, and `-` between its parts, so also in a project directory name such as `-Users-alice-b-blog` |

These masks and `--mask-values` also apply to the fields that are not
text: `project`, `cwd`, `branch`, file paths, `tool`, `model`,
`skill`, `subagent`, `subagent_type`, `command`, the keys of a tool's input, and the warnings on
stderr. The keys of a tool's input get the built-in rules too, so a
secret used as a key, such as a token, is masked there.

- A key that masking makes equal to an earlier one, such as two masked
  file paths, gets `#2`, `#3`, and so on, so both values stay.
- The IPv4 rule cannot tell a bare version number such as `1.2.3.4` from
  an address, so it masks that too; one after a letter or a dot, as in
  `v1.2.3.4`, stays.
- The user name, `git-name`, and `git-email` are masked after a character
  that is not a letter or a digit, and also after a terminal escape such
  as a color (`ESC[31m`), the same written out (`\e[31m`, `\033[31m`), a
  percent code (`%2F`), or an escaped newline (`\n`); right after another
  letter, as in `malice`, they stay.
- A part of the user name alone, such as a first name, stays; add it to
  `--mask-values`.
- An AWS account name on its own, away from an ID, stays; add it to
  `--mask-values`.

### Labeled values

`--mask-values` masks the values in a JSON object of labels to lists of
values, wherever they appear, as typed (case matters):

```json
{"repo": ["acme-billing", "acme-portal"],
 "person": [["Taro Yamada", "yamada"], "Hanako Sato"],
 "": ["secret-word"]}
```

- A value under a label becomes the label and a number in full-width
  brackets, numbered per label in the order given: `acme-billing` becomes
  `［repo1］` and `acme-portal` `［repo2］`, so the records of two
  repositories stay apart while their names are hidden.
- A list in place of a value gives each spelling in it the same number, so
  `Taro Yamada` and `yamada` both become `［person1］`.
- A value under `""` becomes `***REDACTED***`.
- With a leading `@`, the object is read from a file, as in
  `--mask-values @secrets.json`.
- The flag is repeatable: the numbers go on across the objects, and a
  value given twice keeps its first label.
- A malformed object stops the command.

### Report

`--mask-report text` writes on stderr, after the output, how many times
each rule masked something in the records printed, most first:

```text
ccdig: masked 3 by github-token, 2 by values/repo, 1 by email
```

`--mask-report json` writes the same as one object:

```json
{"masked":{"github-token":3,"values/repo":2,"email":1}}
```

`--reveal-masked` adds each value masked, most first, so you can see on
your own terminal whether a mask hides more than it should, such as
`git-name` in repository URLs. With `text`, the default without
`--mask-report`, a line follows for each value:

```text
ccdig: masked 2 by values/repo, 1 by git-name
ccdig: masked 2 by values/repo: "acme-billing"
ccdig: masked 1 by git-name: "alice"
```

With `json`, the object holds them under `revealed`:

```json
{"masked":{"values/repo":2,"git-name":1},"revealed":{"values/repo":{"acme-billing":2},"git-name":{"alice":1}}}
```

- Records left out by a filter or `--limit` are not counted.
- Only `--reveal-masked` writes the values themselves, quoted in `text`,
  with control characters escaped, and only on stderr: the output and the
  top of an HTML page stay as without it. The values are the secrets that were
  masked, so do not share or log that output, and run it on your own
  terminal rather than inside Claude Code, whose transcript would keep
  them, quoted so a later mask of the same value can miss them.
- Each record counts in all its fields, those a format leaves out too.
  Markdown and HTML indent a tool's output that is JSON and mask the
  strings decoding brings out, so they can count more than
  `--format jsonl` for the same records; the top of an HTML page says the
  same count as the report. Markdown, HTML, and `digest` leave fields out
  or cut the text, so they can show fewer masks than they count.

| Rule name | Counts |
| --- | --- |
| `aws-key-id`, `credential-assignment`, and the like | A built-in rule, named after what it finds |
| `credential-key` | A string masked whole for its key in a tool's input |
| `email`, `ip`, and the other values of `--mask` | That mask; `git-user` counts under `git-email` and `git-name` |
| `values` | The values of `--mask-values` under `""` |
| `values/` and a label | The values of `--mask-values` under that label |

When a built-in rule masks a value that is not a secret, find its name in
the report and leave that rule out with `--mask` and a leading `!`; the
other rules still mask. Quote the value, as a shell reads `!` itself:

```sh
ccdig records --session 1a2b --format md --mask '!credential-assignment'
```

- The names are those of the built-in rules in the table above, each of
  which can be left out; an unknown name is an error.
- `credential-assignment` is the rule for values behind a credential-like
  name, and `credential-key` the one for strings under such a key in a
  tool's input, so leaving out one keeps the other.
- `run.mask` of `--format json` lists the rules left out with their `!`,
  and a line on stderr after the output names them in every format, as in
  `ccdig: left out of masking: credential-assignment; the secrets it finds are not masked`,
  so a rule left out by `CCDIG_MASK` does not go unnoticed.

### Limits

- `--no-mask` prints everything as it was written, secrets included, for
  checking the masks on your own machine.
- The patterns need a distinctive prefix or a credential-like name, so
  they miss secrets without one, such as `--password value` with a space
  or a value that looks like a `snake_case` identifier. A secret shaped
  like a label behind a name for an attribute, as in
  `DB_PASSWORD_NAME=hunter2`, is left alone too.
- Tool results hold whatever the tool read: file contents, environment
  variables, command output.
- Tool inputs, which `records` prints in calls and results, hold what was written,
  such as the content of a `Write` call.

Treat masking as a safety net and check the output yourself before you
share it. `--forbid` helps: list what must not go out, such as client
and repository names, one regular expression a line, and the run stops
with status 3, writing nothing, while any of them is left in the masked
output. Add `(?i)` to a pattern to ignore case. It looks in the output as
written and in the records' text before the format escapes or marks it
up, so `Johnson & Johnson` stops a page that writes it as
`Johnson &amp; Johnson`. Keys that `--fields` leaves out are not looked
in.

## Scope

- Claude Code only.

## Getting help

Open an issue at <https://github.com/tsukuboshi/ccdig/issues>. Never attach
a real transcript; reproduce the problem with a synthetic line. To report a
vulnerability, see [SECURITY.md](SECURITY.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## Maintainer

[@tsukuboshi](https://github.com/tsukuboshi)

## License

[MIT](LICENSE)
