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
`--lang ja` writes its headings and labels in Japanese. See [HTML](GUIDE.md#html)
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

## Reference

| Command | Lists |
| --- | --- |
| [`records`](GUIDE.md#records) | One record per prompt, reply, tool call, tool result, summary, or thinking block, in the order they were written |
| [`sessions`](GUIDE.md#sessions) | One record per session with a selected prompt |
| [`stats`](GUIDE.md#stats) | One record per group of records, by the keys `--by` names |
| [`digest`](GUIDE.md#digest) | A size-capped Markdown digest of the prompts |
| [`version`](GUIDE.md#version) | The installed version |

[GUIDE.md](GUIDE.md) covers each command and its options, the options
every command shares, the output format and its keys, what is read from
the transcripts, and how values are masked.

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
