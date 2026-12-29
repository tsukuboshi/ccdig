#!/usr/bin/env bash
# Checks that a release binary is an arm64 macOS executable that runs on
# macOS $MACOSX_DEPLOYMENT_TARGET and later.
#
# The release builds on Linux with cargo-zigbuild, where the binary
# cannot run, and ci-macos.yml builds it natively on macOS. A minimum
# version left to the linker follows the SDK it finds, 15.0 on a recent
# Mac, which would shut out older ones, so both builds name the version
# and are held to it here. Reads the headers with the llvm-objdump of the
# rustup llvm-tools component, which runs on both systems.
#
# Usage: MACOSX_DEPLOYMENT_TARGET=11.0 .github/scripts/check-binary.sh <binary>

set -euo pipefail

binary=${1:?usage: check-binary.sh <binary>}
want=${MACOSX_DEPLOYMENT_TARGET:?set MACOSX_DEPLOYMENT_TARGET to the minimum macOS version}

host=$(rustc -vV | sed -n 's/^host: //p')
objdump="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-objdump"
if [[ ! -x $objdump ]]; then
	echo "check-binary.sh: $objdump not found; run rustup component add llvm-tools" >&2
	exit 1
fi

if ! headers=$("$objdump" --macho --private-headers "$binary" 2>&1); then
	echo "check-binary.sh: cannot read the Mach-O headers of $binary:" >&2
	echo "$headers" >&2
	exit 1
fi

failures=0

# The row under the column names of the Mach header: magic, cputype, ...
header=$(awk '$1 == "magic" { getline; print; exit }' <<<"$headers")
if [[ -z $header ]]; then
	echo "check-binary.sh: $binary is not a Mach-O file" >&2
	exit 1
fi
read -r magic cputype _ _ filetype _ <<<"$header"
if [[ $magic != MH_MAGIC_64 || $cputype != ARM64 || $filetype != EXECUTE ]]; then
	echo "check-binary.sh: $binary is $magic $cputype $filetype, not an arm64 Mach-O executable" >&2
	failures=$((failures + 1))
fi

# platform and minos of the LC_BUILD_VERSION load command.
build_version=$(awk '$2 == "LC_BUILD_VERSION" { found = 1; next }
		found && $1 == "platform" { platform = $2 }
		found && $1 == "minos" { print platform, $2; exit }' <<<"$headers")
read -r platform minos <<<"$build_version"
if [[ $platform != macos ]]; then
	echo "check-binary.sh: $binary is built for platform '$platform', not macos" >&2
	failures=$((failures + 1))
fi
if [[ $minos != "$want" ]]; then
	echo "check-binary.sh: $binary needs macOS $minos or later, not $want" >&2
	failures=$((failures + 1))
fi

if [[ $failures -ne 0 ]]; then
	exit 1
fi
echo "check-binary.sh: $binary is an arm64 macOS executable for macOS $minos and later"
