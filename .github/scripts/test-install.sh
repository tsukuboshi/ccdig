#!/usr/bin/env bash
# Tests install.sh against a fake release on disk.
#
# Each case runs install.sh as a user would, with the release served from
# file:// through CCDIG_DOWNLOAD_BASE and uname answered by a stub first on
# PATH, and checks its exit status, its output, and what it left in the
# install directory.
#
# Usage: .github/scripts/test-install.sh

set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

target=aarch64-apple-darwin
failures=0

fail() {
	echo "FAIL $label: $1" >&2
	if [[ -s $work/out ]]; then
		sed 's/^/    /' "$work/out" >&2
	fi
	failures=$((failures + 1))
}

# Writes the assets of a release whose binary prints "ccdig <version>" into
# the directory given.
make_release() {
	local dir=$1 version=$2 name="ccdig-$target"
	mkdir -p "$dir/$name"
	printf '#!/bin/sh\necho "ccdig %s"\n' "$version" >"$dir/$name/ccdig"
	chmod +x "$dir/$name/ccdig"
	(cd "$dir" && tar -czf "$name.tar.gz" "$name" &&
		shasum -a 256 "$name.tar.gz" >"$name.tar.gz.sha256")
}

# A release tree laid out as GitHub serves it: the newest release under
# latest/download, each one under download/<tag>.
releases=$work/releases
make_release "$releases/latest/download" 0.2.0
make_release "$releases/download/v0.2.0" 0.2.0
make_release "$releases/download/v0.1.0" 0.1.0
make_release "$releases/download/v0.3.0-rc.1" 0.3.0-rc.1

# Runs install.sh with uname reporting the OS and architecture given, the
# VAR=value arguments that follow them in its environment, and the
# remaining arguments passed on. Sets status, and leaves the combined
# output in $work/out and the install directory in $dest.
#
# install.sh runs under /bin/bash, the bash 3.2 that macOS ships and most
# people pipe it to. Each run gets directories of its own, numbered rather
# than named after the case, so no label ends up in a path.
runs=0
run_install() {
	local os=$1 arch=$2
	shift 2
	runs=$((runs + 1))
	local stub=$work/stub-$runs
	dest=$work/dest-$runs
	local vars=()
	while [[ $# -gt 0 && $1 == *=* ]]; do
		# A PATH given replaces the test's own, but the stub still comes first.
		if [[ $1 == PATH=* ]]; then
			vars+=("PATH=$stub:${1#PATH=}")
		else
			vars+=("$1")
		fi
		shift
	done
	mkdir -p "$stub"
	cat >"$stub/uname" <<EOF
#!/bin/sh
case "\$1" in
-s) echo "$os" ;;
-m) echo "$arch" ;;
*) exit 1 ;;
esac
EOF
	chmod +x "$stub/uname"
	status=0
	# bash 3.2 takes an empty "${vars[@]}" for an unset variable under set -u.
	# From $work, so a relative CCDIG_INSTALL_DIR stays inside it.
	(cd "$work" && env -u CCDIG_VERSION -u CCDIG_INSTALL_DIR \
		HOME="$work/home" PATH="$stub:$PATH" \
		CCDIG_DOWNLOAD_BASE="file://$releases" CCDIG_INSTALL_DIR="$dest" \
		${vars[@]+"${vars[@]}"} /bin/bash "$root/install.sh" "$@") >"$work/out" 2>&1 ||
		status=$?
}

label="latest"
run_install Darwin arm64
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$dest/ccdig" 2>&1) != "ccdig 0.2.0" ]]; then
	fail "did not install the latest release to CCDIG_INSTALL_DIR"
fi

label="default-directory"
run_install Darwin arm64 CCDIG_INSTALL_DIR=
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$work/home/.local/bin/ccdig" 2>&1) != "ccdig 0.2.0" ]]; then
	fail "did not install to ~/.local/bin by default"
fi

label="path-hint"
run_install Darwin arm64
if ! grep -qF "export PATH=\"$dest:\$PATH\"" "$work/out"; then
	fail "did not say how to add the directory to PATH"
fi

label="relative-directory"
run_install Darwin arm64 CCDIG_INSTALL_DIR=relative/bin
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$work/relative/bin/ccdig" 2>&1) != "ccdig 0.2.0" ]]; then
	fail "did not install to the directory relative to where it ran"
elif ! grep -qF "export PATH=\"$work/relative/bin:\$PATH\"" "$work/out"; then
	fail "did not give the absolute path of the directory to add to PATH"
fi

label="no-path-hint"
run_install Darwin arm64 CCDIG_INSTALL_DIR="$work/on-path" PATH="$work/on-path:$PATH"
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif grep -qF "export PATH" "$work/out"; then
	fail "said to add a directory already on PATH"
fi

label="version-argument"
run_install Darwin arm64 v0.1.0
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$dest/ccdig" 2>&1) != "ccdig 0.1.0" ]]; then
	fail "did not install the release the argument names"
fi

label="pre-release"
run_install Darwin arm64 v0.3.0-rc.1
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$dest/ccdig" 2>&1) != "ccdig 0.3.0-rc.1" ]]; then
	fail "did not install the pre-release the argument names"
fi

label="version-variable"
run_install Darwin arm64 CCDIG_VERSION=v0.1.0
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$dest/ccdig" 2>&1) != "ccdig 0.1.0" ]]; then
	fail "did not install the release CCDIG_VERSION names"
fi

label="argument-over-variable"
run_install Darwin arm64 CCDIG_VERSION=v0.1.0 v0.2.0
if [[ $status -ne 0 ]]; then
	fail "exited with $status"
elif [[ $("$dest/ccdig" 2>&1) != "ccdig 0.2.0" ]]; then
	fail "the argument did not take precedence over CCDIG_VERSION"
fi

label="checksum-mismatch"
tampered=$work/tampered
make_release "$tampered/latest/download" 0.2.0
echo "0000000000000000000000000000000000000000000000000000000000000000  ccdig-$target.tar.gz" \
	>"$tampered/latest/download/ccdig-$target.tar.gz.sha256"
saved=$releases
releases=$tampered
run_install Darwin arm64
releases=$saved
if [[ $status -eq 0 ]]; then
	fail "succeeded although the checksum does not match"
elif [[ -e $dest/ccdig ]]; then
	fail "installed a binary whose checksum does not match"
elif ! grep -qF "SHA-256" "$work/out"; then
	fail "did not say that the SHA-256 does not match"
fi

label="missing-release"
run_install Darwin arm64 v9.9.9
if [[ $status -eq 0 ]]; then
	fail "succeeded for a release that does not exist"
elif [[ -e $dest/ccdig ]]; then
	fail "installed a binary for a release that does not exist"
fi

for version in 0.1.0 v0.1 "v0.1.0/../../latest/download" "v0.1.0 "; do
	label="invalid version '$version'"
	run_install Darwin arm64 "$version"
	if [[ $status -eq 0 ]]; then
		fail "accepted an invalid version"
	elif [[ -e $dest/ccdig ]]; then
		fail "installed a binary for an invalid version"
	elif ! grep -qF "v1.2.3" "$work/out"; then
		fail "did not show the expected form of a version"
	fi
done

for platform in "Linux x86_64" "Linux aarch64" "Darwin x86_64"; do
	label="unsupported $platform"
	# shellcheck disable=SC2086 # Split into the OS and the architecture.
	run_install $platform
	if [[ $status -eq 0 ]]; then
		fail "succeeded on an unsupported platform"
	elif [[ -e $dest/ccdig ]]; then
		fail "installed a binary on an unsupported platform"
	elif ! grep -qF "cargo install --locked --git https://github.com/tsukuboshi/ccdig" "$work/out"; then
		fail "did not point to cargo install"
	fi
done

if [[ $failures -ne 0 ]]; then
	echo "test-install.sh: $failures case(s) failed" >&2
	exit 1
fi
echo "test-install.sh: all cases passed"
