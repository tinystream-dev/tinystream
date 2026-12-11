#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Packages a built desktop app as tinystream.app in a disk image, with its checksum:
#
#   desktop/packaging/macos/package.sh <binary> <THIRD_PARTY_LICENSES> <version> <arch> <out-dir>
#
# Run it on macOS from the repository root; it needs rsvg-convert (librsvg) for the icon. The app is
# signed ad hoc, which Apple silicon needs to run it at all; it isn't notarized, so the first launch
# goes through System Settings, as README-macos.md says.

set -eu

binary=$1
licenses=$2
version=$3
arch=$4
out=$5
here=desktop/packaging/macos
name=tinystream-desktop-$version-$arch-macos
work=$out/$name
app=$work/tinystream.app

rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/tinystream-desktop"
sed "s/@VERSION@/${version%%-*}/" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

iconset=$out/AppIcon.iconset
rm -rf "$iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    rsvg-convert -w $size -h $size desktop/app/resources/dev.tinystream.app.svg -o "$iconset/icon_${size}x${size}.png"
    double=$((size * 2))
    rsvg-convert -w $double -h $double desktop/app/resources/dev.tinystream.app.svg -o "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
cp "$licenses" "$app/Contents/Resources/THIRD_PARTY_LICENSES"

codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"

cp LICENSE "$work/LICENSE"
cp "$licenses" "$work/THIRD_PARTY_LICENSES"
cp "$here/README-macos.md" "$work/README.md"
ln -s /Applications "$work/Applications"

# hdiutil's own guess at the image's size can come up short.
size=$(($(du -sm "$work" | cut -f1) + 32))
hdiutil create -volname tinystream -srcfolder "$work" -size "${size}m" -ov -format UDZO "$out/$name.dmg"
(cd "$out" && shasum -a 256 "$name.dmg" > "$name.dmg.sha256")
