#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Fails unless every library <binary> links comes with macOS, since the app brings none of its own:
# FFmpeg, libmpv and the rest are linked statically.
#
#   desktop/packaging/macos/check-dylibs.sh <binary>

set -eu

binary=$1
status=0
listing=$(otool -L "$binary")
libraries=$(printf '%s\n' "$listing" | tail -n +2 | sed 's/^[[:space:]]*//; s/ (compatibility.*//')
[ -n "$libraries" ] || { echo "found no libraries in $binary" >&2; exit 1; }

for library in $libraries; do
    case "$library" in
        /System/Library/* | /usr/lib/*) ;;
        *)
            echo "$binary links $library, which doesn't come with macOS" >&2
            status=1
            ;;
    esac
done

echo "$binary links:"
printf '  %s\n' $libraries
exit $status
