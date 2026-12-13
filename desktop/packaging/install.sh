#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Installs the Cobia desktop app from this directory, for you alone by default:
#
#   ./install.sh                     into ~/.local
#   sudo ./install.sh --prefix /usr/local
#   ./install.sh --uninstall [--prefix DIR]
#
# DESTDIR stages the files elsewhere, for packagers; the desktop entry still points at the prefix.

set -eu

id=org.getcobia.app
prefix=$HOME/.local
action=install

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            if [ $# -lt 2 ] || [ -z "$2" ]; then
                echo "--prefix needs a directory" >&2
                exit 1
            fi
            prefix=$2
            shift 2
            ;;
        --prefix=*)
            prefix=${1#--prefix=}
            if [ -z "$prefix" ]; then
                echo "--prefix needs a directory" >&2
                exit 1
            fi
            shift
            ;;
        --uninstall) action=uninstall; shift ;;
        -h | --help) sed -n '4,10s/^# \{0,1\}//p' "$0"; exit 0 ;;
        *) echo "unknown option: $1 (see --help)" >&2; exit 1 ;;
    esac
done

case "$prefix" in
    /*) ;;
    *) prefix=$(pwd)/$prefix ;;
esac
while [ "$prefix" != "/" ] && [ "${prefix%/}" != "$prefix" ]; do
    prefix=${prefix%/}
done

here=$(cd "$(dirname "$0")" && pwd)
root=${DESTDIR:-}$prefix
bin=$root/bin
share=$root/share
docs=$share/doc/cobia-desktop

icons() {
    (cd "$here/icons" && find hicolor -type f)
}

refresh() {
    if [ -n "${DESTDIR:-}" ]; then
        return
    fi
    if command -v update-desktop-database > /dev/null; then
        update-desktop-database -q "$share/applications"
    elif [ "$action" = install ]; then
        echo "update-desktop-database isn't installed (it comes with desktop-file-utils), so some desktops may not open cobia:// links in the app until something else refreshes $share/applications." >&2
    fi
    if command -v gtk-update-icon-cache > /dev/null && [ -f "$share/icons/hicolor/index.theme" ]; then
        gtk-update-icon-cache -q -t "$share/icons/hicolor" || true
    fi
}

if [ "$action" = uninstall ]; then
    rm -f "$bin/cobia-desktop" "$share/applications/$id.desktop" "$share/metainfo/$id.metainfo.xml"
    rm -rf "$docs"
    for icon in $(icons); do
        rm -f "$share/icons/$icon"
    done
    refresh
    echo "Removed Cobia from $prefix. Your servers and settings are kept in ~/.config/cobia and ~/.local/state/cobia."
    exit 0
fi

install -Dm755 "$here/cobia-desktop" "$bin/cobia-desktop"
install -d "$share/applications"
PREFIX="$prefix" awk '
    index($0, "Exec=cobia-desktop") == 1 {
        p = ENVIRON["PREFIX"] "/bin/cobia-desktop"
        gsub(/\\/, "\\\\\\\\", p)
        gsub(/"/, "\\\"", p)
        $0 = "Exec=\"" p "\"" substr($0, length("Exec=cobia-desktop") + 1)
    }
    { print }
' "$here/$id.desktop" > "$share/applications/$id.desktop"
chmod 644 "$share/applications/$id.desktop"
install -Dm644 "$here/$id.metainfo.xml" "$share/metainfo/$id.metainfo.xml"
for icon in $(icons); do
    install -Dm644 "$here/icons/$icon" "$share/icons/$icon"
done
for doc in LICENSE README.md THIRD_PARTY_LICENSES; do
    install -Dm644 "$here/$doc" "$docs/$doc"
done
refresh

echo "Installed Cobia into $prefix; it's in your applications menu."
if [ -n "${DESTDIR:-}" ]; then
    exit 0
fi
case ":${XDG_DATA_DIRS:-/usr/local/share:/usr/share}:${XDG_DATA_HOME:-$HOME/.local/share}:" in
    *":$prefix/share:"* | *":$prefix/share/:"*) ;;
    *) echo "$prefix/share isn't in XDG_DATA_DIRS, so your desktop won't find the app's menu entry or cobia:// links." >&2 ;;
esac
case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) echo "To run cobia-desktop from a terminal, add $prefix/bin to your PATH." >&2 ;;
esac
