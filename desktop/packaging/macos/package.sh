#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Packages a built desktop app as cobia.app in a disk image:
#
#   desktop/packaging/macos/package.sh <binary> <THIRD_PARTY_LICENSES> <version> <arch> <out-dir>
#
# Run it on macOS from the repository root; it needs Xcode 26's actool for the icon. The app is
# signed ad hoc, which Apple silicon needs to run it at all; it isn't notarized, so the first launch
# goes through System Settings, as README-macos.md says.

set -eu

binary=$1
licenses=$2
version=$3
arch=$4
out=$5
here=desktop/packaging/macos
name=cobia-desktop-$version-$arch-macos
work=$out/$name
app=$work/cobia.app

rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/cobia-desktop"
sed "s/@VERSION@/${version%%-*}/" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# Cobia.icon is an Icon Composer icon: actool makes Assets.car for macOS 26 and Cobia.icns for older ones.
xcrun actool "$here/Cobia.icon" --compile "$app/Contents/Resources" --app-icon Cobia --platform macosx \
    --target-device mac --minimum-deployment-target 11.0 --output-partial-info-plist "$out/icon.plist" \
    --errors --warnings
test -f "$app/Contents/Resources/Assets.car" -a -f "$app/Contents/Resources/Cobia.icns"
cp "$licenses" "$app/Contents/Resources/THIRD_PARTY_LICENSES"

codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"

cp LICENSE "$work/LICENSE"
cp "$licenses" "$work/THIRD_PARTY_LICENSES"
cp "$here/README-macos.md" "$work/README.md"
ln -s /Applications "$work/Applications"

# hdiutil's own guess at the image's size can come up short.
size=$(($(du -sm "$work" | cut -f1) + 32))
hdiutil create -volname Cobia -srcfolder "$work" -size "${size}m" -ov -format UDZO "$out/$name.dmg"
