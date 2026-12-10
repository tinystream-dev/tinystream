# tinystream for macOS

The desktop app for [tinystream](https://github.com/tinystream-dev/tinystream), a small self-hosted
media server for your shows, movies, music and books. It needs a tinystream server to connect to.

## Installing

Drag `tinystream.app` onto `Applications`. The app isn't notarized by Apple, so the first time,
macOS refuses to open it: open it once anyway, then allow it under System Settings → Privacy &
Security, at "tinystream was blocked". Once it has run, `tinystream://` links (Watch Together
invites, for one) open in it.

Your servers and settings are in `~/Library/Application Support/tinystream`, and its cache in
`~/Library/Caches/tinystream`; sign-ins are in your login keychain, under `tinystream`.

## Requirements

- A Mac with Apple silicon or Intel, on macOS 11 (Big Sur) or later.

## Licenses

tinystream is free software under the GNU Affero General Public License version 3 or later; see
`LICENSE`. `THIRD_PARTY_LICENSES` has the notices of everything it's built with, and where to get
their source.
