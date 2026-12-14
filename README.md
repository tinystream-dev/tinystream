<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logos/cobia-compact-white.svg">
  <img src="assets/logos/cobia-compact-black.svg" alt="Cobia" width="320">
</picture>

A small self-hosted media server for your shows, movies, music and books.

[![Latest release](https://img.shields.io/github/v/release/getcobia/cobia?sort=semver)](https://github.com/getcobia/cobia/releases/latest)
[![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg)](LICENSE)

<br>

<img src="assets/screenshots/home.webp" alt="The Cobia home page, continuing Sintel" width="100%">

<sub>Films by <a href="https://studio.blender.org/films/">Blender Studio</a>, CC BY.</sub>

</div>

## Features

- Shows, movies, music and books, all from one binary with the web app built in.
- Subtitles that look the way they were made to, styled ASS included, wherever you watch.
- Hardware transcoding with VA-API or NVENC, and the CPU when there's no GPU to use.
- Watch Together and Listen Together, for movie nights and shared albums with friends.
- Clips of any moment, shared with a link.
- Lyrics and loudness normalization, plus OpenSubsonic so the music apps you already like keep working.
- Requests, a calendar, and downloads from the RSS and Torznab indexers you add.
- Invite links for friends and family.
- Tailscale Serve and Funnel, set up for you.
- Apps for Android and the desktop.

## Apps

The web app comes with the server, so you don't need anything else to start watching. If you'd like something native:

- **Desktop**, for Linux, Windows and macOS. It plays nearly everything as-is through mpv, so the server rarely has to transcode, and subtitles keep up with the picture far better than in a browser. It also has picture-in-picture, media keys, a tray icon, and downloads for when you're away from your server.
- **Android**, with the same library and subtitles in your pocket.

Both are on the [releases page](https://github.com/getcobia/cobia/releases/latest).

## Getting started

Point `/path/to/media` in [`docker-compose.yaml`](docker-compose.yaml) at your media, then:

```sh
mkdir -p config data && sudo chown 1000:1000 config data
docker compose up -d
```

Open <http://localhost:3000> and create the admin account. If you'd rather skip Docker, the releases page has the server for Linux (x86_64 and arm64) and Apple silicon Macs, and for Windows as a zip or an installer.

### Health checks

After startup, `GET /healthz` returns 204 while the HTTP server responds. `GET /readyz` also
checks that the database file exists, is not marked read-only and answers a query within two
seconds. It returns 503 on failure. Both endpoints are public and have empty responses.

For the supplied Debian image, add this under the `cobia` service in Compose. Adjust the
address if you change the server's listen address or port.

```yaml
healthcheck:
  test:
    - CMD
    - bash
    - -ec
    - |
      exec 3<>/dev/tcp/127.0.0.1/3000
      printf 'GET /readyz HTTP/1.0\r\nHost: localhost\r\n\r\n' >&3
      read -r protocol status rest <&3
      test "$$status" = 204
  interval: 30s
  timeout: 5s
  retries: 3
  start_period: 30s
```

## License

Released under the [AGPL-3.0-or-later](./LICENSE) open-source license. Subtitles are drawn by [rustyass](https://github.com/getcobia/rustyass), our pure-Rust take on libass, under the LGPL. The logos are by [hctr](mailto:hctr@hctr.xyz), under [CC BY-NC-ND 4.0](assets/logos/LICENSE.md).
