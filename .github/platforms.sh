#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Reads a pull request's changed files, one per line, and prints whether CI should build for Windows
# and macOS too, as GitHub step outputs:
#
#   .github/platforms.sh < files >> "$GITHUB_OUTPUT"
#
# A file is Windows' or macOS' when its path says so, or when it has code for that platform or code
# that is everywhere but Linux. Dependencies, the toolchain and CI itself are everyone's.

set -eu

shared='(target_os|CARGO_CFG_TARGET_OS) *[!=]?=? *"linux"|cfg!?\(not\(target_os|CARGO_CFG_TARGET_(OS|FAMILY|VENDOR)'
windows_code="$shared|\"windows\"|cfg!?\((not\()?windows|windows-gnu|windows-msvc|mingw|\b[Ww]ine\b"
macos_code="$shared|\"macos\"|\"apple\"|apple-darwin|cfg!?\((not\()?unix|macOS"

windows=false
macos=false

while IFS= read -r file; do
    case "$file" in
        Cargo.lock | */Cargo.lock | rust-toolchain.toml | .github/platforms.sh | .github/workflows/ci.yml | .github/actions/*)
            windows=true
            macos=true
            ;;
        *[Ww]indows* | *win32* | *mingw* | *wgl* | *.dll* | */check-dlls.sh)
            windows=true
            ;;
        *macos* | *darwin* | *apple* | *cocoa* | *cgl* | *.plist | *.dylib*)
            macos=true
            ;;
    esac

    if [ -f "$file" ]; then
        if [ "$windows" = false ] && grep -qE "$windows_code" "$file"; then
            windows=true
        fi
        if [ "$macos" = false ] && grep -qE "$macos_code" "$file"; then
            macos=true
        fi
    fi
done

echo "windows=$windows"
echo "macos=$macos"
