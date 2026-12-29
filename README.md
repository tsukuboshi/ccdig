# ccdig

[![CI](https://github.com/tsukuboshi/ccdig/actions/workflows/ci.yml/badge.svg)](https://github.com/tsukuboshi/ccdig/actions/workflows/ci.yml)

Pull the logs you need out of your Claude Code session transcripts,
formatted and masked: to read a session back, to search past sessions,
to pass them to an LLM or to people, or to count them and look back on
how you work. Combine filters for time, project, session, branch, text,
record type, tool, outcome, and skill to narrow the history down to the
part that matters, and count the records and tokens with `stats`. `records`, `sessions`, and `stats` write
JSON Lines to process by default, on a terminal and in a pipe alike; give
`--format md` for Markdown for an agent, or you, to read, or
`--format html` for one page to pass on to people. Common secrets are masked by default,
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
  CCDIG_INSTALL_DIR=~/bin bash -s -- v0.1.5
```

## Use cases

### Read a session

Read what a session asked for and what it came to without opening the
transcript. Lay out only the prompts and the last reply of each turn, and
even a long session can be followed as it went. Read long texts cut
short, and read on only where it matters.

```sh
# Only the prompts the user typed, 300 characters each
# --kind text: keeps only the words the user typed, not commands,
# answers, plans, or rejections
# --superseded false: keeps only the last of a prompt sent again
ccdig records --session 1a2b --type prompt --kind text --superseded false --message-chars 300

# How a session went: its prompts and what each turn came to
# --final true: keeps only the last reply of each turn, what the turn came to
ccdig records --session 1a2b --type prompt,reply --final true --format md

# What turns 76 and 95 came to, alone
# --turn: picks turns by the numbers the headings of Markdown and HTML show
ccdig records --session 1a2b --turn 76,95 --type reply --final true --format md

# A session's replies, each cut to 1500 characters
ccdig records --session 1a2b --type reply --message-chars 1500 --format md

# Read on where the cut left off
# --message-chars FROM-TO: the range named at the end of a text cut short
ccdig records --session 1a2b --turn 76 --type reply --message-chars 1501-3000 --format md

# Read on from a record, by the time its JSON or Markdown wrote
# --since: takes the time with its offset as written, whatever --tz is
ccdig records --session 1a2b --since 2026-10-15T09:01:00+09:00 --type prompt,reply --format md

# Before picking up another session, what it asked for and what each turn
# came to
ccdig records --session 1a2b --type prompt,reply --final true --superseded false --format md

# The flags given every time, kept in a shell function
# Use it as ccread --session 1a2b
ccread() { ccdig records --type reply --message-chars 1500 --format md "$@"; }
```

### Search past sessions

Find what was decided or tried in past sessions. Find the sessions that
matched a word most with `sessions` first, then read around each match
with `records` to follow the prompts and replies of the time as they
went. Run ccdig from inside Claude Code, and Claude can search the other
sessions itself; leave out the session that is running and keep the
output small, so reading it takes few tokens. Search by the path of a
file, and it finds the sessions that changed the file and when, to check
later which request a change came from.

```sh
# The sessions whose prompts mention "deploy" most, each with its first match
# --session '!current': leaves out the session that is running
# --sort prompt-matches: puts a session that only quoted it in a reply later
ccdig sessions --session '!current' --igrep deploy --sort prompt-matches \
  --fields '!usage' --limit 10

# Where a session found is: its full ID, the directory it started in, its
# transcript, and the command that resumes it
# (the Session column of Markdown shows the first 8 characters of the ID)
ccdig sessions --session b799 --format json --fields session,cwd,file,resume_command

# The sessions that mention "deploy", as a narrow table
# --fields: only the columns named, without those each session repeats
ccdig sessions --igrep deploy --fields session,match_counts,first_match,session_titles \
  --format md

# The sessions of a repository that moved, in both places
# --project: picks by a part of the directory name, as blog of
# ~/work/blog and ~/src/blog
ccdig sessions --project blog --format md

# The sessions that mention a name or the one it replaced, in one search
# (--igrep old-name --igrep new-name finds the same sessions)
ccdig sessions --session '!current' --igrep 'old-name|new-name' --sort prompt-matches \
  --format md

# The sessions that mention both "deploy" and "rollback"
# --grep-mode all: every pattern matches, each in any record
ccdig sessions --igrep deploy --igrep rollback --grep-mode all --format md

# The sessions that mention "box" as a word, not "inbox" or "sandbox"
ccdig sessions --igrep '\bbox\b' --format md

# The sessions of the current directory started in a week, with their
# first prompts
# --keep-pastes: keeps the pastes in the first prompts as written
ccdig sessions --project . --started-since 2026-10-05 --started-until 2026-10-11 \
  --keep-pastes --format md

# In the session found, the records that matched and 2 before and after
ccdig records --session b799 --igrep deploy --around-records 2 --format md

# The turns whose final replies mention "deploy", and 1 turn before and after
ccdig records --session b799 --type prompt,reply --final true --igrep deploy \
  --around-turns 1 --format md

# Of a long reply, only the lines that matched and 1 line around each
ccdig records --type reply --igrep deploy --around-lines 1 --format md

# The other sessions' prompts, replies, and tool calls that mention
# "deploy", 20 at most
# --grep '!WIP': leaves out those that mention "WIP" in capitals
# (--igrep ignores case)
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --grep '!WIP' --format md --limit 20

# The same search in JSON Lines, kept small for Claude to read
# --message-chars, --tool-chars: cut the texts and the tool I/O short
# --fields: leaves out the keys every record repeats
ccdig records --session '!current' --type prompt,reply,call --igrep deploy \
  --message-chars 500 --tool-chars 200 \
  --fields '!agent,!session_title,!project,!project_name,!cwd,!branch'

# A session as its prompts and final replies
# --max-chars: fits the texts in 20000 characters, saying on stderr how
# many did not fit and the --since that reads on from the first of them
ccdig records --session b799 --type prompt,reply --final true --max-chars 20000

# Every line that mentions "deploy", one line each, to scan many matches
# --format lines: each matched line after its time, session, and type
ccdig records --type prompt,reply,call --igrep deploy --format lines

# The same matched lines put together, each with how many times it came
# --fields type: only the type before each line, so uniq -c counts the lines
ccdig records --type prompt,reply,call,result --igrep deploy --format lines --fields type | sort | uniq -c | sort -rn

# The calls that changed src/main.rs, with the session, time, and tool
ccdig records --touched src/main.rs --fields session,timestamp,tool

# The calls that changed a Rust file under src, however deep
# --touched 'src/**/*.rs': * matches within a part of a path, ** across parts
ccdig records --touched 'src/**/*.rs' --fields session,timestamp,tool

# The sessions that edited or wrote src/cli
# --touched-tool: leaves out the Bash commands that only name it
ccdig sessions --touched src/cli --touched-tool Edit,Write --format md
```

### Hand context to an LLM

`digest` writes the prompts of the sessions selected as Markdown capped
in size. An LLM can be given what past sessions asked for without their
whole logs, to start a new session where another left off, or to draft a
weekly report from the week's prompts. For what the sessions came to,
give the last reply of each turn, cut short.

```sh
# What a session asked for, at most 4000 characters, to pick it up in a
# new session
# digest keeps only the last of a prompt sent again by default
ccdig digest --session 1a2b --max-session-chars 4000

# A week's prompts, as material for a weekly report
# --message-chars, --max-session-chars: 300 characters a prompt, 2000 a session
ccdig digest --since 2026-10-05 --until 2026-10-11 \
  --message-chars 300 --max-session-chars 2000

# What the other sessions of the current directory came to, for Claude
# to read first
# --message-chars 800: cuts each reply to 800 characters
ccdig records --project . --session '!current' --type reply --final true \
  --message-chars 800 --format md

# The prompts on the branch feature/login, for an agent to review its PR
ccdig digest --branch feature/login
```

### Share a log with people

A session can go out to people as one HTML page, in the order it was
written. Markdown is for an agent, or you, to read; what goes to people
is the page, which reads in a browser without anything installed. Common secrets are masked by default, and the names
of customers and repositories listed in a file read as labels such as
`［repo1］`; what was masked, and how many times, can be checked before
it goes out. The HTML page runs no script and loads nothing, so it can be
attached to a PR as the story of the work, handed to a customer as a
record of what the agent ran and changed, or printed to a PDF for a
report. The output that checks the masks holds the secrets as they were:
never pass it on, nor run it inside Claude Code, whose transcript would
keep it.

```sh
# One session, also masking emails, IPs, the user name, and the values
# listed in a file
# --mask-report text: says on stderr what was masked, and how many times
ccdig records --session 1a2b --format html --mask email,ip,user \
  --mask-values @secrets.json --mask-report text > session.html

# The same session unmasked, to check the masks on your own machine
# Run it on your own terminal, not inside Claude Code, and never pass it on
ccdig records --session 1a2b --format html --no-mask > unmasked.html

# Each value the masks hid, the git email too
# --reveal-masked: writes the values on stderr alone
# Run it on your own terminal, not inside Claude Code, and never pass it on
ccdig records --session 1a2b --mask git-email --reveal-masked > /dev/null

# A log for a teammate on the US west coast
# --tz: writes the times in their local time
ccdig records --session 1a2b --format html --tz America/Los_Angeles > session.html

# For a customer: turns 1 to 3 and 7 as one page, trimmed and checked
# before it goes out
# --fields '!result': leaves out the results of the calls
# --no-preview: leaves out the previews of a question
# --forbid: stops before writing if a name listed in the file is left in
# the page
ccdig records --session 1a2b --turn 1-3,7 --type prompt,reply,call --fields '!result' \
  --no-preview --forbid @do-not-share.txt --format html --mask-report text > session.html

# For a customer: the shell commands the agent ran, each input and output
# cut to 2000 characters
# --lang ja: writes the headings and labels in Japanese
ccdig records --session 1a2b --tool Bash --tool-chars 2000 --lang ja \
  --format html --mask-report text > commands.html
```

### Count usage

Count the records, sessions, and tokens per project, month, or skill, to
see how much AI each project used or which skills are used most. The
transcripts copied from another machine can be counted too, and a script
can count them on a schedule.

```sh
# Records and tokens per project and month
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31

# The project of the current directory, month by month
ccdig stats --project . --by month

# Output tokens per skill, most first
ccdig stats --by skill --type reply,call --since 2026-10-01 --sort output-tokens

# How many minutes each session of a month ran
# --time-format unix: writes the times as seconds, which jq can subtract
ccdig sessions --since 2026-10-01 --until 2026-10-31 --time-format unix \
  --fields session_titles,started_at,ended_at |
  jq '{title: .session_titles[-1], minutes: ((.ended_at - .started_at) / 60 | floor)}'

# A month's counts from a copy of the transcripts, as JSON for a script
# --root: reads the transcripts kept elsewhere, such as a copy from
# another machine
# --format json: writes the range and the masks of the run with the counts
# --on-skip fail: ends with status 4 when a line cannot be read,
# so a gap does not pass for a quiet month
# A redirect empties the old file first, so write a new one
# and move it over the old one only when ccdig succeeds
ccdig stats --by project,month --since 2026-10-01 --until 2026-10-31 \
  --root ~/backup/claude/projects --format json --on-skip fail > usage.json.new &&
  mv usage.json.new usage.json

# Sessions Claude Code has since cleaned up, from a backup zip
# --root: also takes a zip of ~/.claude/projects, read without
# extracting it
ccdig sessions --root ~/backup/claude-projects.zip --since 2025-01-01 --format md
```

### Review how you use Claude Code

Count the calls a permission rule stopped, the calls you turned down, and
the Bash commands run most, as material for tuning the allow and deny
lists of `settings.json`. Find a command that keeps failing, and where in
its steps a skill fails. A session where plans were turned down or asked
for again and again is a sign that the first prompt left conditions out;
the comments typed when turning a plan down show the conditions added
later.

```sh
# The calls a permission rule stopped, per tool
ccdig stats --denial permission-rule --by tool --since 2026-10-05 --until 2026-10-11

# The Bash commands run most, as candidates for permissions.allow
# --by command: counts by the head of the command, such as git diff
ccdig stats --by command --type call --tool Bash --since 2026-10-05 --until 2026-10-11

# The calls you turned down
ccdig records --denial user-rejected --format md

# Failed Bash calls
# --subagents: includes the sub-agents' calls
ccdig records --type result --tool Bash --status error --subagents --format md

# The calls that failed while the skill weekly-report ran
ccdig records --type result --skill weekly-report --status error --format md

# Records and tokens per kind of sub-agent
# --by subagent_type: counts by kind, such as Explore
ccdig stats --by subagent_type --subagents --since 2026-10-01

# The sessions that asked to approve a plan twice or more
ccdig stats --by session --type call --tool ExitPlanMode --min-count 2

# The plans turned down, with the comments typed
# --kind plan: the answers to a plan, kept as prompts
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
