#!/usr/bin/env bash
# Packages the release binary for $TARGET as ccdig-$TARGET.tar.gz and its
# SHA-256 file, in the current directory.
#
# The asset names carry no version, so the README can link to
# releases/latest/download/. The formula in tsukuboshi/homebrew-tap
# downloads this tarball by name and installs ccdig from the one directory
# in it, so keep both. GUIDE.md goes next to README.md, whose links point
# to it.
#
# Runs on macOS and, when the release falls back to a cross build, on
# Linux, so it gives the BSD tar and GNU tar each the options they take
# for the same layout.
#
# Usage: TARGET=aarch64-apple-darwin .github/scripts/package.sh

set -euo pipefail

target=${TARGET:?set TARGET to the Rust target triple}
name="ccdig-$target"

mkdir "$name"
cp "target/$target/release/ccdig" LICENSE README.md GUIDE.md "$name/"
if [[ $(uname -s) == Darwin ]]; then
	# Leave out extended attributes and ._ files, so extracting does not
	# bring back a quarantine flag.
	COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -czf "$name.tar.gz" "$name"
else
	# Owned by root, so the archive names no account of the runner.
	tar --no-xattrs --owner=0 --group=0 --numeric-owner -czf "$name.tar.gz" "$name"
fi
shasum -a 256 "$name.tar.gz" >"$name.tar.gz.sha256"
