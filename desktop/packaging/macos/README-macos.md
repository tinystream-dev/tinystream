# Cobia for macOS

The desktop app for [cobia](https://github.com/getcobia/cobia), a small self-hosted
media server for your shows, movies, music and books. It needs a Cobia server to connect to.

## Installing

Drag `cobia.app` onto `Applications`. The app isn't notarized by Apple, so the first time,
macOS refuses to open it: open it once anyway, then allow it under System Settings → Privacy &
Security, at "Cobia was blocked". Once it has run, `cobia://` links (Watch Together
invites, for one) open in it.

Your servers and settings are in `~/Library/Application Support/cobia`, and its cache in
`~/Library/Caches/cobia`; sign-ins are in your login keychain, under `cobia`.

## Requirements

- A Mac with Apple silicon or Intel, on macOS 11 (Big Sur) or later.

## Licenses

Cobia is free software under the GNU Affero General Public License version 3 or later; see
`LICENSE`. `THIRD_PARTY_LICENSES` has the notices of everything it's built with, and where to get
their source.
