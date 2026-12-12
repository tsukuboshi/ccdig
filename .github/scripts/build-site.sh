#!/usr/bin/env bash
# Builds the site that GitHub Pages serves: README.md and GUIDE.md as the
# English book at the root, README.ja.md and GUIDE.ja.md as the Japanese
# book under ja/.
#
# The documents stay where they are in the repository, so there is one copy
# to edit; site/ holds only the mdBook configuration of each book. Each
# build copies both into a temporary directory and builds from there,
# leaving the checkout as it was. CCDIG_SITE_SOURCE names another directory
# to take the documents from, as the tests do.
#
# Usage: .github/scripts/build-site.sh [OUT_DIR]   (default: target/site)

set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
source=${CCDIG_SITE_SOURCE:-$root}
out=${1:-$root/target/site}
# mdbook reads a relative --dest-dir against the directory it runs in, so
# pin it to where this script was called from before anything else.
if [[ $out != /* ]]; then
	out=$PWD/$out
fi

# The books are put together here, from site/ and the documents.
books=$(mktemp -d)
trap 'rm -rf -- "$books"' EXIT
for book in en ja; do
	mkdir -p "$books/$book/src"
	cp "$root/site/$book/book.toml" "$books/$book/"
	cp "$root/site/$book/src/SUMMARY.md" "$books/$book/src/"
done

# The sed script that rewrites the links of a document in each book. In the
# repository the documents link to each other by file name; in the site each
# book has README.md and GUIDE.md, which mdbook turns into index.html and
# GUIDE.html, and the Japanese book sits under ja/. A link to the other
# language goes to the built page, since a .md link only reaches a chapter
# of the same book. A link to README goes to index.html too: mdbook names
# the page so but still turns README.md in a link into README.html. The
# Japanese rules rewrite the links to the English documents before renaming
# the Japanese ones to theirs. The files the site leaves out are linked on
# GitHub.
repository_links='
s/\]\((LICENSE|CONTRIBUTING\.md|SECURITY\.md)([#) ])/](https:\/\/github.com\/tsukuboshi\/ccdig\/blob\/main\/\1\2/g
'
en_links=$repository_links'
s/\]\(README\.ja\.md([#) ])/](ja\/index.html\1/g
s/\]\(GUIDE\.ja\.md([#) ])/](ja\/GUIDE.html\1/g
s/\]\(README\.md([#) ])/](index.html\1/g
'
ja_links=$repository_links'
s/\]\(README\.md([#) ])/](..\/index.html\1/g
s/\]\(GUIDE\.md([#) ])/](..\/GUIDE.html\1/g
s/\]\(README\.ja\.md([#) ])/](index.html\1/g
s/\]\(GUIDE\.ja\.md([#) ])/](GUIDE.md\1/g
'

# Copies the document given into the book given under the name given, with
# its links rewritten for that book.
copy() {
	local from=$1 book=$2 name=$3 script
	if [[ $book == en ]]; then
		script=$en_links
	else
		script=$ja_links
	fi
	sed -E "$script" "$source/$from" >"$books/$book/src/$name"
}

# The links a book may keep once rewritten: to another site, to a heading of
# the same page, to GUIDE.md of the same book, or to a page of either book.
known='^(https?://|mailto:|#|GUIDE\.md(#|$)|(ja/|\.\./)?(index|GUIDE)\.html(#|$))'

# Prints each link of the copied document given that no rule above rewrote
# and the site has no page for, after the name of its source. Only inline
# links are read; the documents have no reference-style or HTML links.
unknown_links() {
	local from=$1 copied=$2
	{ grep -oE '\]\([^) ]+' "$copied" || true; } |
		cut -c3- |
		{ grep -vE "$known" || true; } |
		sed "s|^|$from: |"
}

copy README.md en README.md
copy GUIDE.md en GUIDE.md
copy README.ja.md ja README.md
copy GUIDE.ja.md ja GUIDE.md

unknown=$(
	unknown_links README.md "$books/en/src/README.md"
	unknown_links GUIDE.md "$books/en/src/GUIDE.md"
	unknown_links README.ja.md "$books/ja/src/README.md"
	unknown_links GUIDE.ja.md "$books/ja/src/GUIDE.md"
)
# Building with such a link would publish it broken.
if [[ -n $unknown ]]; then
	echo "build-site.sh: links the site has no page for; add a rule for them:" >&2
	printf '%s\n' "$unknown" >&2
	exit 1
fi

mdbook build "$books/en" -d "$out"
mdbook build "$books/ja" -d "$out/ja"
