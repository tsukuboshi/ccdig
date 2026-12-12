#!/usr/bin/env bash
# Tests build-site.sh.
#
# Builds the site from the documents in the repository into a temporary
# directory and checks the pages and the links in them, then runs it on fake
# documents through CCDIG_SITE_SOURCE to check what it refuses. Needs mdbook
# and lychee on PATH.
#
# Usage: .github/scripts/test-site.sh

set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

failures=0

fail() {
	echo "FAIL $label: $1" >&2
	if [[ -s $work/out ]]; then
		sed 's/^/    /' "$work/out" >&2
	fi
	failures=$((failures + 1))
}

# Runs build-site.sh into $site with the VAR=value arguments given in its
# environment. Sets status, and leaves its standard error in $work/out.
#
# $site is ccdig/ under $server, as GitHub Pages serves the site under
# /ccdig/, so the links the 404 pages make from site-url resolve.
runs=0
build() {
	runs=$((runs + 1))
	server=$work/server-$runs
	site=$server/ccdig
	status=0
	env "$@" "$root/.github/scripts/build-site.sh" "$site" >/dev/null 2>"$work/out" ||
		status=$?
}

build CCDIG_SITE_SOURCE="$root"
# Without a site, every check below would fail for the same reason.
if [[ $status -ne 0 ]]; then
	label="build"
	fail "exited with $status"
	echo "test-site.sh: the build failed; nothing else was checked" >&2
	exit 1
fi
# The checks below are on the pages, not on what mdbook printed.
: >"$work/out"

label="pages"
for page in index.html GUIDE.html ja/index.html ja/GUIDE.html; do
	if [[ ! -f $site/$page ]]; then
		fail "did not build $page"
	fi
done

# Passes when the page given holds a link to the target given.
links_to() {
	grep -qF "href=\"$2\"" "$site/$1"
}

label="language-links"
for pair in index.html:ja/index.html GUIDE.html:ja/GUIDE.html \
	ja/index.html:../index.html ja/GUIDE.html:../GUIDE.html; do
	page=${pair%%:*}
	target=${pair#*:}
	if ! links_to "$page" "$target"; then
		fail "$page does not link to $target"
	fi
done

label="guide-anchor"
if ! links_to ja/index.html GUIDE.html#records; then
	fail "the Japanese README does not link to GUIDE.html#records"
fi

label="repository-files"
for page in index.html ja/index.html; do
	for file in LICENSE CONTRIBUTING.md SECURITY.md; do
		target=https://github.com/tsukuboshi/ccdig/blob/main/$file
		if ! links_to "$page" "$target"; then
			fail "$page does not link to $target"
		fi
	done
done

# Every link between the pages, anchors included, leads somewhere. Links off
# the site are left to the documents' own review, so the test needs no
# network.
label="lychee"
if ! lychee --offline --include-fragments --no-progress --root-dir "$server" "$site" >"$work/out" 2>&1; then
	fail "found broken links"
fi
: >"$work/out"

# A document with a link the site has no page for, as when a document links
# to a new file in the repository.
label="unknown-link"
fake=$work/fake
mkdir -p "$fake"
for doc in README.md GUIDE.md README.ja.md GUIDE.ja.md; do
	printf '# %s\n' "$doc" >"$fake/$doc"
done
printf '\nSee [the architecture](ARCHITECTURE.md).\n' >>"$fake/GUIDE.ja.md"
build CCDIG_SITE_SOURCE="$fake"
if [[ $status -eq 0 ]]; then
	fail "succeeded with a link it does not rewrite"
elif ! grep -qF "GUIDE.ja.md: ARCHITECTURE.md" "$work/out"; then
	fail "did not name the document and the link"
elif [[ -e $site ]]; then
	fail "built the site with a link it does not rewrite"
fi

# The builds above, the failed one included, work outside the checkout and
# leave site/ as it is, ignored files too. The global gitignore of whoever
# runs the test is not read, so it cannot hide a file left there.
label="untouched-checkout"
changes=$(git -C "$root" -c core.excludesFile=/dev/null \
	status --porcelain --ignored --untracked-files=all -- site)
if [[ -n $changes ]]; then
	printf '%s\n' "$changes" >"$work/out"
	fail "the builds left files in site/ or changed them"
fi

if [[ $failures -ne 0 ]]; then
	echo "test-site.sh: $failures case(s) failed" >&2
	exit 1
fi
echo "test-site.sh: all cases passed"
