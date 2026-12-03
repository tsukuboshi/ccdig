#!/usr/bin/env bash
# Installs the prebuilt ccdig binary for macOS on Apple silicon from a
# GitHub release, after checking it against the SHA-256 the release lists.
#
# Usage:
#   curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh | bash
#   curl -fsSL https://github.com/tsukuboshi/ccdig/releases/latest/download/install.sh | bash -s -- v0.1.0
#
# Environment:
#   CCDIG_VERSION        Release tag to install, such as v0.1.0, when no
#                        argument gives one (default: the latest release)
#   CCDIG_INSTALL_DIR    Directory to put ccdig in (default: ~/.local/bin)
#   CCDIG_DOWNLOAD_BASE  URL of the releases to download from, for tests
#                        (default: https://github.com/tsukuboshi/ccdig/releases)

set -euo pipefail

error() {
	echo "install.sh: $1" >&2
	exit 1
}

main() {
	local base=${CCDIG_DOWNLOAD_BASE:-https://github.com/tsukuboshi/ccdig/releases}
	local install_dir=${CCDIG_INSTALL_DIR:-$HOME/.local/bin}
	local name=ccdig-aarch64-apple-darwin
	local version=${1:-${CCDIG_VERSION:-latest}}
	# A tag as SemVer writes it, pre-releases such as v1.2.3-rc.1 included.
	if [[ $version != latest && ! $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
		error "invalid version '$version'; give a release tag such as v1.2.3"
	fi
	# The asset names carry no version, so the path picks the release.
	local url=$base/latest/download
	if [[ $version != latest ]]; then
		url=$base/download/$version
	fi

	local os arch
	os=$(uname -s)
	arch=$(uname -m)
	if [[ $os != Darwin || $arch != arm64 ]]; then
		error "no prebuilt binary for $os $arch; releases have one for macOS on Apple silicon only.
Build it with Rust instead:
  cargo install --locked --git https://github.com/tsukuboshi/ccdig"
	fi

	# Global rather than local: the EXIT trap runs after main has returned.
	tmp=$(mktemp -d)
	trap 'rm -rf -- "$tmp"' EXIT

	# Download over https only, file:// aside for the tests, and follow
	# GitHub's redirect to another host over https only too.
	local archive=$tmp/$name.tar.gz
	local fetch=(curl -fsSL --proto "=https,file" --proto-redir "=https")
	"${fetch[@]}" -o "$archive" "$url/$name.tar.gz"
	"${fetch[@]}" -o "$archive.sha256" "$url/$name.tar.gz.sha256"
	local expected actual
	expected=$(awk '{ print $1; exit }' "$archive.sha256")
	actual=$(shasum -a 256 "$archive" | awk '{ print $1 }')
	if [[ $actual != "$expected" ]]; then
		error "the SHA-256 of $name.tar.gz is $actual, but $url/$name.tar.gz.sha256 lists '$expected'"
	fi

	tar -xzf "$archive" -C "$tmp"
	install -d "$install_dir"
	# Absolute, so the PATH line below works from any directory.
	install_dir=$(cd "$install_dir" && pwd)
	install "$tmp/$name/ccdig" "$install_dir/"

	local installed
	installed=$("$install_dir/ccdig" version)
	echo "Installed $installed to $install_dir/ccdig"
	if [[ ":$PATH:" != *":$install_dir:"* ]]; then
		echo "$install_dir is not on your PATH. Add this line to your shell's startup file, such as ~/.zshrc:"
		echo "  export PATH=\"$install_dir:\$PATH\""
	fi
}

# Called last, so a download cut short runs nothing.
main "$@"
