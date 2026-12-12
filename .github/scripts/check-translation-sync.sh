#!/usr/bin/env bash
# Checks that each Japanese document follows its English source:
# README.ja.md follows README.md, and GUIDE.ja.md follows GUIDE.md. With two
# files given, checks only that pair.
#
# Translation is not checked; the structure and every literal are. Both
# files are split at their headings, and each pair of sections must have the
# same code blocks, table sizes, list item counts, inline code, and link
# targets, each as often, and the Japanese section must hold every number
# of the English one. Comments in shell blocks may be translated.
#
# Not read: setext headings, reference-style links, HTML links, `1)` items,
# HTML comments, and link targets with parentheses in them.
#
# Usage: .github/scripts/check-translation-sync.sh [EN.md JA.md]

set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)

# Without files, each pair is checked by a run of its own, so every pair's
# drifts are reported and an error in one run still fails it: errexit is
# off in a command on the left of ||, but not in a process it starts.
if (($# == 0)); then
	status=0
	"$BASH" "$0" "$root/README.md" "$root/README.ja.md" || status=1
	"$BASH" "$0" "$root/GUIDE.md" "$root/GUIDE.ja.md" || status=1
	exit "$status"
fi
if (($# != 2)); then
	echo "usage: $0 [EN.md JA.md]" >&2
	exit 2
fi
en=$1
ja=$2
for file in "$en" "$ja"; do
	if [[ ! -f $file ]]; then
		echo "$file: no such file" >&2
		exit 1
	fi
done

# Prints one "<section>\t<item>" line per item a translation must keep.
# Only POSIX awk is used, so it runs the same on macOS and on the CI runner.
program=$(
	cat <<'AWK'
function emit(item) { printf "%03d\t%s\n", sec, item }

# A link target without its title. In a Japanese file, a link to either
# README or either GUIDE is named as the English file names it, so the
# language links and anchors match. Only the file name is swapped and the
# anchor is kept, so a link to a heading of the other file must name one
# whose text is the same in English and Japanese, such as #records or #html.
function target(value,    dot) {
  sub(/[ \t].*$/, "", value)
  if (!swap) return value
  dot = index(value, ".")
  if (value ~ /^(README|GUIDE)\.md(#|$)/)
    return substr(value, 1, dot - 1) ".ja.md" substr(value, dot + 3)
  if (value ~ /^(README|GUIDE)\.ja\.md(#|$)/)
    return substr(value, 1, dot - 1) ".md" substr(value, dot + 6)
  return value
}

# Takes the text of `text` from `opener` to `closer` out, one span at a time,
# and returns what is left with each span replaced by a space.
function spans(text, opener, closer, kind, skip,    out, i, j, rest, value) {
  out = ""
  while ((i = index(text, opener)) > 0) {
    rest = substr(text, i + length(opener) - skip)
    j = index(rest, closer)
    if (j == 0) break
    value = substr(rest, 1, j - 1)
    if (kind == "link") value = target(value)
    emit(kind ": " value)
    out = out substr(text, 1, i - 1) " "
    text = substr(rest, j + length(closer))
  }
  return out text
}

function flush(    t, text) {
  for (t = 1; t <= tables; t++)
    emit(sprintf("table %02d: %d rows, %d columns", t, rows[t], cols[t]))
  emit("list: " bullets " bulleted, " numbered " numbered")
  text = spans(prose, "`", "`", "inline code", 0)
  text = spans(text, "](", ")", "link", 0)
  # Keep "http" of "<http" in the target.
  text = spans(text, "<http", ">", "link", 4)
  while (match(text, /[0-9]+(\.[0-9]+)*/)) {
    emit("number: " substr(text, RSTART, RLENGTH))
    text = substr(text, RSTART + RLENGTH)
  }
  tables = bullets = numbered = blocks = 0
  prose = ""
}

BEGIN { emit("title: (before the first heading)") }

# A fence closes on a line of at least as many of its own characters.
fence != "" {
  text = $0
  sub(/^[ \t]+/, "", text)
  if (index(text, fence) == 1 && text ~ /^(`+|~+)[ \t]*$/) {
    fence = ""
    next
  }
  line++
  shell = lang ~ /^(sh|bash|shell|zsh)$/
  code = $0
  if (shell && text ~ /^#/) code = "#"
  else if (shell) sub(/[ \t]+#.*$/, " #", code)
  emit(sprintf("code %02d line %04d: %s", blocks, line, code))
  next
}
{
  text = $0
  sub(/^[ \t]+/, "", text)
}
match(text, /^(```+|~~~+)/) {
  fence = substr(text, 1, RLENGTH)
  blocks++
  line = 0
  lang = substr(text, RLENGTH + 1)
  sub(/^[ \t]+/, "", lang)
  sub(/[ \t].*$/, "", lang)
  emit(sprintf("code %02d: language %s", blocks, lang == "" ? "(none)" : lang))
  in_table = 0
  next
}

/^#+ / {
  flush()
  sec++
  match($0, /^#+/)
  emit("heading: " RLENGTH)
  emit("title: " $0)
  in_table = 0
  next
}

{
  if (text ~ /^\|/) {
    if (!in_table) { tables++; rows[tables] = 0 }
    rows[tables]++
    cells = text
    sub(/^\|/, "", cells)
    sub(/\|[ \t]*$/, "", cells)
    cols[tables] = gsub(/\|/, "|", cells) + 1
    in_table = 1
  } else {
    in_table = 0
  }
  if (text ~ /^[-*+] /) {
    bullets++
    text = substr(text, 3)
  } else if (match(text, /^[0-9]+\. /)) {
    numbered++
    text = substr(text, RLENGTH + 1)
  }
  prose = prose " " text
}

END { flush() }
AWK
)

outline() {
	LC_ALL=C awk -v swap="$2" "$program" "$1"
}

# The outline in order, with an item that repeats in a section numbered
# from its second time on, so a translation must keep it as often.
skeleton() {
	outline "$1" "$2" |
		LC_ALL=C awk '{ n = ++seen[$0]; print (n > 1 ? $0 " (#" n ")" : $0) }' |
		LC_ALL=C sort
}

# The items of a skeleton with the section titles, which are translated,
# left out.
items() {
	skeleton "$1" "$2" | awk -F '\t' '$2 !~ /^title: /'
}

levels() {
	outline "$1" "$2" | awk -F '\t' '
    $2 ~ /^heading: / { sub(/^heading: /, "", $2); printf "%s ", $2 }'
}

en_name=$(basename "$en")
ja_name=$(basename "$ja")
en_levels=$(levels "$en" 0)
ja_levels=$(levels "$ja" 1)
if [[ $en_levels != "$ja_levels" ]]; then
	echo "$ja_name: heading levels differ: $en_name has [ $en_levels], $ja_name has [ $ja_levels]" >&2
	echo "$en_name is the source; update $ja_name to match it." >&2
	exit 1
fi

# Lines only in the English skeleton, then those only in the Japanese one.
# A number the Japanese text adds, as in "1 つ", is not a drift.
drifts=$(
	{
		LC_ALL=C comm -23 <(items "$en" 0) <(items "$ja" 1) |
			awk -v name="$en_name" '{ print name "\t" $0 }'
		LC_ALL=C comm -13 <(items "$en" 0) <(items "$ja" 1) |
			awk -F '\t' -v name="$ja_name" '$2 !~ /^number: / { print name "\t" $0 }'
	} | LC_ALL=C sort -t "$(printf '\t')" -k2,2 -s
)

if [[ -z $drifts ]]; then
	exit 0
fi
awk -F '\t' -v ja="$ja_name" '
  NR == FNR {
    if ($2 ~ /^title: /) title[$1 + 0] = substr($2, 8)
    next
  }
  {
    item = $0
    sub(/^[^\t]*\t[^\t]*\t/, "", item)
    printf "%s: section %d `%s`: only in %s: %s\n", ja, $2 + 0, title[$2 + 0], $1, item
  }
' <(outline "$en" 0) <(printf '%s\n' "$drifts") >&2
echo "$en_name is the source; update $ja_name to match it." >&2
exit 1
